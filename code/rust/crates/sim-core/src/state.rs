//! The game state: `Game`, `Player`, `Perm` (every permanent and token, land or not), and the stack.
//!
//! Layout rules (documents/archive/rust-design.md):
//! - Everything is plain data. Objects refer to each other by id (`ids.rs`), never by reference, so
//!   `Game: Clone` copies a whole game, which is what the look-ahead does at every playout.
//! - Permanents and lands live in arenas on the `Game` (`perms`, `lands`), never removed or reused; a player's
//!   battlefield is the ordered list of ids it controls (`Player::perms`, `Player::lands`), in entry order as Python
//!   keeps it.
//! - Python's attributes set on the fly (`getattr(g, 'x', default)`) are declared fields here, with the same
//!   default. They are added as the code using them is ported; the runtime inventory in
//! documents/archive/rust-design.md
//!   lists them all.
//! - Tables Python keys by `id(permanent)` (end-of-turn pumps, granted keywords) become fields of the permanent.
//! - Card-specific state on a permanent (Python's `m.data` dict) is `PermData`: a short list of typed keys.

use crate::cards::{CardDb, Colors, Types};
use crate::control::{Humans, Link};
use crate::ids::{CardId, PermId, PlayerId};
use crate::rng::Rng;
use crate::settings::Settings;
use crate::sym::Sym;
use indexmap::{IndexMap, IndexSet};
use std::sync::Arc;

/// The most seats a game can have (cmd_dmg and similar per-seat tables are arrays this long).
pub const MAX_SEATS: usize = 4;

// ------------------------------------------------------------------ per-card state
/// The keys of Python's `m.data` / `land.data` dicts, as found by the runtime inventory. New ones are added as card
/// code is ported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataKey {
    /// [turn stamp, controllers of Spiders that dealt this creature damage].
    SpiderDamage,
    /// the cards a permanent exiled and an ability of it looks for (`common::exile_with`): a `Val::List` of entries
    ExiledWith,
    Abducted,
    Act,
    Age,
    Alliance,
    Anim,
    Artifact,
    Attacks,
    Bestow,
    /// cast for its blitz cost (Jaxis, the Troublemaker)
    Blitz,
    Bound,
    Burden,
    Charge,
    /// fate counters (Oblivion Stone)
    Fate,
    Construct,
    Copy,
    /// Spark Double entered as a copy (its own enter hook doesn't copy again)
    Copied,
    Counters,
    Crewed,
    Ctype,
    /// --- Tiers 4/5 (winota): what a permanent chose as it entered (Windcrag Siege: "mardu" or "jeskai"; Greymond,
    /// Avacyn's Stalwart: the two abilities it grants), a `Val::Str` or a `Val::List` of them
    Mode,
    /// (Dovin's controller, their turn count): damage to and from it is prevented until their next turn
    Dovin,
    /// a land made a creature by Druid Class's level 3
    DruidClass,
    /// echo was dealt with: Mogg War Marshal and Urza's Blueprints, `Val::Str("done")`; Thran Weaponry, `Val::Player` of the
    /// controller it was last handled for (`impls/kr_weaponry.rs`)
    Echo,
    /// Thran Weaponry: the activations that resolved while it stayed tapped and are still in force, a `Val::List` with one
    /// `Val::List` of `Val::Perm` for each (the creatures it covers: +2/+2 each while it stays tapped, `impls/kr_weaponry.rs`)
    Pump,
    /// Thran Weaponry: the Key (`Val::Perm`) the AI's loop held back to untap it at the end of combat and end the pump
    PumpEnd,
    /// t0-zurgo: goaded (a `Val::List` of the goader and the goader's turn count)
    Goaded,
    /// t0-zurgo: a myriad token copy, exiled at end of combat
    MyriadTok,
    /// a token sacrificed at the beginning of the next end step (Lagomos, Hand of Hatred)
    EotSac,
    /// Sakashima the Impostor's ability was activated: return it to its owner's hand at the beginning of the next end step
    ReturnEnd,
    /// a token copy sacrificed at the beginning of the next end step, whoever's turn it is (The Fire Crystal): the value is
    /// `Val::Player(controller)`, the player told to sacrifice it. `turn::end_step` captures the marked permanents as the
    /// step begins, so one made during the step waits for the next end step; it skips a copy that is phased out or under
    /// another player's control
    CopySac,
    /// Sneak Attack: activating player until the next end step, then Bool(true); grants lasting haste.
    SneakAttack,
    /// a permanent cast for its warp cost: the player who cast it (`Val::Player`). Its delayed exile at the beginning of
    /// the next end step is put on the stack by `turn::end_step` with the beginning-of-end-step triggers
    /// (`TrigAct::WarpExile`, `generic_paths::warp_exile`), whatever the permanent can do by then
    WarpExile,
    /// The player a phased-out permanent phased out under (`Val::Player`): it phases in at that player's untap step
    /// wherever it is by then (a Silumgar steal that ended, any change of control while phased out; see
    /// `control::note_phase_holder`). Every site that phases a permanent in or takes it off the battlefield must clear it.
    PhaseInWith,
    /// Ferocity of the Hunt was on the creature as it died: its card returns to the battlefield tapped
    Ferocity,
    /// Kaya's Ghostform was on the creature as it left: its card returns under this player (a `Val::Player`)
    Ghostform,
    /// Rabid Attack: the turn (a `Val::Stamp`) the creature draws a card when it dies
    Rabid,
    /// Dread Slaver damaged the creature (a `Val::Player`, the Slaver's controller)
    Slaver,
    /// Grave Betrayal: the creatures to return at the next end step, as [card, owner] pairs
    Betrayed,
    /// oil counters (Armored Scrapgorger)
    Oil,
    /// Ragavan was cast for its dash cost (returned to hand at the end step)
    Dash,
    Elk,
    Escaped,
    Exerted,
    Exiled,
    /// Whipcorder face down: its printed (power, toughness) (galadriel.enter_face_down)
    Facedown,
    /// Cho-Manno's Blessing: the colour chosen as it entered (on the Aura); a colour waiting for the next such Aura (on its host)
    ChosenColor,
    /// Shardmage's Rescue: the turn it entered (a `Val::Stamp`)
    Entered,
    /// a fetch land put onto the battlefield tapped by Primeval Titan: its {T} cost can not be paid until it untaps
    TitanTapped,
    FableGoblin,
    Final,
    /// --- Tiers 4/5 (chulane-kinnan): a creature card on the battlefield that is not a creature (Enduring Vitality
    /// returned as an enchantment)
    NotCreature,
    /// --- Tiers 4/5 (edgar): Clavileño made it a Demon with "when this creature dies, draw a card and create a tapped
    /// 4/3 Vampire Demon"
    DemonGift,
    /// --- Tiers 4/5 (edgar): bloodline counters (Edgar Markov's Coffin); the city's blessing (Twilight Prophet)
    Bloodline,
    Blessing,
    Flip,
    Flipped,
    /// a Wizard token made by Kuja, Genome Sorcerer: it pings when its controller casts a noncreature spell
    KujaWiz,
    Frozen,
    /// the last spell or ability (`Game::object`) whose targeting set off the Phantasmal Image ability
    ImageSeen,
    /// the last spell or ability whose ward was asked for: the number if it was paid, its negative if it countered
    WardSeen,
    /// the last spell or ability it became the target of (`ward::became_target`)
    AimSeen,
    GarlandHit,
    Held,
    Hidden,
    Hit,
    Hostage,
    /// Venat, Heart of Hydaelyn has transformed into Hydaelyn, the Mothercrystal
    Hydaelyn,
    Imprint,
    /// a land that entered this turn ("in")
    In,
    Indestr,
    /// --- Tiers 1/2 (windgrace): ice counters removed from Dark Depths (it enters with ten)
    IceRemoved,
    /// Palantír of Orthanc's influence counters
    Influence,
    /// (player, their turn count): indestructible until that player's next turn
    IndestrUntil,
    /// a token copy made by Jaxis, the Troublemaker (sacrificed at the end step)
    JaxisCopy,
    Kaldra,
    Kicks,
    Kws,
    Land,
    /// Witch-Blessed Meadow (impls/yoshimaru_cards.rs): a modal double-faced card played as its land face. The permanent
    /// is only a land: not a creature, no creature types, colourless, and its front face's compiled abilities do not
    /// work (set by the card's `land_etb` hook, as it enters). Only that card sets it.
    LandFace,
    /// the place in its list a phased-out land goes back to (`Player::phased_lands`)
    LandSlot,
    Legendary,
    Level,
    Lord,
    /// the walker framework's loyalty activations this round (Python's third item of `loyalty_used`; Oath of Teferi)
    LoyaltyN,
    Lore,
    /// last known information of a permanent that has left the battlefield: Syr Vondam's power as he left and the wipe
    /// he left in, `[Int power, Int batch]` (`impls/vondam_elspeth.rs`; only that card sets it)
    LastKnown,
    /// source trigger extras just before leaving, `[Int extras, Int batch]` (`engine::stack::note_leaving`); a source
    /// that stays while a doubler leaves alone has `[Int extras, Int 0, Int leaver]`: its extras for what that leaving caused
    LkiExtra,
    /// the wipe (`Game::cur_batch`, 0 outside one) a trigger copier left in, `Int` (`engine::stack::note_leaving`; only
    /// Gandalf the White, Teysa Karlov and Drivnod set it)
    LkiCopier,
    /// whether a permanent was legendary or an artifact as it left, `Bool` (Gandalf the White reads it; set on every
    /// permanent that leaves while a Gandalf is on the battlefield or a copier left in the same wipe)
    LkiLegArt,
    /// a Spellgorger Weird token made by Ral and the Implicit Maze (+1/+1 counter per noncreature spell)
    WeirdToken,
    Lure,
    /// practice mode: damage a person dealt to this creature this turn, [Stamp, Int] (Triskelion pinging itself)
    Marked,
    /// practice mode: where a person sends every ping of this Niv-Mizzet this turn, [Stamp, Player]
    Ping,
    /// Knight of the Holy Nimbus: an opponent paid {2}, it can't regenerate this turn
    Noregen,
    Manatok,
    MordDog,
    MustAttack,
    Oring,
    Prepared,
    Prevent,
    Prowess,
    Reflection,
    /// a Monster Role (Monstrous Rage) is on the creature: +1/+1 and trample
    Role,
    /// a hasty token copy made by Rionya, Fire Dancer (exiled at the end step)
    Rionya,
    Ruin,
    Serenity,
    /// Sephiroth, Fabled SOLDIER: [turn stamp, times its drain has resolved that turn]
    SephTimes,
    /// The Soul Stone has been harnessed (its upkeep reanimation is active)
    Harnessed,
    Stolen,
    /// stun counters (the untap step removes one instead of untapping)
    Stun,
    /// creatures weakened until their caster's next turn: [caster, caster's turn count, power lost] (Mouth of the Storm)
    Weaken,
    /// until-your-next-turn P/T changes (Liliana, the Last Hope's +1): flat entries of five, `[caster, the caster's turn
    /// count, the round it was made in, power change, toughness change]`; read by `chars::power` and `chars::toughness` (`lili_last_hope::until_pt`)
    PtUntil,
    /// Emrakul, the Exigent Doom's exile ability: this land has "{T}: Add {C}{C}" until that card is cast from exile
    /// (`[Player(owner), Int(exile object id)]`, `impls/exigent_doom.rs`; read by `engine/mana.rs`)
    ExigentGrant,
    /// Elrond, Lord of Rivendell: how many times his ability has resolved, and on which turn
    Resolved,
    ResolvedAt,
    /// suspected (menace, can't block) until it leaves the battlefield
    Suspect,
    /// Mirage Mirror is a copy of another permanent until end of turn (its own card is in `phys`)
    MirageMirror,
    /// --- scion: Scion of the Ur-Dragon is a copy of a Dragon until end of turn (its own card is in `phys`)
    ScionCopy,
    /// --- card-models-2: time counters of a permanent with vanishing (`t6_copies::vanishing_upkeep`)
    Vanish,
    /// --- card-models-2: Shifting Woodland is a copy of a permanent card until end of turn (its own card is in `phys`)
    WoodlandCopy,
    /// Hall of Echoes is temporarily a creature copy, with its physical land in `phys`.
    HallCopy,
    /// --- card-models-3: the cipher cards encoded on this creature (a list of `Val::Card`; `card_models3::cipher_hit`)
    Cipher,
    /// --- card-models-3: a battle's defense counters (`card_models3::battle_enter`)
    Defense,
    /// --- card-models-3: the player protecting a battle (a Siege: the opponent its controller chose)
    Protector,
    /// --- card-models-3: the "becomes tapped" watchers that last saw this permanent untapped (`card_models3::newly_tapped`)
    TapArmed,
    /// Wall of Junk blocked this combat: it returns to its owner's hand at end of combat
    WallBlocked,
    TapOnReturn,
    Unblockable,
    /// Reconstructed Thopter came back by unearth (exiled at the end step)
    Unearth,
    Unbl,
    Used,
    Voice,
    /// Rest in Peace: the cards that were already in a graveyard as it entered (a `Val::List` of `Val::Card`): its
    /// replacement never reaches them, and its enters trigger (an opponent's Elesh Norn may blank it) exiles them
    Spared,
    Void,
    Voja,
    /// Susurian Voidborn was cast for its warp cost (exiled at the next end step)
    Warp,
    Wishes,
    Witch,
    /// Tier 0 Stella deck cards: Midnight Clock's hour counters (Int), Octavia's base 8/8 mark (Stamp)
    T0Stella,
    /// Calix, Destiny's Hand: this enchantment holds a -3 exile (DataKey::Oring) that returns when it leaves
    CalixLink,
    /// soulbond (Silverblade Paladin): the paired creature (a `Val::Perm`), set on both; valid only while both are on the battlefield under one controller and point at each other
    Soulbond,
    /// t45-prosper: Ob Nixilis, Captive Kingpin's last batch of life losses (a `Val::List`: work, stack pushes, the players)
    ObBatch,
    /// --- Tiers 4/5 (heliod-zur): Archivist of Oghma: library searches by its opponents still to answer
    T45Search,
    /// --- Tiers 4/5 (urza-yawgmoth): Nine-Lives Familiar's revival counters (Int)
    Revival,
    /// --- Tiers 4/5 (urdragon): Dragon's Hoard's gold counters (Int); a commander Hellkite Courser put onto the
    /// battlefield (Str: back to the command zone at the next end step); Rivaz's once-each-turn graveyard cast (Stamp)
    T45Dragon,
    /// Number of dies-exile abilities Rivaz cast triggers granted to this creature (Int).
    RivazExile,
    /// --- Tiers 1/2 (isshin): the player Curse of Opulence enchants (`Val::Player`); Firebender Ascension's quest
    /// counters (`Val::Int`)
    T12Isshin,
    /// --- Tiers 1/2 (lightpaws): Pariah: the damage it has sent to the enchanted creature this turn ([Stamp, Int])
    T12Pariah,
    /// --- Tiers 1/2 (brago-meren): Reality Acid's time counters (Int); Twilight Diviner's once-each-turn trigger (Stamp)
    T12,
    /// --- Tiers 1/2 (brago-meren): the creature entered from a graveyard on this turn (Stamp; Twilight Diviner)
    T12FromGy,
    /// --- garth: the names this Garth One-Eye has chosen (Int: a bit for each of its six names; `garth::chosen`)
    Garth,
    /// practice mode: the artifact cards a person's Emry, Lurker of the Loch let them cast from the graveyard this turn
    /// (a `Val::List`: the turn stamp, then the cards; `human::gaps_c::emry_permits`)
    Emry,
    /// practice mode: the exiled cards a person's Dauthi Voidwalker lets them play this turn (a `Val::List`: the turn
    /// stamp, then the cards; `human::gaps_c::dauthi_permits`)
    Dauthi,
    /// the X a permanent spell was cast with (Int, set as it enters: `Enter::x`); absent when it did not enter from a cast
    CastX,
    /// Kyodai, Soul of Kamigawa: the controller as its enter trigger resolved, then each permanent it made indestructible
    /// (a `Val::List` of `Val::Player` and `Val::Perm`s); read by `impls::kyodai::grants`
    Kyodai,
    /// a permanent made indestructible by a Kyodai (a `Val::List` of `Val::Perm`: each Kyodai that granted it); read in
    /// `chars::has_keyword`, live only while that Kyodai's own `DataKey::Kyodai` list still names the permanent
    KyodaiOn,
    /// the timestamp of the latest Kyodai grant (`Val::Int`): a later loss of all abilities takes it
    KyodaiAt,
    /// its card was put into a graveyard as it left (`zones::die`)
    ReachedGy,
    /// the timestamp an Aura or Equipment was last attached at (`Game::attach`, CR 613.7e)
    AttachedAt,
    /// a token made by a Tombstone Stairwell: the Stairwell (`Val::Perm`). It is destroyed at the next end step and
    /// when that Stairwell leaves the battlefield (`impls/marchesa.rs`); appended last so no discriminant moves
    Tombspawn,
    /// a Skullclamp that already took a doomed Tombspawn this turn (a `Val::Stamp`): once per Skullclamp per turn
    /// (`ai/pool.rs`; only set when a Tombstone Stairwell's token is clamped)
    ClampedDoomed,
    /// a permanent whose exhaust ability was used (`Val::Bool`): once per object, so a new object (a return, a blink, a
    /// copy) can use it again (`impls/self_mill.rs`: Liliana the Repentant); appended last so no discriminant moves
    Exhausted,
    /// a Liliana the Repentant that the AI's rule is sacrificing (`Val::Bool`, set for the duration of the sacrifice so her death
    /// or exile hook counts the exit once; `impls/self_mill.rs`)
    RuleSac,
    /// a permanent that gives a graveyard-cast permission once each turn (Lurrus): the turn (a `Val::Stamp`) it was last
    /// used, stamped as the spell is cast (`engine::gycast`; a countered spell still used it); appended last so no
    /// discriminant moves
    GyOnce,
    /// a finality counter (`Val::Bool`; Noctis, Prince of Lucis): if the permanent would die it is exiled instead, so it
    /// causes no dies trigger. Stays on the object through becoming a copy and through Noctis leaving (`engine::gycast`)
    Finality,
    /// Emet-Selch of the Third Seat: the last loss of life it queued its trigger for (a `Val::List`: work, stack pushes), so
    /// the opponents who lose life in one event queue it once (`engine::life::loss_event_key`; `impls::gy_casters`)
    EmetBatch,
}

