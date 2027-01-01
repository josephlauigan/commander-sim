//! Hand-written card code (Python's `cardimpl.py` registry and `cards/impl/*.py`).
//!
//! Python registers a function per (card name, event) with `@on(name, event)`, and the engine finds the hooked
//! permanents for an event by walking `g.hooks`. Here each card with code has a `CardImpl`: one typed function slot
//! per event, so a hook with the wrong shape doesn't compile. The `Registry` maps `CardId` to its `CardImpl`; card
//! modules fill it at startup by card name.
//!
//! Slots are added to `CardImpl` event by event, as the engine code that fires each event is ported (M2, M3).
//!
//! Triggered abilities don't run when their event fires: they wait in `Game::trig_queue` as a `Trigger`, then go on
//! the stack. Python stores the hook function and its arguments; here a `Trigger` stores the event and its
//! arguments as data (`Call`), and the hook is found again in the registry when it resolves, so a game copy
//! (which may hold pending triggers) stays plain data.

use crate::cards::CardDb;
use crate::engine::cost::Paid;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::Sym;

/// Every event card code can hook (Python: the second argument of `@on(name, event)`, and the events the engine
/// fires), sorted by name. `TRIGGER_EVENTS` are triggered abilities and go on the stack; the rest are asked for
/// a value at once (cost changes, locks, options).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Event {
    AllArtifacts,
    Attack,
    AttackCap,
    AttackTax,
    Blocks,
    BloodMoon,
    CanCast,
    CardsToGy,
    Cast,
    CastCounter,
    CombatDamage,
    CombatStart,
    Copycast,
    Cost,
    CreatureToGy,
    Crew,
    DamageOpp,
    Defend,
    Dies,
    Discard,
    DiscardBatch,
    Draw,
    EachCombat,
    EndStep,
    EntersTapped,
    Etb,
    ExiledFromBf,
    ExtraLands,
    ExtraMana,
    GainLife,
    GrantKw,
    GyDies,
    GyHate,
    GyLandfall,
    GyUpkeep,
    GyOptions,
    HandAttack,
    HandCast,
    HandDefend,
    HandOptions,
    LandColorless,
    LandDefend,
    LandEnters,
    LandEtb,
    LandGy,
    LandMana,
    LandOptions,
    LandPlay,
    LandUpkeep,
    Landfall,
    LandsFromGy,
    LandsFromTop,
    Leaves,
    LoseLife,
    LoyaltyExtra,
    Main1,
    Main2,
    ManaLock,
    ManaTapped,
    MinCost,
    Monarch,
    Ninjutsu,
    NoArtifactMana,
    NoCreatureMana,
    NoGraveyard,
    NoLifegain,
    NonlandManaBonus,
    Options,
    PlayerHexproof,
    PlayerShroud,
    PreventDamage,
    ProliferateExtra,
    Proliferated,
    Rebound,
    Regenerate,
    Resolve,
    Sacrifice,
    Sba,
    SearchLimit,
    SelfDies,
    SelfExiled,
    SkipDraw,
    StealDraw,
    TokenCreated,
    TokensEnter,
    TreasureBonus,
    TriggerCopies,
    Uncounterable,
    Upkeep,
}

pub const EVENTS: [(Event, &str); 89] = [
    (Event::AllArtifacts, "all_artifacts"),
    (Event::Attack, "attack"),
    (Event::AttackCap, "attack_cap"),
    (Event::AttackTax, "attack_tax"),
    (Event::Blocks, "blocks"),
    (Event::BloodMoon, "blood_moon"),
    (Event::CanCast, "can_cast"),
    (Event::CardsToGy, "cards_to_gy"),
    (Event::Cast, "cast"),
    (Event::CastCounter, "cast_counter"),
    (Event::CombatDamage, "combat_damage"),
    (Event::CombatStart, "combat_start"),
    (Event::Copycast, "copycast"),
    (Event::Cost, "cost"),
    (Event::CreatureToGy, "creature_to_gy"),
    (Event::Crew, "crew"),
    (Event::DamageOpp, "damage_opp"),
    (Event::Defend, "defend"),
    (Event::Dies, "dies"),
    (Event::Discard, "discard"),
    (Event::DiscardBatch, "discard_batch"),
    (Event::Draw, "draw"),
    (Event::EachCombat, "each_combat"),
    (Event::EndStep, "end_step"),
    (Event::EntersTapped, "enters_tapped"),
    (Event::Etb, "etb"),
    (Event::ExiledFromBf, "exiled_from_bf"),
    (Event::ExtraLands, "extra_lands"),
    (Event::ExtraMana, "extra_mana"),
    (Event::GainLife, "gain_life"),
    (Event::GrantKw, "grant_kw"),
    (Event::GyDies, "gy_dies"),
    (Event::GyHate, "gy_hate"),
    (Event::GyLandfall, "gy_landfall"),
    (Event::GyOptions, "gy_options"),
    (Event::GyUpkeep, "gy_upkeep"),
    (Event::HandAttack, "hand_attack"),
    (Event::HandCast, "hand_cast"),
    (Event::HandDefend, "hand_defend"),
    (Event::HandOptions, "hand_options"),
    (Event::LandColorless, "land_colorless"),
    (Event::LandDefend, "land_defend"),
    (Event::LandEnters, "land_enters"),
    (Event::LandEtb, "land_etb"),
    (Event::LandGy, "land_gy"),
    (Event::LandMana, "land_mana"),
    (Event::LandOptions, "land_options"),
    (Event::LandPlay, "land_play"),
    (Event::LandUpkeep, "land_upkeep"),
    (Event::Landfall, "landfall"),
    (Event::LandsFromGy, "lands_from_gy"),
    (Event::LandsFromTop, "lands_from_top"),
    (Event::Leaves, "leaves"),
    (Event::LoseLife, "lose_life"),
    (Event::LoyaltyExtra, "loyalty_extra"),
    (Event::Main1, "main1"),
    (Event::Main2, "main2"),
    (Event::ManaLock, "mana_lock"),
    (Event::ManaTapped, "mana_tapped"),
    (Event::MinCost, "min_cost"),
    (Event::Monarch, "monarch"),
    (Event::Ninjutsu, "ninjutsu"),
    (Event::NoArtifactMana, "no_artifact_mana"),
    (Event::NoCreatureMana, "no_creature_mana"),
    (Event::NoGraveyard, "no_graveyard"),
    (Event::NoLifegain, "no_lifegain"),
    (Event::NonlandManaBonus, "nonland_mana_bonus"),
    (Event::Options, "options"),
    (Event::PlayerHexproof, "player_hexproof"),
    (Event::PlayerShroud, "player_shroud"),
    (Event::PreventDamage, "prevent_damage"),
    (Event::ProliferateExtra, "proliferate_extra"),
    (Event::Proliferated, "proliferated"),
    (Event::Rebound, "rebound"),
    (Event::Regenerate, "regenerate"),
    (Event::Resolve, "resolve"),
    (Event::Sacrifice, "sacrifice"),
    (Event::Sba, "sba"),
    (Event::SearchLimit, "search_limit"),
    (Event::SelfDies, "self_dies"),
    (Event::SelfExiled, "self_exiled"),
    (Event::SkipDraw, "skip_draw"),
    (Event::StealDraw, "steal_draw"),
    (Event::TokenCreated, "token_created"),
    (Event::TokensEnter, "tokens_enter"),
    (Event::TreasureBonus, "treasure_bonus"),
    (Event::TriggerCopies, "trigger_copies"),
    (Event::Uncounterable, "uncounterable"),
    (Event::Upkeep, "upkeep"),
];

/// Python's `engine.TRIGGER_EVENTS`
pub const TRIGGER_EVENTS: [Event; 29] = [
    Event::Attack,
    Event::Blocks,
    Event::CardsToGy,
    Event::Cast,
    Event::CombatDamage,
    Event::CombatStart,
    Event::Copycast,
    Event::CreatureToGy,
    Event::DamageOpp,
    Event::Dies,
    Event::Discard,
    Event::DiscardBatch,
    Event::Draw,
    Event::EachCombat,
    Event::EndStep,
    Event::Etb,
    Event::ExiledFromBf,
    Event::GainLife,
    Event::LandEnters,
    Event::LandGy,
    Event::Landfall,
    Event::Leaves,
    Event::LoseLife,
    Event::Proliferated,
    Event::Sacrifice,
    Event::SelfDies,
    Event::SelfExiled,
    Event::TokenCreated,
    Event::Upkeep,
];
impl Event {
    pub fn name(self) -> &'static str {
        EVENTS[self as usize].1
    }

    pub fn from_name(name: &str) -> Option<Event> {
        EVENTS.binary_search_by(|e| e.1.cmp(name)).ok().map(|i| EVENTS[i].0)
    }

    pub fn is_trigger(self) -> bool {
        TRIGGER_EVENTS.contains(&self)
    }
}

// ------------------------------------------------------------------ hook signatures
/// The permanent whose code is running (Python's `src`).
pub type Src = PermId;

