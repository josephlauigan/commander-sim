//! Practice mode for the Gix deck's discard outlets (`impls/gix_outlets.rs`): what a person is asked.
//!
//! - **Cryptbreaker**: "Tap three untapped Zombies you control: draw a card, lose 1 life", then the three Zombies one at
//!   a time (cancel before the last: nothing is tapped); and `{1}{B}, {T}, discard a card: a 2/2 Zombie`, then the card.
//! - **Zombie Infestation**: "Discard two cards: a 2/2 Zombie", then the two cards.
//! - **Bog Witch**: "{B}, {T}, discard a card: add {B}{B}{B}", then the card. A mana ability: no stack, the mana goes to
//!   the person's pool.
//! - **Mox Diamond** (`zones::mox_discard`): pick a land card to discard, or none (the Mox goes to the graveyard).
//! - **Smuggler's Copter** asks in its own code (`impls/gix_outlets.rs`: the crew prompts and "draw a card, then discard
//!   a card?", then which card).
//! - **Madness** (`madness_cast`): the card is in exile; the person is asked whether to cast it for the madness cost,
//!   then for its target (Ichor Slick, Dark Withering), and pays from the pool and the untapped sources. Declining (or
//!   cancelling the target) puts the card into the graveyard.
//! - **Doom Whisperer** (`whisperer`): "Pay 2 life: Surveil 2", any time the life can be paid; the person picks the cards.
//! - **Rankle, Master of Pranks** (`rankle_modes`): "choose any number": one yes/no for each of the three modes.
//! - **Tergrid, God of Fright** (`tergrid_takes`): "you may put that card onto the battlefield": the person is asked.
//!   **Tergrid's Lantern** (the back face, `impls/opp_discard.rs`): a person casts it from the hand and activates it
//!   (`lantern`: the target player; `lantern_untap`); the target chooses what it gives up (`opp_discard::lantern_effect`).

use super::abilities::{PermAbility, Why, ability};
use super::{cards, choices, mana};
use crate::engine::cast::{cast_allowed, cast_card};
use crate::engine::values::{colors_of, hand_proper, protected_from};
use crate::engine::zones::discard_cards;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::tymna_cards::hexproof_from;
use crate::impls::{gix_backup, gix_outlets};
use crate::state::{Ctx, Game};
use crate::sym::intern;

/// the abilities of p's Cryptbreaker or Bog Witch
pub fn abilities(nm: &str) -> Option<Vec<PermAbility>> {
    Some(match nm {
        "Cryptbreaker" => vec![
            ability("{1}{B}, {T}, discard a card: create a 2/2 black Zombie creature token", cryptbreaker_token),
            ability("Tap three untapped Zombies you control: draw a card, lose 1 life", cryptbreaker),
        ],
        "Zombie Infestation" => {
            vec![ability("Discard two cards: create a 2/2 black Zombie creature token", infestation)]
        }
        "Bog Witch" => vec![ability("{B}, {T}, discard a card: add {B}{B}{B} (a mana ability)", witch)],
        "Tergrid's Lantern" => vec![
            ability(
                "{T}: target player loses 3 life unless they sacrifice a nonland permanent of their choice or discard a card",
                lantern,
            ),
            ability("{3}{B}: untap Tergrid's Lantern", lantern_untap),
        ],
        "Doom Whisperer" => {
            vec![ability("Pay 2 life: surveil 2 (look at the top two cards, put any into your graveyard)", whisperer)]
        }
        _ => return None,
    })
}

/// Doom Whisperer: "Pay 2 life: Surveil 2." any time; the person chooses the cards (`cardcode::scry`)
fn whisperer(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if !gix_backup::whisperer_usable(g, p, m) {
        return Ok(Some("You can't pay 2 life for Doom Whisperer's ability.".into()));
    }
    gix_backup::surveil(g, m, p)?;
    Ok(None)
}

