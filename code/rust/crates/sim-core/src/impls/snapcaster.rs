//! Snapcaster Mage ({1}{U} Human Wizard 2/1, flash): "When this creature enters, target instant or sorcery card in your
//! graveyard gains flashback until end of turn. The flashback cost is equal to its mana cost."
//!
//! The mark is `Player::fb_grant` (turn stamp, cards): the same mark Flashback (the card) puts on a card, read by
//! `human::cards::granted_flashback` (a person's graveyard casts: `legal::gy_mode`, the cost is the card's mana cost, no
//! alternative cost) and, for the AI, by `granted_options` below (offered from `brain::extra_options`) and `brain::do_cast_with`
//! (zone "gy": the card's mana cost, `cost_of`). A card cast from the graveyard with zone "gy" is exiled whenever it
//! leaves the stack (`cast.rs`: resolved, countered, fizzled).
//!
//! The mark ends with the turn (the stamp), when the card is not in the graveyard (`granted_flashback` is read only
//! for a card there) and when it comes back as a new object: `forget` is called where a card is cast from another zone
//! (`cast_card_inner`), put into a graveyard (`put_in_gy`) and milled, so a card that left and returned is unmarked.
//!
//! The trigger is an enters-caused ability like any other `etb` hook: an opponent's Elesh Norn, Mother of Machines
//! and Hushbringer blank it, and your own Elesh Norn, Panharmonicon and the like run it once more per extra instance
//! (each instance chooses its target; the AI never marks the same card twice, a person may name the same card for both).
//! The target is chosen as the trigger goes on the stack, before the table's window (the Kyodai pattern: under the
//! engine's probe the hook only reports whether the trigger goes on the stack, then it chooses once), and nothing
//! happens if the chosen card has left the graveyard by the time it resolves. With no instant or sorcery in the
//! graveyard the trigger is not put on the stack.
//!
//! AI (PROVISIONAL, never tuned by a sim): the target is the instant or sorcery card in the graveyard that scores best,
//! and a card it can cast this turn comes first: a Demonic Consultation or Tainted Pact with Thassa's Oracle in hand
//! (the Oracle line, `combos::oracle`) 100, else the card's `brain::card_utility` (a held kind, a counterspell or removal,
//! has none: 0.5), plus 0.1 per mana value; a card it cannot pay for with the mana left, or a sorcery outside its own main
//! phase, scores 10 less (the trigger is mandatory, so with nothing castable it still marks the best). The AI casts the
//! marked card from `brain::extra_options` like a printed flashback card, for its mana cost.

use crate::ai::brain::{Situation, card_utility};
use crate::cards::CardDb;
use crate::engine::cast::castable;
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use crate::engine::mana::{can_pay_price, cost_of};
use crate::engine::stack::target_window;
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Game, Step};

const SNAPCASTER: &str = "Snapcaster Mage";
const ORACLE: &str = "Thassa's Oracle";

/// the instant and sorcery cards in p's graveyard
fn targets(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).instant || g.db.get(c).sorcery).collect()
}

/// the cards in p's graveyard that have flashback from Snapcaster Mage (or Flashback) this turn
pub fn marked(g: &Game, p: PlayerId) -> Vec<CardId> {
    match &g.player(p).fb_grant {
        Some((st, cs)) if *st == g.turn_stamp() => cs.iter().copied().filter(|c| g.player(p).gy.contains(c)).collect(),
        _ => vec![],
    }
}

/// c, a card of player p's, is a new object: whatever flashback p's copy was given ends (cast from another zone, put into
/// a graveyard, milled). Only p's grant: a `CardId` names the card definition, so another player's copy of the same card
/// is a different object and keeps its own mark
pub fn forget(g: &mut Game, p: PlayerId, c: CardId) {
    if let Some((_, cs)) = g.player_mut(p).fb_grant.as_mut() {
        cs.retain(|&x| x != c);
    }
    if let Some((_, cs)) = g.player_mut(p).gy_grant.as_mut() {
        cs.retain(|&x| x != c); // --- gycast: so does Vohar's permission for it
    }
}

/// may p cast c now by timing: an instant any time, a sorcery in its own main phase with the stack empty
fn timing_ok(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.db.get(c).instant || (g.active == Some(p) && matches!(g.step, Step::Main1 | Step::Main2) && g.stack.is_empty())
}