/// etb(g, src, p, m): m entered under p's control
pub type EtbFn = fn(&mut Game, Src, PlayerId, PermId) -> Res;
/// enter_copy(g, p, c): card c is entering under p's control as a copy of something (Clone, Clever Impersonator ...):
/// the card it copies and the exceptions, chosen as it enters (None: it enters as itself). Read by `zones::enter`.
pub type EnterCopyFn = fn(&mut Game, PlayerId, CardId) -> Option<crate::state::CopyOf>;
/// leaves(g, src, m): m left the battlefield (any way)
pub type LeavesFn = fn(&mut Game, Src, PermId) -> Res;
/// dies(g, src, m, cause): any permanent m died
pub type DiesFn = fn(&mut Game, Src, PermId, Sym) -> Res;
/// upkeep, end_step, main1, main2, draw, landfall, monarch (g, src, p): something happened to or for player p
pub type PlayerFn = fn(&mut Game, Src, PlayerId) -> Res;
/// cast(g, src, caster, c): any player cast c
pub type CastFn = fn(&mut Game, Src, PlayerId, CardId) -> Res;
/// attack(g, src, p, atk, d): p attacked d with atk; returns new attacking creatures
pub type AttackFn = fn(&mut Game, Src, PlayerId, &[PermId], PlayerId) -> Res<Vec<PermId>>;
/// does this attacker count for the card's attack hook: `(game, source, the attacking player, the attacker)`, see
/// `CardImpl::attack_counts`
pub type AttackCountsFn = fn(&Game, Src, PlayerId, PermId) -> bool;
/// tokens_enter(g, src, p, toks): these tokens entered under p's control (Plumecreed Mentor; run at once)
pub type TokensFn = fn(&mut Game, Src, PlayerId, &[PermId]) -> Res;
/// noncombat damage dealt to one player (`impls::noncombat_damage`)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Damage {
    /// who controls the source of the damage
    pub actor: Option<PlayerId>,
    /// the permanent that dealt it (None: a spell)
    pub source: Option<PermId>,
    pub d: PlayerId,
    pub n: i32,
}
/// A "deals noncombat damage to an opponent" ability: `sees` is its trigger condition, read as the damage is dealt;
/// `run` is the triggered ability.
#[derive(Debug, Clone, Copy)]
pub struct DamageWatch {
    /// its condition counts combat damage too ("whenever this creature deals damage to an opponent")
    pub combat: bool,
    pub sees: fn(&Game, Src, &Damage) -> bool,
    pub run: fn(&mut Game, Src, Damage) -> Res,
}
/// combat_damage(g, src, p, a, d, dmg): attacker a dealt dmg combat damage to player d
pub type CombatDamageFn = fn(&mut Game, Src, PlayerId, PermId, PlayerId, i32) -> Res;
/// options(g, src, p, post): activated abilities the AI may use (post: None at the end-of-turn window)
pub type OptionsFn = fn(&mut Game, Src, PlayerId, Option<bool>) -> Res<Vec<Opt>>;
/// cost(g, src, caster, c): generic mana added to (+) or removed from (-) c's cost
pub type CostFn = fn(&Game, Src, PlayerId, CardId) -> i32;
/// can_cast(g, src, caster, c, zone): false forbids casting c
pub type CanCastFn = fn(&Game, Src, PlayerId, CardId, Sym) -> bool;
/// cast_counter(g, src, caster, c, ctx): true counters c as it is cast (ctx: what was spent, `Ctx::mana_spent`)
pub type CastCounterFn = fn(&Game, Src, PlayerId, CardId, &Ctx) -> bool;
/// attack_tax / attack_cap (g, src, attacker, d): mana per attacker / the most creatures that can attack d
pub type AttackLimitFn = fn(&Game, Src, PlayerId, PlayerId) -> Option<i32>;
/// grant_kw(g, src, m, kw): a static keyword grant
pub type GrantKwFn = fn(&Game, Src, PermId, Sym) -> bool;
/// prevent_damage, no_lifegain, player_hexproof, player_shroud (g, src, p): a static that applies to player p
pub type PlayerStaticFn = fn(&Game, Src, PlayerId) -> bool;
/// enters_tapped(g, src, p, m): does a permanent entering under p's control enter tapped (a replacement effect: Blind Obedience,
/// Thalia, Heretic Cathar). m is the permanent (already created, not yet entered); None is an artifact token that is a
/// counter on the player (Treasure, Food, Clue).
pub type EntersTappedFn = fn(&Game, Src, PlayerId, Option<PermId>) -> bool;
/// lose_life, gain_life (g, src, p, n): player p lost or gained n life
pub type LifeFn = fn(&mut Game, Src, PlayerId, i32) -> Res;
/// sba(g, src): state-based checks of a card's own (run at once)
pub type SbaFn = fn(&mut Game, Src) -> Res;
/// mana_lock, no_creature_mana, no_artifact_mana, nonland_mana_bonus, treasure_bonus (g, src, p): a count summed
/// over the hooked permanents (Python's `CI.total`)
pub type PlayerCountFn = fn(&Game, Src, PlayerId) -> i32;
/// land_mana(g, src, p, land): extra mana a tap of a land of p's adds: how much, and its colour (None: one of a type the
/// land produced)
pub type LandManaFn = fn(&Game, Src, PlayerId, crate::ids::PermId) -> (i32, Option<char>);
/// land_colorless(g, src, p, land, n): a land of p tapped for n mana makes one {C} instead (Damping Sphere)
pub type LandColorlessFn = fn(&Game, Src, PlayerId, crate::ids::PermId, u32) -> bool;
/// extra_mana(g, src, p, units): mana sources a card adds (Urza, Kinnan)
pub type ExtraManaFn = fn(&Game, Src, PlayerId, &[crate::engine::mana::Unit]) -> Vec<crate::engine::mana::Unit>;
/// steal_draw(g, src, p): Notion Thief takes p's extra draw
pub type StealDrawFn = fn(&Game, Src, PlayerId) -> bool;
/// trigger_copies(g, src, p, kind, x): extra copies of p's triggered abilities ('etb', 'dies', 'leaves', 'landfall',
/// 'attack', 'cast'). x is the permanent that caused the event (as it last existed, for 'dies' and 'leaves').
/// None means an ARTIFACT TOKEN that is only a counter on a player (Treasure, Food, Clue): ("etb", None) is one
/// entering, ("dies", None) one put into a graveyard from the battlefield (sacrificed). It is never a creature, a land
/// or a creature token: every other caller passes the permanent (the first token of a batch, the land that entered).
pub type TriggerCopiesFn = fn(&Game, Src, PlayerId, Sym, Option<PermId>) -> i32;
/// search_limit(g, src, p): p may only search the top n cards (Aven Mindcensor)
pub type SearchLimitFn = fn(&Game, Src, PlayerId) -> Option<u32>;
/// uncounterable(g, src, caster, c): c can't be countered
pub type UncounterableFn = fn(&Game, Src, PlayerId, CardId) -> bool;
/// resolve(g, p, c, ctx): a hand-written instant or sorcery resolves; returns where the card goes ('gy', 'exile',
/// 'handled' when its code moved it)
pub type ResolveFn = fn(&mut Game, PlayerId, CardId, &crate::state::Ctx) -> Res<Sym>;
/// mana_tapped(g, src, p, m, n): p tapped permanent m for n mana (run at once)
pub type ManaTappedFn = fn(&mut Game, Src, PlayerId, PermId, u32) -> Res;
/// gy_options / hand_options (g, c, p, post): plays from a card in p's graveyard or hand (post: None at the end-of-turn
/// window)
pub type CardOptionsFn = fn(&mut Game, CardId, PlayerId, Option<bool>) -> Res<Vec<Opt>>;
/// sacrifice(g, src, p, what): p sacrificed a permanent, or a Treasure / Food / Clue
pub type SacrificeFn = fn(&mut Game, Src, PlayerId, Sacrificed) -> Res;
/// token_created(g, src, p, kinds, n): p made n Treasure / Food / Clue tokens of these kinds
pub type TokenCreatedFn = fn(&mut Game, Src, PlayerId, &[Sym], i32) -> Res;
/// The attackers' blockers: (attacker, blocker) pairs.
pub type Assign = Vec<(PermId, PermId)>;
/// blocks(g, src, p, atk, d, assign): d's blockers are declared against p's attackers; may change the blocks
pub type BlocksFn = fn(&mut Game, Src, PlayerId, &[PermId], PlayerId, &mut Assign) -> Res;
/// hand_defend(g, c, d, p, atk, assign): a card in defender d's hand answers p's attack (Aetherize; The Wandering
/// Emperor takes the attacker it exiles out of `atk`)
pub type HandDefendFn = fn(&mut Game, CardId, PlayerId, PlayerId, &mut Vec<PermId>, &mut Assign) -> Res;
/// land_defend(g, land, d, p, atk, assign): a land of defender d's answers p's attack (Kor Haven: an attacker taken
/// out of `atk` deals no combat damage)
pub type LandDefendFn = fn(&mut Game, crate::ids::PermId, PlayerId, PlayerId, &mut Vec<PermId>, &mut Assign) -> Res;
/// land_options(g, land, p, post): a land's activated abilities the AI may use (post: None at the end-of-turn window)
pub type LandOptionsFn = fn(&mut Game, crate::ids::PermId, PlayerId, Option<bool>) -> Res<Vec<Opt>>;
/// land_upkeep(g, land, p): p's upkeep, for a land of p's (Emeria, the Sky Ruin)
pub type LandUpkeepFn = fn(&mut Game, crate::ids::PermId, PlayerId) -> Res;
/// gy_dies(g, c, owner, m): card c in owner's graveyard sees owner's creature m die (Nether Traitor)
pub type GyDiesFn = fn(&mut Game, CardId, PlayerId, PermId) -> Res;
/// gy_landfall(g, c, p): card c in p's graveyard sees a land enter under p's control
pub type GyPlayerFn = fn(&mut Game, CardId, PlayerId) -> Res;
/// hand_cast / hand_opp_cast (g, c, p, spell): card c in p's hand sees spell cast (Return the Favor, Dualcaster Mage)
pub type HandCastFn = fn(&mut Game, CardId, PlayerId, CardId) -> Res;
/// hand_blocks(g, c, p, atk, d, assign): card c in attacker p's hand after blocks (ninjutsu-style)
pub type HandBlocksFn = fn(&mut Game, CardId, PlayerId, &[PermId], PlayerId, &mut Assign) -> Res;
/// ninjutsu(g, src, p, m, atk): p's m entered tapped and attacking by ninjutsu (run at once, not a trigger); atk is
/// the attack it joined, which the hook may add to (Thousand-Faced Shadow; Python's `g.ninja_atk`)
pub type NinjutsuFn = fn(&mut Game, Src, PlayerId, PermId, &mut Vec<PermId>) -> Res;
/// hand_attack(g, c, p, atk, d): card c in p's hand as p attacks d
pub type HandAttackFn = fn(&mut Game, CardId, PlayerId, &[PermId], PlayerId) -> Res;
/// defend(g, src, d, p, atk, assign): the defender's permanents after blocks (Yawgmoth)
pub type DefendFn = fn(&mut Game, Src, PlayerId, PlayerId, &[PermId], &mut Assign) -> Res;
/// SELF_CAST(g, p, c): "when you cast this spell" (cascade)
pub type SelfCastFn = fn(&mut Game, PlayerId, CardId) -> Res;
/// AS_ENTERS(g, p, m): as m enters, before any trigger (naming a creature type)
pub type AsEntersFn = fn(&mut Game, PlayerId, PermId) -> Res;
/// SELF_REGEN(g, m): true if m regenerates instead of being destroyed
pub type SelfRegenFn = fn(&mut Game, PermId) -> Res<bool>;
/// ON_TAP for a land / a permanent (g, p, source, n): after it's tapped for n mana (Vivid lands, Heritage Druid)
pub type OnTapLandFn = fn(&mut Game, PlayerId, crate::ids::PermId, u32) -> Res;
pub type OnTapPermFn = fn(&mut Game, PlayerId, PermId, u32) -> Res;
/// DYN_MANA for a land / a permanent (g, p, source): the mana its tap ability makes now (Gaea's Cradle, Priest of
/// Titania)
pub type DynManaLandFn = fn(&Game, PlayerId, crate::ids::PermId) -> u32;
pub type DynManaPermFn = fn(&Game, PlayerId, PermId) -> u32;
/// LAND_ETB(g, p, land): a land played as a land drop enters (Bojuka Bog)
pub type LandEtbFn = fn(&mut Game, PlayerId, crate::ids::PermId) -> Res;
/// LAND_COLS(g, p, land): the colours a land can make now (Vivid lands, Gemstone Mine)
pub type LandColsFn = fn(&Game, PlayerId, crate::ids::PermId) -> crate::cards::Colors;
/// SELF_PT(g, p, m): a creature's own power/toughness rule (Kor Spiritdancer: +2/+2 per Aura on it): Python's
/// `common.SELF_PT`
pub type SelfPtFn = fn(&Game, PlayerId, PermId) -> (i32, i32);
/// combat_start(g, src, p): the beginning of p's combat (Helm of the Host); returns new attacking creatures
pub type CombatStartFn = fn(&mut Game, Src, PlayerId) -> Res<Vec<PermId>>;
/// each_combat(g, src, p): the beginning of combat on p's turn, for every player's combat (Sting, the Glinting Dagger)
pub type EachCombatFn = fn(&mut Game, Src, PlayerId) -> Res;
/// cards_to_gy(g, src, p, cards): these cards of p's are going to the graveyard (milled, discarded)
pub type CardsToGyFn = fn(&mut Game, Src, PlayerId, &[CardId]) -> Res;
/// a card's own cast priority (0-90, 0: not now): Python's `CI.SPELL_PRIO`
pub type PrioFn = fn(&Game, PlayerId, CardId) -> i32;
/// the X the AI pays when it casts a card with {X} in its cost: (g, p, c, spare) -> X, where `spare` is the mana left
/// after the rest of the cost (the engine pays at most that)
pub type CastXFn = fn(&Game, PlayerId, CardId, u32) -> u32;
/// the X the AI casts a card with {X} in its cost for, chosen when the cost is priced (`CardImpl::auto_x`); None: it
/// cannot pay for any X
pub type AutoXFn = fn(&Game, PlayerId, CardId) -> Option<i32>;
/// a spell's importance to counter (0-9): Python's `CI.SPELL_IMP`
pub type SpellImpFn = fn(&Game, PlayerId, CardId) -> f64;
/// an entry of common.TOKEN_PT (tokens with data: Urza's Construct) or common.CREATURE_PT (any creature: the
/// Banners): (g, m) -> (dp, dt)
pub type PtFn = fn(&Game, PermId) -> (i32, i32);
/// gy_hate(g, src, reanimator, gy_owner): true if src exiled gy_owner's graveyard in response
pub type GyHateFn = fn(&mut Game, Src, PlayerId, PlayerId) -> Res<bool>;
/// blood_moon(g, src): true while src makes nonbasic lands tap for R
pub type BloodMoonFn = fn(&Game, Src) -> bool;
/// all_artifacts(g, src): true while src makes every permanent an artifact too
pub type AllArtifactsFn = fn(&Game, Src) -> bool;
/// CI.SAGA's wants(g, p, m): proliferate should add a lore counter to Saga m
pub type SagaWantsFn = fn(&Game, PlayerId, PermId) -> bool;
/// CI.SAGA's add_lore(g, p, m): a lore counter on Saga m (its chapter triggers)
pub type SagaLoreFn = fn(&mut Game, PlayerId, PermId) -> Res;
/// copycast(g, src, p, effect): p cast a copy of a back-face spell (a prepared card's): Thousand-Year Storm copies it.
/// Python passes the copy's effect as a closure; here it is the card code's own number for it (impls::mine).
pub type CopycastFn = fn(&mut Game, Src, PlayerId, u8) -> Res;

