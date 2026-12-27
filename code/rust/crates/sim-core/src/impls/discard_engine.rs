//! The Gix deck's discard engine: the cards whose rules are a response to a discard, and general cycling.
//!
//! **Discard payoffs.** One `zones::discard_cards` call is one discard event: every card fires `Event::Discard` and the
//! whole call fires `Event::DiscardBatch` once ("one or more cards"). Archfiend of Ifnir, Bone Miser, Containment
//! Construct, Moonstone, Harsh Mistress, Faith of the Devoted, Feast of Sanity and Necropotence are `Event::Discard`
//! hooks (one trigger per card); Cryptcaller Chariot is the `Event::DiscardBatch` hook. Cycling is a discard (the cost),
//! so "cycle or discard" triggers once per card: there is no cycle event.
//!
//! **"That card" triggers** (Necropotence, Moonstone, Containment Construct, Tergrid's inline steal) find the discarded
//! card in the graveyard by id. `Player::discard_pending` holds one entry for each card a discard put in a graveyard,
//! tagged with its discard event (`Game::discard_events`; the running trigger's event is `Game::discard_ev`), and the
//! trigger that takes the card out uses its entry up, so a trigger that finds no entry does nothing: Moonstone exiles
//! a discarded Swamp, and Necropotence's later trigger for the same event does not exile an older Swamp instead (CR
//! 400.7: the old object is gone). A trigger never uses an entry of another event (a stale one, or one of a discard
//! nested in the flush). The list is cleared at cleanup. Limitation L8b: the graveyard has no object identity, so when
//! something else removes the discarded card while its trigger waits, an older copy of the same id can be taken instead.
//!
//! **Necropotence** ({B}{B}{B} enchantment): "Whenever you discard a card, exile that card from your graveyard." It is a
//! real triggered ability on `Event::Discard`, marked late, so it resolves after the controller's other triggers from
//! the same discard (the AI always puts it last, the order that is never worse for its controller: Containment Construct
//! and Moonstone, Harsh Mistress take the card first, or Necropotence exiles it anyway). A person orders it with the
//! trigger-order prompt. The discard code (`zones::discard_cards`) no longer exiles the card itself, so Moonstone and
//! the other payoffs see it in the graveyard, and Tergrid's inline steal runs before the trigger (L9). A commander
//! discarded to the command zone and a card that left the graveyard first are not in the graveyard: nothing to exile.
//! Its other rules (the skipped draw step, paying life, the delivery at the end step) stay in `cardcode` and `turn`.
//!
//! **Moonstone and Construct** put the card back in the hand marked exiled-and-playable: one `impulse` (Construct, this
//! turn) or one `impulse_long` entry `(card, turns + 1)` (Moonstone, until the end of its controller's next turn) per
//! exiled object, pushed with `hand.push` and never deduplicated or removed with `retain`. Playing it is the ordinary
//! land drop or cast, which uses the mark up (`zones::played_from_hand`); the end step's loops end the permission.
//!
//! **Bone Miser** adds {B}{B} to `Player::mana` (the Waste Not precedent), so the mana pays what is paid after the
//! trigger resolves and never the cost that caused the discard (it is not a mana ability, and the cost is paid first).
//!
//! **Cycling** is a table (`CYCLING`) and one action (`cycle`): pay the cost, `discard_cards(&[c])` (the payoffs resolve
//! there, before the ability: the discard is a cost), then the draw on the stack. The AI's rules for when to cycle are
//! `cycle_options` (provisional); a person gets the option in the hand menu at instant speed (`human::alt`).
//!
//! **Cryptcaller Chariot's crew** is `crew_vehicle`, shared by the vehicles of the deck. A person is asked; the AI crews
//! before the first combat when the attack is open, with the creatures that would not attack anyway.

