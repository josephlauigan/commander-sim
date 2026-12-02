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

use super::abilities::{PermAbility, Why, ability};
use super::{cards, choices, mana};
use crate::engine::values::hand_proper;
use crate::engine::zones::discard_cards;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::gix_outlets;
use crate::state::Game;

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
        _ => return None,
    })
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
    if let Some(why) = mana::cost_problem(g, p, 1, "B") {
        return Ok(Some(format!("Can't activate Cryptbreaker. {why}")));
    }
    let Some(cs) = pick_hand(g, p, 1, "Cryptbreaker: discard which card?")? else { return Ok(None) };
    mana::pay_from_pool(g, p, 1, "B");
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
    if let Some(why) = mana::cost_problem(g, p, 0, "B") {
        return Ok(Some(format!("Can't activate Bog Witch. {why}")));
    }
    let labels: Vec<String> = hand.iter().map(|&c| choices::card_label(g, c)).collect();
    let Some(k) = choices::choose(g, p, "choose", "Bog Witch: discard which card?", &labels, Some("cancel"), None)?
    else {
        return Ok(None);
    };
    mana::pay_from_pool(g, p, 0, "B");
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