/// A card's alternative cost (engine/altcost.rs). `mana`: the mana it costs, generic and pips (`None`: none); the engine
/// prices it with every increase and reduction and pays it, so `ok` and `pay` never look at mana. `ok(g, p, card, spell)`:
/// can p pay the rest now (`spell` is the spell the card answers, if any); `pay` pays the rest (false, nothing paid, if it
/// can't be); `lost` is the cards' worth of value it gives up, which the AI weighs against the mana saved.
#[derive(Debug, Clone, Copy)]
pub struct AltCost {
    pub mana: Option<(u32, &'static str)>,
    pub ok: fn(&Game, PlayerId, CardId, Option<CardId>) -> bool,
    /// pays what the alternative cost takes besides its mana (the engine pays `mana` and `pips` first, with the
    /// increases: `altcost::pay_alt`)
    pub pay: fn(&mut Game, PlayerId, CardId, Option<CardId>) -> Res<Paid>,
    pub lost: fn(&Game, PlayerId, CardId, Option<CardId>) -> f64,
}

/// What a `CardImpl` slot is (`cardgen audit --paths`): a **rule** slot runs part of the game (an event's effect, a
/// cost, a replacement, a static rule); an **AI** slot only chooses or values (which plays to offer, cast priority,
/// counter importance, removal value). Phase 2 aims to delete rule slots the ability language covers; AI slots stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotClass {
    Rule,
    Ai,
}

/// Every `CardImpl` slot's class, in field order: the one place a slot is classed. `at_once` is not a slot (it marks
/// how other slots run). `options` / `gy_options` / `hand_options` / `land_options` build the plays the AI may pick;
/// `prio`, `spell_imp` and `pval` are numbers it ranks by.
pub const SLOT_CLASS: [(&str, SlotClass); 110] = [
    ("etb", SlotClass::Rule),
    ("enter_copy", SlotClass::Rule),
    ("leaves", SlotClass::Rule),
    ("dies", SlotClass::Rule),
    ("self_dies", SlotClass::Rule),
    ("self_exiled", SlotClass::Rule),
    ("upkeep", SlotClass::Rule),
    ("end_step", SlotClass::Rule),
    ("main1", SlotClass::Rule),
    ("main2", SlotClass::Rule),
    ("draw", SlotClass::Rule),
    ("landfall", SlotClass::Rule),
    ("cast", SlotClass::Rule),
    ("attack", SlotClass::Rule),
    ("attack_counts", SlotClass::Rule),
    ("combat_damage", SlotClass::Rule),
    ("damage_opp", SlotClass::Rule),
    ("options", SlotClass::Ai),
    ("alt_cost", SlotClass::Rule),
    ("cost", SlotClass::Rule),
    ("can_cast", SlotClass::Rule),
    ("cast_counter", SlotClass::Rule),
    ("attack_tax", SlotClass::Rule),
    ("attack_cap", SlotClass::Rule),
    ("grant_kw", SlotClass::Rule),
    ("prevent_damage", SlotClass::Rule),
    ("no_lifegain", SlotClass::Rule),
    ("enters_tapped", SlotClass::Rule),
    ("player_hexproof", SlotClass::Rule),
    ("player_shroud", SlotClass::Rule),
    ("lose_life", SlotClass::Rule),
    ("gain_life", SlotClass::Rule),
    ("sba", SlotClass::Rule),
    ("min_cost", SlotClass::Rule),
    ("mana_lock", SlotClass::Rule),
    ("no_creature_mana", SlotClass::Rule),
    ("no_artifact_mana", SlotClass::Rule),
    ("nonland_mana_bonus", SlotClass::Rule),
    ("treasure_bonus", SlotClass::Rule),
    ("land_mana", SlotClass::Rule),
    ("land_colorless", SlotClass::Rule),
    ("extra_mana", SlotClass::Rule),
    ("mana_tapped", SlotClass::Rule),
    ("steal_draw", SlotClass::Rule),
    ("trigger_copies", SlotClass::Rule),
    ("search_limit", SlotClass::Rule),
    ("uncounterable", SlotClass::Rule),
    ("no_graveyard", SlotClass::Rule),
    ("resolve", SlotClass::Rule),
    ("gy_options", SlotClass::Ai),
    ("hand_options", SlotClass::Ai),
    ("extra_lands", SlotClass::Rule),
    ("lands_from_gy", SlotClass::Rule),
    ("lands_from_top", SlotClass::Rule),
    ("blocks", SlotClass::Rule),
    ("sacrifice", SlotClass::Rule),
    ("land_play", SlotClass::Rule),
    ("token_created", SlotClass::Rule),
    ("discard", SlotClass::Rule),
    ("discard_batch", SlotClass::Rule),
    ("land_gy", SlotClass::Rule),
    ("hand_defend", SlotClass::Rule),
    ("land_defend", SlotClass::Rule),
    ("land_options", SlotClass::Ai),
    ("land_upkeep", SlotClass::Rule),
    ("gy_dies", SlotClass::Rule),
    ("gy_landfall", SlotClass::Rule),
    ("gy_upkeep", SlotClass::Rule),
    ("hand_cast", SlotClass::Rule),
    ("hand_opp_cast", SlotClass::Rule),
    ("hand_blocks", SlotClass::Rule),
    ("hand_attack", SlotClass::Rule),
    ("ninjutsu", SlotClass::Rule),
    ("defend", SlotClass::Rule),
    ("skip_draw", SlotClass::Rule),
    ("creature_to_gy", SlotClass::Rule),
    ("copycast", SlotClass::Rule),
    ("combat_start", SlotClass::Rule),
    ("each_combat", SlotClass::Rule),
    ("cards_to_gy", SlotClass::Rule),
    ("monarch", SlotClass::Rule),
    ("exiled_from_bf", SlotClass::Rule),
    ("loyalty_extra", SlotClass::Rule),
    ("self_cast", SlotClass::Rule),
    ("as_enters", SlotClass::Rule),
    ("self_regen", SlotClass::Rule),
    ("on_tap_land", SlotClass::Rule),
    ("on_tap_perm", SlotClass::Rule),
    ("dyn_mana_land", SlotClass::Rule),
    ("dyn_mana_perm", SlotClass::Rule),
    ("land_etb", SlotClass::Rule),
    ("land_enters", SlotClass::Rule),
    ("land_cols", SlotClass::Rule),
    ("crew", SlotClass::Rule),
    ("tokens_enter", SlotClass::Rule),
    ("rebound", SlotClass::Rule),
    ("self_pt", SlotClass::Rule),
    ("prio", SlotClass::Ai),
    ("spell_imp", SlotClass::Ai),
    ("pval", SlotClass::Ai),
    ("gy_hate", SlotClass::Rule),
    ("blood_moon", SlotClass::Rule),
    ("all_artifacts", SlotClass::Rule),
    ("proliferate_extra", SlotClass::Rule),
    ("saga", SlotClass::Rule),
    ("self_cost", SlotClass::Rule),
    ("cast_x", SlotClass::Ai),
    ("auto_x", SlotClass::Ai),
    ("aura", SlotClass::Rule),
    ("walker", SlotClass::Rule),
];