use super::t3::tokens;
use crate::cards::{CardDb, Colors};
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::mana::{can_pay, cost_of, next_turn_mana, pay, total_mana};
use crate::engine::pool::Kind;
use crate::engine::repl;
use crate::engine::stack::{ability_run_w, may_window_ask, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{epow, etgh, hand_proper, pval};
use crate::engine::zones::{Tokens, discard_cards, draw, has_discard_pending, make_tokens, take_discard_pending};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Step, Val};

pub const NECROPOTENCE: &str = "Necropotence";
pub const BAG: &str = "Bag of Holding";
pub const ARCHFIEND: &str = "Archfiend of Ifnir";
pub const BONE_MISER: &str = "Bone Miser";
pub const CONSTRUCT: &str = "Containment Construct";
pub const MOONSTONE: &str = "Moonstone, Harsh Mistress";
pub const FAITH: &str = "Faith of the Devoted";
pub const FEAST: &str = "Feast of Sanity";
pub const CHARIOT: &str = "Cryptcaller Chariot";

/// the seven discard payoffs of the deck (Necropotence is not one: it only exiles)
pub const PAYOFFS: &[&str] = &[ARCHFIEND, BONE_MISER, CONSTRUCT, MOONSTONE, FAITH, FEAST, CHARIOT];

/// the cards with a cycling cost: (name, generic, coloured pips)
pub const CYCLING: &[(&str, u32, &str)] =
    &[(ARCHFIEND, 2, ""), ("Barren Moor", 0, "B"), ("Polluted Mire", 2, ""), ("Desert of the Glorified", 1, "B")];

// ------------------------------------------------------------------ helpers
fn name_is(g: &Game, c: CardId, name: &str) -> bool {
    &*g.db.get(c).name == name
}

/// p controls a live (on the battlefield, not phased out) permanent of this card
fn has_live(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && x.cd.is_some_and(|c| name_is(g, c, name))
    })
}

/// the opposing creatures of p on the battlefield
fn opp_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.opps(p)
        .flat_map(|q| g.creature_field(q).copied())
        .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && g.is_creature(m))
        .collect()
}

/// p has a land drop left this turn (their own turn, fewer lands played than allowed)
fn land_drop_left(g: &Game, p: PlayerId) -> bool {
    let pl = g.player(p);
    g.active == Some(p) && pl.lands_played < 1 + crate::cardcode::extra_lands(g, p) + pl.extra_land_now
}

/// the mana a card costs now, generic and coloured together
fn total_cost(g: &Game, p: PlayerId, c: CardId) -> u32 {
    let (generic, pips) = cost_of(g, p, c);
    generic + pips.chars().count() as u32
}

/// `c` can be played this turn if Containment Construct exiles it: a land with the land drop unused, or a spell the mana
/// pays for now (on its controller's turn, or an instant). Never from the end step on: the AI casts nothing after it, and
/// the permission ends with the turn.
fn playable_this_turn(g: &Game, o: PlayerId, c: CardId) -> bool {
    if g.step == Step::End {
        return false;
    }
    let d = g.db.get(c);
    if d.land {
        return land_drop_left(g, o);
    }
    let (generic, pips) = cost_of(g, o, c);
    (g.active == Some(o) || d.instant || d.has_kw("flash")) && can_pay(g, o, generic, &pips, false)
}

/// ... and if Moonstone exiles it (until the end of the controller's next turn): a land, or a spell the mana sources pay
/// for with one more land
fn playable_by_next_turn(g: &Game, o: PlayerId, c: CardId) -> bool {
    g.db.get(c).land || total_cost(g, o, c) <= total_mana(g, o, false) + 1
}

// ------------------------------------------------------------------ Necropotence
/// Necropotence's trigger: its controller discarded `c`; exile it from the graveyard
fn necro_discard(g: &mut Game, src: Src, q: PlayerId, c: CardId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    let ev = g.discard_ev; // this trigger's discard event, read before any window runs other hooks
    if q != o || !has_discard_pending(g, q, c, ev) || !g.player(q).gy.contains(&c) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "exile the discarded card from your graveyard", None)? {
        return Ok(()); // countered
    }
    if take_discarded(g, q, c, ev) {
        g.player_mut(q).exile.push(c); // (still there after the window)
    }
    Ok(())
}

