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
    // the targeted triggers of the owned and cEDH decks that chose as they resolved
    ("Fiend Hunter", Event::Etb, PushKind::Required, "hunter_etb"),
    ("All-Fates Stalker", Event::Etb, PushKind::Optional, "stalker_etb"),
    ("Touch the Spirit Realm", Event::Etb, PushKind::Optional, "touch_etb"),
    ("Static Prison", Event::Etb, PushKind::Required, "prison"),
    ("Paladin Class", Event::Attack, PushKind::Required, "paladin_attack"),
    ("Endurance", Event::Etb, PushKind::Optional, "endurance_etb"),
    ("Tataru Taru", Event::Etb, PushKind::Required, "tataru_etb"),
    ("Derevi, Empyrial Tactician", Event::Etb, PushKind::Required, "derevi_etb"),
    ("Derevi, Empyrial Tactician", Event::CombatDamage, PushKind::Required, "derevi_hit"),
    ("Silas Renn, Seeker Adept", Event::CombatDamage, PushKind::Required, "silas_damage"),
    ("Scourge of Valkas", Event::Etb, PushKind::Required, "valkas"),
    ("Dragon Tempest", Event::Etb, PushKind::Required, "tempest"),
    ("Vibrance", Event::Etb, PushKind::Required, "vibrance_etb"),
    ("Zealous Conscripts", Event::Etb, PushKind::Required, "conscripts"),
    ("Loki's Scepter", Event::Etb, PushKind::Required, "loki_etb"),
    ("Hullbreaker Horror", Event::Cast, PushKind::Modal, "hullbreaker_cast"),
    ("Grenzo, Havoc Raiser", Event::CombatDamage, PushKind::Modal, "grenzo_damage"),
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
    // "When this creature enters, you may exile another target permanent you control, then return that card ..."
    ("Felidar Guardian", Event::Etb, PushKind::Required, "felidar"),
    // "At the beginning of your upkeep, return target creature card from your graveyard to the battlefield."
    ("The Soul Stone", Event::Upkeep, PushKind::Required, "soul_stone_upkeep"),
    // "When this creature enters, exile up to one other target creature."
    ("Solitude", Event::Etb, PushKind::Optional, "solitude"),
    // "When this creature enters, you may exile target non-Angel creature you control, then return that card ..."
    ("Restoration Angel", Event::Etb, PushKind::Required, "resto_etb"),
    // "When this creature enters, return up to one other target nonland permanent you control to its owner's hand."
    ("Sunpearl Kirin", Event::Etb, PushKind::Optional, "kirin_etb"),
    // "When this creature enters, return target creature card from your graveyard to the battlefield."
    ("Phyrexian Delver", Event::Etb, PushKind::Required, "delver_etb"),
    // "At the beginning of your upkeep, put target creature card from a graveyard onto the battlefield ..."
    ("Portal to Phyrexia", Event::Upkeep, PushKind::Required, "portal_upkeep"),
    // "Whenever this creature or another creature or artifact you control dies, target opponent loses 1 life ..."
    ("Susurian Voidborn", Event::Dies, PushKind::Required, "voidborn_drain"),
    ("Susurian Voidborn", Event::Sacrifice, PushKind::Required, "voidborn_drain"),
    // "When Kyodai enters, another target permanent gains indestructible ..."
    ("Kyodai, Soul of Kamigawa", Event::Etb, PushKind::Required, "kyodai_etb"),
    // "Whenever Black Panther or another creature you control enters, put a +1/+1 counter on target land you control."
    ("Black Panther, Wakandan King", Event::Etb, PushKind::Required, "survey_etb"),
    // "Opus — Whenever you cast an instant or sorcery spell, target player mills three cards."
    ("Exhibition Tidecaller", Event::Cast, PushKind::Required, "tidecaller_cast"),
    // "Whenever one or more opponents lose life, you may cast target instant or sorcery card from your graveyard."
    ("Emet-Selch of the Third Seat", Event::LoseLife, PushKind::Required, "emet_target"),
    // the read-ahead Sagas whose chapters target: chapters II and III of Braids's Frightful Return, I and III of The
    // Cruelty of Gix (the chapters run in the enters and lore hooks)
    ("Braids's Frightful Return", Event::Etb, PushKind::Modal, "braids_chapter"),
    ("Braids's Frightful Return", Event::Upkeep, PushKind::Modal, "braids_chapter"),
    ("The Cruelty of Gix", Event::Etb, PushKind::Modal, "gix_chapter"),
    ("The Cruelty of Gix", Event::Upkeep, PushKind::Modal, "gix_chapter"),
    // chapter I, in the enters hook (chapter II runs at once from the main-phase hook, choosing before its window)
    ("Summon: Bahamut", Event::Etb, PushKind::Optional, "bahamut_destroy"),
];

/// hooks that run at once only to queue their own trigger for the same event, which chooses as it goes on the stack
const QUEUES_ITS_OWN: &[&str] = &["Emet-Selch of the Third Seat"];

/// Mark each listed hook. The hook must already be registered (this runs late in `impls::registry`) and be a queued
/// trigger: marking a card with no such hook is an error, not a new empty `CardImpl`.
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    for &(name, e, _, _) in PUSH_CHOICE {
        let id = db.id(name).ok_or_else(|| format!("{name}: not in the card database"))?;
        let queued = r
            .get(id)
            .is_some_and(|c| c.handles(e) && e.is_trigger() && (!c.runs_at_once(e) || QUEUES_ITS_OWN.contains(&name)));
        if !queued {
            return Err(format!("{name}: no queued {e:?} hook to mark"));
        }
        let c = r.card(db, name)?;
        *c = c.push_choice(e);
    }
    Ok(())
}