/// a slot's class by name (None: not a `CardImpl` slot)
pub fn slot_class(name: &str) -> Option<SlotClass> {
    SLOT_CLASS.iter().find(|(n, _)| *n == name).map(|&(_, c)| c)
}

/// One card's code: a slot per event it handles.
#[derive(Debug, Clone, Copy, Default)]
pub struct CardImpl {
    pub etb: Option<EtbFn>,
    /// "you may have it enter as a copy of ..." (a replacement effect, applied as the permanent is created)
    pub enter_copy: Option<EnterCopyFn>,
    pub leaves: Option<LeavesFn>,
    pub dies: Option<DiesFn>,
    pub self_dies: Option<DiesFn>,
    /// self_exiled(g, src, m): src (m) was put into exile from the battlefield: "when this dies or is put into exile"
    /// (Syr Vondam). Like `self_dies`, it runs for the permanent that left, which can't hear itself through `hooked`.
    pub self_exiled: Option<LeavesFn>,
    pub upkeep: Option<PlayerFn>,
    pub end_step: Option<PlayerFn>,
    pub main1: Option<PlayerFn>,
    pub main2: Option<PlayerFn>,
    pub draw: Option<PlayerFn>,
    pub landfall: Option<PlayerFn>,
    pub cast: Option<CastFn>,
    pub attack: Option<AttackFn>,
    /// which attackers the `attack` hook counts, for a card whose text counts the creatures that attacked ("one or more
    /// Dragons you control attack, draw that many"): decided as the ability triggers (CR 603.2, 603.3), so the hook's `atk`
    /// holds only those, at the probe and at resolution alike, whatever happens to the creatures in between. Opt-in: a
    /// card that leaves it empty gets every declared attacker, read at resolution as before
    pub attack_counts: Option<AttackCountsFn>,
    pub combat_damage: Option<CombatDamageFn>,
    pub damage_opp: Option<DamageWatch>,
    pub options: Option<OptionsFn>,
    /// the card's alternative cost for a spell cast from hand (engine/altcost.rs): Daze, pitch spells
    pub alt_cost: Option<AltCost>,
    pub cost: Option<CostFn>,
    pub can_cast: Option<CanCastFn>,
    /// counter-on-cast (Vexing Bauble, Chalice of the Void, Void Mirror): checked in `cast_card` after the cast triggers
    pub cast_counter: Option<CastCounterFn>,
    pub attack_tax: Option<AttackLimitFn>,
    pub attack_cap: Option<AttackLimitFn>,
    pub grant_kw: Option<GrantKwFn>,
    pub prevent_damage: Option<PlayerStaticFn>,
    pub no_lifegain: Option<PlayerStaticFn>,
    pub enters_tapped: Option<EntersTappedFn>,
    pub player_hexproof: Option<PlayerStaticFn>,
    pub player_shroud: Option<PlayerStaticFn>,
    pub lose_life: Option<LifeFn>,
    pub gain_life: Option<LifeFn>,
    /// the `gain_life` hook reads "whenever you gain life for the first time each turn": it triggers on no later gain
    pub first_gain_only: bool,
    pub sba: Option<SbaFn>,
    pub min_cost: Option<CostFn>,
    pub mana_lock: Option<PlayerCountFn>,
    pub no_creature_mana: Option<PlayerCountFn>,
    pub no_artifact_mana: Option<PlayerCountFn>,
    pub nonland_mana_bonus: Option<PlayerCountFn>,
    pub treasure_bonus: Option<PlayerCountFn>,
    pub land_mana: Option<LandManaFn>,
    pub land_colorless: Option<LandColorlessFn>,
    pub extra_mana: Option<ExtraManaFn>,
    pub mana_tapped: Option<ManaTappedFn>,
    pub steal_draw: Option<StealDrawFn>,
    pub trigger_copies: Option<TriggerCopiesFn>,
    pub search_limit: Option<SearchLimitFn>,
    pub uncounterable: Option<UncounterableFn>,
    /// no_graveyard (Rest in Peace): a count over the hooked permanents
    pub no_graveyard: Option<PlayerCountFn>,
    pub resolve: Option<ResolveFn>,
    pub gy_options: Option<CardOptionsFn>,
    pub hand_options: Option<CardOptionsFn>,
    /// extra land drops for p (Exploration, Azusa): a count over the hooked permanents
    pub extra_lands: Option<PlayerCountFn>,
    /// p may play lands from the graveyard (Crucible of Worlds) / the top of the library (Oracle of Mul Daya)
    pub lands_from_gy: Option<PlayerCountFn>,
    pub lands_from_top: Option<PlayerCountFn>,
    pub blocks: Option<BlocksFn>,
    pub sacrifice: Option<SacrificeFn>,
    /// land_play(g, src, p, c): p played land c
    pub land_play: Option<CastFn>,
    pub token_created: Option<TokenCreatedFn>,
    /// discard(g, src, q, c): q discarded c
    pub discard: Option<CastFn>,
    /// discard_batch(g, src, q, cards): q discarded these cards, all at once (one discard event: "one or more cards")
    pub discard_batch: Option<CardsToGyFn>,
    /// land_gy(g, src, p, c): land card c of p's went to the graveyard from the battlefield
    pub land_gy: Option<CastFn>,
    pub hand_defend: Option<HandDefendFn>,
    pub land_defend: Option<LandDefendFn>,
    pub land_options: Option<LandOptionsFn>,
    pub land_upkeep: Option<LandUpkeepFn>,
    pub gy_dies: Option<GyDiesFn>,
    pub gy_landfall: Option<GyPlayerFn>,
    pub gy_upkeep: Option<GyPlayerFn>,
    pub hand_cast: Option<HandCastFn>,
    pub hand_opp_cast: Option<HandCastFn>,
    pub hand_blocks: Option<HandBlocksFn>,
    pub hand_attack: Option<HandAttackFn>,
    pub ninjutsu: Option<NinjutsuFn>,
    pub defend: Option<DefendFn>,
    /// skip_draw(g, src, p): p skips its draw step (Solitary Confinement): a count over the hooked permanents
    pub skip_draw: Option<PlayerCountFn>,
    /// creature_to_gy(g, src, m): a creature's card went to its owner's graveyard from the battlefield (Nim Deathmantle)
    pub creature_to_gy: Option<LeavesFn>,
    pub copycast: Option<CopycastFn>,
    pub combat_start: Option<CombatStartFn>,
    /// each_combat: fires at the start of every combat phase, before attackers are declared, also when nobody attacks
    pub each_combat: Option<EachCombatFn>,
    pub cards_to_gy: Option<CardsToGyFn>,
    /// monarch(g, src, p): p became the monarch (run at once: not a triggered event; Garland)
    pub monarch: Option<PlayerFn>,
    /// exiled_from_bf(g, src, m): m was exiled from the battlefield and returned (a blink; Soulherder)
    pub exiled_from_bf: Option<LeavesFn>,
    /// loyalty_extra(g, src, p): extra loyalty each of p's loyalty abilities costs (Carth the Lion): a count over the
    /// hooked permanents
    pub loyalty_extra: Option<PlayerCountFn>,
    // Python's per-card tables (CI.SELF_CAST, AS_ENTERS, SELF_REGEN, ON_TAP, DYN_MANA, LAND_ETB, LAND_COLS)
    pub self_cast: Option<SelfCastFn>,
    pub as_enters: Option<AsEntersFn>,
    pub self_regen: Option<SelfRegenFn>,
    pub on_tap_land: Option<OnTapLandFn>,
    pub on_tap_perm: Option<OnTapPermFn>,
    pub dyn_mana_land: Option<DynManaLandFn>,
    pub dyn_mana_perm: Option<DynManaPermFn>,
    pub land_etb: Option<LandEtbFn>,
    /// land_enters(g, src, p, m): land m entered under p's control, however it came (played, fetched, returned, a token
    /// copy): fired once per land by `zones::lands_entered`; a triggered event (Yoshimaru, Ever Faithful)
    pub land_enters: Option<EtbFn>,
    pub land_cols: Option<LandColsFn>,
    /// crew(g, src, p): p's beginning of combat, its first combat each turn (vehicles crew, Opposition taps; run at
    /// once: not a triggered event in Python)
    pub crew: Option<PlayerFn>,
    /// tokens_enter(g, src, p, toks): tokens entered under p's control (run at once)
    pub tokens_enter: Option<TokensFn>,
    /// rebound(g, p, c): a rebound spell in p's exile is cast again at p's upkeep
    pub rebound: Option<SelfCastFn>,
    /// a creature's own power/toughness rule (common.SELF_PT), applied while `g.selfpt` is on
    pub self_pt: Option<SelfPtFn>,
    /// the AI's cast priority for the card (Python's `CI.SPELL_PRIO`, a number or a function)
    pub prio: Option<PrioFn>,
    /// how much opponents want to counter it (Python's `CI.SPELL_IMP`)
    pub spell_imp: Option<SpellImpFn>,
    /// a fixed value of removing it (Python's `CI.PVAL`)
    pub pval: Option<f64>,
    /// gy_hate(g, src, reanimator, gy_owner): exile a graveyard in response to a reanimation (Tormod's Crypt)
    pub gy_hate: Option<GyHateFn>,
    /// blood_moon(g, src): nonbasic lands tap for R (Magus of the Moon)
    pub blood_moon: Option<BloodMoonFn>,
    /// all_artifacts(g, src): every permanent is an artifact in addition to its other types (Mycosynth Lattice)
    pub all_artifacts: Option<AllArtifactsFn>,
    /// proliferate_extra(g, src, p): p proliferates this many more times (Tekuthal), summed
    pub proliferate_extra: Option<PlayerCountFn>,
    /// a Saga's proliferate rule (Python's `CI.SAGA`): (wants another lore counter, add it: that chapter)
    pub saga: Option<(SagaWantsFn, SagaLoreFn)>,
    /// engine.SELF_COST: generic mana added to (+) or taken off (-) the card's own cost (Draco's domain, delve)
    pub self_cost: Option<PrioFn>,
    /// the AI's X for a spell cast with {X} in its cost (The Meathook Massacre): chosen as the spell is cast
    pub cast_x: Option<CastXFn>,
    /// the X the AI casts an {X}{X}-style card for when the cost is priced before the cast (`cost_of`: Hangarback Walker,
    /// Chalice of the Void); `None`: it cannot pay for any X, so the card is not cast. `cost_of_x` never reads it
    pub auto_x: Option<AutoXFn>,
    /// an Aura's bonus, keywords and host rule (common.AURA; set by `impls::common::aura`)
    pub aura: Option<&'static crate::impls::common::AuraSpec>,
    /// a planeswalker's loyalty abilities for the walker framework (common.WALKERS; set by `impls::common::walker`)
    pub walker: Option<&'static [crate::impls::common::WalkerAb]>,
    /// triggered-event hooks that run at once instead of going on the stack: Python's hooks without a
    /// `trigger_window` call (cardimpl `converted` is false). A bit per `Event`.
    pub at_once: u128,
    /// the events whose hook is wholly an enters-caused triggered ability (Thassa's Oracle's, a Treasure watcher's):
    /// an opponent's Elesh Norn, Mother of Machines blanks it and the event doublers copy it. The default for a hook
    /// of `Etb`, `LandEnters` or `Landfall` that goes on the stack; a hook that runs at once (or a `TokensEnter` or
    /// `TokenCreated` hook) needs this bit. For a leave event (`Leaves`, `Dies`, `SelfDies`, `SelfExiled`,
    /// `ExiledFromBf`, `CreatureToGy`, `LandGy`, `Sacrifice`) it means a leave-caused triggered ability that Teysa
    /// Karlov, Drivnod and Gandalf the White copy: the default for a hook that goes on the stack (but not for
    /// `Sacrifice`), needed by a hook that runs at once and by a `Sacrifice` hook that models an artifact put into a
    /// graveyard. A bit per `Event`. See `engine::hooks::enter_hook_is_trigger` and `leave_hook_is_trigger`.
    pub enter_trigger: u128,
    /// a run-now hook that only queues the real triggers (one per token); they get their own event copies and
    /// source extras when queued. Still an enters-caused trigger for blanking, but the dispatcher runs it once.
    /// A bit per `Event`; implies `enter_trigger`.
    pub enter_queues: u128,
    /// the events whose QUEUED hook is a triggered ability that the entering did not cause (a Saga's chapter I, which
    /// triggers on the lore counter, CR 714.2b; Hero of Iroas' heroic, which a cast causes): the dispatcher neither
    /// blanks nor copies it for the enters, while Cloud, Delney and Roaming Throne still copy it. Setup (enters tapped,
    /// enters with counters, a name chosen as it enters, a static or state registration, an Aura attaching) is not a
    /// triggered ability and never waits in the queue: its hook runs at once (`at_once`), and a hook that mixes it with
    /// a trigger part runs at once too and loops `engine::hooks::enters_trigger_times` for that part. A bit per
    /// `Event`; never set together with `enter_trigger`. For a leave event: a queued hook that the leave did not
    /// cause (a duration the engine queues, "until this leaves the battlefield").
    pub enter_setup: u128,
    /// the events whose queued hook is a trigger that resolves after the other triggers put on the stack with it, within
    /// its controller's group (Trostani's and Verdant Sun's Avatar's life gain reads toughness once every counter trigger
    /// of the same entering has resolved, CR 603.3b: their controller orders them). A bit per `Event`; see
    /// `engine::stack::is_late` and `late_order`.
    pub late: u128,
    /// the events whose queued hook is a trigger that resolves before the other triggers put on the stack with it, within
    /// its controller's group (Near-Death Experience's and Triskaidekaphile's upkeep wins: their controller puts them on
    /// top of Mana Crypt's damage and The One Ring's burden, CR 603.3b). A bit per `Event`; see `engine::stack::is_first`
    /// and `late_order`. A batch with no such trigger is ordered exactly as before.
    pub first: u128,
    /// the events whose queued hook has a CR 603.4 intervening "if" (When/Whenever/At ..., if ...,). The no-response
    /// path (`stack::triggered_now`) probes only these, before the batch resolves. The stack path probes every hook
    /// whatever this says (ticket T6s). A bit per `Event`; the list is `impls::intervening_if`.
    pub checks_on_trigger: u128,
    /// the events whose queued hook is a triggered ability with a target or a mode choice (CR 601.2c, 603.3c): the stack
    /// path's choose pass asks it for its choice as it goes on the stack (`stack::choose_on`), and the hook reads that
    /// choice as it resolves (`stack::target_window`). A bit per `Event`; the list is `impls::push_choice`.
    pub push_choice: u128,
}