/// take the discarded card `c` out of q's graveyard, using up its `discard_pending` entry of discard event `ev`: false
/// (nothing done) when it is not in the graveyard any more, or another trigger of the same discard has taken it
fn take_discarded(g: &mut Game, q: PlayerId, c: CardId, ev: u32) -> bool {
    let Some(i) = g.player(q).gy.iter().position(|&x| x == c) else { return false };
    if !take_discard_pending(g, q, c, ev) {
        return false;
    }
    g.player_mut(q).gy.remove(i);
    true
}

// ------------------------------------------------------------------ Bag of Holding
/// whenever you discard a card, exile that card from your graveyard: it waits under the Bag for its return ability
fn bag_discard(g: &mut Game, src: Src, q: PlayerId, c: CardId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    let ev = g.discard_ev;
    if q != o || !has_discard_pending(g, q, c, ev) || !g.player(q).gy.contains(&c) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "exile the discarded card from your graveyard", None)? {
        return Ok(()); // countered
    }
    if take_discarded(g, q, c, ev) {
        g.player_mut(q).exile.push(c);
        crate::impls::common::exile_with(g, src, q, c);
    }
    Ok(())
}

// ------------------------------------------------------------------ Archfiend of Ifnir
/// whenever you cycle or discard another card: a -1/-1 counter on each creature your opponents control
fn archfiend_discard(g: &mut Game, src: Src, q: PlayerId, _c: CardId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if q != o || !trigger_window(g, o, Some(src), "put a -1/-1 counter on each creature your opponents control", None)?
    {
        return Ok(());
    }
    for m in opp_creatures(g, o) {
        if g.perm(m).on_bf {
            repl::put_counters(g, o, m, -1); // the doublers and Melira / Solemnity apply
        }
    }
    check_state(g)
}