/// A value in per-card state.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    None,
    Bool(bool),
    Int(i64),
    Card(CardId),
    Perm(PermId),
    Land(PermId),
    Player(PlayerId),
    Str(Sym),
    Stamp(TurnStamp),
    List(Vec<Val>),
}

impl Val {
    /// Python truthiness, for code written `if m.data.get('x'):`
    pub fn truthy(&self) -> bool {
        match self {
            Val::None => false,
            Val::Bool(b) => *b,
            Val::Int(n) => *n != 0,
            Val::Str(s) => !s.is_empty(),
            Val::List(v) => !v.is_empty(),
            _ => true,
        }
    }

    pub fn int(&self) -> i64 {
        match self {
            Val::Int(n) => *n,
            Val::Bool(b) => *b as i64,
            _ => 0,
        }
    }
}

/// Python's `data` dict on a permanent or land. Usually empty or a key or two, so a short list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PermData(Vec<(DataKey, Val)>);

impl PermData {
    pub fn get(&self, k: DataKey) -> Option<&Val> {
        self.0.iter().find(|x| x.0 == k).map(|x| &x.1)
    }

    pub fn get_mut(&mut self, k: DataKey) -> Option<&mut Val> {
        self.0.iter_mut().find(|x| x.0 == k).map(|x| &mut x.1)
    }

    /// `data.get(k)` as Python tests it
    pub fn truthy(&self, k: DataKey) -> bool {
        self.get(k).is_some_and(Val::truthy)
    }

    pub fn int(&self, k: DataKey) -> i64 {
        self.get(k).map_or(0, Val::int)
    }

    pub fn set(&mut self, k: DataKey, v: Val) {
        match self.get_mut(k) {
            Some(x) => *x = v,
            None => self.0.push((k, v)),
        }
    }

    pub fn remove(&mut self, k: DataKey) -> Option<Val> {
        let i = self.0.iter().position(|x| x.0 == k)?;
        Some(self.0.remove(i).1)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Val> {
        self.0.iter_mut().map(|x| &mut x.1)
    }

    /// set every entry of `other` here (over an entry of the same key)
    pub fn set_all(&mut self, other: PermData) {
        for (k, v) in other.0 {
            self.set(k, v);
        }
    }
}

// ------------------------------------------------------------------ small value types
/// What a player-level "can't cast" lock stops (Silence, Chant, Mandate, Bilbo's Gambit: every spell; Calamity's Wake,
/// Hope of Ghirapur: noncreature spells; Abeyance: instants and sorceries, and abilities that aren't mana abilities).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockKind {
    AllSpells,
    Noncreature,
    InstSorcAbilities,
    /// --- Tiers 1/2 (lightpaws): creature and planeswalker spells (Single Combat)
    CreatureWalker,
}

/// When a cast lock ends: with the turn it was set in, or when the given player's turn count passes the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockEnd {
    Turn(TurnStamp),
    TurnOf(PlayerId, u32),
    /// --- Tiers 1/2 (lightpaws): until the end of the player's next turn, set when their turn count was the number
    /// (Single Combat: the rest of this turn, the others' turns, then that player's next one)
    ThroughNextTurn(PlayerId, u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastLock {
    pub kind: LockKind,
    pub end: LockEnd,
}

/// Python's `turn_stamp(g)`: (round, the active player). Used for "this turn" flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TurnStamp {
    pub round: u32,
    pub active: Option<PlayerId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Step {
    #[default]
    Start,
    Main1,
    Combat,
    Main2,
    End,
}

/// The id of a spell or ability that targets: bookkeeping that tells one from the next (so becoming its target is
/// recorded once), not game state, so it prints as nothing (state snapshots compare `Debug`).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct ObjectId(pub u32);

impl std::fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("_")
    }
}

// ------------------------------------------------------------------ permanents and lands
/// What a copy is "except": the exceptions of a clone, a token copy or Preston's Illusions. Stored on the copy
/// (`Perm::exc`) so that the type queries (`values::subtypes`, `values::ptypes`, `colors_of`, `is_legendary`) see them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CopyExc {
    /// card types it has in addition (Copy Artifact: enchantment; Molten Duplication: artifact)
    pub add_types: Types,
    pub only_types: Option<Types>,
    /// The Food activation added by Shelob, a copiable ability.
    pub food: bool,
    /// a creature type it has in addition (Mockingbird: Bird; Phantasmal Image: Illusion)
    pub add_subtype: Option<Sym>,
    /// it has ONLY this creature type (Preston's Illusions)
    pub only_subtype: Option<Sym>,
    /// further creature types it has in addition, from the earlier copies in a chain (a copy of a Phantasmal Image's
    /// copy that is a Mockingbird: Illusion and Bird): the exceptions of each are copiable values (CR 707.9b)
    pub more_subtypes: [Option<Sym>; 3],
    /// "except it's a Vehicle artifact with crew 3 and it loses all other card types" (Imposter Mech)
    pub vehicle: bool,
    /// it copies the back face of a double-faced permanent (CR 707.2)
    pub back: bool,
    /// it is a token copy of a single-faced object: it cannot transform (CR 701.28c; a token copy of a double-faced
    /// permanent has both faces)
    pub one_face: bool,
    /// it copies a face-down permanent: it has no name
    pub nameless: bool,
    /// its power and toughness are these (Preston: 0/1)
    pub pt: Option<(i32, i32)>,
    /// its colours are these (Preston: white)
    pub colors: Option<Colors>,
    pub fly: bool,
    pub haste: bool,
    /// it is not legendary (Helm of the Host)
    pub not_legendary: bool,
    /// --- card-models-2: it has vanishing N (Flesh Duplicate: 3): it enters with N time counters (`DataKey::Vanish`)
    pub vanishing: u8,
    /// --- urdragon: the copy lasts until end of turn, then the permanent is this card again (Cursed Mirror;
    /// `t0_stella::mirror_revert`, at the start of the next turn)
    pub revert_to: Option<CardId>,
    /// "except its name is ..." (Sakashima the Impostor): it keeps this card's name
    pub name: Option<CardId>,
    /// "it's legendary in addition to its other types" (Sakashima the Impostor)
    pub legendary: bool,
    /// it has "{2}{U}{U}: Return this to its owner's hand at the beginning of the next end step" (Sakashima the Impostor)
    pub returns: bool,
    /// it has "When this creature becomes the target of a spell or ability, sacrifice it" (Phantasmal Image)
    pub shy: bool,
    /// it has "At the beginning of your upkeep, you may exile this enchantment. If you do, return it to the battlefield
    /// under its owner's control" (Estrid's Invocation)
    pub blinks: bool,
}

impl CopyExc {
    /// the creature types the copy has in addition, or the only one it has (`only_subtype`)
    pub fn added_subtypes(&self) -> impl Iterator<Item = Sym> + '_ {
        self.add_subtype.into_iter().chain(self.more_subtypes.into_iter().flatten())
    }

    fn add_subtype_too(&mut self, s: Sym) {
        if self.added_subtypes().any(|t| t == s) {
            return;
        }
        if self.add_subtype.is_none() {
            self.add_subtype = Some(s);
        } else if let Some(slot) = self.more_subtypes.iter_mut().find(|x| x.is_none()) {
            *slot = Some(s);
        }
    }

    /// `self` (what was copied, or an earlier copy effect) with the later effect `new` on top
    pub fn layer(self, new: CopyExc) -> CopyExc {
        let mut out = CopyExc {
            // "loses all other card types": what an earlier copy effect added goes with them
            add_types: if new.vehicle || new.only_types.is_some() {
                new.add_types
            } else {
                self.add_types.union(new.add_types)
            },
            only_types: if new.vehicle { None } else { new.only_types.or(self.only_types) },
            food: self.food || new.food,
            add_subtype: None,
            more_subtypes: [None; 3],
            only_subtype: if new.vehicle { None } else { new.only_subtype.or(self.only_subtype) },
            pt: new.pt.or(self.pt),
            colors: new.colors.or(self.colors),
            fly: self.fly || new.fly,
            haste: self.haste || new.haste,
            not_legendary: (self.not_legendary || new.not_legendary) && !new.legendary,
            vanishing: if self.vanishing > 0 { self.vanishing } else { new.vanishing },
            revert_to: new.revert_to.or(self.revert_to),
            name: new.name.or(self.name),
            legendary: (self.legendary || new.legendary) && !new.not_legendary,
            returns: self.returns || new.returns,
            shy: self.shy || new.shy,
            blinks: self.blinks || new.blinks,
            vehicle: if new.only_types.is_some() { false } else { self.vehicle || new.vehicle },
            back: self.back || new.back,
            one_face: self.one_face || new.one_face,
            nameless: self.nameless || new.nameless,
        };
        // "it has only this creature type" replaces the types added before it
        let kept = if new.only_subtype.is_some() || new.vehicle { None } else { Some(self) };
        for s in kept.iter().flat_map(|e| e.added_subtypes()).chain(new.added_subtypes()) {
            out.add_subtype_too(s);
        }
        out
    }
}

/// An "enters as a copy of" replacement: the card that is copied, and the exceptions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CopyOf {
    pub cd: CardId,
    pub exc: CopyExc,
    /// the permanent copied, when there is one: a token with no card behind it has its copiable values only there
    pub of: Option<PermId>,
}

/// A permanent or a token, land or not (Python's `Perm`, every slot kept, and its `Land`). A land is put in by
/// `Game::add_land` and listed in `Player::lands`; every other permanent in `Player::perms`.
#[derive(Debug, Clone, PartialEq)]
pub struct Perm {
    pub id: PermId,
    /// None for a token
    pub cd: Option<CardId>,
    /// the controller (Python's `owner`)
    pub owner: PlayerId,
    /// the owner (Python's `orig`)
    pub orig: PlayerId,
    pub token: bool,
    /// the card's name, or the token's
    pub name: Sym,
    pub tapped: bool,
    /// summoning sick
    pub sick: bool,
    pub pow: i32,
    pub tgh: i32,
    pub fly: bool,
    /// deathtouch
    pub dt: bool,
    pub vig: bool,
    /// lifelink (Python's `life`)
    pub lifelink: bool,
    /// +1/+1 counters (negative: -1/-1 counters)
    pub plus: i32,
    pub undying: bool,
    pub army: bool,
    pub warrior: bool,
    pub noatk: bool,
    pub phased: bool,
    /// the creature an Equipment or Aura is attached to
    pub attached: Option<PermId>,
    pub age: u32,
    /// its abilities are turned off
    pub neutered: bool,
    pub is_cmd: bool,
    /// Python's `phys`: the physical card a copy came from
    pub phys: Option<CardId>,
    /// the copy exceptions that stay when the copy effect in `exc` ends (`revert_to`): an earlier, lasting copy
    /// effect's (Copy Artifact as a copy of Cursed Mirror stays an enchantment)
    pub under: Option<CopyExc>,
    /// a temporary token (exiled at end of turn)
    pub temp: bool,
    pub loyalty: Option<i32>,
    pub loyalty_used: Option<TurnStamp>,
    /// a token's colours
    pub colors: Colors,
    /// a token's subtypes (lower case)
    pub ttypes: Vec<Sym>,
    pub data: PermData,
    pub born: u32,
    /// is it on the battlefield? (Python: `m in m.owner.perms`)
    pub on_bf: bool,
    /// until end of turn: power/toughness change and granted keywords (Python's `g.eot_pt`, `g.eot_kw`)
    pub eot_pt: (i32, i32),
    pub eot_kw: Vec<Sym>,
    /// the exceptions this permanent was copied with (added types, only one creature type, new colour, not legendary)
    pub exc: CopyExc,
    /// while it is a copy "until end of turn" (`alela::temp_copy`): what it was before
    pub before_copy: Option<BeforeCopy>,
    /// while Song of the Dryads or Imprisoned in the Moon makes it a land (`impls::land_auras`): what it was before
    pub land_was: Option<Box<LandWas>>,
    /// the effects that changed what it is, and what it was before them (`engine::remade`)
    pub changes: Option<Box<crate::engine::remade::Changes>>,
}