impl CardImpl {
    /// Every slot by name, and whether it is filled. Destructuring the struct makes a new field a compile error here
    /// until it is listed, and the test `every_slot_has_a_class` then needs its class in `SLOT_CLASS`.
    pub fn slot_fill(&self) -> [(&'static str, bool); 110] {
        let CardImpl {
            etb,
            enter_copy,
            leaves,
            dies,
            self_dies,
            self_exiled,
            upkeep,
            end_step,
            main1,
            main2,
            draw,
            landfall,
            cast,
            attack,
            attack_counts,
            combat_damage,
            damage_opp,
            options,
            alt_cost,
            cost,
            can_cast,
            cast_counter,
            attack_tax,
            attack_cap,
            grant_kw,
            prevent_damage,
            no_lifegain,
            enters_tapped,
            player_hexproof,
            player_shroud,
            lose_life,
            gain_life,
            sba,
            min_cost,
            mana_lock,
            no_creature_mana,
            no_artifact_mana,
            nonland_mana_bonus,
            treasure_bonus,
            land_mana,
            land_colorless,
            extra_mana,
            mana_tapped,
            steal_draw,
            trigger_copies,
            search_limit,
            uncounterable,
            no_graveyard,
            resolve,
            gy_options,
            hand_options,
            extra_lands,
            lands_from_gy,
            lands_from_top,
            blocks,
            sacrifice,
            land_play,
            token_created,
            discard,
            discard_batch,
            land_gy,
            hand_defend,
            land_defend,
            land_options,
            land_upkeep,
            gy_dies,
            gy_landfall,
            gy_upkeep,
            hand_cast,
            hand_opp_cast,
            hand_blocks,
            hand_attack,
            ninjutsu,
            defend,
            skip_draw,
            creature_to_gy,
            copycast,
            combat_start,
            each_combat,
            cards_to_gy,
            monarch,
            exiled_from_bf,
            loyalty_extra,
            self_cast,
            as_enters,
            self_regen,
            on_tap_land,
            on_tap_perm,
            dyn_mana_land,
            dyn_mana_perm,
            land_etb,
            land_enters,
            land_cols,
            crew,
            tokens_enter,
            rebound,
            self_pt,
            prio,
            spell_imp,
            pval,
            gy_hate,
            blood_moon,
            all_artifacts,
            proliferate_extra,
            saga,
            self_cost,
            cast_x,
            auto_x,
            aura,
            walker,
            at_once: _,
            first_gain_only: _,
            enter_trigger: _,
            enter_queues: _,
            enter_setup: _,
            late: _,
            first: _,
            checks_on_trigger: _,
            push_choice: _,
        } = self;
        [
            ("etb", etb.is_some()),
            ("enter_copy", enter_copy.is_some()),
            ("leaves", leaves.is_some()),
            ("dies", dies.is_some()),
            ("self_dies", self_dies.is_some()),
            ("self_exiled", self_exiled.is_some()),
            ("upkeep", upkeep.is_some()),
            ("end_step", end_step.is_some()),
            ("main1", main1.is_some()),
            ("main2", main2.is_some()),
            ("draw", draw.is_some()),
            ("landfall", landfall.is_some()),
            ("cast", cast.is_some()),
            ("attack", attack.is_some()),
            ("attack_counts", attack_counts.is_some()),
            ("combat_damage", combat_damage.is_some()),
            ("damage_opp", damage_opp.is_some()),
            ("options", options.is_some()),
            ("alt_cost", alt_cost.is_some()),
            ("cost", cost.is_some()),
            ("can_cast", can_cast.is_some()),
            ("cast_counter", cast_counter.is_some()),
            ("attack_tax", attack_tax.is_some()),
            ("attack_cap", attack_cap.is_some()),
            ("grant_kw", grant_kw.is_some()),
            ("prevent_damage", prevent_damage.is_some()),
            ("no_lifegain", no_lifegain.is_some()),
            ("enters_tapped", enters_tapped.is_some()),
            ("player_hexproof", player_hexproof.is_some()),
            ("player_shroud", player_shroud.is_some()),
            ("lose_life", lose_life.is_some()),
            ("gain_life", gain_life.is_some()),
            ("sba", sba.is_some()),
            ("min_cost", min_cost.is_some()),
            ("mana_lock", mana_lock.is_some()),
            ("no_creature_mana", no_creature_mana.is_some()),
            ("no_artifact_mana", no_artifact_mana.is_some()),
            ("nonland_mana_bonus", nonland_mana_bonus.is_some()),
            ("treasure_bonus", treasure_bonus.is_some()),
            ("land_mana", land_mana.is_some()),
            ("land_colorless", land_colorless.is_some()),
            ("extra_mana", extra_mana.is_some()),
            ("mana_tapped", mana_tapped.is_some()),
            ("steal_draw", steal_draw.is_some()),
            ("trigger_copies", trigger_copies.is_some()),
            ("search_limit", search_limit.is_some()),
            ("uncounterable", uncounterable.is_some()),
            ("no_graveyard", no_graveyard.is_some()),
            ("resolve", resolve.is_some()),
            ("gy_options", gy_options.is_some()),
            ("hand_options", hand_options.is_some()),
            ("extra_lands", extra_lands.is_some()),
            ("lands_from_gy", lands_from_gy.is_some()),
            ("lands_from_top", lands_from_top.is_some()),
            ("blocks", blocks.is_some()),
            ("sacrifice", sacrifice.is_some()),
            ("land_play", land_play.is_some()),
            ("token_created", token_created.is_some()),
            ("discard", discard.is_some()),
            ("discard_batch", discard_batch.is_some()),
            ("land_gy", land_gy.is_some()),
            ("hand_defend", hand_defend.is_some()),
            ("land_defend", land_defend.is_some()),
            ("land_options", land_options.is_some()),
            ("land_upkeep", land_upkeep.is_some()),
            ("gy_dies", gy_dies.is_some()),
            ("gy_landfall", gy_landfall.is_some()),
            ("gy_upkeep", gy_upkeep.is_some()),
            ("hand_cast", hand_cast.is_some()),
            ("hand_opp_cast", hand_opp_cast.is_some()),
            ("hand_blocks", hand_blocks.is_some()),
            ("hand_attack", hand_attack.is_some()),
            ("ninjutsu", ninjutsu.is_some()),
            ("defend", defend.is_some()),
            ("skip_draw", skip_draw.is_some()),
            ("creature_to_gy", creature_to_gy.is_some()),
            ("copycast", copycast.is_some()),
            ("combat_start", combat_start.is_some()),
            ("each_combat", each_combat.is_some()),
            ("cards_to_gy", cards_to_gy.is_some()),
            ("monarch", monarch.is_some()),
            ("exiled_from_bf", exiled_from_bf.is_some()),
            ("loyalty_extra", loyalty_extra.is_some()),
            ("self_cast", self_cast.is_some()),
            ("as_enters", as_enters.is_some()),
            ("self_regen", self_regen.is_some()),
            ("on_tap_land", on_tap_land.is_some()),
            ("on_tap_perm", on_tap_perm.is_some()),
            ("dyn_mana_land", dyn_mana_land.is_some()),
            ("dyn_mana_perm", dyn_mana_perm.is_some()),
            ("land_etb", land_etb.is_some()),
            ("land_enters", land_enters.is_some()),
            ("land_cols", land_cols.is_some()),
            ("crew", crew.is_some()),
            ("tokens_enter", tokens_enter.is_some()),
            ("rebound", rebound.is_some()),
            ("self_pt", self_pt.is_some()),
            ("prio", prio.is_some()),
            ("spell_imp", spell_imp.is_some()),
            ("pval", pval.is_some()),
            ("gy_hate", gy_hate.is_some()),
            ("blood_moon", blood_moon.is_some()),
            ("all_artifacts", all_artifacts.is_some()),
            ("proliferate_extra", proliferate_extra.is_some()),
            ("saga", saga.is_some()),
            ("self_cost", self_cost.is_some()),
            ("cast_x", cast_x.is_some()),
            ("auto_x", auto_x.is_some()),
            ("aura", aura.is_some()),
            ("walker", walker.is_some()),
        ]
    }

    /// the names of the filled slots, in field order
    pub fn slots(&self) -> Vec<&'static str> {
        self.slot_fill().into_iter().filter(|&(_, f)| f).map(|(n, _)| n).collect()
    }