fn cryptbreaker(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let mut left = gix_outlets::zombies(g, p);
    if left.len() < 3 {
        return Ok(Some("Cryptbreaker needs three untapped Zombies you control to tap.".into()));
    }
    let mut picks = vec![];
    while picks.len() < 3 {
        let prompt = format!("Cryptbreaker: tap which Zombie? ({} of 3)", picks.len() + 1);
        let Some(z) = cards::pick_perm(g, p, "choose", &prompt, &left, Some("cancel"))? else { return Ok(None) };
        left.retain(|&x| x != z);
        picks.push(z);
    }
    gix_outlets::cryptbreaker_draw(g, m, p, picks)?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

/// the person picks `n` of p's cards really in the hand, one at a time (cancel before the last: None)
fn pick_hand(g: &Game, p: PlayerId, n: usize, prompt: &str) -> Res<Option<Vec<CardId>>> {
    let mut left = hand_proper(g, p);
    let mut got = vec![];
    while got.len() < n {
        let labels: Vec<String> = left.iter().map(|&c| choices::card_label(g, c)).collect();
        let pr = if n > 1 { format!("{prompt} ({} of {n})", got.len() + 1) } else { prompt.to_string() };
        let Some(k) = choices::choose(g, p, "choose", &pr, &labels, Some("cancel"), None)? else { return Ok(None) };
        got.push(left.remove(k));
    }
    Ok(Some(got))
}

fn cryptbreaker_token(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.perm(m).tapped {
        return Ok(Some("Cryptbreaker is tapped.".into()));
    }
    if crate::engine::combat::tap_sick(g, m) {
        return Ok(Some("Cryptbreaker has summoning sickness (it came under your control this turn).".into()));
    }
    if hand_proper(g, p).is_empty() {
        return Ok(Some("You have no card to discard.".into()));
    }
    if let Some(why) = mana::ability_cost_problem(g, p, 1, "B") {
        return Ok(Some(format!("Can't activate Cryptbreaker. {why}")));
    }
    let Some(cs) = pick_hand(g, p, 1, "Cryptbreaker: discard which card?")? else { return Ok(None) };
    if let Some(why) = super::mana::pay_ability_from_pool(g, p, 1, "B")? {
        return Ok(Some(why));
    }
    gix_outlets::cryptbreaker_token(g, m, p, cs[0])?;
    Ok(None)
}

fn infestation(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if hand_proper(g, p).len() < 2 {
        return Ok(Some("You need two cards to discard.".into()));
    }
    let Some(cs) = pick_hand(g, p, 2, "Zombie Infestation: discard which card?")? else { return Ok(None) };
    gix_outlets::infestation(g, m, p, &cs)?;
    Ok(None)
}

fn witch(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.perm(m).tapped {
        return Ok(Some("Bog Witch is tapped.".into()));
    }
    if crate::engine::combat::tap_sick(g, m) {
        return Ok(Some("Bog Witch has summoning sickness (it came under your control this turn).".into()));
    }
    let hand = hand_proper(g, p);
    if hand.is_empty() {
        return Ok(Some("You have no card to discard.".into()));
    }
    if let Some(why) = mana::ability_cost_problem(g, p, 0, "B") {
        return Ok(Some(format!("Can't activate Bog Witch. {why}")));
    }
    let labels: Vec<String> = hand.iter().map(|&c| choices::card_label(g, c)).collect();
    let Some(k) = choices::choose(g, p, "choose", "Bog Witch: discard which card?", &labels, Some("cancel"), None)?
    else {
        return Ok(None);
    };
    if let Some(why) = super::mana::pay_ability_from_pool(g, p, 0, "B")? {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    crate::impls::t0_captain::became_tapped(g, m);
    crate::glog!(g, "  {} activates Bog Witch: discards {}", g.player(p).name, g.db.get(hand[k]).name);
    discard_cards(g, p, &[hand[k]])?; // Bone Miser's {B}{B} comes first, then the Witch's mana
    g.player_mut(p).pool.add('B', 3);
    crate::glog!(g, "    {} adds {{B}}{{B}}{{B}}", g.player(p).name);
    Ok(None)
}

/// Mox Diamond: the land card the person discards instead of the Mox going to the graveyard, or None (declined)
pub fn mox_land(g: &Game, p: PlayerId, lands: &[CardId]) -> Res<Option<CardId>> {
    let labels: Vec<String> = lands.iter().map(|&c| choices::card_label(g, c)).collect();
    let prompt = "Mox Diamond: discard which land card instead? (none: it goes to the graveyard)";
    Ok(choices::choose(g, p, "choose", prompt, &labels, Some("none"), None)?.map(|k| lands[k]))
}

/// Madness (`impls::madness::resolve`): p discarded the card c into exile, and its trigger has resolved. The person is
/// asked whether to cast it for its madness cost `generic` + `pips` (already priced: cost reductions applied), then for the
/// target of a spell that has one (Ichor Slick: a creature; Dark Withering: a nonblack creature), and pays from the pool
/// and the untapped sources. True if it was cast; false (the card goes to the graveyard) when it cannot be, or the person
/// says no or cancels the target.
pub fn madness_cast(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Res<bool> {
    let name = g.db.get(c).name.to_string();
    let cost = mana::cost_text(generic, pips);
    if !cast_allowed(g, p, c, "madness") {
        crate::glog!(g, "    {} can't cast {name} for its madness cost (something stops it)", g.player(p).name);
        return Ok(false);
    }
    let Some(left) = super::legal::tap_way(g, p, c, generic, pips, 0) else {
        return Ok(false);
    };
    if !mana::can_tap_to_pay(g, p, generic, &left) {
        crate::glog!(g, "    {} can't pay {cost} for the madness of {name}", g.player(p).name);
        return Ok(false);
    }
    // a spell with a target needs a legal one before the person is asked (CR 601.2c: it cannot be cast without one)
    let targeted = matches!(name.as_str(), "Ichor Slick" | "Dark Withering");
    let cands: Vec<PermId> = if targeted {
        let nonblack = name == "Dark Withering";
        let cols = g.db.get(c).colors;
        cards::creatures(g, p, false)
            .into_iter()
            .filter(|&m| {
                !(nonblack && colors_of(g, m).has('B'))
                    && !protected_from(g, m, cols)
                    && !(g.perm(m).owner != p && hexproof_from(g, m, cols))
            })
            .collect()
    } else {
        Vec::new()
    };
    if targeted && cands.is_empty() {
        crate::glog!(g, "    {name} has no legal target: it goes to the graveyard");
        return Ok(false);
    }
    let prompt = format!("{name} was discarded into exile (madness). Cast it for {cost}?");
    if !choices::yes_no(g, p, &prompt)? {
        return Ok(false);
    }
    let target = if targeted {
        let what = if name == "Dark Withering" { "nonblack creature" } else { "creature" };
        let Some(t) =
            cards::pick_perm(g, p, "target", &format!("{name}: choose a target ({what})"), &cands, Some("cancel"))?
        else {
            return Ok(false);
        };
        Some(t)
    } else {
        None
    };
    let (base_gn, base_pips) = crate::impls::madness::madness_cost(g, c).expect("madness cost");
    if !mana::tap_to_pay(g, p, generic, &left)?
        || !crate::engine::mana::pay_alternative(g, p, c, base_gn, base_pips, 0)?
    {
        crate::glog!(g, "    {} can't pay {cost} for the madness of {name}", g.player(p).name);
        return Ok(false);
    }
    crate::impls::madness::cast_from_exile(g, p, c);
    crate::glog!(g, "    {} casts {name} for its madness cost", g.player(p).name);
    cast_card(g, p, c, intern("madness"), Ctx { target, ..Ctx::default() })?;
    Ok(true)
}

/// Tergrid, God of Fright (controlled by the person `t`): "you may put that card from a graveyard onto the battlefield
/// under your control". True if the person says yes.
pub fn tergrid_takes(g: &Game, t: PlayerId, c: CardId, loser: PlayerId) -> Res<bool> {
    let prompt = format!(
        "Tergrid, God of Fright: put {} from {}'s graveyard onto the battlefield under your control?",
        g.db.get(c).name,
        g.player(loser).name
    );
    choices::yes_no(g, t, &prompt)
}

/// Tergrid's Lantern: `{T}: target player loses 3 life unless they sacrifice a nonland permanent of their choice or
/// discard a card`. The person names the target player; the target chooses as it resolves.
fn lantern(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.perm(m).tapped {
        return Ok(Some("Tergrid's Lantern is tapped.".into()));
    }
    let ps: Vec<PlayerId> =
        g.players.iter().filter(|q| q.alive && super::legal::player_targetable(g, q.id)).map(|q| q.id).collect();
    let labels: Vec<String> =
        ps.iter().map(|&q| super::legal::describe_target(g, p, super::Target::Player(q))).collect();
    let Some(k) =
        choices::choose(g, p, "target", "Tergrid's Lantern: choose a target (player)", &labels, Some("cancel"), None)?
    else {
        return Ok(None);
    };
    g.perm_mut(m).tapped = true;
    crate::impls::t0_captain::became_tapped(g, m);
    crate::glog!(g, "  {} activates Tergrid's Lantern: {}", g.player(p).name, g.player(ps[k]).name);
    let q = ps[k];
    crate::engine::stack::ability_run(
        g,
        p,
        Some(m),
        None,
        "target player loses 3 life unless they sacrifice a nonland permanent or discard a card",
        None,
        None,
        |g| crate::impls::opp_discard::lantern_effect(g, p, q),
    )?;
    Ok(None)
}

/// Tergrid's Lantern: `{3}{B}: untap it`
fn lantern_untap(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if !g.perm(m).tapped {
        return Ok(Some("Tergrid's Lantern is untapped.".into()));
    }
    if let Some(why) = mana::ability_cost_problem(g, p, 3, "B") {
        return Ok(Some(format!("Can't activate Tergrid's Lantern. {why}")));
    }
    if let Some(why) = super::mana::pay_ability_from_pool(g, p, 3, "B")? {
        return Ok(Some(why));
    }
    crate::engine::stack::ability_run(g, p, Some(m), None, "untap Tergrid's Lantern", None, None, |g| {
        g.perm_mut(m).tapped = false;
        Ok(())
    })?;
    Ok(None)
}

/// Rankle, Master of Pranks: "Whenever Rankle deals combat damage to a player, choose any number": the person says yes or
/// no to each mode (all no: none is chosen). (discard, lose 1 life and draw, sacrifice a creature)
pub fn rankle_modes(g: &Game, p: PlayerId) -> Res<(bool, bool, bool)> {
    let discard = choices::yes_no(g, p, "Rankle, Master of Pranks: each player discards a card?")?;
    let draw = choices::yes_no(g, p, "Rankle, Master of Pranks: each player loses 1 life and draws a card?")?;
    let sac = choices::yes_no(g, p, "Rankle, Master of Pranks: each player sacrifices a creature of their choice?")?;
    Ok((discard, draw, sac))
}