/// what a permanent was before an Aura made it a land
#[derive(Debug, Clone, PartialEq)]
pub struct LandWas {
    pub perm: Perm,
}

/// what a permanent was before it became a copy until end of turn: its face, its physical card (when it was already a
/// copy: Sculpting Steel as Mirage Mirror), its name and the earlier copy's exceptions
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeforeCopy {
    pub cd: CardId,
    pub phys: Option<CardId>,
    pub name: Sym,
    pub exc: CopyExc,
    pub under: Option<CopyExc>,
    pub pt: (i32, i32),
}

impl Perm {
    /// the card this permanent is (a land always has one); panics on a token
    pub fn card(&self) -> CardId {
        self.cd.expect("a permanent with a card")
    }

    /// the card that is really there when the permanent leaves: its own card when it is a copy (`phys`: a Mirage Mirror
    /// that is a copy of a land), else the face it shows (`card`). Zone changes of a land read this, not `card()`.
    pub fn real_card(&self) -> CardId {
        self.phys.or(self.cd).expect("a permanent with a card")
    }

    // Three questions are asked of a permanent, each with its own reader:
    // - "which abilities does it have now?": `ability_cd`, `ability_name` (none once it lost them);
    // - "what is it?": `name` (`values::is_called`), `chars::card_types` / `subtypes` / `colors`,
    //   `values::mana_value`, `mine::is_legendary`: what the effects left it, never the ability readers;
    // - "what would a copy, a blink or a return of it be?": the card, or the copy it is (CR 707.2): `cd` for a blink or
    //   a return, `copy_cd` / `copy_name` for a copy (a face-down permanent's copy is a blank 2/2)

    /// Which abilities does it have now? The card whose abilities this permanent has: none once it lost them (Oko's
    /// Elk, Kenrith's Transformation, a face-down creature: CR 613 layer 6, 708.2). Every reader of what it does now (a
    /// card's abilities, tags or name-based effect) reads this
    pub fn ability_cd(&self) -> Option<CardId> {
        if self.lost_abilities() { None } else { self.cd }
    }

    /// It has no abilities: it lost them (`neutered`). An ability it already had on the stack still resolves (CR
    /// 113.7a): that ability's own code reads its card with `Game::own_cd`
    pub fn lost_abilities(&self) -> bool {
        self.neutered
    }

    /// Which abilities does it have now? The name they go by: empty once it lost them. What it is called (the legend
    /// rule, "with the same name") is `name`
    pub fn ability_name(&self, db: &crate::cards::CardDb) -> Sym {
        if self.lost_abilities() { crate::sym::intern("") } else { self.copy_name(db) }
    }

    /// What would a copy of it be? The card it is, or the copy it is: losing its abilities is no copiable value (CR
    /// 707.2). None for a token with no card, and for a face-down permanent (its copy is a blank 2/2)
    pub fn copy_cd(&self) -> Option<CardId> {
        if self.data.truthy(DataKey::Facedown) { None } else { self.cd }
    }

    /// What would a copy of it do, by name? The name of the card it shows, also under a copy's "except its name is ..."
    /// (Sakashima the Impostor as Platinum Angel has Platinum Angel's abilities); empty for a face-down permanent
    pub fn copy_name(&self, db: &crate::cards::CardDb) -> Sym {
        if self.data.truthy(DataKey::Facedown) {
            return crate::sym::intern("");
        }
        match (self.exc.name, self.cd) {
            (Some(_), Some(_)) if crate::impls::card_models3::is_zilortha(self, db) => {
                crate::sym::intern(crate::impls::card_models3::ZILORTHA)
            }
            (Some(_), Some(c)) => crate::sym::intern(&db.get(c).name),
            _ => self.name,
        }
    }

    /// can it transform (CR 701.28c)? Not a copy whose own card (`phys`) is another, and not a token copy of a
    /// single-faced object: only a double-faced card or token has another face to turn to
    pub fn can_transform(&self) -> bool {
        self.phys.is_none() && !self.exc.one_face
    }
}

// ------------------------------------------------------------------ players
// --- phase4-search
/// a seat's look-ahead cost in one game, by kind (`MAIN`, `ATTACK`, `COUNTER`, and phase4-search-b's `BLOCK`,
/// `PROTECT`, `WIPE`): decisions searched and the engine steps their playouts took, and the playouts; `policy` counts
/// the decisions the search's stakes test left to the policy
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SearchCost {
    pub n: [u32; 6],
    pub steps: [u64; 6],
    pub policy: [u32; 6],
    /// playouts the searched decisions ran
    pub playouts: [u64; 6],
    /// --- phase4-search-b: blocks, protection and wipe responses of a generic-policy seat in the real game: the times
    /// each came up (`seen`: blockers able to block; targeted removal aimed at its permanent; a wipe costing it 6+
    /// value), with something at stake (`hot`: the attack reaches half its life; a protector that would save the
    /// permanent; one that would save the board) and the heuristic's answer acting (`acted`: the blocks leave lethal;
    /// a protector used; a wipe answered)
    pub seen: [u32; 6],
    pub hot: [u32; 6],
    pub acted: [u32; 6],
}