    /// the filled slots of one class
    pub fn slots_of(&self, class: SlotClass) -> Vec<&'static str> {
        self.slots().into_iter().filter(|n| slot_class(n) == Some(class)).collect()
    }

    /// Mark a triggered-event hook as running at once (not through the stack).
    pub fn at_once(mut self, e: Event) -> CardImpl {
        self.at_once |= 1u128 << (e as u32);
        self
    }

    pub fn runs_at_once(&self, e: Event) -> bool {
        self.at_once >> (e as u32) & 1 == 1
    }

    /// Mark the hook for e as wholly an enters-caused triggered ability (see `enter_trigger`).
    pub fn enter_trigger(mut self, e: Event) -> CardImpl {
        self.enter_trigger |= 1u128 << (e as u32);
        self
    }

    pub fn is_enter_trigger(&self, e: Event) -> bool {
        self.enter_trigger >> (e as u32) & 1 == 1
    }

    /// Mark a run-now hook that queues the real enters triggers (see `enter_queues`).
    pub fn enter_queues(mut self, e: Event) -> CardImpl {
        self.enter_queues |= 1u128 << (e as u32);
        self.enter_trigger(e)
    }

    pub fn is_enter_queues(&self, e: Event) -> bool {
        self.enter_queues >> (e as u32) & 1 == 1
    }

    /// Mark the queued hook for e as one that resolves late (see `late`).
    pub fn late(mut self, e: Event) -> CardImpl {
        self.late |= 1u128 << (e as u32);
        self
    }

    pub fn is_late(&self, e: Event) -> bool {
        self.late >> (e as u32) & 1 == 1
    }

    /// Mark the queued hook for e as one that resolves first among its controller's triggers of the batch (see `first`).
    pub fn first(mut self, e: Event) -> CardImpl {
        self.first |= 1u128 << (e as u32);
        self
    }

    pub fn is_first(&self, e: Event) -> bool {
        self.first >> (e as u32) & 1 == 1
    }

    /// Mark the queued hook for e as one whose ability has an intervening "if" (see `checks_on_trigger`).
    pub fn checks_on_trigger(mut self, e: Event) -> CardImpl {
        self.checks_on_trigger |= 1u128 << (e as u32);
        self
    }

    pub fn is_checked_on_trigger(&self, e: Event) -> bool {
        self.checks_on_trigger >> (e as u32) & 1 == 1
    }

    /// Mark the queued hook for e as one that chooses targets or modes as it goes on the stack (see `push_choice`).
    pub fn push_choice(mut self, e: Event) -> CardImpl {
        self.push_choice |= 1u128 << (e as u32);
        self
    }

    pub fn chooses_on_push(&self, e: Event) -> bool {
        self.push_choice >> (e as u32) & 1 == 1
    }

    /// Mark the hook for e as not an enters-caused trigger, or mixed (see `enter_setup`).
    pub fn enter_setup(mut self, e: Event) -> CardImpl {
        self.enter_setup |= 1u128 << (e as u32);
        self
    }

    pub fn is_enter_setup(&self, e: Event) -> bool {
        self.enter_setup >> (e as u32) & 1 == 1
    }

    /// Python's `CI.live(name)` (`name in HOOKS`): the card handles an event, rather than only having a table entry
    /// (PVAL, SPELL_PRIO, DYN_MANA, LAND_ETB ...). A live card's permanents go in `g.hooks`.
    pub fn live(&self) -> bool {
        EVENTS.iter().any(|&(e, _)| self.handles(e)) || self.hand_opp_cast.is_some() || self.hand_blocks.is_some()
    }

    /// Does the card handle `e`? (only for the events with a slot so far)
    pub fn handles(&self, e: Event) -> bool {
        match e {
            Event::Etb => self.etb.is_some(),
            Event::Leaves => self.leaves.is_some(),
            Event::Dies => self.dies.is_some(),
            Event::SelfDies => self.self_dies.is_some(),
            Event::SelfExiled => self.self_exiled.is_some(),
            Event::Upkeep => self.upkeep.is_some(),
            Event::EndStep => self.end_step.is_some(),
            Event::Main1 => self.main1.is_some(),
            Event::Main2 => self.main2.is_some(),
            Event::Draw => self.draw.is_some(),
            Event::Landfall => self.landfall.is_some(),
            Event::Cast => self.cast.is_some(),
            Event::Attack => self.attack.is_some(),
            Event::CombatDamage => self.combat_damage.is_some(),
            Event::DamageOpp => self.damage_opp.is_some(),
            Event::Options => self.options.is_some(),
            Event::Cost => self.cost.is_some(),
            Event::CanCast => self.can_cast.is_some(),
            Event::CastCounter => self.cast_counter.is_some(),
            Event::AttackTax => self.attack_tax.is_some(),
            Event::AttackCap => self.attack_cap.is_some(),
            Event::GrantKw => self.grant_kw.is_some(),
            Event::PreventDamage => self.prevent_damage.is_some(),
            Event::NoLifegain => self.no_lifegain.is_some(),
            Event::EntersTapped => self.enters_tapped.is_some(),
            Event::PlayerHexproof => self.player_hexproof.is_some(),
            Event::PlayerShroud => self.player_shroud.is_some(),
            Event::LoseLife => self.lose_life.is_some(),
            Event::GainLife => self.gain_life.is_some(),
            Event::Sba => self.sba.is_some(),
            Event::MinCost => self.min_cost.is_some(),
            Event::ManaLock => self.mana_lock.is_some(),
            Event::NoCreatureMana => self.no_creature_mana.is_some(),
            Event::NoArtifactMana => self.no_artifact_mana.is_some(),
            Event::NonlandManaBonus => self.nonland_mana_bonus.is_some(),
            Event::TreasureBonus => self.treasure_bonus.is_some(),
            Event::LandMana => self.land_mana.is_some(),
            Event::LandColorless => self.land_colorless.is_some(),
            Event::ExtraMana => self.extra_mana.is_some(),
            Event::ManaTapped => self.mana_tapped.is_some(),
            Event::StealDraw => self.steal_draw.is_some(),
            Event::TriggerCopies => self.trigger_copies.is_some(),
            Event::SearchLimit => self.search_limit.is_some(),
            Event::Uncounterable => self.uncounterable.is_some(),
            Event::NoGraveyard => self.no_graveyard.is_some(),
            Event::Resolve => self.resolve.is_some(),
            Event::GyOptions => self.gy_options.is_some(),
            Event::HandOptions => self.hand_options.is_some(),
            Event::ExtraLands => self.extra_lands.is_some(),
            Event::LandsFromGy => self.lands_from_gy.is_some(),
            Event::LandsFromTop => self.lands_from_top.is_some(),
            Event::Blocks => self.blocks.is_some(),
            Event::Sacrifice => self.sacrifice.is_some(),
            Event::LandPlay => self.land_play.is_some(),
            Event::TokenCreated => self.token_created.is_some(),
            Event::Discard => self.discard.is_some(),
            Event::DiscardBatch => self.discard_batch.is_some(),
            Event::LandGy => self.land_gy.is_some(),
            Event::HandDefend => self.hand_defend.is_some(),
            Event::LandDefend => self.land_defend.is_some(),
            Event::LandEnters => self.land_enters.is_some(),
            Event::LandEtb => self.land_etb.is_some(),
            Event::LandOptions => self.land_options.is_some(),
            Event::LandUpkeep => self.land_upkeep.is_some(),
            Event::GyDies => self.gy_dies.is_some(),
            Event::GyLandfall => self.gy_landfall.is_some(),
            Event::GyUpkeep => self.gy_upkeep.is_some(),
            Event::HandCast => self.hand_cast.is_some(),
            Event::HandAttack => self.hand_attack.is_some(),
            Event::Ninjutsu => self.ninjutsu.is_some(),
            Event::Defend => self.defend.is_some(),
            Event::SkipDraw => self.skip_draw.is_some(),
            Event::Rebound => self.rebound.is_some(),
            Event::GyHate => self.gy_hate.is_some(),
            Event::BloodMoon => self.blood_moon.is_some(),
            Event::AllArtifacts => self.all_artifacts.is_some(),
            Event::LoyaltyExtra => self.loyalty_extra.is_some(),
            Event::ProliferateExtra => self.proliferate_extra.is_some(),
            Event::CreatureToGy => self.creature_to_gy.is_some(),
            Event::Copycast => self.copycast.is_some(),
            Event::Crew => self.crew.is_some(),
            Event::CombatStart => self.combat_start.is_some(),
            Event::EachCombat => self.each_combat.is_some(),
            Event::CardsToGy => self.cards_to_gy.is_some(),
            Event::Monarch => self.monarch.is_some(),
            Event::ExiledFromBf => self.exiled_from_bf.is_some(),
            Event::TokensEnter => self.tokens_enter.is_some(),
            _ => false,
        }
    }
}

