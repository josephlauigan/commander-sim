//! The hooks whose triggered ability chooses targets or modes as it goes on the stack (CR 601.2c, 603.3c, 603.3d), marked
//! `CardImpl::push_choice` for their event. On the stack path the engine runs each of them once more after the person
//! has ordered their triggers (`engine::stack::choose_pass`), asking its `stack::target_window` for the choice, and the
//! hook reads that choice as it resolves, checking every target again after priority (CR 608.2b). A hook not listed here
//! chooses as it resolves, as every hook did before T-tgt (ticket T-tgt, step 2a-5).
//!
//! The test `tests/push_choice_coverage.rs` checks this list against the Oracle text of every card that has a queued
//! trigger hook: a trigger line with a target or a mode choice is listed here or in `tests/push_choice_exempt.txt`
//! (`card | reason`), and every entry here has such a line and a function that calls a target window. Until the sweep
//! PRs (2a-5b to 2a-5i) have converted the rest, their cards sit in the exempt file under a temporary `pending 2a-5: `
//! reason; the flip PR (2a-5z) asserts none is left.

use crate::cards::CardDb;
use crate::hooks::{Event, Registry};

/// How the ability chooses (documentation, and the coverage test's wording check)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushKind {
    /// a required target: no legal choice, no trigger (CR 603.3d)
    Required,
    /// "up to N" targets: zero is a legal choice, so the trigger is never removed for want of one
    Optional,
    /// a mode choice (CR 603.3c), some of whose modes may have targets
    Modal,
}

/// (the card's name in the database, the event of its queued hook, how it chooses, the function whose body calls the
/// window: `tests/push_choice_coverage.rs` reads its source, so the window is reached before the hook asks anyone)
pub const PUSH_CHOICE: &[(&str, Event, PushKind, &str)] = &[
    // "Whenever another Scarecrow you control enters, destroy target permanent."
    ("Reaper King", Event::Etb, PushKind::Required, "reaper_king_etb"),
    // "When The Reaper enters, put a -1/-1 counter on each of up to two target creatures."
    ("The Reaper, King No More", Event::Etb, PushKind::Optional, "reaper_etb"),
    // "When this creature enters, put a -1/-1 counter on target creature."
    ("Dread Tiller", Event::Etb, PushKind::Required, "tiller_etb"),
    // "Whenever Rankle deals combat damage to a player, choose any number: ..."
    ("Rankle, Master of Pranks", Event::CombatDamage, PushKind::Modal, "rankle_damage"),
    // "When Juri dies, it deals damage equal to its power to any target."
    ("Juri, Master of the Revue", Event::SelfDies, PushKind::Required, "juri_dies"),
    // "When this creature enters, target instant or sorcery card in your graveyard gains flashback until end of turn."
    ("Snapcaster Mage", Event::Etb, PushKind::Required, "snapcaster_etb"),
    // "Whenever you gain life, target opponent loses that much life."
    ("Vito, Thorn of the Dusk Rose", Event::GainLife, PushKind::Required, "bond_drain"),
    ("Enduring Tenacity", Event::GainLife, PushKind::Required, "bond_drain"),
    // "Whenever you gain life, target opponent loses that much life."
    ("Sanguine Bond", Event::GainLife, PushKind::Required, "bond_drain"),
    // "Whenever you attack, target attacking non-Demon Vampire you control becomes a Demon ..."
    ("Clavileño, First of the Blessed", Event::Attack, PushKind::Required, "clavileno_attack"),
    // "Whenever another Vampire you control enters, target creature gets +1/+1 until end of turn."
    ("Forerunner of the Legion", Event::Etb, PushKind::Required, "forerunner_other"),
    // "Whenever you discard a card, this enchantment deals 1 damage to any target and you gain 1 life."
    ("Feast of Sanity", Event::Discard, PushKind::Required, "feast_discard"),
    // "When this artifact enters, choose one: draw two cards; or target creature gets -5/-5 until end of turn."
    ("The Mightstone and Weakstone", Event::Etb, PushKind::Modal, "mightstone_etb"),
    // "At the beginning of your end step, if you gained life this turn, each opponent sacrifices a creature ... and you return up to one target creature card from your graveyard to your hand."
    ("Witch of the Moors", Event::EndStep, PushKind::Optional, "witch_end"),
    // "Whenever another creature enters under your control, Terror of the Peaks deals damage equal to that creature's power to any target."
    ("Terror of the Peaks", Event::Etb, PushKind::Required, "terror"),
    // "Whenever Smaug attacks, it deals damage equal to the number of Treasures you control to any target."
    ("Smaug the Magnificent", Event::Attack, PushKind::Required, "smaug_attack"),
    // "When this creature enters, target opponent reveals their hand. You choose a nonland card from it and exile that card."
    ("Thought-Knot Seer", Event::Etb, PushKind::Required, "tks_etb"),
    // "When this creature leaves the battlefield, target opponent draws a card."
    ("Thought-Knot Seer", Event::Leaves, PushKind::Required, "tks_leaves"),
    // "Whenever a Swamp you control enters, choose one: draw a card and lose 1 life; or this creature deals 2 damage to any target and you gain 2 life."
    ("Dread Presence", Event::Etb, PushKind::Modal, "dread_etb"),
    // "When Derevi enters and whenever a creature you control deals combat damage to a player, you may tap or untap
    // target permanent."
    ("Derevi, Empyrial Tactician", Event::Etb, PushKind::Required, "derevi_trigger"),
    ("Derevi, Empyrial Tactician", Event::CombatDamage, PushKind::Required, "derevi_trigger"),
    // "Whenever Silas Renn deals combat damage to a player, choose target artifact card in your graveyard."
    ("Silas Renn, Seeker Adept", Event::CombatDamage, PushKind::Required, "silas_damage"),
    // "When this creature enters, up to one target player puts all the cards from their graveyard on the bottom ..."
    ("Endurance", Event::Etb, PushKind::Optional, "endurance_etb"),
    // "When Loki's Scepter enters, gain control of target creature until end of turn."
    ("Loki's Scepter", Event::Etb, PushKind::Required, "loki_etb"),
    // "When this enchantment enters, exile up to one target artifact or creature until this enchantment leaves ..."
    ("Touch the Spirit Realm", Event::Etb, PushKind::Optional, "touch_etb"),
    // "Whenever you cast a spell, choose up to one: return target spell ...; or return target nonland permanent ..."
    ("Hullbreaker Horror", Event::Cast, PushKind::Modal, "hullbreaker_cast"),
];

/// Mark each listed hook. The hook must already be registered (this runs late in `impls::registry`) and be a queued
/// trigger: marking a card with no such hook is an error, not a new empty `CardImpl`.
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    for &(name, e, _, _) in PUSH_CHOICE {
        let id = db.id(name).ok_or_else(|| format!("{name}: not in the card database"))?;
        let queued = r.get(id).is_some_and(|c| c.handles(e) && e.is_trigger() && !c.runs_at_once(e));
        if !queued {
            return Err(format!("{name}: no queued {e:?} hook to mark"));
        }
        let c = r.card(db, name)?;
        *c = c.push_choice(e);
    }
    Ok(())
}