impl SearchCost {
    pub const MAIN: usize = 0;
    pub const ATTACK: usize = 1;
    pub const COUNTER: usize = 2;
    pub const BLOCK: usize = 3;
    pub const PROTECT: usize = 4;
    pub const WIPE: usize = 5;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub id: PlayerId,
    /// the deck key ('sauron', 'krenko-mono-red-goblins')
    pub key: Sym,
    /// the name shown in logs ('Sauron', 'Krenko')
    pub name: Sym,
    pub ident: Colors,
    pub cmd: CardId,
    /// the second commander of a Partner pair (None for every single-commander seat); `cmd` is the first
    pub cmd2: Option<CardId>,
    pub deck_names: Arc<[CardId]>,
    /// the deck list holds Fblthp, Impossibly Lost, Doctor Doom, Unrivaled, Near-Death Experience or Triskaidekaphile
    /// (set by `Game::new`, which has the card data); every code path of those four cards is gated on it. Off: nothing changes.
    pub novel_outlets: bool,
    /// Fblthp's trigger is waiting on the stack for this player (impls/library_out.rs); 0 means none
    pub lib_win_pending: u8,
    /// the player's own turn count (`turns`) when the Fblthp line was armed this turn (impls/library_out.rs); None = not armed
    pub fblthp_armed: Option<u32>,
    /// the novel Doomsday pile planned for the Doomsday on the stack (`impls::doomsday`, as a `NovelKind` index); None = none
    pub dd_novel: Option<u8>,
    /// top card last, as in Python
    pub library: Vec<CardId>,
    pub hand: Vec<CardId>,
    pub gy: Vec<CardId>,
    pub exile: crate::engine::exile::ExileZone,
    /// the lands that are there. A phased-out one is not (702.26b): it is in `phased_lands` until it phases in
    pub lands: Vec<PermId>,
    /// the phased-out lands this player controls, out of every count, cost, static and target that reads `lands`.
    /// `zones::phase_out` moves them here and `turn::phase_in_for` puts each back where it was
    pub phased_lands: Vec<PermId>,
    pub perms: Vec<PermId>,
    pub life: i32,
    /// the life total the player started with (`Settings.rules.life`, set by `Game::new`): cards and the AI that
    /// measure against "your starting life total" read this, not a literal 40
    pub start_life: i32,
    pub alive: bool,
    pub turns: u32,
    pub cmd_in_zone: bool,
    pub tax: u32,
    /// commander damage taken, by the seat whose commander dealt it
    pub cmd_dmg: [i32; MAX_SEATS],
    /// the second commander: in the command zone, its own tax (+2 per cast from there), the damage it dealt
    pub cmd2_in_zone: bool,
    pub tax2: u32,
    pub cmd2_dmg: [i32; MAX_SEATS],
    /// Draconic Visitor's iterative replacement: nested Treasure creation queues the next batch.
    pub visitor_busy: bool,
    pub visitor_pending: u32,
    /// the tokens kept as numbers (Treasure, Food, Clue, Blood, the Incubator): read them with `tokens_there`
    pub tokens: crate::counted::CountedTokens,
    pub poison: u32,
    /// the mana pool: mana made and not spent yet (`engine::pool`; Python's `floatR`, `floatA` ...)
    pub mana: crate::engine::pool::Pool,
    /// practice mode: the mana a person has made and not spent (Python's `p.pool`; inert for AI seats)
    pub pool: crate::human::mana::ManaPool,
    pub extra_combats: u32,
    pub combat_no: u32,
    pub spells_this_turn: u32,
    pub land_played: bool,
    pub lands_played: u32,
    pub land_turn: i32,
    pub pump: i32,
    pub pumpadd: i32,
    pub trample: bool,
    pub combo_tried: bool,
    pub haste_all: bool,
    pub decked: bool,
    pub killer: Option<PlayerId>,
    pub last_src: Option<PlayerId>,
    pub ring_prot: bool,
    pub life_locked: bool,
    /// --- Tiers 4/5 (winota): `life_locked` lasts until end of turn (Flare of Fortitude): cleared as a turn starts
    pub life_lock_eot: bool,
    /// the kind of the last life loss (for how the player was eliminated)
    pub last_kind: Sym,
    pub death_kind: Sym,
    /// a Tier 6 deck (pool or Godo): the report counters (`t6stats`) are kept for it
    pub t6: bool,
    /// this player's own turn count when it last dealt damage to an opponent
    pub hit_turn: i32,
    /// --- phase4-search: the look-ahead's cost for this seat: decisions and playout steps by kind (`SearchCost`)
    pub search_cost: SearchCost,
    /// Lightning, Army of One: (its controller, that player's turn count when it connected); all damage to this player and their
    /// permanents is doubled until that controller's next turn begins (see `engine::life::stagger_mult`)
    pub stagger: Option<(PlayerId, u32)>,
    /// life lost / gained this turn (Bloodsoaked Insight, Archfiend, Y'shtola)
    pub lost_turn: Option<(TurnStamp, i32)>,
    pub gained_turn: Option<(TurnStamp, i32)>,
    /// the last turn a creature died under this player's control (Essenceknit Scholar)
    pub creature_died: Option<TurnStamp>,
    /// tokens this player created this turn: (the turn, how many) (Thalisse, Reverent Medium)
    pub tok_made: (Option<TurnStamp>, u32),
    // --- Tiers 4/5 (krenko)
    /// Goblins that entered under this player's control this turn, counted as they enter (Hobgoblin Bandit Lord):
    /// (the turn, how many)
    pub goblins_in: (Option<TurnStamp>, u32),
    /// speed (Start your engines!: 0 until a permanent with it is out, then 1 to 4) and the turn it last rose
    pub speed: u8,
    pub speed_rose: Option<TurnStamp>,
    /// emblems from planeswalker ultimates ('tamiyo', 'nissa' ...)
    pub emblems: Vec<Sym>,
    /// cards taken with Opposition Agent (castable with mana of any type)
    pub agent_ids: Vec<CardId>,
    /// --- card-models-2: cards taken with Mnemonic Betrayal: at the next end step those not cast go back to their
    /// owners' graveyards (`t6_blue::betrayal_return`)
    pub betrayed: Vec<CardId>,
    /// the last turn a permanent of this player's left the battlefield (revolt)
    pub left_turn: Option<TurnStamp>,
    /// the last turn a card left this player's graveyard (Living History)
    pub gy_left: Option<TurnStamp>,
    /// noncombat damage was dealt to this player this turn / last turn (Command the Stage)
    pub nc_dmg_this: bool,
    pub nc_dmg_last: bool,
    /// once-per-turn flags (Python's `flag_turn`)
    pub flag_turn: IndexMap<Sym, TurnStamp>,
    /// Teferi, Time Raveler +1: the `turns` count of this player's turn it was used on; "until your next turn" ends when
    /// `turns` goes up (`cast::grants_flash`: sorcery spells may be cast as though they had flash)
    pub sorc_flash: Option<u32>,
    /// the AI's memory of who hurt it (brain.note_damage)
    pub grudge: IndexMap<Sym, f64>,
    /// the dungeon p is in: (index into `engine::dungeon::DUNGEONS`, room index); None = not in one
    pub dungeon: Option<(usize, u8)>,
    /// dungeons p has completed this game
    pub dungeons_done: u32,
    /// cards cast this game
    pub cast_names: IndexSet<CardId>,
    /// the turn (own turn count) each card was first cast, logged at the end of each of its owner's turns;
    /// `cast_logged` is how many of `cast_names` are in it already (the analysis report's "average round cast")
    pub cast_turns: Vec<(CardId, u32)>,
    pub cast_logged: usize,
    /// cards this player has seen (drawn, tutored)
    pub seen: IndexSet<CardId>,
    /// --- ai-flow: the source of the effect resolving for this player (a spell, trigger or ability), which the flow
    /// stats credit its draws to (`t6stats::flow_source`; Tier 6 players only)
    pub flow_src: Option<CardId>,
    /// the turn draws are counted for (Narset, Parter of Veils)
    pub draw_st: Option<TurnStamp>,
    /// cards drawn this turn
    pub draw_n: u32,
    /// the cards drawn this turn (valid while `draw_st` is this turn), in the order drawn: Sylvan Library's "drawn this
    /// turn" for a person (`human::triggers_t1::sylvan_library`)
    pub drawn_cards: Vec<CardId>,
    /// this turn's first draw (miracle), with the miracle cost Molecule Man granted it at the draw (`Some(0)`; None: no grant)
    pub miracle: Option<(TurnStamp, CardId, Option<u32>)>,
    /// Urabrask, Heretic Praetor: the next draw this turn is exiled instead
    pub urabrask: Option<TurnStamp>,
    /// the turn this player last scried or surveilled (Desperate Futurescribe)
    pub scry_turn: Option<TurnStamp>,
    /// the turn Veil of Summer resolved for this player (`engine::values::veil_shield`): no counters, hexproof from U/B
    pub veil_turn: Option<TurnStamp>,
    /// cards exiled with "you may play them this turn" (held in hand)
    pub impulse: Vec<CardId>,
    /// practice mode: exiled cards (in any player's exile) this player may play this turn without paying their mana costs
    /// (Urza, Lord High Artificer's {5}; Triple Triad). The cards stay in exile until played; the end step clears the list
    /// (`human::gaps_c::exile_permits`).
    pub free_play: Vec<CardId>,
    /// key spells milled (reports)
    pub milled_keys: Vec<CardId>,
    /// The Ozolith: counters it holds
    pub ozolith_counters: i32,
    /// this player's bombs that were removed
    pub removed_bombs: Vec<CardId>,
    /// a regeneration shield this turn
    pub regen_turn: Option<TurnStamp>,
    /// creatures borrowed until end of turn (free to sacrifice)
    pub borrowed: Vec<PermId>,
    /// this player's permanents removed, by name
    pub lost_names: IndexMap<Sym, u32>,
    /// the last turn this player discarded
    pub discarded_turn: Option<TurnStamp>,
    /// the cards a discard put in this player's graveyard that its "that card" triggers (Necropotence, Moonstone,
    /// Containment Construct, Tergrid) have not taken out yet: one entry per card, used up by the trigger that takes it
    /// (`zones::take_discard_pending`). Each entry names its discard event (`Game::discard_events`), so a trigger uses
    /// only the entries of its own event. Cleared at cleanup.
    pub discard_pending: Vec<(CardId, u32)>,
    /// the cards this player discarded into exile with madness whose trigger has not resolved yet (`impls::madness`): the
    /// card is in `exile` until the trigger casts it or puts it into the graveyard
    pub madness_wait: Vec<CardId>,
    /// the cards of this player's with mayhem discarded this turn (kefka.rs)
    pub discard_log: Option<(TurnStamp, Vec<CardId>)>,
    /// extra land drops this turn (Explore)
    pub extra_land_now: u32,
    /// "can't cast" locks on this player (Silence, Orim's Chant, Hope of Ghirapur, Abeyance ...); see `engine::cast`
    pub cast_locks: Vec<CastLock>,
    /// Mistrise Village: the next spell this turn can't be countered
    pub mistrise_next: Option<TurnStamp>,
    /// pact costs owed at the next upkeep (generic, pips)
    pub pact_debts: Vec<(u32, String)>,
    /// Pact of Negation casts to pay for
    pub pacts: u32,
    /// Glimpse of Tomorrow-style cast draws
    pub glimpse: bool,
    /// spells cast this turn
    pub turn_casts: Option<(TurnStamp, Vec<CardId>)>,
    /// instants and sorceries cast this turn
    pub is_cast_n: Option<(TurnStamp, i32)>,
    /// Galvanic Iteration: copy the next instant or sorcery this turn
    pub galvanic: Option<TurnStamp>,
    /// Ral, Storm Conduit -2: copy the next instant or sorcery this turn
    pub ral_copy: Option<TurnStamp>,
    /// cards taken from other players' decks (Gonti, Hostage Taker): whose they are
    pub stolen: IndexMap<CardId, PlayerId>,
    /// Yawgmoth's Will this turn
    pub yawg: bool,
    /// the graveyard as it was when Yawgmoth's Will resolved
    pub yawg_gy: Vec<CardId>,
    /// Mana Drain: colourless mana at the next main phase
    pub drain_mana: u32,
    /// Arcane Denial: draws at the next upkeep
    pub delayed_draws: u32,
    /// the tutor being chosen puts the card on top (tutor_pick reads it)
    pub to_top: bool,
    /// --- ai-fix: B: the cards p put on top of its library itself (Vampiric Tutor, Imperial Seal, Mystical Tutor,
    /// Enlightened Tutor), top last: p knows them until the library is shuffled or they are drawn (`tutors::known_top`)
    pub known_top: Vec<CardId>,
    /// --- phase4-rules: the cards a tutor of this player's found, with the turn number (`ai::rules::mark_tutored`;
    /// empty while `AI_RULES` has the tutored guard off; it is on by default)
    pub tutored: Vec<(CardId, u32)>,
    /// --- ai-planner: the card the line planner chose for the tutor being cast (`ai::planner`); a tutor takes it
    /// when it meets the tutor's own restriction, else picks as usual. Set only around the planner's cast
    pub plan_tutor: Option<CardId>,
    /// --- t6-xtutor: the X the line planner pays for the X tutor being cast (the mana value of the card it chose), in
    /// place of all the spare mana. Set only around the planner's cast
    pub plan_x: Option<u32>,
    /// the permanent number (born) when this player's last turn ended
    pub last_turn_end: u32,
    /// the graveyard at the start of this turn
    pub gy_start: Vec<CardId>,
    /// Glacial Chasm's age counters (cumulative upkeep)
    pub chasm_age: i32,
    /// t0-zurgo: the most creatures this player attacked with this turn, and the turn it last attacked with a commander
    pub atk_count: (Option<TurnStamp>, u32),
    pub cmd_atk: Option<TurnStamp>,
    /// t0-zurgo (Neriv): cards exiled by Neriv, playable on turns this player attacked with a commander (in exile, or in
    /// hand for the turn)
    pub neriv: Vec<CardId>,
    /// suspended cards (Profane Tutor)
    pub suspended: Vec<(CardId, u32)>,
    /// the Stella precon's one-shot effects (impls/t0_stella.rs)
    pub t0s: crate::impls::t0_stella::StellaState,
    /// cards playable until the end of a later turn (Prosper): (card, the turn count it lasts to)
    pub impulse_long: Vec<(CardId, u32)>,
    /// Erebos's draw this turn
    pub erebos_t: Option<TurnStamp>,
    /// no maximum hand size this turn (its turn count)
    pub nomax_turn: Option<u32>,
    /// turns this player skips (Ral Zarek's -7)
    pub skip_turns: u32,
    /// Venser, the Sojourner's -1: creatures can't be blocked this turn
    pub unbl_all: Option<TurnStamp>,
    /// Elspeth's emblem: creatures have flying
    pub elspeth_emblem: bool,
    /// the turn each milestone was first reached (reports: 'combo', 'engine', 'bomb_by' ...)
    pub milestone: IndexMap<Sym, u32>,
    /// the turn a bomb (bomb 6+ or power 6+) first landed (ais.note_bomb: Sephiroth's plan turn)
    pub first_bomb: Option<u32>,
    /// compiled activated abilities used this round: (permanent, ability) -> (round stamp, uses)
    pub act_uses: IndexMap<(PermId, u16), (TurnStamp, u32)>,
    /// counters for reports (Python's `p.stats`)
    pub stats: IndexMap<Sym, i64>,
    /// --- t5-hold: the turn-end snapshot being followed to this player's next turn (`holdstats`; trace-only)
    pub hw: Option<crate::holdstats::Watch>,
    /// rebound spells (Ephemerate) cast again at the next upkeep
    pub rebound: Vec<CardId>,
    /// Flashback (the card): the instants and sorceries in the graveyard that have flashback this turn (practice mode)
    /// Necropotence (practice mode): cards exiled face down with the turn count they come to hand at
    pub necro_wait: Vec<(CardId, u32)>,
    pub fb_grant: Option<(TurnStamp, Vec<CardId>)>,
    /// --- gycast (Vohar, Vodalian Desecrator): the instants and sorceries in the graveyard that may be cast this turn, for
    /// their mana cost and exiled instead of reaching a graveyard (`engine::gycast`: `Way::Grant`)
    pub gy_grant: Option<(TurnStamp, Vec<CardId>)>,
    /// --- gycast (Bösium Strip): the turn its controller may cast instants and sorceries from the top of their graveyard
    /// (`Way::StripTop`); the permission outlives the Strip
    pub strip_turn: Option<TurnStamp>,
    /// the turn count Jace's Archivist was last used on
    pub arch_t: Option<u32>,
    /// the Ring's level (how many times it has tempted this player, at most 4) and the chosen Ring-bearer
    pub ring_level: u32,
    pub ring_bearer: Option<PermId>,
    /// adventure cards whose adventure half was cast (Python's `adv_done`; common.adventure_options)
    pub adv_done: Vec<CardId>,
    /// combos.attempt: the combo last gone for, (turn count, combo name): once per turn each
    pub combo_turn: Option<(u32, Sym)>,
    /// combos: the turn count of the last Yawgmoth loop without a payoff (it doesn't loop twice in a turn)
    pub yawg_loop: Option<u32>,
    /// Reflector Mage: (the card name this player can't cast, until the Mage's controller has this turn count, that
    /// controller) (Python's `locked_name`)
    pub locked_name: Option<(Sym, u32, PlayerId)>,
    /// Urza's Sagas on the battlefield and their lore counters (Python's `p.sagas`)
    pub sagas: Vec<(PermId, u32)>,
    /// Hunter's Insight: (the turn, the creature): its combat damage to a player draws that many
    pub insight: Option<(TurnStamp, PermId)>,
    /// Conduit of Worlds: no more spells this turn
    pub conduit_lock: Option<TurnStamp>,
    /// Oath of Teferi: the cards it exiled, back at the end step
    pub oath_return: Vec<(PlayerId, CardId)>,
    /// Muldrotha, the Gravetide: the permanent types played from the graveyard this turn (Python's `muld_used`)
    pub muld_used: Option<(TurnStamp, Vec<Sym>)>,
    /// Sephiroth: the turn count a loop was last gone for (mine.run_loop)
    pub loop_turn: Option<u32>,
    /// Sephiroth: the turn count Tortured Existence was last used on
    pub te_used: Option<u32>,
    /// Sephiroth's Skullclamp: (turn count, uses that turn)
    pub clamp_t: Option<u32>,
    pub clamp_n: u32,
    /// Legion Loyalist's battalion this turn: tokens can't block this player's creatures (rules.evasion_blocked)
    pub loyalist_turn: Option<TurnStamp>,
    /// Embercleave: the turn this player last attacked, and with what (rules2: its cost is {1} less per attacker)
    pub attacking: Option<TurnStamp>,
    pub attackers: Vec<PermId>,
    /// Valakut Exploration: the cards it exiled this turn (held in hand until the end step)
    pub valakut_cards: Vec<CardId>,
    /// once-a-turn pumps: Battle Cry Goblin, Purphoros
    pub bcg_turn: Option<TurnStamp>,
    pub purph_turn: Option<TurnStamp>,
    /// Glimpse of Nature: the turn it was cast (Python keeps the turn in `p.glimpse`; `glimpse` stays the flag)
    pub glimpse_turn: Option<TurnStamp>,
    /// Bloodchief's Thirst: the last one this player cast was kicked (rules.thirst_cast records it for the resolve)
    pub thirst_kicked: bool,
    /// Meren of Clan Nel Toth's experience counters (Python's `p.experience`)
    pub experience: i32,
    /// energy counters (Static Prison, Aether Hub)
    pub energy: i32,
    /// Malcator: artifact tokens made this turn, (turn, how many) (Python's `art_tok`)
    pub art_tok: Option<(TurnStamp, i32)>,
    /// Reconstructed Thopter cards already unearthed (once each)
    pub unearthed: Vec<CardId>,
    /// the wipe (by `Game::cur_batch`) Marchesa, the Black Rose died in: creatures dying in the same wipe return too
    /// (Python's `p.marchesa_batch`)
    pub marchesa_batch: Option<u32>,
}

impl Player {
    /// Treasures that can make mana now
    pub fn live_treasures(&self) -> u32 {
        let t = self.tokens.there();
        t.treasures.saturating_sub(t.tapped_treasures)
    }

    /// the counted tokens that are there (a phased-out one is not)
    pub fn tokens_there(&self) -> crate::counted::TokenCounts {
        self.tokens.there()
    }

    pub fn new(id: PlayerId, key: Sym, name: Sym, ident: Colors, cmd: CardId, cards: Arc<[CardId]>) -> Player {
        let mut library: Vec<CardId> = cards.iter().copied().collect();
        if let Some(i) = library.iter().position(|&c| c == cmd) {
            library.remove(i);
        }
        Player {
            id,
            key,
            name,
            ident,
            cmd,
            cmd2: None,
            deck_names: cards,
            novel_outlets: false,
            lib_win_pending: 0,
            fblthp_armed: None,
            dd_novel: None,
            library,
            hand: vec![],
            gy: vec![],
            exile: crate::engine::exile::ExileZone::default(),
            lands: vec![],
            phased_lands: vec![],
            perms: vec![],
            life: 40,
            start_life: 40,
            alive: true,
            turns: 0,
            cmd_in_zone: true,
            tax: 0,
            cmd_dmg: [0; MAX_SEATS],
            cmd2_in_zone: false,
            tax2: 0,
            cmd2_dmg: [0; MAX_SEATS],
            visitor_busy: false,
            visitor_pending: 0,
            tokens: Default::default(),
            poison: 0,
            mana: Default::default(),
            pool: Default::default(),
            extra_combats: 0,
            combat_no: 0,
            spells_this_turn: 0,
            land_played: false,
            lands_played: 0,
            land_turn: -1,
            pump: 0,
            pumpadd: 0,
            trample: false,
            combo_tried: false,
            haste_all: false,
            decked: false,
            killer: None,
            last_src: None,
            ring_prot: false,
            life_locked: false,
            life_lock_eot: false,
            last_kind: "other",
            death_kind: "",
            t6: crate::t6stats::is_t6_key(key),
            hit_turn: -1,
            search_cost: SearchCost::default(), // --- phase4-search
            stagger: None,
            lost_turn: None,
            gained_turn: None,
            creature_died: None,
            tok_made: (None, 0),
            goblins_in: (None, 0),
            speed: 0,
            speed_rose: None,
            emblems: vec![],
            agent_ids: vec![],
            betrayed: vec![],
            left_turn: None,
            gy_left: None,
            nc_dmg_this: false,
            nc_dmg_last: false,
            flag_turn: IndexMap::new(),
            sorc_flash: None,
            grudge: IndexMap::new(),
            dungeon: None,
            dungeons_done: 0,
            cast_names: IndexSet::new(),
            cast_turns: vec![],
            cast_logged: 0,
            seen: IndexSet::new(),
            flow_src: None, // --- ai-flow
            draw_st: None,
            draw_n: 0,
            drawn_cards: vec![],
            miracle: None,
            urabrask: None,
            scry_turn: None,
            veil_turn: None,
            impulse: vec![],
            free_play: vec![],
            milled_keys: vec![],
            ozolith_counters: 0,
            removed_bombs: vec![],
            regen_turn: None,
            borrowed: vec![],
            lost_names: IndexMap::new(),
            discarded_turn: None,
            discard_pending: vec![],
            madness_wait: vec![],
            discard_log: None,
            extra_land_now: 0,
            cast_locks: vec![],
            mistrise_next: None,
            pact_debts: vec![],
            pacts: 0,
            glimpse: false,
            turn_casts: None,
            is_cast_n: None,
            galvanic: None,
            ral_copy: None,
            stolen: IndexMap::new(),
            yawg: false,
            yawg_gy: vec![],
            drain_mana: 0,
            delayed_draws: 0,
            to_top: false,
            known_top: vec![], // --- ai-fix: B
            tutored: vec![],   // --- phase4-rules
            plan_tutor: None,  // --- ai-planner
            plan_x: None,      // --- t6-xtutor
            last_turn_end: 0,
            gy_start: vec![],
            chasm_age: 0,
            suspended: vec![],
            t0s: Default::default(),
            atk_count: (None, 0),
            cmd_atk: None,
            neriv: vec![],
            impulse_long: vec![],
            erebos_t: None,
            nomax_turn: None,
            skip_turns: 0,
            unbl_all: None,
            elspeth_emblem: false,
            milestone: IndexMap::new(),
            first_bomb: None,
            act_uses: IndexMap::new(),
            rebound: vec![],
            fb_grant: None,
            gy_grant: None,
            strip_turn: None,
            necro_wait: vec![],
            arch_t: None,
            ring_level: 0,
            ring_bearer: None,
            adv_done: vec![],
            combo_turn: None,
            yawg_loop: None,
            locked_name: None,
            sagas: vec![],
            insight: None,
            conduit_lock: None,
            oath_return: vec![],
            muld_used: None,
            loop_turn: None,
            te_used: None,
            clamp_t: None,
            clamp_n: 0,
            loyalist_turn: None,
            attacking: None,
            attackers: vec![],
            valakut_cards: vec![],
            bcg_turn: None,
            purph_turn: None,
            glimpse_turn: None,
            thirst_kicked: false,
            experience: 0,
            energy: 0,
            art_tok: None,
            unearthed: vec![],
            marchesa_batch: None,
            stats: IndexMap::new(),
            hw: None,
        }
    }