/// the options the AI has for the cards marked now (flashback for their mana cost): each scored by `card_utility` less
/// 0.5, as a printed flashback is. `sorcery_ok`: sorcery timing is allowed in this window
pub fn granted_options(g: &Game, p: PlayerId, s: &Situation, sorcery_ok: bool) -> Vec<crate::hooks::Opt> {
    let mut o = vec![];
    for c in marked(g, p) {
        let d = g.db.get(c);
        // a card with a printed flashback is offered at that cost by the printed-flashback loop
        if d.tags.str(crate::tag::Tag::Fb).is_some()
            || (d.sorcery && !sorcery_ok)
            || crate::impls::vivi_cards::ai_own_options(g, c)
        {
            continue;
        }
        let (cg, cp) = cost_of(g, p, c).parts();
        if !can_pay_price(g, p, c, cg, &cp, false) || (g.cast_checks() && !castable(g, p, c, "gy")) {
            continue;
        }
        let Some(u) = card_utility(g, p, s, c) else { continue };
        o.push(crate::hooks::Opt {
            utility: u - 0.5,
            label: format!("{} (flashback from Snapcaster Mage)", d.name),
            act: Some(crate::hooks::Action::Cast { card: c, zone: Some("gy") }),
        });
    }
    o
}

/// the AI's score for marking c (see the module comment)
fn ai_score(g: &Game, p: PlayerId, s: &Situation, c: CardId) -> f64 {
    if crate::impls::vivi_cards::ai_own_options(g, c) {
        return -20.0; // no generic option casts it: the flashback would go unused
    }
    let d = g.db.get(c);
    let oracle_line = matches!(&*d.name, "Demonic Consultation" | "Tainted Pact")
        && g.player(p).hand.iter().any(|&h| &*g.db.get(h).name == ORACLE);
    let mut v = if oracle_line { 100.0 } else { card_utility(g, p, s, c).unwrap_or(0.5) } + 0.1 * d.cmc as f64;
    let (cg, cp) = cost_of(g, p, c).parts();
    if !can_pay_price(g, p, c, cg, &cp, false) || !timing_ok(g, p, c) {
        v -= 10.0;
    }
    v
}

fn ai_pick(g: &Game, p: PlayerId, cands: &[CardId]) -> Option<CardId> {
    let s = Situation::new(g, p);
    let mut best: Option<(CardId, f64)> = None;
    for &c in cands {
        let v = ai_score(g, p, &s, c);
        if best.is_none_or(|b| v > b.1) {
            best = Some((c, v));
        }
    }
    best.map(|b| b.0)
}

const TRIGGER: &str = "target instant or sorcery card in your graveyard gains flashback until end of turn";

fn snapcaster_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(()); // (p is who controlled Snapcaster as it entered: the trigger's controller)
    }
    // the target is chosen as the trigger goes on the stack (CR 601.2c, 603.3d: with none, it is not put there) and is
    // checked again as it resolves (CR 608.2b: a card that left the graveyard in response means nothing happens)
    let cands = |g: &Game| targets(g, p).into_iter().map(|c| Tgt::Card(c, p)).collect::<Vec<_>>();
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Card(c, q) if q == p && targets(g, p).contains(&c));
    let slot = Slot::one(
        "Snapcaster Mage: which instant or sorcery in your graveyard gains flashback this turn (its mana cost)?",
        &cands,
        &legal,
    );
    // a second instance (Elesh Norn, Panharmonicon) resolves its copy first, so the AI takes another card than the ones
    // already marked or chosen by another instance, rather than the same one twice; a person may name the same card
    let ai = |g: &Game| -> Option<TrigChoice> {
        let all = targets(g, p);
        let marked = marked(g, p);
        let chosen: Vec<CardId> = choice::pending_choices(g).iter().flat_map(|c| c.cards(0)).collect();
        let fresh: Vec<CardId> = all.iter().copied().filter(|c| !marked.contains(c) && !chosen.contains(c)).collect();
        let pick = ai_pick(g, p, &fresh).or_else(|| ai_pick(g, p, &all))?;
        Some(TrigChoice::of(Tgt::Card(pick, p)))
    };
    let Some(ch) = target_window(g, p, Some(src), TRIGGER, None, &Spec::single(&slot), &ai)? else {
        return Ok(()); // no target, countered, or the card left the graveyard in response: nothing happens
    };
    let Some(pick) = ch.card(0) else { return Ok(()) };
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    if pl.fb_grant.as_ref().map(|x| x.0) != Some(st) {
        pl.fb_grant = Some((st, vec![])); // last turn's grants have ended
    }
    let cs = &mut pl.fb_grant.as_mut().unwrap().1;
    if !cs.contains(&pick) {
        cs.push(pick);
    }
    crate::glog!(g, "    {} gains flashback this turn (Snapcaster Mage)", g.db.get(pick).name);
    Ok(())
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, SNAPCASTER)?.etb = Some(snapcaster_etb);
    Ok(())
}