/// Every card's code, by card id.
#[derive(Debug, Default)]
pub struct Registry {
    by_card: Vec<Option<CardImpl>>,
    /// common.TOKEN_PT: bonuses for tokens with data, summed (modules push theirs in `register`)
    pub token_pt: Vec<PtFn>,
    /// common.CREATURE_PT: bonuses for any creature while `g.selfpt` is on, summed
    pub creature_pt: Vec<PtFn>,
}

impl Registry {
    pub fn new(db: &CardDb) -> Registry {
        Registry { by_card: vec![None; db.len()], ..Registry::default() }
    }

    /// Register a card's code by name (Python's `@on(name, ...)`). A name not in the card database is an error, so
    /// a typo can't silently leave a card unimplemented.
    pub fn on(&mut self, db: &CardDb, name: &str, imp: CardImpl) -> Result<(), String> {
        let id = db.id(name).ok_or_else(|| format!("card code for {name:?}, which isn't in the card database"))?;
        let slot = &mut self.by_card[id.index()];
        if slot.is_some() {
            return Err(format!("{name}: card code registered twice"));
        }
        *slot = Some(imp);
        Ok(())
    }

    /// A card's code to fill in, by name: Python modules add events to the same card (`@on` in t1.py and
    /// partials.py), so modules set the slots they implement. A name not in the card database is an error.
    pub fn card(&mut self, db: &CardDb, name: &str) -> Result<&mut CardImpl, String> {
        let id = db.id(name).ok_or_else(|| format!("card code for {name:?}, which isn't in the card database"))?;
        Ok(self.by_card[id.index()].get_or_insert_with(CardImpl::default))
    }

    /// how many cards have code
    pub fn len(&self) -> usize {
        self.by_card.iter().filter(|x| x.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, c: CardId) -> Option<&CardImpl> {
        self.by_card.get(c.index())?.as_ref()
    }
}

// ------------------------------------------------------------------ triggers
/// A triggered ability's event and arguments, as data.
#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    Etb {
        p: PlayerId,
        m: PermId,
    },
    Leaves {
        m: PermId,
    },
    Dies {
        m: PermId,
        cause: Sym,
    },
    Player {
        p: PlayerId,
    },
    Cast {
        caster: PlayerId,
        c: CardId,
    },
    Life {
        p: PlayerId,
        n: i32,
        /// a gain that is p's first this turn
        first: bool,
    },
    Sacrifice {
        p: PlayerId,
        what: Sacrificed,
    },
    /// cards_to_gy: these cards of p's are going to the graveyard (discard_batch: p discarded these cards at once)
    Cards {
        p: PlayerId,
        cards: Vec<CardId>,
    },
    /// tokens_enter: these tokens entered under p's control
    Tokens {
        p: PlayerId,
        toks: Vec<PermId>,
    },
    /// discard: p discarded c, in discard event `ev` (`Game::discard_events`; 0: a discard outside `discard_cards`)
    Discard {
        p: PlayerId,
        c: CardId,
        ev: u32,
    },
    /// draw: p drew a card, their `ord`th of the turn, counted as it was drawn (`Game::draw_ord` inside the hook;
    /// 0: none stamped, so no second card; only `Call::Player` readers see the live `draw_n`)
    Draw {
        p: PlayerId,
        ord: u32,
    },
    /// token_created: p made n Treasure / Food / Clue tokens of these kinds
    ArtifactTokens {
        p: PlayerId,
        kinds: Vec<Sym>,
        n: i32,
    },
    Attack {
        p: PlayerId,
        atk: Vec<PermId>,
        d: PlayerId,
    },
    CombatDamage {
        p: PlayerId,
        a: PermId,
        d: PlayerId,
        dmg: i32,
    },
    DamageOpp(Damage),
    /// copycast: p cast a copy whose effect is the card code's number `effect`
    Copycast {
        p: PlayerId,
        effect: u8,
    },
}

/// What was sacrificed (Python passes a permanent, or 'Treasure' / 'Food' / 'Clue', or a land's card).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sacrificed {
    Perm(PermId),
    Token(Sym),
    Card(CardId),
}

/// A triggered ability waiting to go on the stack (Python's `Trigger`).
#[derive(Debug, Clone, PartialEq)]
pub struct Trigger {
    pub controller: PlayerId,
    /// its source permanent (None: a land's or the engine's own)
    pub src: Option<PermId>,
    pub act: TrigAct,
    pub name: Option<Sym>,
    /// it triggers for sure (the engine's and the ability language's), so no probe is needed
    pub known: bool,
    pub imp: Option<f64>,
    /// an enters trigger of a permanent that was cast
    pub cast_etb: bool,
    /// and what was spent on that spell, with whether any of it was coloured
    pub cast_spent: (u32, bool),
    /// one of the additional times an event made this ability trigger (a Panharmonicon-style copy, or a clone that
    /// `stack::queue_triggers` made for Cloud, Delney or Roaming Throne), not the first. The effects add up (CR 603.2d),
    /// so `queue_triggers` makes its own additional triggers only for the ones that are not repeats. Not a copy on the
    /// stack (`stack::copy_trigger`).
    pub repeat: bool,
    /// the abilities of a multi-ability hook that this trigger stands for (bit i = ability i, `stack::trigger_ability_window`);
    /// 0 = the whole hook, as every hook is
    pub abs: u8,
    /// what its controller chose as it went on the stack: its modes and targets (CR 601.2c, 603.3c). Made by the choose
    /// pass (`stack::choose_on`) and read by the hook's `stack::target_window` as it resolves; a copy of the trigger keeps
    /// it (CR 707.10). None: nothing was chosen at push (a hook that does not choose on push, or the no-response path's
    /// first trigger, which chooses at its own slot).
    pub choice: Option<Box<crate::engine::choice::TrigChoice>>,
    /// triggered too deep in a chain of triggers to nest further: it waits for the outermost loop, so the chain unwinds
    /// and state-based actions are checked
    pub deferred: bool,
}