    /// seat a second commander (Partner): it starts in the command zone, with its own tax and its own damage
    pub fn set_partner(&mut self, c2: Option<CardId>) {
        self.cmd2 = c2;
        self.cmd2_in_zone = c2.is_some();
        if let Some(c) = c2 {
            self.library.retain(|&x| x != c);
        }
    }

    /// is `c` one of this seat's commanders?
    pub fn is_commander(&self, c: CardId) -> bool {
        c == self.cmd || self.cmd2 == Some(c)
    }

    /// this seat's commanders: one, or two with Partner (the first is `cmd`)
    pub fn commanders(&self) -> impl Iterator<Item = CardId> {
        std::iter::once(self.cmd).chain(self.cmd2)
    }

    /// is this commander card in the command zone?
    pub fn cmd_zone_of(&self, c: CardId) -> bool {
        if c == self.cmd { self.cmd_in_zone } else { self.cmd2 == Some(c) && self.cmd2_in_zone }
    }

    /// is any commander in the command zone?
    pub fn any_cmd_in_zone(&self) -> bool {
        self.cmd_in_zone || (self.cmd2.is_some() && self.cmd2_in_zone)
    }

    /// the commanders now in the command zone
    pub fn cmds_in_zone(&self) -> impl Iterator<Item = CardId> {
        self.commanders().filter(|&c| self.cmd_zone_of(c))
    }

    pub fn set_cmd_zone(&mut self, c: CardId, v: bool) {
        if c == self.cmd {
            self.cmd_in_zone = v;
        } else if self.cmd2 == Some(c) {
            self.cmd2_in_zone = v;
        }
    }

    /// the commander tax of this commander card (+2 for each earlier cast from the command zone)
    pub fn tax_of(&self, c: CardId) -> u32 {
        if c == self.cmd {
            self.tax
        } else if self.cmd2 == Some(c) {
            self.tax2
        } else {
            0
        }
    }

    pub fn add_tax(&mut self, c: CardId) {
        if c == self.cmd {
            self.tax += 2;
        } else if self.cmd2 == Some(c) {
            self.tax2 += 2;
        }
    }

    /// the most commander damage any one commander of seat `from` has dealt this seat
    pub fn cmd_dmg_from(&self, from: usize) -> i32 {
        self.cmd_dmg[from].max(self.cmd2_dmg[from])
    }

    pub fn stat(&mut self, name: Sym, n: i64) {
        *self.stats.entry(name).or_insert(0) += n;
    }
}

// ------------------------------------------------------------------ the stack
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackKind {
    Spell,
    Ability,
    Trigger,
}

/// A spell's targets and choices (Python's `ctx` dict). Fields are added as the code that sets them is ported.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ctx {
    /// the permanent it targets
    pub target: Option<PermId>,
    /// who is casting it, on the copy `Game::cur_cast` holds while it is cast
    pub caster: Option<PlayerId>,
    /// the player it targets (burn to the face)
    pub face: Option<PlayerId>,
    /// a counterspell: the stack item it counters (by `StackItem::id`)
    pub counter: Option<u32>,
    /// an ability or trigger: its source
    pub source: Option<PermId>,
    /// a trigger on the stack: what it does when it resolves
    pub trigger: Option<Box<crate::hooks::Trigger>>,
    /// X
    pub x: i32,
    /// the owner of a card cast from another player's deck (it goes back to their graveyard)
    pub owner: Option<PlayerId>,
    /// exiled instead of going to the graveyard after it resolves
    pub exile_after: bool,
    /// A response already moved this spell off the stack; its casting frame must not move the card again.
    pub left_stack: bool,
    /// A newly created copy is queued until its own priority window opens; this is not a casting choice.
    pub pending_copy: bool,
    /// Life was paid for a compleated symbol as this spell was cast.
    pub compleated: bool,
    /// Desertion: the countered artifact or creature enters under this player's control
    pub desert_to: Option<PlayerId>,
    /// the removal kind, when it differs from the card's `rem` tag (a modal spell)
    pub rem_kind: Option<Sym>,
    /// an alternative cost paid the life it would cost (Snuff Out ...)
    pub paid_otherwise: bool,
    /// a reanimation spell's target and its value (counter decisions)
    pub rean_target: Option<CardId>,
    pub rean_value: f64,
    /// Muldrotha: the permanent type it was cast as
    pub muld_type: Option<Sym>,
    /// Mizzix's Mastery overloaded
    pub overload: bool,
    /// Toxic Deluge's X when a person chose it
    pub deluge_x: Option<i32>,
    /// Cyclonic Rift-style wipes of one player (rebuke): the player
    pub victim: Option<PlayerId>,
    /// a reanimation spell's target is in this player's graveyard
    pub rean_src: Option<PlayerId>,
    /// storm: the spells cast before it this turn, as counted when it was cast (the Breach line)
    pub storm: Option<i32>,
    /// Brain Freeze in the Breach line: who each copy mills
    pub mill: Vec<PlayerId>,
    /// a modal spell's chosen mode (Golgari Charm, Mardu Charm: Python's `ctx['mode']`)
    pub mode: Option<Sym>,
    /// Compiled spell modes chosen before targets/payment; copied without choosing again.
    pub modes: Vec<usize>,
    /// the creature a spell is cast on without targeting it as removal (Hunter's Insight: `ctx['host']`)
    pub host: Option<PermId>,
    /// Mizzix's Mastery: the graveyard card a person chose as it was cast (Python's `ctx['mastery_pick']`)
    pub mastery_pick: Option<CardId>,
    /// the spell was cast from its owner's graveyard (flashback): set as it resolves (Retrieve the Esper)
    pub from_gy: bool,
    /// Rivaz cast triggers that granted this spell a dies-exile ability.
    pub rivaz_exile: u32,
    /// The Rivaz permission used for this cast, consumed only on the actual cast event.
    pub rivaz_permission: Option<PermId>,
    /// Multikicker: how many times the spell was kicked (Comet Storm)
    pub kicks: u32,
    /// the mana actually spent to cast it, after reductions and alternative costs (0 for a free cast); set by `cast_card`
    pub mana_spent: u32,
    /// some of that mana was coloured (Void Mirror, Vibrance)
    pub mana_colored: bool,
    /// a person's extra choices at cast time (human/specs.rs): more permanent targets (Comet Storm's kicks), more
    /// player targets, and graveyard cards (Victimize, Helping Hand, Rewrite Regrets). Empty for the AI.
    pub perms: Vec<PermId>,
    pub faces: Vec<PlayerId>,
    pub cards: Vec<CardId>,
    /// --- card-models-2: an ability on the stack that the ability language runs: its card and ability index (a
    /// copy of it can be resolved again, Peter Parker's Camera; its single `target` can be changed, Redirect Lightning)
    pub dsl_ab: Option<(CardId, u16)>,
    /// --- model-gaps-a3: a hand-written (card code) activated ability on the stack whose caller carries out its copies
    /// (`stack::ability_run_w`): what a Peter Parker's Camera copy is worth to the AI (0: only a person copies it)
    pub copy_worth: Option<f64>,
    /// --- gycast (`engine::gycast`): the spell goes to exile, not the graveyard, where it would have reached one (it
    /// resolved, fizzled or was countered into the graveyard); a counter that sends it to the hand or library still does
    pub gy_exile: bool,
    /// --- gycast: the permanent enters with a finality counter (Noctis, Prince of Lucis)
    pub finality: bool,
    /// --- gycast: the permission used for this cast that is spent once per turn (Lurrus), stamped on the actual cast
    pub gy_once: Option<PermId>,
}

/// A spell or ability on the stack (Python's `StackItem`).
#[derive(Debug, Clone, PartialEq)]
pub struct StackItem {
    /// unique within the game, so other items (a counterspell) can name it
    pub id: u32,
    pub controller: PlayerId,
    pub card: Option<CardId>,
    pub ctx: Ctx,
    /// where a spell was cast from ('hand', 'cmd', 'gy' ...); 'trigger' for triggers
    pub zone: Sym,
    /// how much it matters to everyone, and per player
    pub imp: f64,
    pub aff: Vec<(PlayerId, f64)>,
    /// resolved by the engine's own casting code (false: by its caster's code)
    pub generic: bool,
    pub kind: StackKind,
    pub name: String,
    /// seats that chose not to counter it
    pub passed: Vec<PlayerId>,
    pub countered: bool,
    pub countered_by: Option<CardId>,
}

impl StackItem {
    /// how much it matters to q (Python's `top.aff.get(q, top.imp)`)
    pub fn value_to(&self, q: PlayerId) -> f64 {
        self.aff.iter().find(|x| x.0 == q).map_or(self.imp, |x| x.1)
    }
}

// ------------------------------------------------------------------ the game
/// One control-changing effect on a permanent. `Game::control_links` holds every one still in force, in the order they
/// began (613.7): the permanent's controller is the holder of its last one, and `prev` (who controlled it before the
/// first) when none is left (`engine::control::end_links`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlLink {
    pub stolen: PermId,
    /// the effect's source (`stolen` itself where the duration names none)
    pub anchor: PermId,
    pub holder: PlayerId,
    pub prev: PlayerId,
    pub until: Until,
}

/// how long a control effect stays in force
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    EndOfTurn,
    Forever,
    /// for as long as the holder controls `anchor` (Dragonlord Silumgar, Roil Elemental)
    WhileControls,
    /// for as long as the Aura `anchor` is attached to it; its controller is the holder (Coerced to Kill, Abduction)
    Attached,
    /// for as long as this player is the monarch (Garland of the Guild)
    Monarch(PlayerId),
    /// until the end of the turn that is `player`'s turn number `turn` (`Player::turns`): "until the end of your next turn"
    /// (Treasure Nabber). If that player leaves, it ends then (800.4a)
    EndOfTurnOf {
        player: PlayerId,
        turn: u32,
    },
}