// ------------------------------------------------------------------ Bone Miser
/// whenever you discard a creature card, a 2/2 black Zombie; a land card, {B}{B}; a noncreature, nonland card, a card
fn miser_discard(g: &mut Game, src: Src, q: PlayerId, c: CardId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if q != o {
        return Ok(());
    }
    let (creature, land) = {
        let d = g.db.get(c);
        (d.creature, d.land)
    };
    if creature && trigger_window(g, o, Some(src), "create a 2/2 black Zombie", None)? {
        tokens(g, o, 1, 2, 2, "B", &["zombie"])?;
    }
    if land && trigger_window(g, o, Some(src), "add {B}{B}", None)? {
        g.player_mut(o).mana.add(Kind::B, 2); // not a mana ability: it pays what is paid next, not the cost that discarded
        crate::glog!(g, "    {} adds {{B}}{{B}} (Bone Miser)", g.player(o).name);
    }
    if !creature && !land && trigger_window(g, o, Some(src), "draw a card", None)? {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Containment Construct and Moonstone
/// the discarded card `c` goes from the graveyard back to the hand, marked as an exiled card its controller may play
/// (`long`: until the end of their next turn, else this turn). One mark per exiled object: never deduplicated.
fn exile_playable(g: &mut Game, o: PlayerId, c: CardId, long: bool, ev: u32) {
    if !take_discarded(g, o, c, ev) {
        return;
    }
    let pl = g.player_mut(o);
    pl.hand.push(c);
    pl.seen.insert(c);
    if long {
        let t = pl.turns + 1;
        pl.impulse_long.push((c, t));
    } else {
        pl.impulse.push(c);
    }
}

/// the shared body of the two "you may exile that card from your graveyard; if you do, you may play it" triggers
fn exile_and_play(g: &mut Game, src: Src, q: PlayerId, c: CardId, long: bool) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    let ev = g.discard_ev; // this trigger's discard event, read before any window runs other hooks
    if q != o || !has_discard_pending(g, q, c, ev) || !g.player(q).gy.contains(&c) {
        return Ok(());
    }
    if !crate::human::is_human(g, o) {
        let wants = if long {
            playable_by_next_turn(g, o, c)
        } else {
            !has_live(g, o, MOONSTONE) && playable_this_turn(g, o, c) // Moonstone keeps it longer: Construct stands aside
        };
        if !wants {
            return Ok(());
        }
    }
    let n = g.db.get(c).name.clone();
    let when = if long { "until the end of your next turn" } else { "this turn" };
    let prompt = format!("{}: exile {n} from your graveyard? You may play it {when}.", g.perm(src).name);
    if !may_window_ask(g, o, Some(src), &format!("exile {n} from your graveyard"), None, &prompt)? {
        return Ok(());
    }
    if g.player(o).gy.contains(&c) && has_discard_pending(g, o, c, ev) {
        exile_playable(g, o, c, long, ev);
        crate::glog!(g, "    {} exiles {n}: it may be played {when}", g.player(o).name);
    }
    Ok(())
}

fn construct_discard(g: &mut Game, src: Src, q: PlayerId, c: CardId) -> Res {
    exile_and_play(g, src, q, c, false)
}

fn moonstone_discard(g: &mut Game, src: Src, q: PlayerId, c: CardId) -> Res {
    exile_and_play(g, src, q, c, true)
}

// ------------------------------------------------------------------ Faith of the Devoted
/// whenever you cycle or discard a card, you may pay {1}: each opponent loses 2 life and you gain 2 life. The {1} is paid
/// as the trigger resolves; a person is asked and taps for it, the AI pays when it has the mana to spare.
fn faith_discard(g: &mut Game, src: Src, q: PlayerId, _c: CardId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if q != o {
        return Ok(());
    }
    let human = crate::human::is_human(g, o);
    if !trigger_window(g, o, Some(src), "pay {1}: each opponent loses 2 life and you gain 2 life", None)? {
        return Ok(());
    }
    // the payment is decided as the trigger resolves, after Bone Miser's mana and any other trigger ahead of it (the
    // probe pass runs before any of them resolves, so this cannot be checked earlier)
    // (a pending madness cast of the controller resolved ahead of this trigger: `stack::late_order`)
    if !human && !can_pay(g, o, 1, "", false) {
        return Ok(());
    }
    let paid = if human {
        let prompt = "Faith of the Devoted: pay {1}? Each opponent loses 2 life and you gain 2 life.".to_string();
        crate::human::mana::pay_tax_ask(g, o, 1, "Faith of the Devoted", Some(prompt))?
    } else {
        pay(g, o, 1, "", false)?
    };
    if !paid {
        return Ok(());
    }
    for opp in g.opps(o).collect::<Vec<_>>() {
        lose_life(g, opp, 2, Some(o), "drain", None)?;
    }
    gain(g, o, 2)
}

// ------------------------------------------------------------------ Feast of Sanity
/// whenever you discard a card, 1 damage to any target and you gain 1 life. The target is chosen as the trigger goes on the
/// stack and checked again as it resolves (CR 601.2c, 608.2b: with it gone neither the damage nor the life happens).
fn feast_discard(g: &mut Game, src: Src, q: PlayerId, _c: CardId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if q != o {
        return Ok(());
    }
    let Some(ch) = super::t2::any_target_window(
        g,
        o,
        Some(src),
        Some(src),
        "1 damage to any target, you gain 1 life",
        None,
        "Feast of Sanity: 1 damage to which target?",
        &|_| 1,
        false,
    )?
    else {
        return Ok(());
    };
    super::t2::any_target_apply(g, o, &ch, 1, Some(src))?; // the AI's target, a person's choice
    gain(g, o, 1)
}

// ------------------------------------------------------------------ Cryptcaller Chariot
/// whenever you discard one or more cards, that many tapped 2/2 black Zombies (one trigger for the whole discard)
fn chariot_batch(g: &mut Game, src: Src, q: PlayerId, cards: &[CardId]) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if q != o
        || cards.is_empty()
        || !trigger_window(g, o, Some(src), "create that many tapped 2/2 black Zombies", None)?
    {
        return Ok(());
    }
    let n = cards.len() as u32;
    // made tapped with the triggers held, so no hook sees them untapped
    let spec = Tokens {
        tapped: true,
        tgh: Some(2),
        color: Some(Colors::from_letters("B")),
        types: vec!["zombie"],
        ..Tokens::new(n, 2)
    };
    repl::resolving_with(g, |g| make_tokens(g, o, spec).map(|_| ()))
}

