//! Cards of the Yoshimaru / Tymna blink deck whose Oracle text needs card code beyond the compiled patterns (the P6 set):
//! Sunpearl Kirin. (Haliya, Guided by Light is in `t45_heliod_zur.rs` and The Meathook Massacre in
//! `t45_urza_yawgmoth.rs`, where their other code is.) Each card's text is in the doc comment above its
//! code.

use crate::cards::CardDb;
use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use crate::engine::stack::target_window;
use crate::engine::stack::trigger_window;
use crate::engine::values::{colors_of, pval, untargetable_by_its_controller};
use crate::engine::zones::{bounce, draw};
use crate::flow::Res;
use crate::hooks::{Registry, Src};

use crate::ids::{PermId, PlayerId};
use crate::state::Game;

const KIRIN: &str = "Sunpearl Kirin";

/// what Sunpearl Kirin can return: a permanent, or one of the Treasure, Food, Clue and Blood tokens the engine keeps as
/// counters on the player (each is a nonland permanent too)
#[derive(Clone, Copy, PartialEq)]
enum Back {
    Perm(PermId),
    Token(&'static str),
}

fn live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased
}

/// another nonland permanent p controls (a creature that is also a land, by a card or by a token, is a land) that
/// `src`, with the colours it has now, may target
fn nonland(g: &Game, p: PlayerId, m: PermId, src: PermId) -> bool {
    live(g, m)
        && g.perm(m).owner == p
        && !g.player(p).lands.contains(&m)
        && g.perm(m).cd.is_none_or(|c| !g.db.get(c).land)
        && !untargetable_by_its_controller(g, m, colors_of(g, src))
}

fn candidates(g: &Game, p: PlayerId, src: PermId) -> Vec<Back> {
    let mut v: Vec<Back> =
        g.player(p).perms.iter().copied().filter(|&m| m != src && nonland(g, p, m, src)).map(Back::Perm).collect();
    let pl = g.player(p);
    for (kind, n) in [("Treasure", pl.treasures), ("Food", pl.foods), ("Clue", pl.clues), ("Blood", pl.bloods)] {
        if n > 0 {
            v.push(Back::Token(kind));
        }
    }
    v
}

// ================================================================== Sunpearl Kirin
/// **Sunpearl Kirin** ({1}{W} 2/1 Kirin, flash, flying): "When this creature enters, return up to one other target
/// nonland permanent you control to its owner's hand. If it was a token, draw a card." The card's tags carry no draw
/// (data/card_overrides.toml): this code does the whole trigger. A permanent goes back to its owner's hand (a
/// commander as the engine's bounce does); a token ceases to exist and its controller draws a card; a Treasure, Food,
/// Clue or Blood token (counters on the player in the engine) is returned the same way. The trigger does not depend on
/// Kirin still being on the battlefield, and the permanent must be a legal target for it (`values::untargetable_by_its_controller`: shroud, Lightning Greaves,
/// Whispersilk Cloak, protection from a colour Kirin has now; hexproof does not stop its controller). The target is
/// chosen as the trigger goes on the stack (CR 603.3d) and checked again as it resolves. A
/// person chooses among every candidate, or none ("up to one"). The AI returns the permanent whose enter effect is worth replaying most (`mine::flicker_worth`, at
/// least 2, the Displacer Kitten threshold; never a commander, a stolen permanent or one carrying counters it would
/// lose), or a token worth less than the card it draws (`pval` under 1: a 1/1 or 2/2 token); it never returns a
/// Treasure, Food, Clue or Blood.
fn kirin_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(()); // (p is who controlled Kirin as she entered: the trigger's controller, whoever has her now)
    }
    let nothing =
        if crate::human::is_human(g, p) { candidates(g, p, src).is_empty() } else { ai_choice(g, p, src).is_none() };
    if nothing {
        return empty_trigger(g, p, src);
    }
    let tgt = |b: Back| match b {
        Back::Perm(t) => Tgt::Perm(t),
        Back::Token(k) => Tgt::Token(k),
    };
    let cands = |g: &Game| candidates(g, p, src).into_iter().map(tgt).collect::<Vec<_>>();
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let prompt = "Sunpearl Kirin: return which other nonland permanent you control to its owner's hand?";
    let slot = Slot::up_to(1, prompt, &cands, &legal);
    let ai = |g: &Game| Some(ai_choice(g, p, src).map_or_else(TrigChoice::none, |b| TrigChoice::of(tgt(b))));
    let what = "return up to one other nonland permanent you control to its owner's hand";
    let Some(ch) = target_window(g, p, Some(src), what, None, &Spec::single(&slot), &ai)? else { return Ok(()) };
    let b = match ch.targets.first() {
        Some(&(_, Tgt::Perm(t))) => Back::Perm(t),
        Some(&(_, Tgt::Token(k))) => Back::Token(k),
        _ => return Ok(()),
    };
    let token = match b {
        Back::Perm(t) => {
            let token = g.perm(t).token;
            crate::glog!(g, "    Sunpearl Kirin returns {} to its owner's hand", g.perm(t).name);
            bounce(g, t)?; // a token is returned to the hand too (Stormfront Riders sees it) and then ceases to exist
            if g.perm(t).on_bf {
                return Ok(()); // it did not go: not returned, so no card
            }
            token
        }
        Back::Token(k) => {
            let pl = g.player_mut(p);
            match k {
                "Treasure" => pl.sac_treasure(),
                "Food" => pl.foods -= 1,
                "Clue" => pl.clues -= 1,
                _ => pl.bloods -= 1,
            }
            crate::glog!(g, "    Sunpearl Kirin returns a {k} token to its owner's hand: it ceases to exist");
            true
        }
    };
    if token {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

/// "Up to one target": with nothing to return the trigger is still put on the stack (CR 603.3d) and the table may
/// respond; importance 0 so no AI answers it (an AI-only table sees no stack push and no random draw)
fn empty_trigger(g: &mut Game, p: PlayerId, src: Src) -> Res {
    trigger_window(
        g,
        p,
        Some(src),
        "return up to one other nonland permanent you control to its owner's hand",
        Some(0.0),
    )?;
    Ok(())
}

/// the AI's choice (see `kirin_etb`): the highest score, the replay value of a permanent (at least 2) or what a token's
/// card is worth over the token (1.5 less its worth, when positive and more than half a card)
fn ai_choice(g: &Game, p: PlayerId, src: PermId) -> Option<Back> {
    let mut best: Option<(Back, f64)> = None;
    for m in g.player(p).perms.iter().copied().filter(|&m| m != src && nonland(g, p, m, src)) {
        let x = g.perm(m);
        if x.is_cmd || super::common::holds_live_exile(g, m) {
            continue; // returning an Oblivion Ring family permanent frees the card it holds
        }
        let score = if x.token {
            let v = 1.5 - pval(g, m);
            if v > 0.5 { v } else { continue }
        } else {
            let v = super::mine::flicker_worth(g, p, m);
            if v >= 2.0 { v } else { continue }
        };
        if best.is_none_or(|b| score > b.1) {
            best = Some((Back::Perm(m), score));
        }
    }
    best.map(|b| b.0)
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, KIRIN)?.etb = Some(kirin_etb);
    Ok(())
}