#[derive(Debug, Clone)]
pub struct Game {
    pub db: Arc<CardDb>,
    pub settings: Arc<Settings>,
    /// the card code (hooks.rs)
    pub registry: Arc<crate::hooks::Registry>,
    pub players: Vec<Player>,
    /// the one permanent arena: every permanent and token, land or not, by its `PermId`
    pub perms: Vec<Perm>,
    /// play decisions (Python's `g.rng`, seeded `play:{seed}`)
    pub rng: Rng,
    pub round: u32,
    /// the round the active player's turn began in (`turn::step_start` sets it with `active`). `round` itself moves on
    /// before the end-of-turn window ahead of seat 0, while `active` still names the last turn's player; an effect that
    /// lasts "until your next turn" for a player who has left the game reads this (Liliana, the Last Hope's +1)
    pub turn_round: u32,
    pub active: Option<PlayerId>,
    pub step: Step,
    pub over: bool,
    pub winner: Option<PlayerId>,
    pub wintype: Option<Sym>,
    /// eliminated players, with the round they went out
    pub elim: Vec<(PlayerId, u32)>,
    pub monarch: Option<PlayerId>,
    /// bumped whenever a permanent enters, leaves or changes control (Python's `bf_ver`)
    pub bf_ver: u64,
    /// Auras on the battlefield that the card code tracks (Python's `g.auras`)
    pub auras: Vec<PermId>,
    /// Disruptor Flutes and the card each names
    pub flutes: Vec<(PermId, CardId)>,
    /// Panoptic Mirror: the cards imprinted on each mirror
    pub imprint: Vec<(PermId, CardId)>,
    /// Shadowspear's activation: the turn opponents' permanents lose hexproof and indestructible
    pub spear: Option<TurnStamp>,
    /// the card being paid for now (Mishra's Workshop mana is for artifact spells only): Python's `PAY_FOR`
    pub pay_for: Option<CardId>,
    /// --- gycast: a permission to cast one card from its owner's graveyard that exists only while something resolves: (the
    /// caster, the card, the source). Some source: Emet-Selch's trigger (`Way::Emet`, once each turn); None: a card the AI
    /// weighs as if it were granted (Vohar, Bösium Strip, Dralnu choosing a target: `Way::Grant`)
    pub gy_now: Option<(PlayerId, CardId, Option<PermId>)>,
    /// permanents the AI keeps out of its mana payment for now (a combo piece that must stay untapped: Ioreth in
    /// the Sisay DDR line); set around a step and restored after it
    pub keep_untapped: Vec<PermId>,
    /// the coloured pips the source being tapped paid for (read by on-tap card code): Python's `TAP_COLS`
    pub tap_cols: Colors,
    /// triggered abilities of a permanent that entered as it was cast see it was cast (Python's `last_cast_etb`)
    pub last_cast_etb: bool,
    /// a creature entering doesn't trigger its enter effects (Venser cast as a counter)
    pub skip_etb: bool,
    /// the permanent a sacrifice cost being paid has already taken (the Birthing Pod's creature): a Priest of Yawgmoth's
    /// mana in the same payment can't sacrifice it too (one permanent pays one sacrifice cost); it can still be tapped
    pub sac_reserved: Option<PermId>,
    /// the permanent whose removal is happening (Skyclave Apparition remembers what it exiled)
    pub rem_src: Option<PermId>,
    /// destruction can't be regenerated from (Wrath of God)
    pub noregen: bool,
    /// who destroyed the permanents dying now (Karmic Justice)
    pub destroyer: Option<PlayerId>,
    /// Notion Thief's draw replacements already applied to this draw (614.5)
    pub thief_chain: Vec<PermId>,
    /// the spell being cast now: (card, its choices, zone) (cast triggers see its targets and X)
    pub cur_cast: Option<(CardId, Ctx, Sym)>,
    /// an Aura's target chosen as it was cast
    pub cast_target: Option<PermId>,
    /// what a combo line's clone card copies (the Godo line's Sculpting Steel: the Cursed Mirror)
    pub line_copy: Option<PermId>,
    /// the creature an Aura entering now goes on (Light-Paws fetching an Aura onto itself): Python's `g.attach_to`
    pub attach_to: Option<PermId>,
    /// what a sacrificed permanent was, for spells that count it: (mana value, toughness)
    pub sac_snapshot: Option<(u32, i32)>,
    /// Silence-style lock: (the turn, the player it doesn't stop)
    pub silence: Option<(TurnStamp, PlayerId)>,
    /// a player cast-lock was ever set this game (the gate that turns the lock checks on when no card is hooked)
    pub locks_used: bool,
    /// undying / persist returns this turn, by card (RETURN_CAP)
    pub returns_turn: Option<TurnStamp>,
    pub returns: IndexMap<CardId, u32>,
    /// the permanent dying now (Auras that care how their creature left)
    pub dying: Option<PermId>,
    /// the permanent being exiled now (Kaya's Ghostform)
    pub exiling: Option<PermId>,
    /// the permanent whose leaving fires the event now, when the call has no permanent (a land card put into a graveyard,
    /// a land sacrificed): set around those fires like `dying` and `exiling` and taken by the event fired for it, so what is fired
    /// while its triggers are handled is not about it; Teysa Karlov, Drivnod and Gandalf the White read it
    pub leaving: Option<PermId>,
    /// trigger copiers (Gandalf the White, Teysa Karlov, Drivnod) that have left the battlefield: what they caused as they
    /// left, and what left with them in the same wipe, still triggers an additional time (CR 603.10a)
    pub left_copiers: Vec<PermId>,
    /// the last turn a creature died (Barad-dûr)
    pub died_turn: Option<TurnStamp>,
    /// creatures that died this turn: (the turn, how many) (Lagomos, Hand of Hatred)
    pub died_count: (Option<TurnStamp>, u32),
    /// Treasure mana paid since the last payment began; the spell cast with it takes it (Kalain, Reclusive Painter)
    pub treasure_paid: u32,
    /// the last spell cast and the Treasure mana paid for it (Kalain, Reclusive Painter)
    pub cast_treasure: Option<(CardId, u32)>,
    /// mana spent and whether any was coloured, since the last payment began; the spell cast with it takes it (`Ctx::mana_spent`)
    pub mana_spent: u32,
    pub mana_colored: bool,
    /// an alternative cost is being paid: its several payments add up instead of restarting the record
    pub spent_keep: bool,
    /// the mana spent to cast the permanent spell that is entering (Chalice of the Void: X is half of it)
    pub entering_spent: u32,
    /// whether the entry now being made is of a spell that was cast (Mockingbird reads the mana spent only then)
    pub entry_was_cast: bool,
    /// the source of the ability that is resolving or being activated (`stack::resolving`)
    pub resolving_src: Option<PermId>,
    /// permanents entered, numbered in order (born)
    pub enter_no: u32,
    /// the permanents with a change in force or waiting (`engine::remade`)
    pub changed: Vec<PermId>,
    /// permanents that entered this turn
    pub entered: Vec<(TurnStamp, PermId)>,
    /// lands put onto the battlefield this turn (`add_land`): with `entered`, every permanent that entered this turn
    /// (Sakashima's Protege). Apart from `entered`, which a Temple transforming reads for summoning sickness
    pub lands_in: Vec<(TurnStamp, PermId)>,
    /// creatures in combat now (Settle the Wreckage, Prophesied End)
    pub in_combat: Vec<PermId>,
    /// an Aura put onto the battlefield without being cast (Zur): placed by its card code
    pub aura_put: bool,
    /// Uro, Titan of Nature's Wrath is entering by escape: it isn't sacrificed (Python's `g.uro_escaping`)
    pub uro_escaping: bool,
    /// the last removal: (card, owner, kind, who removed it)
    pub last_removed: Option<(Option<CardId>, PlayerId, Sym, Option<PlayerId>)>,
    /// wipes resolved so far: creatures destroyed together die simultaneously
    pub batch: u32,
    /// Marchesa's return triggers are in play
    pub marchesa_on: bool,
    /// Chatterfang doesn't add Squirrels (its own tokens)
    pub no_fang: bool,
    /// a permanent with compiled abilities has been on the battlefield (the interpreter is active)
    pub dsl_on: bool,
    /// some deck holds a creature land (Dryad Arbor), or one entered: `creature_field` then looks among the lands too
    pub land_creatures: bool,
    /// how deep the ability language's triggers are nested (MAX_DEPTH stops runaway chains)
    pub dsl_depth: u32,
    /// creatures with a power/toughness rule of their own (card code; Python's `g.selfpt`)
    pub selfpt: bool,
    /// a Thran Weaponry activation resolved this game (the gate that turns on the read of its pump, `impls/kr_weaponry.rs`)
    pub pump_live: bool,
    /// blocking creatures in the combat being resolved
    pub blocking: Vec<PermId>,
    /// a fog this turn (Spore Frog): no combat damage
    pub fog: Option<TurnStamp>,
    /// "end the combat phase" (Mandate of Peace) was cast: the current combat skips its remaining steps (cleared by `combat`)
    pub end_combat: bool,
    /// Arachnogenesis: combat damage from non-Spider creatures is prevented this turn
    pub fog_spiders: Option<TurnStamp>,
    /// --- Tiers 4/5 (winota): creatures without flying can't block this turn (Sundering Eruption)
    pub ground_noblock: Option<TurnStamp>,
    /// day and night (Infestation Expert): 0 neither, 1 day, 2 night
    pub day_night: u8,
    /// the player whose turn began last (day and night look at the turn before)
    pub dn_last: Option<PlayerId>,
    /// Impractical Joke: damage can't be prevented this turn
    pub no_prevent: Option<TurnStamp>,
    /// attacking creatures card code made during attack triggers (Python returns them from CI.fire)
    pub new_attackers: Vec<PermId>,
    /// t0-zurgo: every attacking creature and the player it attacks (set when attackers are declared; new attackers add theirs)
    pub atk_targets: Vec<(PermId, PlayerId)>,
    /// practice mode: (attacker, planeswalker) pairs the person declared; the AI computes its own (`walker_attacks`)
    pub human_walker_atk: Vec<(PermId, PermId)>,
    /// t0-zurgo: `enter_no` when the current turn began (tokens with a larger `born` entered this turn)
    pub turn_enter: u32,
    /// the game ran out of engine steps (a runaway loop) and was stopped
    pub stopped: bool,
    /// a game with one player and no opponents to beat (Python's `goldfish`)
    pub goldfish: bool,
    /// Garland, Royal Kidnapper's steals are in play (Python's `g.garland`)
    pub garland: bool,
    /// Control-changing effects that last while a player controls an anchor permanent.
    pub control_links: Vec<ControlLink>,
    /// Garland's steals: (who took it, the creature, the player it came from, the round it was taken)
    pub garland_list: Vec<(PlayerId, PermId, PlayerId, u32)>,
    /// Marchesa's returns at the next end step: (the player it returns for, the card, its owner)
    pub marchesa_due: Vec<(PlayerId, CardId, PlayerId)>,
    /// extra turns waiting (the last queued plays first): (who takes it, whether that player loses at its end step)
    pub extra_turns: Vec<(PlayerId, bool)>,
    /// the player whose current turn is one that ends in a loss (Final Fortune, Last Chance)
    pub doomed_turn: Option<PlayerId>,
    /// Memory Jar: the hands set aside, returned at the end step
    pub jar_due: Vec<(PlayerId, Vec<CardId>)>,
    /// --- Tiers 4/5 (urza-yawgmoth): Nine-Lives Familiar returns at the next end step: (controller, card, revival
    /// counters it returns with)
    pub t45_due: Vec<(PlayerId, CardId, i64)>,
    /// --- Tiers 1/2 (lathril): behold costs paid: (the spell, the card it exiled), so the card returns when the
    /// permanent leaves (Champions of the Perfect)
    pub beheld: Vec<(CardId, CardId)>,
    /// --- Tiers 1/2 (kaalia-sythis): Avacyn, Angel of Horror and Liesa's returns at the next end step: (controller,
    /// card, owner, to its owner's hand rather than the battlefield)
    pub t12_due: Vec<(PlayerId, CardId, PlayerId, bool)>,
    /// Avacyn / Liesa died in a wipe: (controller, the wipe's batch, Liesa) for the creatures dying with them
    pub t12_batch: Vec<(PlayerId, u32, bool)>,
    /// Valgavoth, Terror Eater: the one these lists belong to; the cards exiled with it (card, owner); the cards in
    /// opponents' graveyards it has seen; the cards cast through it that go back to their owner's graveyard
    pub t12_valg: Option<PermId>,
    pub t12_void: Vec<(CardId, PlayerId)>,
    pub t12_kept: Vec<(CardId, PlayerId)>,
    pub t12_pass: Vec<(CardId, PlayerId)>,
    /// a Serra's Emissary has entered this game (combat and blocks look for it from then on)
    pub t12_emissary: bool,
    /// --- Tiers 1/2 (brago-meren): creature cards put into a graveyard (died, milled, discarded, surveilled, searched
    /// for) and not seen to leave it since; `zones::enter` reads it (Twilight Diviner: "entered from a graveyard")
    pub t12_gy: Vec<CardId>,
    /// the wipe resolving now (its `batch` number), if any: creatures dying in it die together (Python's `g.batch`
    /// while not None)
    pub cur_batch: Option<u32>,
    /// --- T3b (2026-12-11): permanents with a compiled non-self "dies" trigger that left the battlefield in a wipe, with the
    /// wipe (`cur_batch`): the later deaths of the same wipe still trigger them (CR 603.10a; `dsl::fire_inner`). Cleared by the
    /// next "dies" event outside any wipe
    pub batch_dead_listeners: Vec<(u32, PermId)>,
    /// --- T3b: permanents created (`new_perm`) while a wipe was resolving, with that wipe's number (`cur_batch`): an undying,
    /// persist or Mikaeus return, a token, a copy. They come into existence after the wipe's deaths, so they do not see them
    /// (CR 603.10a; `dsl::fire_inner` skips them as sources for the wipe's later "dies" events). Cleared with
    /// `batch_dead_listeners`. Assumption: nothing enters during a wipe that the rules put before it. A response to the
    /// wipe (`ai::wipe_response`, which `removal::apply_wipe_inner` asks inside `cur_batch`) that put a permanent onto the
    /// battlefield, such as a flash Dictate of Erebos, would be recorded here and miss the deaths; none does today
    pub batch_entered: Vec<(u32, PermId)>,
    /// permanents with hand-written card code, in entry order (Python's `g.hooks`)
    pub hooks: Vec<PermId>,
    pub stack: Vec<StackItem>,
    /// practice mode: >0 while the person is responding with something on the stack (Python's `g.responding`)
    pub responding: u32,
    /// items ever put on the stack: tells whether a player with priority did something; also the next item's id
    pub stack_pushes: u32,
    /// 'probe' while finding out which pending triggers really trigger (Python's `trig_mode`)
    pub trig_probe: bool,
    /// the stack item of the trigger being resolved (by id)
    pub trig_current: Option<u32>,
    /// the spell or ability now being announced or resolved, 0 for none: a permanent it targets "becomes the target"
    /// of it once (`new_object`)
    pub object: ObjectId,
    /// the last number `new_object` gave out
    pub objects: ObjectId,
    /// the source and controller of the hook trigger being probed or resolved (`hooks::trigger_controller`)
    pub trig_ctl: Option<(PermId, PlayerId)>,
    /// the abilities of the multi-ability hook being resolved that it may run (0 = all): `Trigger::abs`, set by
    /// `stack::call` (`stack::trigger_ability_window`)
    pub trig_abs: u8,
    /// the windows of a multi-ability hook reached so far by the probe being run (`stack::trigger_ability_window`)
    pub probe_wins: Vec<(u8, crate::flow::Probe)>,
    /// tests only: every batch of triggers takes the stack path (a priority round on each), as if an ability answer or a
    /// person were at the table (`stack::abilities_answered`)
    pub force_stack_path: bool,
    /// the choice the hook trigger being resolved made as it went on the stack (`Trigger::choice`), set by `stack::call`
    /// and taken by the hook's `stack::target_window`
    pub trig_choice: Option<Box<crate::engine::choice::TrigChoice>>,
    /// the engine's choose pass is running a hook (`stack::choose_on`): a probe that may ask a person and must choose
    pub trig_choosing: bool,
    /// a probe reached a `stack::target_window` (the audit checks the hook is in `impls::push_choice`)
    pub probe_chooses: bool,
    /// the choices already made in the choose pass being run, for an AI that spreads its targets
    /// (`choice::pending_choices`)
    pub trig_pending: Vec<crate::engine::choice::TrigChoice>,
    /// the production flag of T-tgt: false (until its flip PR) keeps the no-response path's old timing (each hook chooses
    /// as its trigger resolves) and the AI's legacy "skip a bad mandatory target"; the stack path chooses at push either way
    pub ttgt_full: bool,
    /// the number of discard events so far (`zones::discard_held` numbers each one; an entry of `discard_pending` carries it)
    pub discard_events: u32,
    /// the discard event of the `Event::Discard` trigger being probed or resolved (0: none), set by the hook dispatch
    pub discard_ev: u32,
    /// the draw ordinal (the player's nth card this turn, counted as it was drawn) of the `Event::Draw` trigger being
    /// probed or resolved, set by the hook dispatch (0: none)
    pub draw_ord: u32,
    /// ids of trigger items that have a copy which resolved (Peter Parker's Camera): the hook runs its effect again
    /// for each, before the original (`stack::take_copies`)
    pub trig_copies: Vec<u32>,
    /// the counterspell that countered the last spell (Python's `LAST_COUNTER`)
    pub last_counter: Option<CardId>,
    /// Hullbreaker Horror bounced the spell instead of countering it
    pub bounced_spell: bool,
    /// a spell made uncounterable by Mistrise Village: (card, turn)
    pub unc_cast: Option<(CardId, TurnStamp)>,
    /// practice mode: the person paid for a counterspell from their pool
    pub free_counter: bool,
    /// practice mode: a person's Mystic Confluence modes, set as it is cast and used as it resolves: (counter modes,
    /// creatures to return, cards to draw) (`human::confluence`)
    pub confluence: Option<(u32, Vec<PermId>, u32)>,
    pub trig_queue: Vec<crate::hooks::Trigger>,
    /// > 0 while a spell or effect is resolving: its triggers wait until it's done
    pub resolving: u32,
    pub draining_copy: Option<u32>,
    /// engine steps taken, and allowed (Python's `work`, `work_cap`; see `tick`)
    pub work: u64,
    pub work_cap: u64,
    /// look-ahead copies: stop once the table has this many permanents
    pub board_cap: Option<usize>,
    /// a copy being played forward by the look-ahead
    pub in_search: bool,
    /// Jeska's Will always adds mana (the Underworld Breach line, impls/breach_line.rs)
    pub jeska_mana: bool,
    /// the Breach line's dry run worked only without its setup casts (Laboratory Maniac, Birgi, Jeska's Will)
    pub line_no_setup: bool,
    /// the Breach line's dry run for a position: (its turn, the position's numbers, does it finish the table)
    pub breach_dry: Option<(TurnStamp, Vec<u32>, bool)>,
    /// --- ai-fix: E: in a look-ahead copy, the deciding player's own-turn count when the playout began (a win scores
    /// by how many of its own turns later it came)
    pub search_from: u32,
    /// play-by-play lines when tracing a game (`--trace`)
    pub log: Option<Vec<String>>,
    /// practice mode's people; a copy of the game never has any (see `control::Humans`)
    pub humans: Humans,
    /// practice mode: the session's log sink and abort flag (a copy has none)
    pub link: Link,
    /// practice mode: the real game's look-ahead decisions, recorded and replayed (a copy has none)
    pub search_tape: crate::ai::tape::TapeSlot,
    /// the X paid for the last X spell (card code that reads it: Walking Ballista ...)
    pub last_x: i32,
    /// creatures dealt damage this turn: (the creature, the turn) (Rooftop Assassin); cleared of old turns on write
    pub dmg_marks: Vec<(PermId, TurnStamp)>,
    /// the order each person chose for their simultaneous triggers last time (practice mode; Python's `trig_orders`)
    pub trig_orders: Vec<(Sym, Vec<String>)>,
    /// a look-ahead copy playing out one attack plan: (defender, 'filtered' | 'all' | 'none')
    pub forced_attack: Option<(PlayerId, Sym)>,
    /// the Ur-Dragon seat's Twinflame release proved an all-out attack on one opponent: (the seat, its `turns` count when
    /// the copies entered, the opponent, the lethal estimate's margin on that opponent right after the copies entered:
    /// damage counted minus life, `i64::MAX` when it did not count it). The seat's first combat that turn takes it when
    /// it still holds (`mine::release_plan`); `continue_turn` clears it after the combat; a look-ahead copy that resumes
    /// after combat keeps it, unused, and the seat-and-turn key drops it at the next combat that asks. Never set inside
    /// a look-ahead copy.
    pub release_attack: Option<(PlayerId, u32, PlayerId, i64)>,
    /// look-ahead decisions taken in this game, and engine steps its playouts used (the per-game caps)
    pub search_n: u32,
    pub search_work: u64,
    /// creature lands animated until the start of the next turn: (controller, the creature, the land)
    /// (lands.animate, revert_animated)
    pub animated: Vec<(PlayerId, PermId, PermId)>,
    /// the Auras that make a permanent a land, oldest first: (Aura, permanent, `rem` kind)
    pub land_auras: Vec<(PermId, PermId, Sym)>,
    /// practice mode: artifacts a person's Karn, the Great Creator (+1) made creatures until their next turn: (the player
    /// whose next turn ends it, the artifact, its power and toughness before)
    pub karn_anim: Vec<(PlayerId, PermId, i32, i32)>,
    /// a combo's last pieces are being cast (combos.attempt): Thassa's Oracle waits for the exile spell
    pub combo_spell: bool,
    /// the self-deck line (`impls::karn_gilded_selfdeck`) is casting this exile spell for this player: its resolution, and a
    /// copy's, does the card's effect (set around the cast and restored after, like `combo_spell`)
    pub exile_intent: Option<(PlayerId, CardId)>,
    /// Gifts Ungiven cast by the Doomsday line (`impls::doomsday`, the novel piles) for this player: its pile tutor offers
    /// up to four cards (`engine::tutors::pile_tutor`); None = a plain cast
    pub gifts_intent: Option<(PlayerId, CardId)>,
    /// practice mode: a batch of tokens or a loop is making a person's "deals damage to any target" triggers (Terror of
    /// the Peaks ...): the person is asked once whether to aim them all at one target (`human::choices::DamageBatch`)
    pub damage_batch: Option<crate::human::choices::DamageBatch>,
    /// Tier 6: the player now going for a combo (set around `combos::attempt`): opponents answer its steps as wins
    pub t6_going: Option<PlayerId>,
    /// --- ai-planner: a line planner's copy of the game, played for this player: nobody else takes priority (the
    /// planner reads the table through `go_ok`, as the real game does, and never through the opponents' hidden hands)
    pub plan_for: Option<PlayerId>,
    /// Karn, the Great Creator + Mycosynth Lattice: the player whose lock is on
    pub lattice_lock: Option<PlayerId>,
    /// Coat of Arms has entered (partials.coat_bonus applies)
    pub coat: bool,
    /// Bloodline Keeper has entered (partials.lineage_bonus applies)
    pub lineage: bool,
    /// partials.coat_bonus's cache: (bf_ver, each creature's bonus), as Python's `g.coat_cache`
    pub coat_cache: std::cell::RefCell<Option<(u64, Vec<(PermId, i32)>)>>,
    /// the colours the hybrid symbols of a card were last priced at (engine::hybrid; per game, never shared)
    pub hybrid_paid: std::cell::RefCell<std::collections::HashMap<CardId, String>>,
    /// the stack item a counterspell is being weighed or paid against (`stack::stack_mv` reads its X: two of one card
    /// may be on the stack)
    pub answered: std::cell::Cell<Option<u32>>,
    /// some seat's deck holds Leyline of the Guildpact (set in `Game::new`); false: `chars::leyline` skips its scan
    pub leyline_deck: bool,
    /// some seat's deck holds Eldrazi Monument (set in `Game::new`); false: every Monument-aware AI read is skipped
    pub monument_deck: bool,
    /// Return the Favor is being cast (it doesn't copy itself): Python's `g.in_rtf`
    pub in_rtf: bool,
    /// how deep Chatterfang's Squirrels for artifact tokens are nested (t3: a token loop stops at 10)
    pub chatter_depth: u32,
    /// t2.blink: how deep blinks are nested (blink chains are combos, not loops: Python's `g.blink_depth`)
    pub blink_depth: u32,
    /// how deep Consecrated Sphinx draws are nested (two Sphinxes feed each other: t4's `g.sphinx_depth`)
    pub sphinx_depth: u32,
    /// how deep Sanguine Bond / Exquisite Blood are nested (t4's `g.bond_depth`)
    pub bond_depth: u32,
    /// creatures that died this turn while Mahadi, Emporium Master was out (t4's `g.deaths_turn`, current turn only)
    pub deaths_turn: Option<(TurnStamp, i32)>,
    /// The Eternal Wanderer's exiles, back at their owner's next end step: (owner, card) (zur's `g.zur_due`)
    pub zur_due: Vec<(PlayerId, CardId)>,
    /// the creature Restoration Angel's enter trigger blinks (Python's `g.resto_target`)
    pub resto_target: Option<PermId>,
    /// Eerie Interlude: (player, card) exiled until the beginning of the next end step (Python's `g.eot_returns`)
    pub eot_returns: Vec<(PlayerId, CardId)>,
    /// Palace Jailer: (the Jailer's controller, the link `common::link_exiled` made) for each creature exiled until an
    /// opponent becomes the monarch. It belongs to the game, not to the Jailer: the exile outlasts it.
    pub jailed: Vec<(PlayerId, Val)>,
    /// the Captain America precon's bookkeeping (impls/t0_captain.rs)
    pub t0c: crate::impls::t0_captain::T0c,
    /// --- Tiers 1/2 (lightpaws): Flickerform's exiles waiting for the next end step (impls/t12_lightpaws.rs)
    pub t12lp: crate::impls::t12_lightpaws::T12,
    /// --- ai-audit: the goldfish loss accounting of the deck under test (gf_audit.rs); None outside goldfish games
    /// and in look-ahead copies
    pub audit: Option<Box<crate::gf_audit::Audit>>,
    /// the trigger-probe audit (`stack::probe`): what each probe of a pending hook changed in the game. None in every
    /// simulation and in look-ahead copies; `testkit::play_audited` turns it on for the census test
    pub probe_audit: Option<Box<crate::engine::stack::ProbeAudit>>,
}