/// Crew 2: the Chariot becomes a 5/5 menace artifact creature until end of turn
fn chariot_crew(g: &mut Game, src: Src, p: PlayerId) -> Res {
    crew_vehicle(g, src, p, 2, (5, 5)).map(|_| ())
}

/// A vehicle's crew: creatures of p's with total power `need` tap, and the vehicle (src) becomes a `pt` creature until
/// end of turn (`rules2::uncrew` ends it). Run at the beginning of p's first combat. A person is asked whether to crew
/// and which creatures to tap (cancel: no crew); the AI crews when the attack is open, tapping creatures that would not
/// attack anyway first (summoning sick, tokens, `noatk`), then the least valuable, never Gix or a creature nothing can
/// block. True if it crewed.
pub fn crew_vehicle(g: &mut Game, src: PermId, p: PlayerId, need: i32, pt: (i32, i32)) -> Res<bool> {
    let x = g.perm(src);
    if p != x.owner || x.tapped || x.sick || !x.on_bf || x.phased || x.data.truthy(DataKey::Anim) {
        return Ok(false);
    }
    let name = x.name;
    let cands: Vec<PermId> = g
        .creature_field(p)
        .copied()
        .filter(|&m| m != src && g.is_creature(m) && !g.perm(m).tapped && !g.perm(m).phased && g.perm(m).on_bf)
        .collect();
    if cands.iter().map(|&m| epow(g, m).max(0)).sum::<i32>() < need {
        return Ok(false);
    }
    let pick = if crate::human::is_human(g, p) {
        let prompt = format!("{name}: crew {need}? Tap untapped creatures with total power {need} or more.");
        if !crate::human::choices::yes_no(g, p, &prompt)? {
            return Ok(false);
        }
        let (mut left, mut got, mut power) = (cands, vec![], 0);
        while power < need {
            let prompt = format!("{name}: tap which creature to crew {need}? (power {power} of {need} so far)");
            let Some(m) = crate::human::cards::pick_perm(g, p, "choose", &prompt, &left, Some("cancel"))? else {
                return Ok(false);
            };
            left.retain(|&y| y != m);
            power += epow(g, m).max(0);
            got.push(m);
        }
        got
    } else {
        let Some(pick) = ai_crew(g, p, &cands, need, pt.0) else { return Ok(false) };
        pick
    };
    for m in pick {
        g.perm_mut(m).tapped = true;
        crate::impls::t0_captain::became_tapped(g, m); // Captain America, Living Legend
    }
    let st = g.turn_stamp();
    g.perm_mut(src).data.set(DataKey::Crewed, Val::Stamp(st));
    crate::engine::remade::under(g, src, |b| {
        (b.pow, b.tgh) = pt;
        b.anim = true;
    });
    g.bf_ver += 1;
    crate::glog!(g, "  {} crews {name}", g.player(p).name);
    Ok(true)
}

