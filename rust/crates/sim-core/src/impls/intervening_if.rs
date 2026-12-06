//! The hooks whose triggered ability has an intervening "if" (CR 603.4: "When/Whenever/At ..., if ..., ..."), marked
//! `CardImpl::checks_on_trigger` for their event. Only these are probed by the no-response path's pass
//! (`engine::stack::triggered_now`): the condition is read when the trigger triggers and again as it resolves, so a
//! hook whose condition was false as the batch began does not exist. Every other hook reads its condition as it
//! resolves, which its own guard does at its slot.
//!
//! The test `tests/intervening_if_coverage.rs` checks this list against the Oracle text of every card that has a
//! queued trigger hook; a card whose condition cannot change between the event and the batch is listed with its reason
//! in `tests/intervening_if_exempt.txt`. A flagged hook must read its condition, and do nothing else, before its
//! window (the census asserts it: `tests/trigger_probe_census.rs`).

use crate::cards::CardDb;
use crate::hooks::{Event, Registry};

/// (the card's name in the database, the event of its queued hook), with the Oracle words of the intervening "if"
pub const INTERVENING_IF: &[(&str, Event)] = &[
    // "At the beginning of your upkeep, if you have 40 or more life, you win the game."
    ("Felidar Sovereign", Event::Upkeep),
    // "At the beginning of your upkeep, if you have 50 or more life, you win the game."
    ("Test of Endurance", Event::Upkeep),
    // "At the beginning of your end step, if one or more cards were put into exile this turn, ..."
    ("Ennis, Debate Moderator", Event::EndStep),
    // "At the beginning of your end step, if you gained life this turn, ..."
    ("Witch of the Moors", Event::EndStep),
    // "At the beginning of each upkeep, if you control no Snakes, ..."
    ("Ophiomancer", Event::Upkeep),
    // "At the beginning of your upkeep, if you control twenty or more artifacts, you win the game."
    ("Hellkite Tyrant", Event::Upkeep),
    // "At the beginning of your upkeep, if you control ten or more Treasures, you win the game." (its dies hook has no "if")
    ("Revel in Riches", Event::Upkeep),
    // "At the beginning of your end step, if a player lost 4 or more life this turn, ..."
    ("Knight of the Ebon Legion", Event::EndStep),
    // "At the beginning of your upkeep, if you control the artifact with the greatest mana value or tied ..., draw a card."
    ("Padeem, Consul of Innovation", Event::Upkeep),
    // "At the beginning of your upkeep, if an opponent controls more lands than you, ..."
    ("Land Tax", Event::Upkeep),
    // "At the beginning of each end step, if a player discarded a card this turn, ..."
    ("The Raven Man", Event::EndStep),
    // "At the beginning of each end step, if an opponent discarded a card this turn, ..."
    ("Tinybones, Trinket Thief", Event::EndStep),
    // "Whenever a nontoken creature you control enters, if it doesn't have the same name as another creature you control ..."
    ("Guardian Project", Event::Etb),
    // "At the beginning of each player's upkeep, if that player has no cards in hand, ..."
    ("Asylum Visitor", Event::Upkeep),
    // "At the beginning of each end step, if you gained 5 or more life this turn, ..."
    ("Resplendent Angel", Event::EndStep),
    // "At the beginning of your upkeep, if you control a creature with power 7 or greater, draw a card."
    ("Bugenhagen, Wise Elder", Event::Upkeep),
    // "At the beginning of your upkeep, if you have exactly 1 life, you win the game."
    ("Near-Death Experience", Event::Upkeep),
    // "At the beginning of your upkeep, if you have exactly thirteen cards in your hand, you win the game."
    ("Triskaidekaphile", Event::Upkeep),
    // "At the beginning of your end step, if you control three or more permanents you don't own, draw three cards."
    ("Agent of Treachery", Event::EndStep),
    // "Whenever a player attacks one of your opponents, if that opponent has more life than another of your opponents, ..."
    ("Breena, the Demagogue", Event::Attack),
    // "When this creature enters, if you control another Elf, create a 1/1 green Elf Warrior creature token."
    ("Dwynen's Elite", Event::Etb),
    // "At the beginning of your end step, if two or more creatures died this turn, this creature becomes prepared."
    ("Emeritus of Woe // Demonic Tutor", Event::EndStep),
    // "Whenever a nontoken creature enters, if this artifact is untapped, that creature's controller creates a 1/1 ... Myr ..."
    ("Genesis Chamber", Event::Etb),
    // "At the beginning of your end step, if you control four or more creatures, transform Growing Rites of Itlimoc." (its hook has its window since PR3)
    ("Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun", Event::EndStep),
    // "At the beginning of each opponent's end step, if that player controls more creatures than you, ..." (and "more lands")
    ("Keeper of the Accord", Event::EndStep),
    // "When this creature enters, if an opponent controls more lands than you, ..."
    ("Knight of the White Orchid", Event::Etb),
    // "Whenever you cast a spell, if the amount of mana spent to cast that spell is greater than Liberator's power, ..."
    ("Liberator, Urza's Battlethopter", Event::Cast),
    // "When Linvala enters, if an opponent has more life than you, ..." (and "controls more creatures")
    ("Linvala, the Preserver", Event::Etb),
    // "When this creature enters, if an opponent controls more lands than you, search your library for a basic Plains ..."
    ("Loyal Warhound", Event::Etb),
    // "At the beginning of your end step, if three or more artifacts entered the battlefield under your control this turn, ..."
    ("Malcator, Purity Overseer", Event::EndStep),
    // "Whenever a player attacks, if one or more players being attacked are poisoned, the attacking player draws a card."
    ("Norn's Decree", Event::Attack),
    // "At the beginning of your end step, if you gained life this turn, create a Blood token."
    ("Restless Bloodseeker // Bloodsoaked Reveler", Event::EndStep),
    // "At the beginning of your end step, if a creature or planeswalker an opponent controlled was dealt excess damage this turn, ..."
    ("Rith, Liberated Primeval", Event::EndStep),
    // "Whenever this creature attacks for the first time each turn, if it's attacking the player with the most life or tied ..., "
    ("Scourge of the Throne", Event::Attack),
    // "At the beginning of your upkeep, if you have the city's blessing, reveal the top card of your library ..."
    ("Twilight Prophet", Event::Upkeep),
    // "At the beginning of each end step, if a player lost 4 or more life this turn, you draw a card."
    ("Y'shtola, Night's Blessed", Event::EndStep),
    // "Whenever a land an opponent controls enters, if that player controls more lands than you, you may put a land card from your hand ..." (a land in hand is the "you may")
    ("Archaeomancer's Map", Event::Landfall),
    // "At the beginning of your end step, if there are cards exiled with this enchantment, ..."
    ("Valakut Exploration", Event::EndStep),
    // "At the beginning of the end step, if no creatures are on the battlefield, sacrifice this enchantment."
    ("Pestilence", Event::EndStep),
];

/// Mark each listed hook. The hook must already be registered (this runs last in `impls::registry`) and be a queued
/// trigger: marking a card with no such hook is an error, not a new empty `CardImpl`.
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    for &(name, e) in INTERVENING_IF {
        let id = db.id(name).ok_or_else(|| format!("{name}: not in the card database"))?;
        let queued = r.get(id).is_some_and(|c| c.handles(e) && e.is_trigger() && !c.runs_at_once(e));
        if !queued {
            return Err(format!("{name}: no queued {e:?} hook to mark"));
        }
        let c = r.card(db, name)?;
        *c = c.checks_on_trigger(e);
    }
    Ok(())
}