impl Game {
    pub fn new(
        db: Arc<CardDb>,
        registry: Arc<crate::hooks::Registry>,
        settings: Arc<Settings>,
        mut players: Vec<Player>,
        rng: Rng,
    ) -> Game {
        let land_creatures = players
            .iter()
            .any(|p| p.library.iter().chain(&p.hand).chain(&p.gy).any(|&c| db.get(c).land && db.get(c).creature));
        let novel: Vec<CardId> =
            ["Fblthp, Impossibly Lost", "Doctor Doom, Unrivaled", "Near-Death Experience", "Triskaidekaphile"]
                .iter()
                .filter_map(|n| db.id(n))
                .collect();
        for p in &mut players {
            p.start_life = settings.rules.life;
            p.life = settings.rules.life;
            p.novel_outlets = p.deck_names.iter().any(|c| novel.contains(c));
        }
        let work_cap = settings.game_work;
        let leyline_deck =
            db.id("Leyline of the Guildpact").is_some_and(|c| players.iter().any(|p| p.library.contains(&c)));
        let monument_deck = db.id("Eldrazi Monument").is_some_and(|c| players.iter().any(|p| p.library.contains(&c)));
        Game {
            db,
            settings,
            registry,
            players,
            perms: vec![],
            rng,
            round: 0,
            turn_round: 0,
            active: None,
            step: Step::Start,
            over: false,
            winner: None,
            wintype: None,
            elim: vec![],
            monarch: None,
            bf_ver: 0,
            auras: vec![],
            flutes: vec![],
            imprint: vec![],
            spear: None,
            pay_for: None,
            gy_now: None,
            keep_untapped: vec![],
            tap_cols: Colors::NONE,
            last_cast_etb: false,
            skip_etb: false,
            sac_reserved: None,
            rem_src: None,
            noregen: false,
            destroyer: None,
            thief_chain: vec![],
            cur_cast: None,
            cast_target: None,
            line_copy: None,
            attach_to: None,
            sac_snapshot: None,
            silence: None,
            locks_used: false,
            returns_turn: None,
            returns: IndexMap::new(),
            dying: None,
            exiling: None,
            leaving: None,
            left_copiers: vec![],
            died_turn: None,
            died_count: (None, 0),
            treasure_paid: 0,
            cast_treasure: None,
            mana_spent: 0,
            mana_colored: false,
            spent_keep: false,
            entering_spent: 0,
            entry_was_cast: false,
            resolving_src: None,
            enter_no: 0,
            changed: vec![],
            entered: vec![],
            lands_in: vec![],
            in_combat: vec![],
            aura_put: false,
            uro_escaping: false,
            last_removed: None,
            batch: 0,
            marchesa_on: false,
            no_fang: false,
            dsl_on: false,
            land_creatures,
            dsl_depth: 0,
            selfpt: false,
            pump_live: false,
            blocking: vec![],
            fog: None,
            end_combat: false,
            fog_spiders: None,
            ground_noblock: None,
            day_night: 0,
            dn_last: None,
            no_prevent: None,
            new_attackers: vec![],
            atk_targets: vec![],
            human_walker_atk: vec![],
            turn_enter: 0,
            stopped: false,
            goldfish: false,
            garland: false,
            control_links: vec![],
            garland_list: vec![],
            marchesa_due: vec![],
            extra_turns: vec![],
            doomed_turn: None,
            jar_due: vec![],
            t45_due: vec![],
            beheld: vec![],
            t12_due: vec![],
            t12_batch: vec![],
            t12_valg: None,
            t12_void: vec![],
            t12_kept: vec![],
            t12_pass: vec![],
            t12_emissary: false,
            t12_gy: vec![],
            cur_batch: None,
            batch_dead_listeners: vec![],
            batch_entered: vec![],
            hooks: vec![],
            stack: vec![],
            responding: 0,
            stack_pushes: 0,
            trig_probe: false,
            trig_current: None,
            object: ObjectId::default(),
            objects: ObjectId::default(),
            trig_ctl: None,
            trig_abs: 0,
            probe_wins: vec![],
            force_stack_path: false,
            trig_choice: None,
            trig_choosing: false,
            probe_chooses: false,
            trig_pending: vec![],
            ttgt_full: false,
            discard_events: 0,
            discard_ev: 0,
            draw_ord: 0,
            trig_copies: vec![],
            last_counter: None,
            bounced_spell: false,
            unc_cast: None,
            free_counter: false,
            confluence: None,
            trig_queue: vec![],
            resolving: 0,
            draining_copy: None,
            work: 0,
            work_cap,
            board_cap: None,
            in_search: false,
            jeska_mana: false,
            line_no_setup: false,
            breach_dry: None,
            search_from: 0, // --- ai-fix: E
            log: None,
            humans: Humans::none(),
            link: Link::default(),
            search_tape: Default::default(),
            last_x: 0,
            dmg_marks: vec![],
            trig_orders: vec![],
            forced_attack: None,
            release_attack: None,
            search_n: 0,
            search_work: 0,
            animated: vec![],
            land_auras: vec![],
            karn_anim: vec![],
            combo_spell: false,
            exile_intent: None,
            gifts_intent: None,
            damage_batch: None,
            t6_going: None,
            plan_for: None, // --- ai-planner
            lattice_lock: None,
            coat: false,
            lineage: false,
            coat_cache: std::cell::RefCell::new(None),
            hybrid_paid: Default::default(),
            answered: Default::default(),
            leyline_deck,
            monument_deck,
            in_rtf: false,
            chatter_depth: 0,
            blink_depth: 0,
            sphinx_depth: 0,
            bond_depth: 0,
            deaths_turn: None,
            zur_due: vec![],
            resto_target: None,
            eot_returns: vec![],
            jailed: vec![],
            t0c: Default::default(),
            t12lp: Default::default(),
            audit: None, // --- ai-audit
            probe_audit: None,
        }
    }