/// the creatures the AI taps to crew `need`, or None when it should not crew: not when the attack is not open, nor when
/// it would tap attackers worth more than the vehicle's `power`
fn ai_crew(g: &Game, p: PlayerId, cands: &[PermId], need: i32, power: i32) -> Option<Vec<PermId>> {
    let free = |m: PermId| g.perm(m).sick || g.perm(m).token || g.perm(m).noatk;
    let mut v: Vec<PermId> = cands
        .iter()
        .copied()
        .filter(|&m| !name_is_perm(g, m, "Gix, Yawgmoth Praetor") && !crate::dsl::has_kw(g, m, "unblockable"))
        .collect();
    v.sort_by(|&a, &b| {
        (!free(a), pval(g, a)).partial_cmp(&(!free(b), pval(g, b))).unwrap_or(std::cmp::Ordering::Equal)
    });
    let (mut total, mut pick, mut lost) = (0, vec![], 0);
    for m in v {
        if total >= need {
            break;
        }
        total += epow(g, m).max(0);
        if !free(m) {
            lost += epow(g, m).max(0); // an attacker that stays home
        }
        pick.push(m);
    }
    (total >= need && lost < power && super::lands::open_attack(g, p, power, false)).then_some(pick)
}

fn name_is_perm(g: &Game, m: PermId, name: &str) -> bool {
    g.perm(m).cd.is_some_and(|c| name_is(g, c, name))
}

// ------------------------------------------------------------------ cycling
/// c's cycling cost: (generic, coloured pips)
pub fn cycling_cost(g: &Game, c: CardId) -> Option<(u32, &'static str)> {
    let n = &*g.db.get(c).name;
    CYCLING.iter().find(|r| r.0 == n).map(|r| (r.1, r.2))
}

/// can p cycle c now: it is really in the hand (not an exiled card held there), Pithing Needle has not named it, and no
/// effect stops activated abilities (Abeyance). The cost is not looked at.
pub fn can_cycle(g: &Game, p: PlayerId, c: CardId) -> bool {
    cycling_cost(g, c).is_some()
        && hand_proper(g, p).contains(&c)
        && !crate::impls::t6_stax::needle_stops(g, &g.db.get(c).name)
        && !crate::engine::cast::abilities_locked(g, p)
}

/// can p cycle c now and pay its cost, colours included: a person's priority stops list it only then. `can_pay` is the
/// AI's test (`cycle_options`); a person's `can_pay` counts only the floating pool, so a person is asked whether the pool
/// and the untapped sources (which the person taps at the stop) can pay.
pub fn cycle_ready(g: &Game, p: PlayerId, c: CardId) -> bool {
    let payable = |generic, pips| {
        if crate::human::is_human(g, p) {
            crate::human::mana::can_tap_to_pay(g, p, generic, pips)
        } else {
            can_pay(g, p, generic, pips, false)
        }
    };
    cycling_cost(g, c).is_some_and(|(generic, pips)| payable(generic, pips)) && can_cycle(g, p, c)
}

/// p cycles c: pays the cost, discards it (the payoffs resolve here: the discard is a cost, and a Bone Miser trigger
/// resolves before the ability), then the draw goes on the stack. False (nothing done) if it can't.
pub fn cycle(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    let Some((generic, pips)) = cycling_cost(g, c) else { return Ok(false) };
    if !can_cycle(g, p, c) || !can_pay(g, p, generic, pips, false) || !pay(g, p, generic, pips, false)? {
        return Ok(false);
    }
    crate::glog!(g, "  {} cycles {}", g.player(p).name, g.db.get(c).name);
    discard_cards(g, p, &[c])?;
    ability_run_w(g, p, None, Some(c), "cycling: draw a card", None, None, 0.0, |g, _| draw(g, p, 1, false))?;
    Ok(true)
}