impl Trigger {
    /// a trigger that waits for a hook, an ability or the engine's enter effects to resolve: not known for sure, no
    /// name, not a repeat
    pub fn new(controller: PlayerId, src: Option<PermId>, act: TrigAct) -> Trigger {
        Trigger {
            controller,
            src,
            act,
            name: None,
            known: false,
            imp: None,
            cast_etb: false,
            cast_spent: (0, false),
            repeat: false,
            abs: 0,
            choice: None,
            deferred: false,
        }
    }
}

/// What a trigger does when it resolves.
#[derive(Debug, Clone, PartialEq)]
pub enum TrigAct {
    /// Grist's reflexive "when you do" after its -2 sacrifices a creature (CR 603.12).
    Grist { p: PlayerId, src: PermId },
    /// Granted combat-damage abilities and emblems, queued before state-based actions.
    CombatCards { p: PlayerId, a: PermId, d: PlayerId, dmg: i32 },
    /// The dies draw granted to a token by Jaxis, independent of its creator.
    JaxisDraw { p: PlayerId },

    /// A dies-exile ability granted to a spell by Rivaz.
    RivazExile { m: PermId },
    /// a warped permanent's delayed exile (`generic_paths::warp_exile`), put on the stack with the other
    /// beginning-of-end-step triggers
    WarpExile { caster: PlayerId, m: PermId },
    /// a card's hook for this event (found again in the registry by its source's card)
    Hook { event: Event, call: Call },
    /// the engine's tag-driven enter effects (Python's `etb_once`)
    EtbOnce { p: PlayerId, m: PermId },
    /// a compiled triggered ability: ability `idx` of `card` on permanent `src`, with what triggered it
    Dsl { p: PlayerId, src: PermId, card: CardId, idx: u16, ctx: Box<crate::dsl::DslCtx> },
    /// Wildwood Scourge `y`: +1/+1 counters were put on another non-Hydra creature `m` of its controller's
    /// (`repl::scourge_grows`; resolved by `trostani_counters::scourge_resolve`)
    Scourge { y: PermId, m: PermId },
    /// card `c`, which `p` discarded into exile (madness): "when you do, cast it for its madness cost or put it into
    /// your graveyard". A trigger with no source permanent (`impls::madness::resolve`), marked late (`stack::is_late`).
    Madness { p: PlayerId, c: CardId },
    /// card `c` (a Kozilek, Butcher of Truth or an Ulamog, the Infinite Gyre) was put into `owner`'s graveyard: "its owner
    /// shuffles their graveyard into their library". A trigger with no source permanent, controlled by `owner` (the
    /// ability is the card's, in the graveyard: a thief who controlled it on the battlefield does not control it, CR
    /// 603.3a); `zones::gy_arrival` queues it, `eldrazi_core::gy_shuffle` resolves it.
    GyShuffle { owner: PlayerId, c: CardId },
    /// "when you cast this spell, counter target spell" (Hope-Ender Coatl, card `c`, cast by `p` meaning to counter the
    /// stack item `aim`): an ability of its own, so countering the creature spell doesn't stop it. No source permanent
    CastCounter { p: PlayerId, c: CardId, aim: u32 },
}

// ------------------------------------------------------------------ AI options
/// A play the AI may make: Python's `(utility, label, fn)`. The look-ahead finds the same option again in a copy of
/// the game by its label (and which occurrence of that label it is), so the action is data, re-created in each copy.
#[derive(Debug, Clone)]
pub struct Opt {
    pub utility: f64,
    pub label: String,
    /// None: "stop" (hold the mana, or move on)
    pub act: Option<Action>,
}

/// What an option does. Engine verbs are variants; card abilities name their card's function and arguments.
#[derive(Debug, Clone)]
pub enum Action {
    /// brain.do_cast: zone None (hand or command zone), 'gy' (flashback), 'yawg' (Yawgmoth's Will)
    Cast {
        card: CardId,
        zone: Option<Sym>,
    },
    /// brain.cast_removal: at one of `targets` (sampled by value as it's cast), kicked for `kick` more
    Removal {
        card: CardId,
        targets: Vec<PermId>,
        kick: u32,
        kind: Option<Sym>,
    },
    /// a board wipe (victim: the player a one-player wipe hits)
    Wipe {
        card: CardId,
        victim: Option<PlayerId>,
    },
    /// burn at player q's face (kick: the kicker paid)
    Face {
        card: CardId,
        q: PlayerId,
        kick: u32,
    },
    /// Crackle with Power for X
    Crackle {
        card: CardId,
        x: u32,
    },
    /// crack a Clue
    Clue,
    /// a deck plan's play (its function and an argument: a card or permanent id, or 0). From the hand or graveyard it
    /// casts the card: a play that doesn't is an `Action::Use`
    Plan {
        f: PlanFn,
        arg: i64,
    },
    /// a play with a card in hand or graveyard that doesn't cast it: one of its abilities, a special action, or the
    /// land face of a modal card. `how` is what decides which locks and what timing apply to it
    Use {
        how: CardUse,
        f: PlanFn,
        arg: i64,
    },
    Ability {
        src: PermId,
        f: AbilityFn,
        arg: i64,
    },
    /// a compiled activated ability (dsl::activate)
    Dsl {
        src: PermId,
        idx: u16,
    },
    /// a compiled loyalty ability (dsl::use_loyalty)
    Loyalty {
        src: PermId,
        idx: u16,
    },
    /// equip src to target for {n} (dsl::equip)
    Equip {
        src: PermId,
        target: PermId,
        n: u32,
    },
}

/// What a play with a card is when it doesn't cast it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardUse {
    /// an activated ability (cycling, channel, {cost}, discard or exile this card ...): any time you have priority.
    /// Pithing Needle stops it; nothing that stops casting does
    Ability,
    /// an activated ability only as a sorcery (transmute, unearth, encore)
    SorceryAbility,
    /// foretell: a special action, any time you have priority in your own turn
    Foretell,
    /// plot: a special action, as a sorcery
    Plot,
    /// suspend: a special action, only when you could begin to cast the card (CR 702.62a)
    Suspend,
    /// the card played as a land (the back face of a modal double-faced card): as a sorcery
    Land,
}

impl CardUse {
    /// an activated ability, which Pithing Needle can stop (a special action and a land drop are not)
    pub fn activated(self) -> bool {
        matches!(self, CardUse::Ability | CardUse::SorceryAbility)
    }

    /// does it take permission to cast the card
    pub fn needs_cast(self) -> bool {
        self == CardUse::Suspend
    }
}

impl Opt {
    /// an option that uses a card without casting it
    pub fn uses(utility: f64, label: String, how: CardUse, f: PlanFn, arg: i64) -> Opt {
        Opt { utility, label, act: Some(Action::Use { how, f, arg }) }
    }
}

/// A card ability chosen from `options`: returns whether it did anything (Python's `fn()` returning a truth value).
pub type AbilityFn = fn(&mut Game, PermId, PlayerId, i64) -> Res<bool>;
/// A deck plan's play (Python's closures in the AI's option lists): returns whether it did anything.
pub type PlanFn = fn(&mut Game, PlayerId, i64) -> Res<bool>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::tests::db;

    #[test]
    fn every_slot_has_a_class() {
        // slot_fill destructures CardImpl, so a new field must be listed there; it must then be classed here
        let names: Vec<&str> = CardImpl::default().slot_fill().iter().map(|&(n, _)| n).collect();
        let classed: Vec<&str> = SLOT_CLASS.iter().map(|&(n, _)| n).collect();
        assert_eq!(names, classed, "slot_fill and SLOT_CLASS must list the same slots, in field order");
        let mut uniq = names.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), names.len(), "a slot is listed twice");
        assert!(CardImpl::default().slots().is_empty());
        let imp = CardImpl { prio: Some(|_, _, _| 1), cost: Some(|_, _, _, _| 0), ..CardImpl::default() };
        assert_eq!(imp.slots(), ["cost", "prio"]);
        assert_eq!(imp.slots_of(SlotClass::Rule), ["cost"]);
        assert_eq!(imp.slots_of(SlotClass::Ai), ["prio"]);
    }

    #[test]
    fn every_event_in_the_export_is_known() {
        for c in db().iter() {
            for e in c.python_hooks.iter() {
                assert!(Event::from_name(e).is_some(), "{}: event {e:?}", c.name);
            }
        }
        assert_eq!(Event::from_name("end_step"), Some(Event::EndStep));
        assert!(Event::EndStep.is_trigger() && !Event::Cost.is_trigger());
        assert_eq!(Event::Main1.name(), "main1");
    }

    fn noop(_: &mut Game, _: Src, _: PlayerId) -> Res {
        Ok(())
    }

    #[test]
    fn the_registry_finds_card_code_by_card() {
        let db = db();
        let mut r = Registry::new(&db);
        r.on(&db, "Conjurer's Closet", CardImpl { end_step: Some(noop), ..Default::default() }).unwrap();
        let closet = db.id("Conjurer's Closet").unwrap();
        assert!(r.get(closet).unwrap().handles(Event::EndStep));
        assert!(!r.get(closet).unwrap().handles(Event::Etb));
        assert!(r.get(db.id("Sol Ring").unwrap()).is_none());
        assert!(r.on(&db, "Conjurers Closet", CardImpl::default()).is_err(), "a misspelt name");
        assert!(r.on(&db, "Conjurer's Closet", CardImpl::default()).is_err(), "registered twice");
    }
}