    pub fn player(&self, p: PlayerId) -> &Player {
        &self.players[p.index()]
    }

    pub fn player_mut(&mut self, p: PlayerId) -> &mut Player {
        &mut self.players[p.index()]
    }

    pub fn perm(&self, m: PermId) -> &Perm {
        &self.perms[m.index()]
    }

    pub fn perm_mut(&mut self, m: PermId) -> &mut Perm {
        &mut self.perms[m.index()]
    }

    /// Python's `g.opps(p)`: the other living players, in seat order
    pub fn opps(&self, p: PlayerId) -> impl Iterator<Item = PlayerId> + '_ {
        self.players.iter().filter(move |q| q.alive && q.id != p).map(|q| q.id)
    }

    /// Python's `g.after(p)`: every other seat, in turn order starting after p
    pub fn after(&self, p: PlayerId) -> impl Iterator<Item = PlayerId> + '_ {
        let n = self.players.len();
        (1..n).map(move |k| PlayerId(((p.index() + k) % n) as u8))
    }

    /// damage can't be prevented this turn (Impractical Joke)
    pub fn unpreventable(&self) -> bool {
        self.no_prevent == Some(self.turn_stamp())
    }

    /// note that creature `m` was dealt damage this turn
    pub fn mark_damaged(&mut self, m: PermId) {
        let ts = self.turn_stamp();
        self.dmg_marks.retain(|x| x.1 == ts);
        if !self.dmg_marks.iter().any(|x| x.0 == m) {
            self.dmg_marks.push((m, ts));
        }
    }

    /// was creature `m` dealt damage this turn?
    pub fn was_damaged_now(&self, m: PermId) -> bool {
        let ts = self.turn_stamp();
        self.dmg_marks.iter().any(|x| x.0 == m && x.1 == ts)
    }

    /// the card of m as the resolving ability of m reads it: its own card, abilities lost since or not (CR 113.7a).
    /// Nothing else reads through a loss: statics, mana, keywords and other triggers ask `Perm::ability_cd`
    pub fn own_cd(&self, m: PermId) -> Option<CardId> {
        let x = self.perm(m);
        if self.resolving_src == Some(m) { x.cd } else { x.ability_cd() }
    }

    pub fn turn_stamp(&self) -> TurnStamp {
        TurnStamp { round: self.round, active: self.active }
    }

    /// Do the cast checks (`engine::cast::castable`) have anything to look at: a hooked card, or a cast lock / split
    /// second ever used this game. Callers that skip `castable` when nothing could forbid a cast gate on this.
    pub fn cast_checks(&self) -> bool {
        !self.hooks.is_empty() || self.locks_used
    }

    /// One engine step (Python's `tick`): a game, or a look-ahead copy, that runs past its budget stops.
    pub fn tick(&mut self) -> crate::flow::Res {
        self.work += 1;
        if self.link.abort.is_some() && self.link.aborted() {
            return Err(crate::flow::Stop::Cancelled);
        }
        if self.work > self.work_cap {
            return Err(crate::flow::Stop::OutOfWork);
        }
        if let Some(cap) = self.board_cap
            && self.players.iter().map(|q| q.perms.len()).sum::<usize>() > cap
        {
            return Err(crate::flow::Stop::OutOfWork);
        }
        Ok(())
    }

    /// A new permanent of `cd` (or a token, `cd` None) for player p: put in the arena, not yet on the battlefield
    /// (the engine's `enter` does that). Python's `Perm.__init__`.
    pub fn new_perm(&mut self, p: PlayerId, cd: Option<CardId>, token_name: Sym, pow: i32, tgh: i32) -> PermId {
        let id = PermId(self.perms.len() as u32);
        let mut m = Perm {
            id,
            cd,
            owner: p,
            orig: p,
            token: cd.is_none(),
            name: token_name,
            tapped: false,
            sick: true,
            pow,
            tgh,
            fly: false,
            dt: false,
            vig: false,
            lifelink: false,
            plus: 0,
            undying: false,
            army: false,
            warrior: false,
            noatk: false,
            phased: false,
            attached: None,
            age: 0,
            neutered: false,
            is_cmd: false,
            phys: None,
            under: None,
            temp: false,
            loyalty: None,
            loyalty_used: None,
            colors: Colors::NONE,
            ttypes: vec![],
            data: PermData::default(),
            born: 0,
            on_bf: false,
            eot_pt: (0, 0),
            eot_kw: vec![],
            exc: CopyExc::default(),
            before_copy: None,
            land_was: None,
            changes: None,
        };
        if let Some(c) = cd {
            use crate::tag::Tag;
            let d = self.db.get(c);
            let t = &d.tags;
            m.name = crate::sym::intern(&d.name);
            m.pow = d.pow;
            m.tgh = d.tgh;
            m.fly = t.has(Tag::Fly);
            m.dt = t.has(Tag::Dt);
            m.vig = t.has(Tag::Vig);
            m.lifelink = t.has(Tag::Lifelink);
            m.warrior = t.has(Tag::Warrior);
            m.noatk = t.has(Tag::Noatk);
        }
        self.perms.push(m);
        if let Some(b) = self.cur_batch {
            self.batch_entered.push((b, id)); // created inside a wipe: see `batch_entered`
        }
        id
    }

    /// A land put onto p's battlefield, without its enter effects (the engine's land play adds those).
    pub fn add_land_entering(&mut self, p: PlayerId, cd: CardId, tapped: bool) -> PermId {
        self.add_land(p, cd, tapped)
    }

    pub fn add_land(&mut self, p: PlayerId, cd: CardId, tapped: bool) -> PermId {
        // --- Tiers 1/2 (windgrace): Spelunking, "lands you control enter untapped"
        let tapped = tapped && !crate::impls::t12_windgrace::lands_enter_untapped(self, p);
        // a land is a permanent in the one arena, on the battlefield at once; it is listed in `Player::lands`
        let id = self.new_perm(p, Some(cd), crate::sym::intern(""), 0, 0);
        let d = self.db.get(cd);
        // a creature land (Dryad Arbor) has a creature's size
        let size = d.creature.then_some((d.pow, d.tgh));
        let d_creature = d.creature;
        self.land_creatures |= d_creature;
        let x = self.perm_mut(id);
        x.tapped = tapped;
        x.sick = d_creature; // a creature land (Dryad Arbor) came under p's control now (302.6)
        x.on_bf = true;
        if let Some((pw, th)) = size {
            (x.pow, x.tgh) = (pw, th);
        }
        if !self.dsl_on && crate::dsl::land_live(self.db.get(cd)) {
            self.dsl_on = true; // its compiled abilities run (Phase 3), as zones::enter does for other permanents
        }
        self.player_mut(p).lands.push(id);
        let st = self.turn_stamp();
        self.lands_in.retain(|e| e.0 == st);
        self.lands_in.push((st, id));
        id
    }

    /// Is l a land that is a creature too (Dryad Arbor), listed among the lands alone? False for every permanent that is
    /// no land. A creature token that is a land is listed among the permanents as well, so it is not one of these.
    pub fn is_land_creature(&self, l: PermId) -> bool {
        let x = self.perm(l);
        !x.token
            && x.cd.is_some_and(|c| {
                let d = self.db.get(c);
                d.creature && (d.land || self.player(x.owner).lands.contains(&l))
            })
            && self.is_creature(l)
    }

    /// The one walk over the permanents of p that may be creatures: its nonland permanents, then the creature lands
    /// among its lands. Everything that looks for creatures goes through this (and still asks `is_creature`).
    pub fn creature_field(&self, p: PlayerId) -> impl Iterator<Item = &PermId> + Clone {
        let q = self.player(p);
        let lands: &[PermId] = if self.land_creatures { &q.lands } else { &[] };
        q.perms.iter().chain(lands.iter().filter(move |&&l| self.is_land_creature(l)))
    }

    /// a new spell or ability: what it targets becomes its target once (ward, Phantasmal Image)
    pub fn new_object(&mut self) {
        self.objects.0 += 1;
        self.object = self.objects;
    }

    /// The permanent as it will be again: what Song of the Dryads or Imprisoned in the Moon made a land of keeps its own
    /// state (printed face, marks, until-end-of-turn changes) here until the Aura leaves; any other permanent is this
    /// itself. Also its copiable values (CR 707.2): what an Aura's "is a land" makes of it is no part of them.
    ///
    /// Everything that reads what a permanent was, or ends an effect on it, goes through this pair; what happens to the
    /// permanent while it is a land (controller, tapped, counters, leaving) is on `perm`.
    pub fn printed(&self, m: PermId) -> &Perm {
        let x = self.perm(m);
        x.land_was.as_ref().map_or(x, |w| &w.perm)
    }

    /// the Aura or Equipment `a` becomes attached to `host`: it receives a new timestamp (CR 613.7e); attached where
    /// it already is, nothing happens (701.3b)
    pub fn attach(&mut self, a: PermId, host: PermId) {
        if self.perm(a).attached != Some(host) {
            let at = crate::engine::remade::stamp(self);
            let x = self.perm_mut(a);
            x.data.set(DataKey::AttachedAt, Val::Int(i64::from(at)));
            x.attached = Some(host);
        }
    }

    /// `printed`, to change it
    pub fn printed_mut(&mut self, m: PermId) -> &mut Perm {
        let x = &mut self.perms[m.index()];
        match x.land_was {
            Some(ref mut w) => &mut w.perm,
            None => x,
        }
    }

    /// run f with m as it will be again, in `perm` itself: for what m's printed card does as m leaves the battlefield
    /// while it is a land
    pub fn as_it_was<T>(&mut self, m: PermId, f: impl FnOnce(&mut Game) -> T) -> T {
        let Some(mut w) = self.perms[m.index()].land_was.take() else { return f(self) };
        let now = &self.perms[m.index()];
        (w.perm.owner, w.perm.on_bf, w.perm.tapped, w.perm.attached) = (now.owner, now.on_bf, now.tapped, now.attached);
        std::mem::swap(&mut w.perm, &mut self.perms[m.index()]);
        let r = f(self);
        std::mem::swap(&mut w.perm, &mut self.perms[m.index()]);
        self.perms[m.index()].land_was = Some(w);
        r
    }

    /// a mark on the permanent, set while it was a land or before
    pub fn mark(&self, m: PermId, k: DataKey) -> Option<&Val> {
        self.perm(m).data.get(k).or_else(|| self.printed(m).data.get(k))
    }

    /// take such a mark off
    pub fn unmark(&mut self, m: PermId, k: DataKey) -> Option<Val> {
        let now = self.perm_mut(m).data.remove(k);
        let was = self.printed_mut(m).data.remove(k);
        now.or(was)
    }

    /// p's permanents, and those of p's lands that an Aura made lands of: every permanent of p's that a clean-up or a
    /// delayed trigger can concern
    pub fn field(&self, p: PlayerId) -> Vec<PermId> {
        let q = self.player(p);
        let mut out = q.perms.clone();
        if !self.land_auras.is_empty() {
            out.extend(q.lands.iter().copied().filter(|&l| self.perm(l).land_was.is_some()));
        }
        out
    }

    /// run f as a spell or ability of its own (a copy: CR 707.10) and come back to the one being carried out
    pub fn as_new_object<T>(&mut self, f: impl FnOnce(&mut Game) -> T) -> T {
        self.keep_object(|g| {
            g.new_object();
            f(g)
        })
    }

    /// run f (a response, a nested trigger) and come back to the spell or ability that was being carried out
    pub fn keep_object<T>(&mut self, f: impl FnOnce(&mut Game) -> T) -> T {
        let prev = self.object;
        let r = f(self);
        self.object = prev;
        r
    }

    /// m entered the battlefield this turn (`Game::entered`)
    pub fn note_entered(&mut self, m: PermId) {
        let st = self.turn_stamp();
        self.entered.retain(|e| e.0 == st);
        self.entered.push((st, m));
    }

    /// Is m a creature now (Python's `Perm.creature`): layer 4 of the characteristics pass, `chars::is_creature`.
    #[inline]
    pub fn is_creature(&self, m: PermId) -> bool {
        crate::engine::chars::is_creature(self, m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sym::intern;

    pub fn four_seat_game() -> Game {
        let t1: Vec<&str> = crate::testkit::decks()
            .iter()
            .filter(|d| d.tier.as_deref() == Some("t1"))
            .take(3)
            .map(|d| &*d.key)
            .collect();
        crate::testkit::table(&["sauron", t1[0], t1[1], t1[2]])
    }

    #[test]
    fn a_table_of_four_is_seated_with_full_libraries() {
        let g = four_seat_game();
        assert_eq!(g.players.len(), 4);
        for p in &g.players {
            assert_eq!(p.library.len() + 1, p.deck_names.len(), "{}", p.key);
            assert!(!p.library.contains(&p.cmd), "the commander starts in the command zone");
            assert_eq!(p.life, 40);
        }
        assert_eq!(g.after(PlayerId(2)).collect::<Vec<_>>(), vec![PlayerId(3), PlayerId(0), PlayerId(1)]);
    }

    #[test]
    fn a_new_permanent_takes_its_cards_stats_and_keywords() {
        let mut g = four_seat_game();
        let atraxa = g.db.id("Atraxa, Grand Unifier").unwrap();
        let m = g.new_perm(PlayerId(0), Some(atraxa), intern("Token"), 1, 1);
        let p = g.perm(m);
        assert_eq!(
            (p.name, p.pow, p.tgh, p.fly, p.dt, p.vig, p.lifelink),
            ("Atraxa, Grand Unifier", 7, 7, true, true, true, true)
        );
        assert!(g.is_creature(m));
        let z = g.new_perm(PlayerId(1), None, intern("Zombie"), 2, 2);
        assert!(g.perm(z).token && g.is_creature(z));
        assert_ne!(m, z);
    }

    #[test]
    fn per_card_state_reads_like_python_dicts() {
        let mut d = PermData::default();
        assert!(!d.truthy(DataKey::Lore));
        d.set(DataKey::Lore, Val::Int(2));
        d.set(DataKey::Lore, Val::Int(3));
        assert_eq!(d.int(DataKey::Lore), 3);
        assert!(d.truthy(DataKey::Lore));
        assert_eq!(d.remove(DataKey::Lore), Some(Val::Int(3)));
        assert!(d.is_empty());
    }

    #[test]
    fn running_out_of_steps_stops_the_game() {
        let mut g = four_seat_game();
        g.work_cap = 3;
        assert!(g.tick().is_ok() && g.tick().is_ok() && g.tick().is_ok());
        assert_eq!(g.tick(), Err(crate::flow::Stop::OutOfWork));
    }
}