/// the plays cycling gives (the AI's hand options; a person's hand menu lists them too, at any priority stop). A person
/// is offered it whenever it can be paid. The AI's rules are provisional:
/// - an Archfiend cycles only at the end of a turn when it cannot be cast next turn (fewer than five mana next turn, from
///   its fourth turn on);
/// - a land cycles at the end of a turn or in the second main phase with five lands out, or four and another land in
///   hand (the Irrigated Farmland rule), and at once in a main phase when a payoff makes it pay: Bone Miser with a cost of
///   {2} or less, an Archfiend out and a creature with toughness 1 worth 2 or more, Faith with {1} spare, Containment
///   Construct with the land drop unused (the land is replayed from exile);
/// - never the only land in hand with fewer than four lands out (Construct's replay aside).
fn cycle_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let Some((generic, pips)) = cycling_cost(g, c) else { return Ok(vec![]) };
    if !can_cycle(g, p, c) || !can_pay(g, p, generic, pips, false) {
        return Ok(vec![]);
    }
    let act = Some(Action::Plan { f: cycle_go, arg: c.0 as i64 });
    let cost = crate::human::mana::cost_text(generic, pips);
    if crate::human::is_human(g, p) {
        return Ok(vec![Opt { utility: 0.0, label: format!("Cycling {cost}: discard it, draw a card"), act }]);
    }
    let pl = g.player(p);
    if pl.library.len() < 8 {
        return Ok(vec![]);
    }
    let name = g.db.get(c).name.clone();
    let utility = if !g.db.get(c).land {
        // an Archfiend that cannot be cast next turn
        if post.is_some() || pl.turns < 4 || next_turn_mana(g, p) >= 5 {
            return Ok(vec![]);
        }
        1.4
    } else {
        let out = pl.lands.len();
        let spare = hand_proper(g, p).iter().any(|&x| x != c && g.db.get(x).land);
        let spent = generic + pips.chars().count() as u32;
        let construct = has_live(g, p, CONSTRUCT) && land_drop_left(g, p);
        let payoff = post.is_some()
            && ((has_live(g, p, BONE_MISER) && spent <= 2)
                || (has_live(g, p, ARCHFIEND)
                    && opp_creatures(g, p).iter().any(|&m| etgh(g, m) <= 1 && pval(g, m) >= 2.0))
                || (has_live(g, p, FAITH) && total_mana(g, p, false) > spent)
                || construct);
        let idle = post != Some(false) && (out >= 5 || (out >= 4 && spare));
        if (!payoff && !idle) || (!spare && out < 4 && !construct) {
            return Ok(vec![]);
        }
        if payoff {
            1.6
        } else if post.is_none() {
            1.4
        } else {
            0.8
        }
    };
    Ok(vec![Opt { utility, label: format!("{name} (cycling {cost})"), act }])
}

fn cycle_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    cycle(g, p, CardId(arg as u16))
}

// ------------------------------------------------------------------ the AI's discard choice
/// p controls a live payoff: its discards are worth something, so `discard_worst` weighs them (`discard_bonus`)
pub fn engine_on(g: &Game, p: PlayerId) -> bool {
    !g.hooks.is_empty()
        && (g.player(p).perms.iter().any(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && x.cd.is_some_and(|c| PAYOFFS.iter().any(|&n| name_is(g, c, n)))
        }) || hand_proper(g, p).into_iter().any(|c| super::madness::would_cast(g, p, c, 0)))
}

/// what discarding c now is worth to p beyond losing it, on `tutors::card_worth`'s scale (a card is about 25-60). The
/// weights are provisional: a Zombie is 30, {B}{B} 20, a card 40, Faith's drain 25 with a mana spare, a Feast ping 12,
/// a Chariot Zombie 30, an Archfiend counter 5 for each opposing creature and 5 times the worth of one it kills,
/// Moonstone and Construct 70% of the card's worth when it can be played in time (Construct stands aside for a live
/// Moonstone), a madness card the mana pays for 90% of its worth (it is cast at once, `madness::would_cast`), minus 35
/// for a permanent card an opposing Tergrid would take.
pub fn discard_bonus(g: &Game, p: PlayerId, c: CardId) -> f64 {
    discard_bonus_after(g, p, c, 0)
}

/// `discard_bonus` when `held` more mana is spent first (Gix's {4}{B}{B}{B} before its discard): a madness card the mana
/// left still pays for is cast for its madness cost, so it is worth nearly all of what it is (0.9 of its worth)
pub fn discard_bonus_after(g: &Game, p: PlayerId, c: CardId, held: u32) -> f64 {
    let d = g.db.get(c);
    let mut v = 0.0;
    if super::madness::would_cast(g, p, c, held) {
        v += 0.9 * card_worth(g, p, c, false);
    }
    if has_live(g, p, BONE_MISER) {
        if d.creature {
            v += 30.0;
        }
        if d.land {
            v += 20.0;
        }
        if !d.creature && !d.land {
            v += 40.0;
        }
    }
    if has_live(g, p, ARCHFIEND) {
        for m in opp_creatures(g, p) {
            v += if etgh(g, m) <= 1 { 5.0 * pval(g, m).min(8.0) } else { 5.0 };
        }
    }
    if has_live(g, p, FAITH) && total_mana(g, p, false) >= 1 {
        v += 25.0;
    }
    if has_live(g, p, FEAST) {
        v += 12.0;
    }
    if has_live(g, p, CHARIOT) {
        v += 30.0;
    }
    let keep = 0.7 * card_worth(g, p, c, false);
    if (has_live(g, p, MOONSTONE) && playable_by_next_turn(g, p, c))
        || (has_live(g, p, CONSTRUCT) && playable_this_turn(g, p, c))
    {
        v += keep;
    }
    if (d.perm || d.land) && g.opps(p).any(|q| crate::engine::values::has(g, q, crate::tag::Tag::Tergrid)) {
        v -= 35.0;
    }
    v
}

/// the n cards of `from` (cards really in the hand) a player with a payoff out discards first: the highest
/// `discard_bonus` less what the card is worth to keep, a spare land (more than two in hand) and the dearest card
/// settling a tie, as the old choice did
pub fn pick_discards(g: &Game, p: PlayerId, from: &[CardId], n: usize) -> Vec<CardId> {
    let lands = from.iter().filter(|&&c| g.db.get(c).land).count();
    let key = |c: CardId| {
        let d = g.db.get(c);
        (discard_bonus(g, p, c) - card_worth(g, p, c, false), d.land && lands > 2, d.cmc as f64)
    };
    let mut left = from.to_vec();
    let mut out = vec![];
    while out.len() < n && !left.is_empty() {
        let mut best = 0;
        for i in 1..left.len() {
            if key(left[i]).partial_cmp(&key(left[best])) == Some(std::cmp::Ordering::Greater) {
                best = i;
            }
        }
        out.push(left.remove(best));
    }
    out
}

// ------------------------------------------------------------------ registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, NECROPOTENCE)?;
    c.discard = Some(necro_discard);
    *c = c.late(Event::Discard); // after the controller's other triggers from the same discard
    r.card(db, BAG)?.discard = Some(bag_discard);
    r.card(db, ARCHFIEND)?.discard = Some(archfiend_discard);
    r.card(db, BONE_MISER)?.discard = Some(miser_discard);
    r.card(db, CONSTRUCT)?.discard = Some(construct_discard);
    r.card(db, MOONSTONE)?.discard = Some(moonstone_discard);
    let c = r.card(db, FAITH)?;
    c.discard = Some(faith_discard);
    *c = c.late(Event::Discard); // after the controller's other triggers from the same discard (Bone Miser's mana)
    r.card(db, FEAST)?.discard = Some(feast_discard);
    let c = r.card(db, CHARIOT)?;
    c.discard_batch = Some(chariot_batch);
    c.crew = Some(chariot_crew);
    super::partials::at_once(c, Event::Crew, true);
    for &(name, _, _) in CYCLING {
        r.card(db, name)?.hand_options = Some(cycle_options);
    }
    Ok(())
}
