//! Python's `cards/impl/combos.py`: combos for the opponent pools. A combo is assembled from pieces; when a player
//! has everything it needs, the AI goes for it: any spell still to be cast goes through the normal counter window,
//! then each opponent gets one chance to answer a key piece with instant-speed removal (or with a counter / ability
//! counter where noted). If nothing stops it, the loop is executed abstractly: the player wins (or, for locks, the
//! lock applies).
//!
//! Opponents value the pieces of a combo that is one step from completion much higher (removal, counterspells), and
//! combo decks get tutor wish lists for their missing pieces. search.deck_combos and search.combo_progress (the
//! look-ahead's reading of a combo in the making) are here too.

use crate::ai::hand_key; // --- phase4-hand-off
use crate::ai::plans::DRAIN_PAYOFFS;
use crate::ai::prereq;
use crate::cards::{CardDb, Colors};
use crate::engine::cast::{cast_allowed, castable};
use crate::engine::cost::Cost;
use crate::engine::hooks::hooked;
use crate::engine::life::{check_state, lose_life, prevents_damage};
use crate::engine::mana::{can_pay, can_pay_price, can_pay_with_rituals, cost_of, cost_of_x, pay, pay_price}; // --- ai-fix: C
use crate::engine::removal::legal_targets;
use crate::engine::repl;
use crate::engine::reserve::{self, Later};
use crate::engine::stack::{ability_run_w, ability_window, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{has, pval, stopped, untargetable};
use crate::engine::zones::{Enter, die, draw, enter, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::line_check::{self as check, Takes, TakesFn};
use crate::rng::Rng;
use crate::state::{Ctx, DataKey, Game, Step as TurnStep, Val};
use crate::tag::Tag;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::LazyLock;

/// what a combo's `ready` finds: (ready, its key permanents, the cards still to cast from hand)
pub type Ready = (bool, Vec<PermId>, Vec<CardId>);

const NOT_READY: fn() -> Ready = || (false, vec![], vec![]);

/// combos.Combo: groups of card names (one of each group is needed); `ready` checks the position; `mana` is paid
/// for the loop; `finish` is what happens (None: p wins); `xcost`: mana spent on X for X spells cast as part of the
/// combo (Walking Ballista needs X >= 1 to survive)
pub struct Combo {
    pub name: &'static str,
    pub groups: &'static [&'static [&'static str]],
    pub ready: fn(&Game, PlayerId) -> Ready,
    pub mana: (u32, &'static str),
    pub finish: Option<fn(&mut Game, PlayerId) -> Res>,
    pub xcost: &'static [(&'static str, u32)],
    /// the steps of the line, each with its own answer window (empty: the old single window at the end)
    pub steps: &'static [Step],
    /// which opponents the line takes out as the board stands (None: it takes nobody out by itself, a lock or a board
    /// that grows). `ready` is false when it takes out nobody and has no other use
    pub takes: Option<TakesFn>,
}

impl Combo {
    fn x_for(&self, name: &str) -> u32 {
        self.xcost.iter().find(|x| x.0 == name).map_or(0, |x| x.1)
    }
}

/// how the opponents may answer a step of a combo
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepKind {
    /// a spell: `run` casts it (normal counter window, as any spell); false if it was countered or can't be cast
    Spell,
    /// a triggered ability: its cost is paid, it goes on the stack with `src` as its source (the ability-answer
    /// path: Ertai, Louisoix, Tidebinder, Stifle-likes), and `run` is its effect if it resolves
    Trigger,
    /// an activated ability: as Trigger (`ability_window`)
    Ability,
    /// an equip ability (model-gaps-a4): as Ability, but the ability is a stack object the others can copy (Peter Parker's
    /// Camera, Rings of Brighthearth): `stack::ability_run_w` runs `run` once for each copy that resolved, then for it
    Equip,
    /// a permanent that must survive: `run` happens, then each opponent may remove or bounce one of `keys` at instant
    /// speed (`interrupted`)
    Permanent,
    /// something the real engine does with its own windows (a cast Godo's enter trigger, a copy's enters effect):
    /// `run` makes it happen and answers whether it came out as the line needs
    Engine,
}

/// one step of a combo's line (see `Combo::steps`): an answered step stops the combo
#[derive(Clone, Copy)]
pub struct Step {
    pub label: &'static str,
    pub kind: StepKind,
    /// Trigger / Ability: the permanent the ability belongs to
    pub src: fn(&Game, PlayerId) -> Option<PermId>,
    /// Trigger / Ability: the cost, paid before the ability goes on the stack
    pub pay: (u32, &'static str),
    pub run: fn(&mut Game, PlayerId) -> Res<bool>,
    /// Permanent: what opponents may answer, looked up after `run`
    pub keys: fn(&Game, PlayerId) -> Vec<PermId>,
    /// what `run` will pay, in order (only what no later step's bill names), read from the position before the step:
    /// the payments before it leave this payable (`reserve::keeping`). `pay` is not repeated here
    pub bill: fn(&Game, PlayerId) -> Vec<Later>,
}

impl Step {
    pub const fn billed(self, bill: fn(&Game, PlayerId) -> Vec<Later>) -> Step {
        Step { bill, ..self }
    }
}

pub fn no_bill(_g: &Game, _p: PlayerId) -> Vec<Later> {
    vec![]
}

/// the bill of a step that casts `c` from p's hand (nothing when it is not there to be cast)
pub fn spell_bill(g: &Game, p: PlayerId, c: Option<CardId>) -> Vec<Later> {
    // a card still to be cast: in hand, or a commander in the command zone
    let pl = g.player(p);
    c.filter(|&c| pl.hand.contains(&c) || (pl.is_commander(c) && pl.cmd_zone_of(c)))
        .map(|c| Later::spell(c, &cost_of(g, p, c)))
        .into_iter()
        .collect()
}

pub fn no_src(_g: &Game, _p: PlayerId) -> Option<PermId> {
    None
}

pub fn no_keys(_g: &Game, _p: PlayerId) -> Vec<PermId> {
    vec![]
}

pub fn done(_g: &mut Game, _p: PlayerId) -> Res<bool> {
    Ok(true)
}

/// every modeled combo, in order: `BASE` (Python's), then each Tier 6 module's slice. A new `t6_combos_*.rs` module
/// exports `pub static COMBOS: [Combo; N]` and is chained here (the index of a combo is its place in this list)
pub fn all() -> &'static [&'static Combo] {
    static ALL: LazyLock<Vec<&'static Combo>> = LazyLock::new(|| {
        BASE.iter()
            .chain(super::t6_combos_godo::COMBOS.iter())
            .chain(super::t6_combos_t6::COMBOS.iter())
            .chain(super::t6_combos_extra::COMBOS.iter())
            .chain(super::t3_marwyn::COMBOS.iter()) // --- Tier 3 (marwyn)
            .chain(super::t45_krenko::COMBOS.iter()) // --- Tiers 4/5 (krenko)
            .chain(super::t45_prosper::COMBOS.iter()) // --- Tiers 4/5 (prosper)
            .chain(super::t45_chulane_kinnan::COMBOS.iter()) // --- Tiers 4/5 (chulane-kinnan)
            .chain(super::t45_winota::COMBOS.iter()) // --- Tiers 4/5 (winota)
            .chain(super::t45_heliod_zur::COMBOS.iter()) // --- Tiers 4/5 (heliod-zur)
            .chain(super::t45_urza_yawgmoth::COMBOS.iter()) // --- Tiers 4/5 (urza-yawgmoth)
            .chain(super::t45_edgar::COMBOS.iter()) // --- Tiers 4/5 (edgar)
            .chain(super::t12_windgrace::COMBOS.iter()) // --- Tiers 1/2 (windgrace)
            .chain(super::t12_brago_meren::COMBOS.iter()) // --- Tiers 1/2 (brago-meren)
            .chain(super::t45_miirym::COMBOS.iter()) // --- Tiers 4/5 (miirym)
            .chain(super::t3_lines::COMBOS.iter()) // --- t3 lines
            .chain(super::cc_brago::COMBOS.iter()) // --- casual combos (brago)
            .chain(super::cc_teysa::COMBOS.iter()) // --- casual combos (teysa)
            .chain(super::t6_combos_scion::COMBOS.iter()) // --- scion
            .chain(super::mikaeus_trisk::COMBOS.iter()) // --- Mikaeus + Triskelion
            .chain(super::t45_urdragon_combos::COMBOS.iter()) // --- Ur-Dragon combos (Astral Dragon, Garth)
            .chain(super::doomsday::COMBOS.iter()) // --- doomsday: the pile line
            .chain(super::library_out::COMBOS.iter())
            .collect()
    });
    &ALL
}

// ------------------------------------------------------------------ the pieces
const KIKI: &str = "Kiki-Jiki, Mirror Breaker";
const KIKI_TARGETS: &[&str] =
    &["Zealous Conscripts", "Felidar Guardian", "Restoration Angel", "Pestermite", "Deceiver Exarch"];
const MANA_SINKS: &[&str] = &[
    "Walking Ballista",
    "Urza, Lord High Artificer",
    "Kinnan, Bonder Prodigy",
    "Thassa's Oracle",
    "Staff of Domination",
    "Stroke of Genius",
    "Rocket Launcher",
];
const BOUNCERS: &[&str] = &["Shrieking Drake", "Whitemane Lion", "Kor Skyfisher", "Man-o'-War"];
// --- Tiers 4/5 (urza-yawgmoth): Hancock, Ghoulish Mayor has undying
const UNDYING_LOOP: &[&str] = &[
    "Mikaeus, the Unhallowed",
    "Geralf's Messenger",
    "Butcher Ghoul",
    "Young Wolf",
    "Nether Traitor",
    "Hancock, Ghoulish Mayor",
];
const STAFF_OUTLETS: &[&str] = &["Skirk Prospector", "Goblin Bombardment", "Ashnod's Altar", "Phyrexian Altar"];

/// combos.COMBOS, in Python's order
pub static BASE: [Combo; 14] = [
    Combo {
        name: "Kiki-Jiki + Zealous Conscripts / Felidar / Resto",
        groups: &[&[KIKI], KIKI_TARGETS],
        ready: kiki,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &[],
        takes: Some(kiki_takes),
    },
    Combo {
        name: "Isochron Scepter + Dramatic Reversal",
        groups: &[&["Isochron Scepter"], &["Dramatic Reversal"], MANA_SINKS],
        ready: scepter,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &[],
        takes: Some(scepter_takes),
    },
    Combo {
        name: "Power Artifact / Rings of Brighthearth + Monolith",
        groups: &[&["Power Artifact", "Rings of Brighthearth"], &["Basalt Monolith", "Grim Monolith"], MANA_SINKS],
        ready: power_artifact,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &[],
        takes: Some(monolith_takes),
    },
    Combo {
        name: "Kinnan + Basalt Monolith",
        groups: &[&["Kinnan, Bonder Prodigy"], &["Basalt Monolith"]],
        ready: kinnan_basalt,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &super::t6_combos_extra::KINNAN_BASALT_STEPS,
        takes: Some(kinnan_basalt_takes),
    },
    Combo {
        name: "Kinnan + Freed from the Real / Pemmin's Aura",
        groups: &[&["Kinnan, Bonder Prodigy"], &["Freed from the Real", "Pemmin's Aura"]],
        ready: kinnan_aura,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &[],
        takes: Some(kinnan_aura_takes),
    },
    Combo {
        name: "Aluren + Chulane + a bouncing creature",
        groups: &[&["Aluren"], &["Chulane, Teller of Tales"], BOUNCERS],
        ready: aluren,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &[],
        takes: Some(aluren_takes),
    },
    Combo {
        name: "Sanguine Bond + Exquisite Blood",
        groups: &[&["Sanguine Bond"], &["Exquisite Blood"]],
        ready: bond,
        mana: (0, ""),
        finish: Some(bond_start),
        xcost: &[],
        steps: &[],
        takes: Some(bond_takes),
    },
    Combo {
        name: "Thassa's Oracle + Demonic Consultation / Tainted Pact",
        groups: &[&["Thassa's Oracle"], &["Demonic Consultation", "Tainted Pact"]],
        ready: oracle,
        mana: (0, ""),
        finish: Some(super::t6_combos_extra::oracle_finish),
        xcost: &[],
        steps: &super::t6_combos_extra::ORACLE_STEPS,
        takes: Some(check::outright),
    },
    Combo {
        name: "Helm of the Host + Combat Celebrant",
        groups: &[&["Helm of the Host"], &["Combat Celebrant"]],
        ready: helm,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &[],
        takes: Some(helm_takes),
    },
    Combo {
        name: "Gravecrawler + Phyrexian Altar + a Zombie + a death payoff",
        groups: &[&["Gravecrawler"], &["Phyrexian Altar"], &DRAIN_PAYOFFS],
        ready: gravecrawler,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &[],
        takes: Some(gravecrawler_takes),
    },
    Combo {
        name: "Yawgmoth + undying loop + a death payoff",
        groups: &[&["Yawgmoth, Thran Physician"], UNDYING_LOOP, &DRAIN_PAYOFFS],
        ready: yawg,
        mana: (0, ""),
        finish: Some(yawg_finish),
        xcost: &[],
        steps: &[],
        takes: Some(yawg_takes),
    },
    Combo {
        name: "Krenko + Thornbite Staff + a sacrifice outlet",
        groups: &[&["Krenko, Mob Boss"], &["Thornbite Staff"], STAFF_OUTLETS],
        ready: staff,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &[],
        takes: Some(staff_takes),
    },
    Combo {
        name: KARN_LOCK,
        groups: &[&["Karn, the Great Creator"], &["Mycosynth Lattice"]],
        ready: karn,
        mana: (0, ""),
        finish: Some(lock_lattice),
        xcost: &[],
        steps: &[],
        takes: None,
    },
    Combo {
        name: "Heliod, Sun-Crowned + Walking Ballista",
        groups: &[&["Heliod, Sun-Crowned"], &["Walking Ballista"]],
        ready: heliod,
        mana: (1, "W"),
        finish: None,
        xcost: &[("Walking Ballista", 2)],
        steps: &[],
        takes: Some(heliod_takes),
    },
];

/// the first group of a "quiet" combo: a line that is offered and played (options, steps, answers) but whose cards are
/// not registered as pieces (no tutor wish lists, discard keeps, piece threats or deck progress: a deck outside Tier 6
/// that happens to play Sol Ring, Underworld Breach or Goblin Welder must not change). The sentinel is no card, so
/// `deck_combos` and `missing_pieces` never see the combo either.
pub const QUIET: &[&str] = &["~quiet"];

pub fn quiet(c: &Combo) -> bool {
    c.groups.first().is_some_and(|g| *g == QUIET)
}

/// combos.PIECES: is this card name a piece of a modeled combo?
pub fn is_piece_name(name: &str) -> bool {
    // a set built once: this runs for every permanent each time the AI values a board
    static SET: std::sync::OnceLock<std::collections::HashSet<&'static str>> = std::sync::OnceLock::new();
    SET.get_or_init(|| {
        all().iter().filter(|c| !quiet(c)).flat_map(|c| c.groups.iter().flat_map(|grp| grp.iter().copied())).collect()
    })
    .contains(name)
}

/// combos.PIECES as card ids (the names in the card database)
pub fn pieces(g: &Game) -> Vec<CardId> {
    let mut out = vec![];
    for cmb in all() {
        if quiet(cmb) {
            continue;
        }
        for grp in cmb.groups {
            for n in grp.iter() {
                if let Some(c) = g.db.id(n)
                    && !out.contains(&c)
                {
                    out.push(c);
                }
            }
        }
    }
    out
}

// ------------------------------------------------------------------ helpers
fn name_of(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

/// combos.on_bf: p's permanent of this name (not phased out; untapped, or able to tap now, if asked)
fn on_bf_with(g: &Game, p: PlayerId, name: &str, untapped: bool, unsick: bool) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        x.cd.is_some_and(|c| name_of(g, c) == name)
            && check::live(g, m)
            && x.owner == p
            && (!untapped || !x.tapped)
            && (!unsick || !x.sick || crate::dsl::has_kw(g, m, "haste"))
    })
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    on_bf_with(g, p, name, false, false)
}

/// combos.in_hand
fn in_hand(g: &Game, p: PlayerId, name: &str) -> Option<CardId> {
    g.player(p).hand.iter().copied().find(|&c| name_of(g, c) == name)
}

fn any_bf(g: &Game, p: PlayerId, names: &[&str]) -> Option<PermId> {
    names.iter().find_map(|n| on_bf(g, p, n))
}

fn any_hand(g: &Game, p: PlayerId, names: &[&str]) -> Option<CardId> {
    names.iter().find_map(|n| in_hand(g, p, n))
}

fn has_piece(g: &Game, p: PlayerId, grp: &[&str]) -> bool {
    // --- Tiers 1/2 (windgrace): a land piece on the battlefield (Dark Depths, Thespian's Stage)
    let land = |n: &str| g.player(p).lands.iter().any(|&l| name_of(g, g.perm(l).card()) == n);
    grp.iter().any(|n| on_bf(g, p, n).is_some() || in_hand(g, p, n).is_some() || land(n))
}

/// combos.free_outlet: a sacrifice outlet of p's (common.outlets); `only`: one of these
fn free_outlet(g: &Game, p: PlayerId, only: Option<&[&str]>) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        x.cd.is_some_and(|c| {
            let n = name_of(g, c);
            crate::cardcode::is_sac_outlet(n)
                && only.is_none_or(|o| o.contains(&n))
                && !crate::engine::values::stopped(g, n)
        }) && check::live(g, m)
            && x.owner == p
    })
}

/// a payoff that drains on each death of a loop. Goblin Bombardment isn't one: it is an outlet (its damage comes
/// from sacrificing to it, which no loop here does), and sacrificing to it makes no mana to keep a loop going.
pub(crate) fn loop_payoff(g: &Game, p: PlayerId) -> Option<PermId> {
    // (not the outlet, and not one that lost its abilities: an Elk triggers nothing)
    let not = |m: PermId| g.perm(m).neutered || g.perm(m).cd.is_some_and(|c| name_of(g, c) == "Goblin Bombardment");
    DRAIN_PAYOFFS.iter().filter_map(|n| on_bf(g, p, n)).find(|&m| !not(m)).or_else(|| {
        g.player(p).perms.iter().copied().find(|&m| {
            !not(m) && g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(Tag::Bartist) || g.db.get(c).tag(Tag::Drain))
        })
    })
}

// ------------------------------------------------------------------ who a line can take out, and what it can still cast
/// how a line takes an opponent out
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kill {
    /// unlimited damage
    Damage,
    /// unlimited life loss
    LifeLoss,
    /// drawing more cards than their library holds
    Draw,
}

/// q can be taken out of the game this way now. Whether the line's source can target q is `targets`
pub(crate) fn can_kill(g: &Game, p: PlayerId, q: PlayerId, how: Kill) -> bool {
    use crate::impls::t6_stax::grace_active;
    let x = g.player(q);
    if !x.alive || crate::impls::t0_giada::cant_lose(g, q) || grace_active(g, q) {
        return false;
    }
    match how {
        // (at 0 or less under Phyrexian Unlife the damage goes on as poison counters, which Solemnity stops)
        Kill::Damage => {
            // (Serra's emblem keeps a player with a creature at 1 against any damage)
            let mut floored = i32::MAX;
            crate::impls::alela::serra_floor(g, q, &mut floored);
            !x.life_locked
                && floored == i32::MAX
                && !prevents_damage(g, q, Some(p))
                && !(crate::impls::tymna_cards::unlife(g, q) && repl::solemnity(g))
        }
        Kill::LifeLoss => crate::impls::t4::can_die(g, q),
        Kill::Draw => draws_freely(g, q),
    }
}

/// a spell or ability of p's may target q (shroud, hexproof)
pub(crate) fn targets(g: &Game, p: PlayerId, q: PlayerId) -> bool {
    crate::engine::choice::player_legal(g, p, q, &|_, _| true)
}

/// every card q is told to draw is drawn, and by q: no draw limit (an opponent's Narset, Spirit of the Labyrinth) and no
/// Notion Thief that takes the extra ones
pub(crate) fn draws_freely(g: &Game, q: PlayerId) -> bool {
    !g.opps(q).any(|o| has(g, o, Tag::Narset))
        && !g.players.iter().any(|x| x.alive && has(g, x.id, Tag::Labyrinth))
        && (g.hooks.is_empty()
            || !hooked(g, Event::StealDraw).into_iter().any(|(src, imp)| (imp.steal_draw.unwrap())(g, src, q)))
}

/// p can cast these one after another as far as the locks go (Rule of Law, Deafening Silence, Drannith Magistrate), each
/// read with the earlier ones counted as cast; each is (card, the zone it is cast from)
pub(crate) fn casts_in_a_row(g: &Game, p: PlayerId, casts: &[(CardId, &'static str)]) -> bool {
    let st = g.turn_stamp();
    let mut copy: Option<Game> = None;
    // (the earlier casts are read by a permanent that limits casts, or by a tax under one that counters for the mana
    // spent: no copy of the game without either)
    let handles =
        |e: Event| g.hooks.iter().any(|&m| g.perm(m).cd.and_then(|c| g.registry.get(c)).is_some_and(|i| i.handles(e)));
    let counted = casts.len() > 1 && (handles(Event::CanCast) || handles(Event::CastCounter) && handles(Event::Cost));
    for (i, &(c, zone)) in casts.iter().enumerate() {
        let now = copy.as_ref().unwrap_or(g);
        // (a Ballista's X comes from the loop: the AI's counter estimate has no cost to read)
        let ok =
            if name_of(g, c) == "Walking Ballista" { cast_allowed(now, p, c, zone) } else { castable(now, p, c, zone) };
        if !ok {
            return false;
        }
        if i + 1 < casts.len() && counted {
            let next = copy.get_or_insert_with(|| g.clone());
            match &mut next.player_mut(p).turn_casts {
                Some((s, cs)) if *s == st => cs.push(c),
                t => *t = Some((st, vec![c])),
            }
        }
    }
    true
}

/// the activated abilities of p's `name` would be stopped once it is on the battlefield (a Needle or a Disruptor Flute
/// naming it; Collector Ouphe, Null Rod, Karn for an artifact; Cursed Totem for a `creature`)
pub(crate) fn stopped_once_out(g: &Game, p: PlayerId, name: &str, creature: bool) -> bool {
    let artifact = g.db.id(name).is_none_or(|c| g.db.get(c).types.has(crate::cards::Types::ARTIFACT));
    stopped(g, name)
        || crate::impls::t6_stax::needle_stops(g, name)
        || g.players.iter().filter(|q| q.alive).any(|q| {
            q.perms.iter().any(|&m| {
                let x = g.perm(m);
                !x.phased
                    && !x.neutered
                    && x.cd.is_some_and(|c| match name_of(g, c) {
                        "Collector Ouphe" | "Null Rod" | "Stony Silence" => artifact,
                        "Karn, the Great Creator" => artifact && q.id != p,
                        "Cursed Totem" => creature,
                        _ => false,
                    })
            })
        })
}

/// what a line with unlimited mana still has for what its sink needs
#[derive(Default)]
pub(crate) struct Supply {
    /// generic mana the line takes from untapped sources before it makes any: those sources are then spent
    pub start: u32,
    /// the coloured pips the line's own costs take
    pub pips: &'static str,
    /// the colours the loop itself makes without limit
    pub unlimited: Colors,
    /// Thrasios on the battlefield can draw the deck with this mana
    pub thrasios: bool,
    /// Thrasios is not out, but the line puts him there first
    pub thrasios_coming: bool,
}

impl Supply {
    /// the sink's coloured pips can still be paid
    fn pays(&self, g: &Game, p: PlayerId, pips: &str) -> bool {
        let need: String = pips.chars().filter(|&c| !self.unlimited.has(c)).collect();
        need.is_empty() || can_pay(g, p, self.start, &format!("{}{need}", self.pips), false)
    }
}

/// the opponents unbounded mana takes out, carried out from this board: the spells it still casts (after the line's own,
/// `line`) get through the locks and the coloured mana they need is left (`supply`).
/// The ways: Walking Ballista (on the battlefield, or cast from hand for any X); Urza (his {5} plays the whole library,
/// each card for no mana, with a way to win among them or in hand); Thrasios or a tutor in hand that gets the Ballista
/// from the library (Thrasios for JD's `thrasios` seat and the lines that say so: the Tier 6 pool decks keep their
/// lines; not Kinnan: his {5}{G}{U} needs green and blue each time, and digging the library puts creatures onto the
/// battlefield, a Ballista found that way with no counters); a Rocket Launcher p has had since the beginning of this
/// turn; a Staff of Domination (it draws the whole library) or a Stroke of Genius with something in the library to draw
/// into; a Stroke on the last opponent standing. Not Thassa's Oracle alone: mana doesn't empty the library.
///
/// A way to win the game outright (the Oracle) is taken over one that takes opponents out by damage.
pub(crate) fn mana_sink(g: &Game, p: PlayerId, supply: &Supply, line: &[(CardId, &'static str)]) -> Takes {
    let casts = |extra: &[CardId]| {
        let mut v = line.to_vec();
        v.extend(extra.iter().map(|&c| (c, "hand")));
        casts_in_a_row(g, p, &v)
    };
    let library = |n: &str| g.player(p).library.iter().copied().find(|&c| name_of(g, c) == n);
    let pinged = check::pinged(g, p);
    // the Oracle: its enters trigger must work, and no opponent may say p can't win
    let wins = if check::enters_work(g, p, true) { check::outright(g, p) } else { Takes::none() };
    // the Ballista's counters and pings: none under Solemnity, and its abilities must work
    let shots = !pinged.is_empty() && !repl::solemnity(g);
    let new_ballista = shots && !stopped_once_out(g, p, "Walking Ballista", true);
    // the Oracle cast once the library is drawn
    let oracle = in_hand(g, p, "Thassa's Oracle").or_else(|| library("Thassa's Oracle"));
    // what drawing the whole library finds, after `first` (the draw spell) is cast
    let ballista = library("Walking Ballista").filter(|_| new_ballista);
    let after = |first: &[CardId], c: CardId| [first, &[c]].concat();
    let finds_ballista =
        |first: &[CardId], pips: &str| ballista.is_some_and(|b| casts(&after(first, b)) && supply.pays(g, p, pips));
    let finds_oracle = |first: &[CardId], pips: &str| {
        !wins.is_empty() && oracle.is_some_and(|o| casts(&after(first, o)) && supply.pays(g, p, &format!("{pips}UU")))
    };

    let mut damage = shots && on_bf(g, p, "Walking Ballista").is_some_and(|m| check::works(g, p, m));
    damage = damage || new_ballista && in_hand(g, p, "Walking Ballista").is_some_and(|c| casts(&[c]));
    damage = damage
        || !pinged.is_empty() && g.player(p).perms.iter().any(|&m| crate::impls::fix_shared::launcher_ready(g, p, m));
    let mut outright = false;
    // Urza's {5} exiles the library a card at a time, at random, each to be cast free until end of turn. Only what wins
    // in any order counts: an Oracle (cast when the library is gone) or an Aetherflux Reservoir (cast first, then all
    // the rest, its gains paying the activations). A Ballista found there has X = 0 and dies, a Launcher can't tap yet,
    // and a draw or a tutor found there may come up after the Ballista has been exiled.
    let mut reservoir = false;
    if let Some(urza) = on_bf(g, p, "Urza, Lord High Artificer")
        && check::works(g, p, urza)
    {
        let exiled = library("Thassa's Oracle").filter(|&c| check::free_cast_ok(g, p, c, "exile"));
        outright |= !wins.is_empty()
            && (exiled.is_some_and(|c| casts_in_a_row(g, p, &[line, &[(c, "exile")]].concat()))
                || in_hand(g, p, "Thassa's Oracle").is_some_and(|c| casts(&[c]) && supply.pays(g, p, "UU")));
        reservoir = urza_reservoir(g, p, &pinged, line);
    }
    damage = damage || reservoir;
    // (the cast check last: it copies the game)
    damage = damage
        || (supply.thrasios_coming
            || (supply.thrasios || g.player(p).key == "thrasios")
                && on_bf(g, p, "Thrasios, Triton Hero").is_some_and(|m| check::works(g, p, m)))
            && draws_freely(g, p)
            && ballista.is_some_and(|b| casts(&[b]));
    if let Some(b) = ballista
        && check::search_ok(g, p)
    {
        damage = damage
            || SINK_TUTORS.iter().any(|&(n, pips)| {
                in_hand(g, p, n).is_some_and(|t| casts(&[t, b]) && supply.pays(g, p, pips))
                    // (a creature searches as it enters: not under Torpor Orb and its kin)
                    && (!matches!(n, "Recruiter of the Guard" | "Trinket Mage") || check::enters_work(g, p, true))
                    && (n != "Diabolic Intent"
                        || g.player(p).perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased))
            });
    }
    if draws_freely(g, p) {
        let out = on_bf(g, p, "Staff of Domination").is_some_and(|m| check::works(g, p, m));
        let cast =
            in_hand(g, p, "Staff of Domination").filter(|_| !stopped_once_out(g, p, "Staff of Domination", false));
        damage = damage || out && finds_ballista(&[], "") || cast.is_some_and(|c| finds_ballista(&[c], ""));
        outright |= out && finds_oracle(&[], "") || cast.is_some_and(|c| finds_oracle(&[c], ""));
    }
    let mut lone = None;
    if let Some(stroke) = in_hand(g, p, "Stroke of Genius") {
        if draws_freely(g, p) {
            damage = damage || finds_ballista(&[stroke], "U");
            outright |= finds_oracle(&[stroke], "U");
        }
        let mut opps = g.opps(p);
        lone = opps.next().filter(|_| opps.next().is_none()).filter(|&q| {
            targets(g, p, q) && can_kill(g, p, q, Kill::Draw) && casts(&[stroke]) && supply.pays(g, p, "U")
        });
    }
    if outright {
        wins
    } else if let Some(q) = lone {
        Takes::alt(vec![]).aimed(vec![q])
    } else if damage {
        pinged
    } else if let Some(c) = crate::impls::urza_loop::chance(g, p, line).filter(|_| new_ballista) {
        Takes { chance: (c < 1.0).then_some(c), ..pinged }
    } else {
        Takes::none()
    }
}

/// Urza's exile with an Aetherflux Reservoir (out, in hand, or met on the way): every other card is cast after it, each
/// gaining life for all of p's spells this turn, until p has 50 to pay for each opponent's life
fn urza_reservoir(g: &Game, p: PlayerId, pinged: &Takes, line: &[(CardId, &'static str)]) -> bool {
    const NAME: &str = "Aetherflux Reservoir";
    if pinged.is_empty() || !check::can_gain(g, p) || stopped_once_out(g, p, NAME, false) {
        return false;
    }
    let pl = g.player(p);
    let mut first: Vec<(CardId, &'static str)> = line.to_vec();
    let out = on_bf(g, p, NAME);
    let card = match out {
        Some(m) if check::works(g, p, m) => None,
        Some(_) => return false,
        None => {
            let held = in_hand(g, p, NAME).map(|c| (c, "hand"));
            let deep = || {
                let c = pl.library.iter().copied().find(|&c| name_of(g, c) == NAME)?;
                check::free_cast_ok(g, p, c, "exile").then_some((c, "exile"))
            };
            let Some(x) = held.or_else(deep) else { return false };
            first.push(x);
            Some(x.0)
        }
    };
    // (a countered spell was still cast: the Reservoir's trigger counts it). Urza's {5} casts what it exiles for
    // nothing; a card in the hand still costs its mana, and the loop makes only colourless mana
    let ours = |c: CardId| Some(c) == card || first.iter().any(|x| x.0 == c);
    let held = paid_by_colourless(g, p, pl.hand.iter().copied().filter(|&c| !g.db.get(c).land && !ours(c)));
    let rest: Vec<(CardId, &'static str)> = pl
        .library
        .iter()
        .map(|&c| (c, "exile"))
        .chain(held.into_iter().map(|c| (c, "hand")))
        .filter(|&(c, zone)| !g.db.get(c).land && !ours(c) && cast_allowed(g, p, c, zone))
        // (CR 601.2c: a counterspell with nothing to counter, a bounce with nothing to take, is not cast and is no shot)
        .filter(|&(c, _)| !crate::engine::cast::lacks_targets(g, p, c, &crate::state::Ctx::default()))
        .collect();
    // a limit on the number of spells stops the chain: two more after the line's own stand for the rest
    let two = rest.iter().filter(|&&(c, zone)| check::free_cast_ok(g, p, c, zone)).take(2);
    // and a draw from the emptied library loses the game once it resolves: instants that draw wait on the stack for
    // the shots, with one other card that draws under them
    let draws = |c: CardId| {
        crate::ai::brain::draws_cards(g, c)
            || matches!(name_of(g, c), "Brainstorm" | "Ponder" | "Preordain" | "Opt" | "Consider" | "Serum Visions")
    };
    let slow = rest.iter().filter(|x| draws(x.0) && !g.db.get(x.0).instant).count();
    let before = crate::engine::cast::casts_this_turn(g, p) as i64 + first.len() as i64;
    let n = (rest.len() - slow.saturating_sub(1)) as i64;
    let gained = n * before + n * (n + 1) / 2;
    // (under Phyrexian Unlife one more shot after the last life: its 50 damage is poison)
    let shots: i64 = pinged
        .who
        .iter()
        .map(|&q| {
            let n = (i64::from(g.player(q).life.max(0)) + 49) / 50;
            n + i64::from(crate::impls::tymna_cards::unlife(g, q))
        })
        .sum();
    first.extend(two);
    i64::from(pl.life) + gained > 50 * shots && casts_in_a_row(g, p, &first)
}

/// which of `cards` p can cast one after another with unlimited colourless mana: each coloured symbol takes one mana
/// from a source that makes that colour now, each source used once (cards asking the fewest symbols first)
pub(crate) fn paid_by_colourless(g: &Game, p: PlayerId, cards: impl Iterator<Item = CardId>) -> Vec<CardId> {
    let mut units: Vec<(Colors, u32)> =
        crate::engine::mana::mana_units(g, p, false).iter().map(|u| (u.cols, u.amt)).collect();
    let mut asked: Vec<(usize, CardId, Vec<char>)> = cards
        .map(|c| {
            let pips: Vec<char> = cost_of(g, p, c).pips().chars().filter(|&x| "WUBRG".contains(x)).collect();
            (pips.len(), c, pips)
        })
        .collect();
    asked.sort_by_key(|x| x.0);
    let mut out = vec![];
    for (_, c, pips) in asked {
        let mut left = units.clone();
        let paid = pips.iter().all(|&pip| {
            let best = left
                .iter()
                .enumerate()
                .filter(|(_, u)| u.1 > 0 && u.0.has(pip))
                .min_by_key(|(_, u)| "WUBRG".chars().filter(|&k| u.0.has(k)).count())
                .map(|x| x.0);
            best.map(|i| left[i].1 -= 1).is_some()
        });
        if paid {
            units = left;
            out.push(c);
        }
    }
    out
}

fn can_pay_cost(g: &Game, p: PlayerId, c: CardId) -> bool {
    let cost = cost_of(g, p, c);
    can_pay_price(g, p, c, &cost, false)
}

fn aluren_free(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.db.get(c).creature && g.db.get(c).cmc <= 3 && on_bf(g, p, "Aluren").is_some()
}

fn combo_cost(g: &Game, p: PlayerId, c: CardId, x: u32) -> Cost {
    if aluren_free(g, p, c) {
        crate::engine::mana::cost_of_free(g, p, c)
    } else if x > 0 {
        cost_of_x(g, p, c, x as i32)
    } else {
        cost_of(g, p, c)
    }
}

/// the line's pieces still to cast, in order, each at what the engine will charge for it after the ones before it (taxes
/// such as Thorn of Amethyst, Defense Grid and Damping Sphere included), X included: a piece with an `xcost` is priced
/// at that X through the cost pipeline (a reducer takes its {1} off the generic part that includes X)
pub(crate) fn cast_costs(g: &Game, p: PlayerId, cmb: &Combo, casts: &[CardId]) -> Vec<(CardId, Cost)> {
    let sphere = casts.len() > 1 && g.players.iter().any(|q| check::bf(g, q.id, "Damping Sphere").is_some());
    let mut copy = None;
    let mut out = vec![];
    for (i, &c) in casts.iter().enumerate() {
        let now = copy.as_ref().unwrap_or(g);
        out.push((c, combo_cost(now, p, c, cmb.x_for(name_of(g, c)))));
        if sphere && i + 1 < casts.len() && !g.db.get(c).land {
            let next = copy.get_or_insert_with(|| g.clone());
            let st = next.turn_stamp();
            match &mut next.player_mut(p).turn_casts {
                Some((s, cs)) if *s == st => cs.push(c),
                t => *t = Some((st, vec![c])),
            }
        }
    }
    out
}

/// combos.mana_need: the loop's own mana plus the pieces still to cast (`cast_costs`), as one sum
pub fn mana_need(g: &Game, p: PlayerId, cmb: &Combo, casts: &[CardId]) -> (u32, String) {
    let (mut gn, mut pips) = (cmb.mana.0, cmb.mana.1.to_string());
    for (_, cost) in cast_costs(g, p, cmb, casts) {
        gn += cost.generic();
        pips.push_str(cost.pips());
    }
    (gn, pips)
}

/// what line `cmb` pays, one cost after another: its pieces, then its own mana (`attempt_run`). A line with steps pays
/// its own mana first, then what its steps bill
pub(crate) fn line_parts(g: &Game, p: PlayerId, cmb: &Combo, casts: &[CardId]) -> Vec<Later> {
    let (gn, pips) = cmb.mana;
    let own = (gn > 0 || !pips.is_empty()).then(|| Later::ability(gn, pips));
    if !cmb.steps.is_empty() {
        return own.into_iter().chain(in_place(g, bill_from(g, p, cmb, 0))).collect();
    }
    cast_costs(g, p, cmb, casts).iter().map(|(c, cost)| Later::spell(*c, cost)).chain(own).collect()
}

/// what the steps of `cmb` from the `n`th on pay, each step's own cost before what its `run` pays
fn bill_from(g: &Game, p: PlayerId, cmb: &Combo, n: usize) -> Vec<Later> {
    let mut out = vec![];
    for st in cmb.steps.iter().skip(n) {
        let (cg, cp) = st.pay;
        if cg > 0 || !cp.is_empty() {
            out.push(Later::ability(cg, cp));
        }
        out.extend((st.bill)(g, p));
    }
    out
}

/// the combo and its mana (the loop's own and the pieces' still to cast) can be paid for
fn affordable(g: &Game, p: PlayerId, cmb: &Combo, casts: &[CardId]) -> bool {
    let (gn, pips) = mana_need(g, p, cmb, casts);
    // --- ai-fix: C: with the rituals in hand cast first (each once; never a piece of the line, nor a card it casts)
    can_pay_with_rituals(g, p, gn, &pips, &line_cards(g, p, cmb, casts))
}

// --- t6-stops
/// `affordable`, and (a Tier 6 player, `AI_T6STOPS` on) the cards the line casts can be cast now: no lock forbids the
/// first (Void Winnower on an even mana value, a Chalice or Bauble that would counter it as it is cast), and none
/// forbids a later one once the earlier ones are cast (Rule of Law, Deafening Silence, Ethersworn Canonist: one spell
/// each turn). The line's `ready` looks at the pieces and the mana only, so a line a lock made impossible was gone for
/// again and again (traced: Kraum/Tymna's Thassa's Oracle under Void Winnower, Rograkh/Silas's Tainted Pact under
/// Rule of Law).
fn playable(g: &Game, p: PlayerId, cmb: &Combo, casts: &[CardId]) -> bool {
    affordable(g, p, cmb, casts)
        && (!crate::ai::t6_stops::on() || casts_castable(g, p, casts))
        && (g.line_trial == Some(cmb.name) || !casts_restricted(g) || runs_through(g, p, cmb))
}

/// something on the battlefield changes what a spell costs or whether it may be cast: what the line's later casts meet
/// is not what its first one does
fn casts_restricted(g: &Game) -> bool {
    g.hooks.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf
            && !x.phased
            && !x.neutered
            && x.cd.and_then(|c| g.registry.get(c)).is_some_and(|i| {
                [Event::Cost, Event::MinCost, Event::CanCast, Event::CastCounter].into_iter().any(|e| i.handles(e))
            })
    })
}

/// the most engine steps a line's trial may take
const TRIAL_WORK: u64 = 20_000;

/// the digs and what each may be looking for: the trial puts them on top, one list at a time
const DIGS: [(&str, &[&[&str]]); 1] = [(
    "Ad Nauseam into a win",
    &[
        &["Thassa's Oracle", "Demonic Consultation", "Tainted Pact"],
        &["Thassa's Oracle", "Underworld Breach", "Lion's Eye Diamond", "Brain Freeze"],
    ],
)];

/// the lines whose steps hang on cards p cannot know (a mill, a flip): one shuffle is no answer to them. Their known
/// costs are priced, and the chance is left to the line's own odds
const CHANCE: [&str; 2] = ["Brain Freeze", "Dack Fayden"];

/// how many cards on top of p's library p knows: put there, kept by a scry, or seen (Bolas's Citadel and the like show
/// the top card, Sensei's Divining Top the top three)
fn known_run(g: &Game, p: PlayerId) -> usize {
    let pl = g.player(p);
    let top_three = pl.perms.iter().any(|&m| {
        let x = g.perm(m);
        !x.phased && x.cd.is_some_and(|c| &*g.db.get(c).name == "Sensei's Divining Top")
    });
    let seen = if top_three { 3 } else { usize::from(crate::human::legal::top_visible(g, p)) };
    let put = crate::engine::tutors::known_top(g, p);
    let known = |(i, c): &(usize, &CardId)| *i < seen || put.contains(c) || pl.scried.contains(c);
    pl.library.iter().rev().enumerate().take_while(known).count()
}

/// Line `cmb` run from here on a copy of the game in which nobody else acts: is every cost of it paid and every cast of
/// it allowed (taxes, Damping Sphere's count of the casts before, one spell a turn)? Nothing hidden is read: the
/// opponents' hands and libraries are Islands in the copy, p's library is shuffled but for the cards p knows, and a dig
/// finds what it looks for. A person's trial pays as the person does, from the pool
fn runs_through(g: &Game, p: PlayerId, cmb: &Combo) -> bool {
    let Some(i) = all().iter().position(|c| c.name == cmb.name) else { return true };
    if CHANCE.iter().any(|x| cmb.name.contains(x)) {
        return reserve::payable(g, p, &line_parts(g, p, cmb, &[]));
    }
    let tops = DIGS.iter().find(|x| x.0 == cmb.name).map_or(&[&[] as &[&str]][..], |x| x.1);
    let seed = (u64::from(g.player(p).turns) << 32) | g.player(p).library.len() as u64;
    tops.iter().any(|top| {
        let mut t = unopposed(g, p);
        t.line_trial = Some(cmb.name);
        t.rng = Rng::from_u64(seed);
        let kept = known_run(g, p);
        let mut library = std::mem::take(&mut t.player_mut(p).library);
        let known = library.split_off(library.len() - kept);
        t.rng.shuffle(&mut library);
        library.extend(known);
        for name in top.iter().rev() {
            if let Some(at) = library.iter().position(|&c| name_of(&t, c) == *name) {
                let c = library.remove(at);
                library.push(c);
            }
        }
        t.player_mut(p).library = library;
        let count = |t: &Game, stat| t.player(p).stats.get(stat).copied().unwrap_or(0);
        let (went, stops) = (count(&t, "combo_attempt"), count(&t, "combo_stopped"));
        matches!(reserve::counted(|| attempt(&mut t, p, i as i64)), Ok(true))
            && count(&t, "combo_attempt") > went
            && count(&t, "combo_stopped") == stops
    })
}

fn first_choice(r: &crate::control::Request) -> crate::control::Answer {
    use crate::control::Answer;
    if r.kind == "priority" {
        return Answer::Action(serde_json::json!({"do": "pass"}));
    }
    if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
}

/// a copy of the game played for p alone: nobody else takes priority, and the opponents' hands and libraries are
/// Islands (their sizes kept)
fn unopposed(g: &Game, p: PlayerId) -> Game {
    let mut t = g.clone();
    t.log = None;
    t.audit = None;
    t.humans = crate::control::Humans::none();
    if crate::human::is_human(g, p) {
        // the person plays it out as a person (their pool pays), taking the first choice of each question
        t.humans.add(p, std::sync::Arc::new(crate::human::script::ScriptHuman::from_fn(first_choice)));
    }
    t.in_search = true;
    t.plan_for = Some(p);
    t.board_cap = None;
    t.work_cap = t.work + TRIAL_WORK;
    if let Some(island) = t.db.id("Island") {
        for q in t.opps(p).collect::<Vec<_>>() {
            let pl = t.player_mut(q);
            pl.hand.fill(island);
            pl.library.fill(island);
        }
    }
    t
}

/// the costs `parts`, read from the position as it is, each at its price in its place: under Damping Sphere a spell
/// costs {1} more for every spell of the plan cast before it
fn in_place(g: &Game, mut parts: Vec<Later>) -> Vec<Later> {
    if check::damping(g) == 0 {
        return parts;
    }
    let mut before = 0;
    for part in &mut parts {
        if let Later::Spell { cost, .. } = part {
            *cost = cost.plus(before, ""); // an increase: applied before any minimum (601.2f)
            before += 1;
        }
    }
    parts
}

fn casts_castable(g: &Game, p: PlayerId, casts: &[CardId]) -> bool {
    if !crate::impls::t6_plans::is_t6(g, p) {
        return true;
    }
    for (i, &c) in casts.iter().enumerate() {
        if i == 0 || g.hooks.is_empty() {
            if !castable(g, p, c, "hand") {
                return false;
            }
        } else {
            // the earlier casts of the line are made: a copy of the game that has them in this turn's casts
            let mut g2 = g.clone();
            let st = g2.turn_stamp();
            let mut done: Vec<CardId> = match &g2.player(p).turn_casts {
                Some((s, cs)) if *s == st => cs.clone(),
                _ => vec![],
            };
            done.extend_from_slice(&casts[..i]);
            g2.player_mut(p).turn_casts = Some((st, done));
            if !castable(&g2, p, c, "hand") {
                return false;
            }
        }
    }
    true
}

/// why a stopped line named no card: the step or cast that failed (the report reads it where it read "?")
fn stop_by(g: &Game, what: &str, earlier: Option<CardId>) -> String {
    match g.last_counter {
        Some(c) => name_of(g, c).to_string(),
        None if !crate::ai::t6_stops::on() => "?".to_string(),
        // an earlier step met an answer (a counter war that spent the mana of the rest): `run_steps` forgets it at each step
        None => match earlier {
            Some(c) => format!("no card: {what}, after {} at an earlier step", name_of(g, c)),
            None => format!("no card: {what}"),
        },
    }
}

// --- ai-fix: C
/// the cards in p's hand a line uses: the pieces of its groups and the cards it casts (no ritual among them is spent
/// as mana for the line)
fn line_cards(g: &Game, p: PlayerId, cmb: &Combo, casts: &[CardId]) -> Vec<CardId> {
    let mut v: Vec<CardId> = casts.to_vec();
    v.extend(g.player(p).hand.iter().copied().filter(|&c| cmb.groups.iter().any(|grp| grp.contains(&name_of(g, c)))));
    v
}

// --- ai-fix: C
/// before a line runs: cast the rituals it needs (`affordable` counted them), one at a time, until its mana can be paid
/// from what is open. (the mana is there, a ritual was cast)
fn cast_rituals_for(g: &mut Game, p: PlayerId, cmb: &Combo, casts: &[CardId]) -> Res<(bool, bool)> {
    let mut cast = false;
    loop {
        let (gn, pips) = mana_need(g, p, cmb, casts);
        if can_pay(g, p, gn, &pips, false) {
            return Ok((true, cast));
        }
        let skip = line_cards(g, p, cmb, casts);
        let rituals = crate::engine::mana::rituals_in_hand(g, p, &skip);
        let Some(&r) = rituals.first() else { return Ok((false, cast)) };
        crate::glog!(g, "    {} casts {} for {}", g.player(p).name, name_of(g, r), cmb.name);
        // the ritual's own payment leaves what it, with the rituals after it, is to pay for
        let rest = reserve::ritual_rest(g, p, r, &rituals[1..], &line_parts(g, p, cmb, casts));
        if !reserve::keeping(g, p, rest, |g| crate::ai::brain::do_cast(g, p, r, None))? {
            return Ok((false, cast));
        }
        cast = true;
        if g.over {
            return Ok((false, cast));
        }
    }
}

// ------------------------------------------------------------------ execution
/// the index in COMBOS of the first combo whose name contains `part` (tests: Python's
/// `next(c for c in COMBOS if part in c.name)`)
pub fn combo_index(part: &str) -> Option<usize> {
    all().iter().position(|c| c.name.contains(part))
}

/// COMBOS[i].ready(g, p)[0]: p has everything COMBOS[i] needs
pub fn ready(g: &Game, p: PlayerId, i: usize) -> bool {
    (all()[i].ready)(g, p).0
}

/// --- t6-stops: COMBOS[i] is ready and `playable` now: its pieces are there, the mana pays for it and (a Tier 6
/// player, `AI_T6STOPS` on) a lock lets its spells be cast. The test `combo_options` offers a line by.
pub fn ready_to_go(g: &Game, p: PlayerId, i: usize) -> bool {
    let cmb = all()[i];
    let (ok, _, casts) = (cmb.ready)(g, p);
    ok && playable(g, p, cmb, &casts)
}

/// combos.attempt: p goes for COMBOS[i]
pub fn attempt(g: &mut Game, p: PlayerId, i: i64) -> Res<bool> {
    let t6 = crate::impls::t6_plans::is_t6(g, p);
    // the protection step is Tier 6's, or a plan deck's opt-in (`knobs.protect_before_go`): `go_rules = all` does not
    // widen it (Q-J3)
    // --- stage4: a plan deck may opt in to the protection step alone (`knobs.protect_before_go`)
    // (a trial run of the line has nobody to protect it from: a protection spell cast in it would change its prices)
    let protects = g.line_trial.is_none() && (t6 || crate::ai::plan_data::protect_before_go(g, p));
    // --- cali-c4: the win-attempt flag (`t6_going`) follows the table's go rules: Tier 6, or every seat in Cali
    let go = crate::impls::t6_plans::go_rules(g, p);
    if !protects && !go {
        return attempt_run(g, p, i);
    }
    // Tier 6: protection first (Silence / Orim's Chant), then every spell and ability of the line is a win step the
    // table answers with everything it has
    if protects {
        let cmb = all()[i as usize];
        let (ok, keys, casts) = (cmb.ready)(g, p);
        let turns = g.player(p).turns;
        if ok && playable(g, p, cmb, &casts) && g.player(p).combo_turn != Some((turns, cmb.name)) {
            let need = mana_need(g, p, cmb, &casts);
            // what the protection has to leave: the line's costs, and what a Sisay line's plan still fetches and casts
            let mut parts = line_parts(g, p, cmb, &casts);
            parts.extend(crate::impls::t6_combos_t6::plan_bill(g, p, cmb.name));
            // the line's pieces: one that makes mana (a Bloom Tender that must still be able to tap) is left
            // untapped by the protection where that can be done
            let mut pieces = keys;
            pieces.extend(cmb.steps.iter().flat_map(|s| (s.keys)(g, p)));
            if t6 {
                crate::ai::t6_table::protect_line(g, p, need, parts, pieces)?;
            } else {
                // --- stage4: the opt-in deck's step: Silence also against a single answer when it holds no Orim's Chant,
                // and only if the line is still playable and priced right with the protection spell counted as cast
                let reprice = |g: &Game, c: CardId| line_after_cast(g, p, cmb, c);
                crate::ai::t6_table::protect_line_opt_in(g, p, need, parts, pieces, &reprice)?;
            }
        }
    }
    if !go {
        return attempt_run(g, p, i);
    }
    g.t6_going = Some(p);
    let tried = g.player(p).stats.get("combo_attempt").copied().unwrap_or(0);
    let r = attempt_run(g, p, i);
    g.t6_going = None;
    // --- cali-c4: the counter (stats only; kept when `go_rules = all`): a line gone for under the go rules
    if g.settings.table.go_rules == crate::format::GoRules::All
        && g.player(p).stats.get("combo_attempt").copied().unwrap_or(0) > tried
    {
        g.player_mut(p).stat("go_went", 1);
    }
    r
}

/// --- stage4: the mana of line `cmb` once `spell` counts as a spell p cast this turn (a per-spell tax like Damping
/// Sphere prices the line's first spell higher; `mana_need` on the game as it is does not see that), or None when the
/// line could not be cast then: not ready, or a piece not castable (a lock that allows one spell a turn). Priced on a
/// copy of the game, as `casts_castable` and `seq_cost_x` do.
fn line_after_cast(g: &Game, p: PlayerId, cmb: &Combo, spell: CardId) -> Option<(u32, String)> {
    let mut g2 = g.clone();
    let st = g2.turn_stamp();
    let mut done: Vec<CardId> = match &g2.player(p).turn_casts {
        Some((s, cs)) if *s == st => cs.clone(),
        _ => vec![],
    };
    done.push(spell);
    g2.player_mut(p).turn_casts = Some((st, done));
    let (ok, _, casts) = (cmb.ready)(&g2, p);
    if !ok {
        return None;
    }
    for (i, &c) in casts.iter().enumerate() {
        let mut g3 = g2.clone();
        let mut done = match &g3.player(p).turn_casts {
            Some((_, cs)) => cs.clone(),
            None => vec![],
        };
        done.extend_from_slice(&casts[..i]);
        g3.player_mut(p).turn_casts = Some((st, done));
        if !castable(&g3, p, c, "hand") {
            return None;
        }
    }
    Some(mana_need(&g2, p, cmb, &casts))
}

fn attempt_run(g: &mut Game, p: PlayerId, i: i64) -> Res<bool> {
    let cmb = all()[i as usize];
    let ((ok, keys, casts), read) = ready_and_takes(g, p, cmb);
    if !ok || !playable(g, p, cmb, &casts) {
        return Ok(false);
    }
    let turns = g.player(p).turns;
    if g.player(p).combo_turn == Some((turns, cmb.name)) {
        return Ok(false);
    }
    // the opponents the line takes out, read before anything of it is spent
    let takes = read.or_else(|| cmb.takes.map(|f| f(g, p)));
    // --- ai-fix: C: the rituals the line counted on are cast first; then the line is read again
    let (gn, pips) = mana_need(g, p, cmb, &casts);
    let (keys, casts) = if can_pay(g, p, gn, &pips, false) {
        (keys, casts)
    } else {
        let (paid, cast) = cast_rituals_for(g, p, cmb, &casts)?;
        if !paid {
            return Ok(cast); // a ritual cast (or countered) changed the turn state
        }
        let (ok, keys, casts) = (cmb.ready)(g, p);
        if !ok || !playable(g, p, cmb, &casts) {
            return Ok(true);
        }
        (keys, casts)
    };
    let pl = g.player_mut(p);
    pl.combo_turn = Some((turns, cmb.name));
    pl.stat("combo_attempt", 1);
    pl.milestone.entry("combo").or_insert(turns);
    crate::t6stats::combo_go(g, p, cmb.name);
    g.last_counter = None; // unread by the game; the report names the card that stops a line
    crate::glog!(g, "  {} goes for {}", g.player(p).name, cmb.name);
    if !cmb.steps.is_empty() {
        return run_line(g, p, cmb, takes);
    }
    for (i, &c) in casts.iter().enumerate() {
        // the last pieces are cast normally: they can be countered. They cost what any cast costs (taxes included)
        // (a piece with an X is priced at it: the check and the payment are one price, as `mana_need` counted it)
        let x = cmb.x_for(name_of(g, c));
        let cost = combo_cost(g, p, c, x);
        // what is paid after this piece, read from the position as it is now
        let mut rest = line_parts(g, p, cmb, &casts[i..]);
        let now = Later::spell(c, &cost);
        if !rest.is_empty() {
            rest.remove(0);
        }
        if !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") || !can_pay_price(g, p, c, &cost, false) {
            if i > 0 {
                crate::glog!(g, "    ...{} fizzles ({} is gone)", cmb.name, name_of(g, c));
                g.player_mut(p).stat("combo_stopped", 1);
                crate::t6stats::combo_stop(g, p, cmb.name, "fizzled");
            }
            return Ok(i > 0); // something already happened: the turn state changed
        }
        g.combo_spell = true;
        let chosen = Ctx { x: (x / g.db.get(c).xcount.max(1)) as i32, ..Ctx::default() }; // `x` is the mana spent on X
        let pay = |h: &mut Game| {
            let life = crate::engine::mana::price_life(h, p, c, &cost);
            // a payment after which the line's later costs can still be paid
            if !reserve::pay_part(h, p, &now, &rest)?.ok() {
                return Ok(false);
            }
            if life > 0 {
                let spent = crate::engine::cast::take_mana_record(h, p);
                crate::engine::life::lose_life(h, p, life, Some(p), "life", None)?;
                crate::engine::cast::put_mana_record(h, spent);
            }
            Ok(true)
        };
        let r = reserve::keeping(g, p, rest.clone(), |g| {
            crate::engine::cast::cast_held(g, p, c, "hand", "hand", chosen, pay)
        });
        g.combo_spell = false;
        let r = r?;
        if !r.was_cast() {
            // not cast (forbidden, unpayable with the rest of the line, or it would kill p): nothing was paid
            if i > 0 {
                crate::glog!(g, "    ...{} fizzles ({} is gone)", cmb.name, name_of(g, c));
                g.player_mut(p).stat("combo_stopped", 1);
                crate::t6stats::combo_stop(g, p, cmb.name, "fizzled");
            }
            return Ok(i > 0); // something already happened: the turn state changed
        }
        if !r.resolved() {
            crate::glog!(g, "    ...{} is countered: {} stopped", name_of(g, c), cmb.name);
            g.player_mut(p).stat("combo_stopped", 1);
            let by = stop_by(g, &format!("cast of {}", name_of(g, c)), None);
            crate::t6stats::combo_stop(g, p, cmb.name, &by);
            return Ok(true);
        }
    }
    let (gn, pips) = cmb.mana;
    // (the casts above were paid one at a time, and may have spent what the line's own cost needed)
    if (gn > 0 || !pips.is_empty()) && !pay(g, p, gn, pips, false)?.ok() {
        return Ok(out_of_mana(g, p, cmb));
    }
    // the Power Artifact route is read again once the table has had its window: the Aura still on that Monolith, the
    // Monolith still p's and not locked (the Rings route is not)
    let aura_route = cmb.name == crate::impls::power_artifact::COMBO
        && keys.first().is_some_and(|&k| crate::impls::power_artifact::is_aura(g, k));
    let keys: Vec<PermId> = keys.into_iter().filter(|&k| g.perm(k).on_bf).collect();
    let still_valid = |g: &Game| {
        !aura_route || (keys.len() == 2 && crate::impls::power_artifact::loop_valid(g, p, keys[0], keys[1]).is_some())
    };
    if interrupted(g, p, &keys)? || !still_valid(g) {
        crate::glog!(g, "    ...{} is stopped", cmb.name);
        g.player_mut(p).stat("combo_stopped", 1);
        let by = crate::t6stats::last_counter_name(g);
        crate::t6stats::combo_stop(g, p, cmb.name, &by);
        return Ok(true);
    }
    finish_line(g, p, cmb, takes)?;
    if g.over && g.winner == Some(p) {
        crate::t6stats::combo_win(g, p, cmb.name);
    }
    Ok(true)
}

/// a combo with declared steps: each step is answerable in its own way (`StepKind`); an answered step stops the combo
/// (the pieces already played stay, and p may go for another line later), and once the last one passes the loop is
/// executed abstractly
pub fn run_steps(g: &mut Game, p: PlayerId, cmb: &Combo) -> Res<bool> {
    let takes = cmb.takes.map(|f| f(g, p));
    run_line(g, p, cmb, takes)
}

/// the line's loop has run: its own finish, else the opponents it takes out lose. Its pieces are read again around
/// every loop window in there (`zones::loop_window`)
fn finish_line(g: &mut Game, p: PlayerId, cmb: &Combo, takes: Option<Takes>) -> Res {
    let before = std::mem::replace(&mut g.loop_groups, cmb.groups);
    let read = std::mem::replace(&mut g.loop_takes, cmb.takes);
    let r = match (cmb.finish, takes) {
        (Some(f), _) => f(g, p),
        (None, Some(t)) => crate::ai::win_over(g, p, &t, "combo"),
        (None, None) => crate::ai::win(g, p, "combo", Some(true)),
    };
    g.loop_groups = before;
    g.loop_takes = read;
    r
}

/// the line's own mana is not there: it stops, and that is a change to the turn (the line was gone for)
fn out_of_mana(g: &mut Game, p: PlayerId, cmb: &Combo) -> bool {
    crate::glog!(g, "    ...{} fizzles (its mana is gone)", cmb.name);
    g.player_mut(p).stat("combo_stopped", 1);
    crate::t6stats::combo_stop(g, p, cmb.name, "fizzled");
    true
}

fn run_line(g: &mut Game, p: PlayerId, cmb: &Combo, takes: Option<Takes>) -> Res<bool> {
    g.window_passed.clear(); // a new line: everyone is asked again
    let (gn, pips) = cmb.mana;
    let later = in_place(g, bill_from(g, p, cmb, 0));
    if (gn > 0 || !pips.is_empty()) && !reserve::keeping(g, p, later, |g| pay(g, p, gn, pips, false))?.ok() {
        return Ok(out_of_mana(g, p, cmb)); // none of its steps happens
    }
    let mut earlier: Option<CardId> = None; // --- t6-stops: the last answer an earlier step met
    for (n, st) in cmb.steps.iter().enumerate() {
        earlier = g.last_counter.or(earlier);
        g.last_counter = None;
        // held while the step runs: what it pays after its first cost, and what the steps after it pay
        let own = (st.bill)(g, p);
        let n_own = own.len();
        let priced = in_place(g, own.into_iter().chain(bill_from(g, p, cmb, n + 1)).collect());
        let (own, after) = priced.split_at(n_own);
        let rest: Vec<Later> = own.iter().skip(1).chain(after).cloned().collect();
        let ok = match st.kind {
            StepKind::Spell | StepKind::Engine => reserve::keeping(g, p, rest, |g| (st.run)(g, p))?,
            StepKind::Trigger | StepKind::Ability | StepKind::Equip => {
                let (cg, cp) = st.pay;
                let all: Vec<Later> = priced.clone();
                if !can_pay(g, p, cg, cp, false)
                    || ((cg > 0 || !cp.is_empty())
                        && !reserve::keeping(g, p, all, |g| pay(g, p, cg, cp, false))?.checked())
                {
                    false
                } else {
                    let src = (st.src)(g, p);
                    if st.kind == StepKind::Equip {
                        // model-gaps-a4: the equip is on the stack as a copyable ability (Camera, Rings)
                        let mut ran = false;
                        let resolved = ability_run_w(g, p, src, None, st.label, Some(6.0), None, 0.0, |g, _| {
                            ran = reserve::keeping(g, p, rest.clone(), |g| (st.run)(g, p))?;
                            Ok(())
                        })?;
                        resolved && ran
                    } else {
                        let resolved = if st.kind == StepKind::Trigger {
                            trigger_window(g, p, src, st.label, Some(6.0))?
                        } else {
                            ability_window(g, p, src, st.label, Some(6.0), None)?
                        };
                        if resolved && !g.over { reserve::keeping(g, p, rest, |g| (st.run)(g, p))? } else { resolved }
                    }
                }
            }
            StepKind::Permanent => {
                if !reserve::keeping(g, p, rest, |g| (st.run)(g, p))? {
                    false
                } else {
                    let keys: Vec<PermId> = (st.keys)(g, p).into_iter().filter(|&k| g.perm(k).on_bf).collect();
                    !interrupted(g, p, &keys)?
                }
            }
        };
        if g.over {
            return Ok(true);
        }
        if !ok {
            crate::glog!(g, "    ...{} stops at step {} ({})", cmb.name, n + 1, st.label);
            g.player_mut(p).stat("combo_stopped", 1);
            let by = stop_by(g, &format!("step {} ({})", n + 1, st.label), earlier);
            crate::t6stats::combo_stop(g, p, cmb.name, &by);
            return Ok(true);
        }
    }
    finish_line(g, p, cmb, takes)?;
    if g.over && g.winner == Some(p) {
        crate::t6stats::combo_win(g, p, cmb.name);
    }
    Ok(true)
}

/// combos.interrupted: each opponent may answer one key piece with instant-speed removal (or a stifle effect)
/// before the loop runs
pub(crate) fn interrupted(g: &mut Game, p: PlayerId, keys: &[PermId]) -> Res<bool> {
    if keys.is_empty() {
        return Ok(false);
    }
    let mut asked = false;
    for q in g.after(p).collect::<Vec<_>>() {
        if !g.player(q).alive || q == p || g.over {
            continue;
        }
        if crate::human::is_human(g, q) {
            // nothing of a person's is cast for them: they have priority (`persons_window`, once for all of them)
            // and the board is looked at again
            if !asked {
                asked = true;
                let countered = crate::engine::stack::persons_window(g, p, keys[0], "the loop's ability")?;
                if countered || !keys_stand(g, p, keys) {
                    return Ok(true);
                }
            }
            continue;
        }
        if !castable_any(g, q) {
            continue;
        }
        if g.rng.random() > 0.95 {
            continue;
        }
        for c in g.player(q).hand.clone() {
            let d = g.db.get(c);
            let Some(rem) = d.tags.str(Tag::Rem) else { continue };
            if !(d.instant || d.tag(Tag::Flash)) || !castable(g, q, c, "hand") {
                continue;
            }
            let tgt = d.tags.str(Tag::Tgt).unwrap_or("c");
            let tg: Vec<PermId> = legal_targets(g, q, rem, tgt, d.tag(Tag::Mv4), Some(c))
                .into_iter()
                .filter(|m| keys.contains(m))
                .collect();
            // Wear // Tear: the half that hits this target, or both (CR 702.102), with that way's cost
            let split = &*d.name == crate::impls::split::WEAR_TEAR;
            if tg.is_empty() || !split && !can_pay_cost(g, q, c) {
                continue;
            }
            let mut ctx = Ctx { target: Some(tg[0]), ..Ctx::default() };
            let cost = if split {
                let pays = |g: &Game, way: &Cost| crate::engine::mana::can_pay_spell(g, q, c, way, false);
                let Some(way) = crate::impls::split::ai_prepare(g, q, c, tg[0], &mut ctx, &pays) else { continue };
                way
            } else {
                cost_of(g, q, c)
            };
            let pay = |h: &mut Game| pay_price(h, q, c, &cost, false).map(|paid| paid.ok());
            if !crate::engine::cast::cast_held(g, q, c, "hand", "hand", ctx, pay)?.was_cast() {
                continue;
            }
            g.last_counter = Some(c);
            if !g.perm(tg[0]).on_bf || g.perm(tg[0]).phased {
                g.player_mut(q).stat("combo_stops_removal", 1);
                return Ok(true);
            }
            break;
        }
        // Tishana's Tidebinder / Siren Stormtamer style: counter the activated ability
        for c in g.player(q).hand.clone() {
            if name_of(g, c) == "Tishana's Tidebinder"
                && crate::engine::mana::can_pay_cast(g, q, c, 2, "U")
                && castable(g, q, c, "hand")
            {
                if !crate::engine::mana::pay_cast(g, q, c, 2, "U")?.checked() {
                    return Ok(false);
                }
                let hand = &mut g.player_mut(q).hand;
                if let Some(i) = hand.iter().position(|&x| x == c) {
                    hand.remove(i);
                }
                enter(g, q, c, Enter { was_cast: true, ..Enter::default() })?;
                g.player_mut(q).stat("combo_stops_ability", 1);
                g.last_counter = Some(c);
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// p still has every key permanent of the loop: on the battlefield, not phased out, under p's control
pub(crate) fn keys_stand(g: &Game, p: PlayerId, keys: &[PermId]) -> bool {
    keys.iter().all(|&k| {
        let x = g.perm(k);
        x.on_bf && !x.phased && x.owner == p
    })
}

/// combos.castable_any: may q cast an instant now (no lock forbids it)? Python asks the locks about a blank
/// instant with mana value 0; Pact of Negation (an instant with mana value 0 that no lock singles out) stands in.
fn castable_any(g: &Game, q: PlayerId) -> bool {
    if g.hooks.is_empty() {
        return true;
    }
    match g.db.id("Pact of Negation") {
        Some(c) => crate::engine::hooks::allowed(g, q, c, "hand"),
        None => true,
    }
}

/// whether p would go for a line now
enum Offer {
    No,
    /// ready, but the Tier 6 go rules say wait: the table can still stop it (or the plan slot says wait)
    Held,
    /// `value`: what going for it is worth (`line_value`); `casts`: it casts a spell, so it can be countered
    Go {
        value: f64,
        casts: bool,
    },
}

/// the names of p's cards in hand and on the battlefield, built once: the same test as `has_piece` for every combo
/// which lines name a card p holds (hand, or a permanent not phased out): `all()`'s index by piece name, built once
/// (the planner asks this at every node: hashing every name of every line against what is held was a fifth of a cEDH
/// pod's time)
#[doc(hidden)]
pub fn touched_lines(g: &Game, p: PlayerId) -> Vec<bool> {
    static BY_PIECE: std::sync::OnceLock<HashMap<&'static str, Vec<usize>>> = std::sync::OnceLock::new();
    let by_piece = BY_PIECE.get_or_init(|| {
        let mut m: HashMap<&'static str, Vec<usize>> = HashMap::new();
        for (i, cmb) in all().iter().enumerate() {
            for &n in cmb.groups.iter().flat_map(|grp| grp.iter()) {
                m.entry(n).or_default().push(i);
            }
        }
        m
    });
    let pl = g.player(p);
    let out = pl.perms.iter().filter(|&&m| !g.perm(m).phased).filter_map(|&m| g.perm(m).cd);
    let mut touched = vec![false; all().len()];
    for c in pl.hand.iter().copied().chain(out) {
        for &i in by_piece.get(name_of(g, c)).into_iter().flatten() {
            touched[i] = true;
        }
    }
    touched
}

/// the one test of "p would go for this line now", read by `combo_options` and `ready_line`
fn offer(g: &Game, p: PlayerId, cmb: &Combo, touched: bool, read: Option<(Ready, Option<Takes>)>) -> Offer {
    // a line that starts from the command zone or the library (Godo) has no piece in hand to gate on: ask `ready`
    if !touched && (cmb.steps.is_empty() || !(cmb.ready)(g, p).0) {
        return Offer::No;
    }
    if g.player(p).combo_turn == Some((g.player(p).turns, cmb.name)) {
        return Offer::No; // already gone for this turn: `attempt_run` refuses a second try
    }
    let ((ok, _, casts), takes) = read.unwrap_or_else(|| ready_and_takes(g, p, cmb));
    if !ok || !playable(g, p, cmb, &casts) {
        return Offer::No;
    }
    if crate::impls::t6_plans::go_rules(g, p) && !crate::ai::t6_table::go_ok(g, p, cmb.name) {
        return Offer::Held;
    }
    match line_value(g, p, cmb, &casts, takes) {
        Some(value) => Offer::Go { value, casts: !casts.is_empty() },
        None => Offer::No,
    }
}

/// a catalogued line p is about to attempt (`combo_options` would offer it now), so protection is used first
pub fn ready_line(g: &Game, p: PlayerId) -> Option<&'static str> {
    if crate::ai::is_main(hand_key(g, p)) {
        return None; // JD's decks run their lines from their own code
    }
    let touched = touched_lines(g, p);
    let mut lines = all().iter().zip(touched);
    lines.find(|&(cmb, t)| matches!(offer(g, p, cmb, t, None), Offer::Go { .. })).map(|x| x.0.name)
}

/// combos.combo_options: go for a ready combo (an outside deck's; ctr_risk: the chance a spell in it is countered)
pub fn combo_options(g: &mut Game, p: PlayerId, ctr_risk: f64, post: Option<bool>) -> Res<Vec<Opt>> {
    // Tier 6 speed measurement: stats only. What it reads of a line is read once: the loop below takes it over
    let mut read = if g.player(p).t6 && post.is_some() { t6_measure(g, p) } else { vec![] };
    let key = hand_key(g, p);
    if post.is_none() || crate::ai::is_main(key) {
        return Ok(vec![]); // g.combo_decks: the outside decks
    }
    let mut out = vec![];
    let mut held_back = false;
    let touched = touched_lines(g, p);
    for (i, cmb) in all().iter().enumerate() {
        let seen = read.iter().position(|x| x.0 == i).map(|at| read.swap_remove(at).1);
        match offer(g, p, cmb, touched[i], seen) {
            Offer::No => {}
            Offer::Held => held_back = true, // --- cali-c4: counted below (stats only), once the borrow of `g` ends
            Offer::Go { value, casts } => {
                let risk = if casts { ctr_risk } else { 0.0 };
                out.push(Opt {
                    utility: value - 6.0 * risk,
                    label: format!("combo: {}", cmb.name),
                    act: Some(Action::Plan { f: attempt, arg: i as i64 }),
                });
            }
        }
    }
    if held_back {
        crate::ai::t6_table::note_go_held(g, p);
    }
    Ok(out)
}

/// what a ready line that takes every opponent out is worth going for (and one that takes out nobody: Karn's lock,
/// Yawgmoth's wipe)
const WIN_VALUE: f64 = 14.0;
/// and one that takes out only some of them: above an ordinary play, below a win
const PARTIAL_VALUE: f64 = 12.0;

/// `cmb.ready`, with whom the line takes out where one reading gives both (the costly plans, read once)
fn ready_and_takes(g: &Game, p: PlayerId, cmb: &Combo) -> (Ready, Option<Takes>) {
    let both = |x: Option<(Vec<PermId>, Vec<CardId>, Takes)>| {
        x.map_or_else(|| (NOT_READY(), None), |(keys, casts, takes)| ((true, keys, casts), Some(takes)))
    };
    match cmb.name {
        "Isochron Scepter + Dramatic Reversal" => both(scepter_plan(g, p)),
        "Power Artifact / Rings of Brighthearth + Monolith" => {
            both(monolith_plan(g, p).map(|(keys, takes)| (keys, vec![], takes)))
        }
        "Yawgmoth + undying loop + a death payoff" => both(yawg_plan(g, p).map(|(keys, takes)| (keys, vec![], takes))),
        "Sanguine Bond + Exquisite Blood" => both(bond_halves(g, p).and_then(|pair| started(g, p, pair))),
        "Aluren + Chulane + a bouncing creature" => both(aluren_plan(g, p)),
        "Kinnan + Basalt Monolith" => both(kinnan_basalt_plan(g, p).map(|(keys, takes)| (keys, vec![], takes))),
        "Kinnan + Basalt Monolith + Thrasios (draw the deck)" => {
            both(crate::impls::t6_combos_extra::thrasios_plan(g, p))
        }
        "Kinnan + Freed from the Real / Pemmin's Aura" => {
            both(kinnan_aura_plan(g, p).map(|(keys, takes)| (keys, vec![], takes)))
        }
        _ => ((cmb.ready)(g, p), None),
    }
}

/// what going for the ready line `cmb` is worth; None: not offered, a partial kill that would spend a piece of a win
/// that is ready or a turn away
fn line_value(g: &Game, p: PlayerId, cmb: &Combo, casts: &[CardId], takes: Option<Takes>) -> Option<f64> {
    let takes = takes.or_else(|| cmb.takes.map(|f| f(g, p)));
    let short = match &takes {
        Some(t) => !t.is_empty() && !t.full(g, p),
        None => takes_permanents(cmb),
    };
    let odds = takes.as_ref().and_then(|t| t.chance);
    if !short {
        return Some(WIN_VALUE * odds.unwrap_or(1.0));
    }
    let keep = spends_a_win(g, p, cmb, casts) || takes.is_some_and(|t| keeps_for_the_table(g, p, cmb, casts, &t));
    (!keep).then_some(PARTIAL_VALUE * odds.unwrap_or(1.0))
}

/// a partial kill that spends cards, weighed against keeping them for the whole table next turn: it is taken when it
/// removes the player who threatens p most, or p is not expected to live to its next turn; otherwise the cards are kept
/// if the same line would take everyone with one more turn's mana
fn keeps_for_the_table(g: &Game, p: PlayerId, cmb: &Combo, casts: &[CardId], now: &Takes) -> bool {
    let Some(takes) = cmb.takes else { return false };
    if used_up(g, p, cmb, casts).is_empty() {
        return false;
    }
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let worst = max_by(&opps, |q| crate::engine::values::threat(g, p, q));
    if worst.is_some_and(|q| now.who.contains(&q) || now.alt_who.contains(&q)) || may_die_first(g, p) {
        return false;
    }
    let mut next = next_turn(g, p);
    let Some(land) = next.db.id("Wastes") else { return false };
    next.add_land(p, land, false);
    let later = takes(&next, p);
    later.chance.is_none() && later.full(&next, p)
}

/// p may not live to its next turn: an opponent's creatures, less the biggest ones p's creatures can each block, have
/// the power to take all of p's life
fn may_die_first(g: &Game, p: PlayerId) -> bool {
    let creatures = |q: PlayerId| g.player(q).perms.iter().copied().filter(|&m| !g.perm(m).phased && g.is_creature(m));
    let blockers = creatures(p).count();
    g.opps(p).any(|q| {
        let mut power: Vec<i32> = creatures(q).map(|m| crate::engine::values::epow(g, m).max(0)).collect();
        power.sort_unstable_by(|a, b| b.cmp(a));
        power.into_iter().skip(blockers).fold(0i32, i32::saturating_add) >= g.player(p).life
    })
}

/// the board as p's next main phase finds it, as far as p's own side goes: untapped and able to act
fn next_turn(g: &Game, p: PlayerId) -> Game {
    let mut next = g.clone();
    next.active = Some(p);
    next.step = TurnStep::Main1;
    for m in next.player(p).perms.clone().into_iter().chain(next.player(p).lands.clone()) {
        next.perm_mut(m).tapped = false;
        next.perm_mut(m).sick = false;
    }
    next.player_mut(p).turn_casts = None;
    next.player_mut(p).combat_no = 0;
    next
}

/// a line whose payoff is the table's permanents (Agent of Treachery blinked without end): it takes no player out
fn takes_permanents(cmb: &Combo) -> bool {
    cmb.groups.iter().any(|grp| grp.contains(&"Agent of Treachery"))
}

/// the names of p's cards a line uses up: what it casts, its pieces in hand (a line with steps casts them itself), the
/// hand it discards, and the creatures it sacrifices or destroys
fn used_up<'a>(g: &'a Game, p: PlayerId, cmb: &Combo, casts: &[CardId]) -> Vec<&'a str> {
    let holds = |n: &str| cmb.groups.iter().any(|grp| grp.contains(&n));
    let mut cards = line_cards(g, p, cmb, casts);
    if holds("Lion's Eye Diamond") {
        cards.extend(g.player(p).hand.iter().copied()); // cracking it discards the hand
    }
    let mine = || g.player(p).perms.iter().copied();
    if holds("Blasphemous Act") {
        cards.extend(mine().filter(|&m| g.is_creature(m)).filter_map(|m| g.perm(m).cd));
    }
    if holds("Exquisite Blood")
        && let Some(Starter::Sacrifice(_, m)) = bond_starter(g, p, casts)
    {
        cards.extend(g.perm(m).cd);
    }
    let mut names: Vec<&str> = cards.into_iter().map(|c| name_of(g, c)).collect();
    // (a line that draws into its Finale lists no Finale among its pieces)
    const FINALE: &str = "Finale of Devastation";
    if cmb.steps.iter().any(|s| matches!(s.kind, StepKind::Spell) && s.label.ends_with(FINALE)) {
        names.push(FINALE);
    }
    names
}

/// do the cards the line uses up belong to another line of p's that would win now, or once p has untapped?
fn spends_a_win(g: &Game, p: PlayerId, cmb: &Combo, casts: &[CardId]) -> bool {
    let spent = used_up(g, p, cmb, casts);
    if spent.is_empty() {
        return false;
    }
    let next = next_turn(g, p);
    lines_of(g, p).iter().map(|&i| all()[i]).any(|other| {
        other.name != cmb.name
            && other.groups.iter().any(|grp| grp.iter().any(|n| spent.contains(n)))
            && [g, &next].iter().any(|&at| {
                (other.ready)(at, p).0
                    && other.takes.is_some_and(|f| {
                        let t = f(at, p);
                        t.chance.is_none() && t.full(at, p)
                    })
            })
    })
}

// --- ai-fix: C
/// What ritual `r` is worth to p's catalogued lines: the utility of going for a line that is ready now, can't be paid
/// for from the open mana, and can once `r` is cast (`after`: p's mana units then), gated as `combo_options` gates its
/// offer (a piece held, not gone for this turn, the Tier 6 table's `go_ok`). None if no line needs it. A ritual that is
/// itself a piece of the line, or one of its casts, doesn't count.
pub fn line_enabled_by(g: &Game, p: PlayerId, r: CardId, after: &[crate::engine::mana::Unit]) -> Option<f64> {
    let key = hand_key(g, p);
    if crate::ai::is_main(key) {
        return None; // JD's decks run their lines from their own code (`combo_options` offers them none)
    }
    let rn = name_of(g, r);
    let held: std::collections::HashSet<&str> = {
        let pl = g.player(p);
        let mut s: std::collections::HashSet<&str> = pl.hand.iter().map(|&c| name_of(g, c)).collect();
        s.extend(pl.perms.iter().filter(|&&m| !g.perm(m).phased).filter_map(|&m| g.perm(m).cd).map(|c| name_of(g, c)));
        s
    };
    for cmb in all() {
        let piece_held = cmb.groups.iter().any(|grp| grp.iter().any(|n| held.contains(n)));
        if !piece_held || cmb.groups.iter().any(|grp| grp.contains(&rn)) {
            continue;
        }
        if g.player(p).combo_turn == Some((g.player(p).turns, cmb.name)) {
            continue;
        }
        let (ok, _, casts) = (cmb.ready)(g, p);
        if !ok || casts.contains(&r) {
            continue;
        }
        let (gn, pips) = mana_need(g, p, cmb, &casts);
        if can_pay(g, p, gn, &pips, false) || !crate::engine::mana::can_plan(g, after, gn, &pips) {
            continue;
        }
        if crate::impls::t6_plans::go_rules(g, p) && !crate::ai::t6_table::go_ok(g, p, cmb.name) {
            continue;
        }
        let Some(value) = line_value(g, p, cmb, &casts, None) else { continue };
        return Some(value);
    }
    None
}

/// any modeled combo is ready (Ad Nauseam stops there)
pub fn combo_ready(g: &Game, p: PlayerId) -> bool {
    all().iter().any(|cmb| (cmb.ready)(g, p).0)
}

/// combos.full_deck_names: the cards of p's deck in its library, hand, graveyard and on the battlefield (lands
/// aside)
fn full_deck_names(g: &Game, p: PlayerId) -> Vec<&str> {
    let pl = g.player(p);
    let mut out: Vec<&str> = pl.library.iter().chain(&pl.hand).chain(&pl.gy).map(|&c| name_of(g, c)).collect();
    out.extend(pl.perms.iter().filter_map(|&m| g.perm(m).cd).map(|c| name_of(g, c)));
    out
}

/// combos.missing_pieces: for tutors, the pieces of this player's closest combo that it doesn't have (any combo
/// whose pieces are in its deck; a combo with some pieces already in hand or play first)
pub fn missing_pieces(g: &Game, p: PlayerId) -> Vec<CardId> {
    // --- ai-fix: B: a line complete but for its mana wants the mana first
    let mana = mana_for_lines(g, p);
    if !mana.is_empty() {
        return mana;
    }
    let deck = full_deck_names(g, p);
    // --- ai-fix: B: a card p put on top of its library itself is on its way: not missing
    let top: Vec<&str> = crate::engine::tutors::known_top(g, p).into_iter().map(|c| name_of(g, c)).collect();
    let mut best: Option<(usize, Vec<&str>)> = None;
    for cmb in all() {
        if !cmb.groups.iter().all(|grp| grp.iter().any(|n| deck.contains(n))) {
            continue;
        }
        let miss: Vec<&[&str]> = cmb
            .groups
            .iter()
            .copied()
            .filter(|grp| !has_piece(g, p, grp) && !grp.iter().any(|n| top.contains(n)))
            .collect();
        if miss.is_empty() {
            continue;
        }
        let lib: Vec<&str> = g.player(p).library.iter().map(|&c| name_of(g, c)).collect();
        let want: Vec<&str> = miss.iter().flat_map(|grp| grp.iter().copied()).filter(|n| lib.contains(n)).collect();
        if want.is_empty() {
            continue;
        }
        if best.as_ref().is_none_or(|b| miss.len() < b.0) {
            best = Some((miss.len(), want));
        }
    }
    best.map_or(vec![], |b| b.1.iter().filter_map(|n| g.db.id(n)).collect())
}

// --- ai-fix: B
/// For tutors: the mana to fetch for a line of p's deck whose every piece p holds but which it can't pay for (rituals
/// in hand counted). First the library cards that make it payable this turn once in hand: a ritual or a noncreature
/// rock cast from the open mana, or a land while p's land drop is still to come. Then, when p's mana next turn
/// (`next_turn_mana`) falls short of the line, the cards that close the gap by then: a land if it holds none, a rock
/// that makes more than it costs. Empty when no line waits for mana, or no card helps.
pub(crate) fn mana_for_lines(g: &Game, p: PlayerId) -> Vec<CardId> {
    use crate::engine::mana::{
        land_card_unit, mana_units, next_turn_mana, ritual_out, units_after_cast, units_pay_with_rituals,
    };
    let pl = g.player(p);
    let u = mana_units(g, p, false);
    let drop_now = g.active == Some(p) && pl.land_turn != pl.turns as i32;
    let land_in_hand = pl.hand.iter().any(|&c| g.db.get(c).land);
    let next = next_turn_mana(g, p);
    let (mut now, mut later): (Vec<CardId>, Vec<CardId>) = (vec![], vec![]);
    for i in lines_of(g, p).iter().copied() {
        let cmb = all()[i];
        let (ok, _, casts) = (cmb.ready)(g, p);
        if !ok || affordable(g, p, cmb, &casts) {
            continue;
        }
        let (gn, pips) = mana_need(g, p, cmb, &casts);
        let total = gn + pips.chars().count() as u32;
        let skip = line_cards(g, p, cmb, &casts);
        let mut seen: Vec<&str> = vec![];
        for &c in &pl.library {
            let d = g.db.get(c);
            if seen.contains(&&*d.name) {
                continue;
            }
            seen.push(&*d.name);
            let rock = !d.creature && d.tags.str(Tag::Rock).is_some();
            if d.land {
                let mut v = u.clone();
                v.push(land_card_unit(g, p, c));
                if drop_now && units_pay_with_rituals(g, p, &v, gn, &pips, &skip) {
                    now.push(c);
                } else if !land_in_hand
                    && next < total
                    && next + crate::engine::mana::net_amt(g, &v, &v[u.len()]) >= total
                {
                    later.push(c);
                }
            } else if rock || ritual_out(g, p, c).is_some() {
                let after = units_after_cast(g, p, c, &u);
                if after.is_some_and(|v| units_pay_with_rituals(g, p, &v, gn, &pips, &skip)) {
                    now.push(c);
                } else if rock && next < total {
                    let cost = cost_of(g, p, c);
                    let out: u32 = d.tags.str(Tag::Rock).and_then(|r| r.split(':').next()?.parse().ok()).unwrap_or(1);
                    if next + out >= total + cost.total() {
                        later.push(c);
                    }
                }
            }
        }
    }
    for c in later {
        if !now.contains(&c) {
            now.push(c);
        }
    }
    now
}

/// combos.piece_threat: extra value of m if it's a piece of a combo whose other pieces its controller has on the
/// battlefield (7), or all but one of them in hand or play (2.5)
pub fn piece_threat(g: &Game, m: PermId) -> f64 {
    let Some(c) = g.perm(m).cd else { return 0.0 };
    let name = name_of(g, c);
    if !is_piece_name(name) {
        return 0.0;
    }
    let p = g.perm(m).owner;
    for cmb in all() {
        if quiet(cmb) || !cmb.groups.iter().any(|grp| grp.contains(&name)) {
            continue;
        }
        let others: Vec<&[&str]> = cmb.groups.iter().copied().filter(|grp| !grp.contains(&name)).collect();
        if others.iter().all(|grp| grp.iter().any(|n| on_bf(g, p, n).is_some())) {
            return 7.0;
        }
        if others.iter().filter(|grp| has_piece(g, p, grp)).count() + 1 >= others.len() {
            return 2.5;
        }
    }
    0.0
}

/// combos.combo_imp: importance of a spell for counterspell decisions: it completes (9) or nearly completes (7) a
/// combo
pub fn combo_imp(g: &Game, p: PlayerId, c: CardId) -> f64 {
    let name = name_of(g, c);
    if !is_piece_name(name) {
        return 0.0;
    }
    for cmb in all() {
        if quiet(cmb) || !cmb.groups.iter().any(|grp| grp.contains(&name)) {
            continue;
        }
        let others: Vec<&[&str]> = cmb.groups.iter().copied().filter(|grp| !grp.contains(&name)).collect();
        if others.iter().all(|grp| grp.iter().any(|n| on_bf(g, p, n).is_some())) {
            return 9.0;
        }
        if others.iter().all(|grp| has_piece(g, p, grp)) {
            return 7.0;
        }
    }
    0.0
}

/// `combo_imp` as p's opponents can judge it, from public information only: it completes a combo whose other pieces are
/// all on the battlefield or on the stack (9), or the others are all visible (battlefield, stack, graveyard, a commander
/// in the command zone), or one is not and p plays a deck built on that combo, so a player assumes p holds it (7). A
/// combo that cannot happen as the board stands (`PieceRole`) counts for nothing.
pub fn combo_imp_seen(g: &Game, p: PlayerId, c: CardId) -> f64 {
    combo_imp_cast(g, p, c, None)
}

/// `combo_imp_seen` of a spell being cast with this X (None: not known, taken as enough)
pub(crate) fn combo_imp_cast(g: &Game, p: PlayerId, c: CardId, x: Option<i32>) -> f64 {
    combo_threats(g, p, c, x).iter().map(|x| x.0).fold(0.0, f64::max)
}

/// how a line takes the opponents out, for the counter rating. The engine's own `Combo::takes` reads the board as it
/// stands, which a piece being cast is not on yet
#[derive(Clone, Copy)]
enum KillBy {
    /// "you win the game": every opponent at once, or nobody
    Win,
    /// attacks: one attack step (`one_swing`), or any number of combats
    Attack { one_swing: bool },
    /// damage aimed at one player at a time
    Ping,
    /// life loss
    Drain,
    /// emptied libraries
    Mill,
}

/// the lines whose kill is one way only; every other line (a mana or draw loop with a finisher) can take anyone who can
/// lose
const KILL_BY: &[(&str, KillBy)] = {
    use KillBy::{Attack, Drain, Mill, Ping, Win};
    const ONE: KillBy = Attack { one_swing: true };
    const MANY: KillBy = Attack { one_swing: false };
    &[
        ("Thassa's Oracle + Demonic Consultation / Tainted Pact", Win),
        ("Underworld Breach + Lion's Eye Diamond + Brain Freeze (Thassa's Oracle finish)", Win),
        ("Ad Nauseam into a win", Win),
        ("Doomsday + Thassa's Oracle", Win),
        ("Doctor Doom + Demonic Consultation / Tainted Pact", Win),
        ("Doctor Doom + Necropotence", Win),
        ("Kiki-Jiki + Zealous Conscripts / Felidar / Resto", ONE),
        ("Dualcaster Mage + a copy spell", ONE),
        ("Umbral Mantle + a big mana Elf + Ezuri", ONE),
        ("Krenko + Umbral Mantle / Staff of Domination + Ashnod's Altar / Mana Echoes", ONE),
        ("Kinnan + Basalt Monolith + Thrasios (draw the deck)", ONE),
        ("Kinnan + Basalt Monolith + Mirage Mirror ({U}{G} outlet)", ONE),
        ("Dark Depths + Thespian's Stage", MANY),
        ("Helm of the Host + Combat Celebrant", MANY),
        ("Rionya, Fire Dancer + Combat Celebrant", MANY),
        ("Godo + Helm of the Host (Hammer of Nazahn out)", MANY),
        ("Godo + Helm of the Host (Brass Squire attaches)", MANY),
        ("Godo + Helm of the Host (Magnetic Theft attaches)", MANY),
        ("Godo + Helm of the Host (equip {5})", MANY),
        ("Godo + Peter Parker's Camera copies the enter trigger", MANY),
        ("Godo + Hammer first, then a copy spell on Godo", MANY),
        ("Godo + Hammer first, then Cursed Mirror / Sculpting Steel as Godo", MANY),
        ("Godo + Hammer first, then Jaxis copies Godo", MANY),
        ("Goblin Welder + Goblin Engineer, then Godo", MANY),
        ("Godo already out, Hammer out: Cursed Mirror / Sculpting Steel as a second Godo", MANY),
        ("Godo already out, Hammer out: Jaxis blitzes a copy of Godo", MANY),
        ("Godo already out, Hammer out: a token copy spell on Godo", MANY),
        ("Godo + Basalt Monolith + a copied Kinnan", MANY),
        ("Heliod, Sun-Crowned + Walking Ballista", Ping),
        ("Heliod, Sun-Crowned + Triskelion", Ping),
        ("Mikaeus + Triskelion", Ping),
        ("Wrathful Red Dragon + Blasphemous Act", Ping),
        ("Bolas's Citadel + Sensei's Divining Top + Aetherflux Reservoir", Ping),
        ("Sanguine Bond + Exquisite Blood", Drain),
        (
            "Vito / Enduring Tenacity / Sanguine Bond / Marauding Blight-Priest + Exquisite Blood / Bloodthirsty Conqueror",
            Drain,
        ),
        ("Preston + Felidar Guardian + Radiant Solar (flicker spell)", Drain),
        ("Preston + Felidar Guardian + Radiant Solar (loop running)", Drain),
        ("Dack Fayden: the first flip wins the turn (35 piles)", Drain),
        ("Nim Deathmantle + Ashnod's Altar + Marionette Apprentice", Drain),
        ("Underworld Breach + Lion's Eye Diamond + Brain Freeze (at the table)", Mill),
        ("Scion as Prismari + Underworld Breach + Manamorphose + Brain Freeze (at the table)", Mill),
    ]
};

/// the line names `KILL_BY` sorts (a test checks each is a line)
#[doc(hidden)]
pub fn kill_by_names() -> impl Iterator<Item = &'static str> {
    KILL_BY.iter().map(|x| x.0)
}

/// the opponents line `cmb` could take out, whatever of it is in place
fn line_reach(g: &Game, p: PlayerId, cmb: &Combo) -> Vec<PlayerId> {
    // the Karn + Lattice line locks the whole table; it takes nobody out, and no hoser of a kill stops it
    if cmb.takes.is_none() {
        return g.opps(p).filter(|&q| g.player(q).alive).collect();
    }
    let who = |f: &dyn Fn(PlayerId) -> bool| check::opps_where(g, p, f);
    match KILL_BY.iter().find(|x| x.0 == cmb.name).map(|x| x.1) {
        Some(KillBy::Win) => check::outright(g, p).who,
        Some(KillBy::Attack { one_swing }) => who(&|q| check::attackable(g, p, q, one_swing)),
        Some(KillBy::Ping) => check::pinged(g, p).who,
        Some(KillBy::Drain) => who(&|q| can_kill(g, p, q, Kill::LifeLoss)),
        Some(KillBy::Mill) => check::milled(g, p).who,
        None => who(&|q| check::can_lose(g, q)),
    }
}

/// the lines spell c is a piece of, as the table rates them: (importance, the opponents it would take out). Only lines
/// that could take someone out
pub(crate) fn combo_threats(g: &Game, p: PlayerId, c: CardId, x: Option<i32>) -> Vec<(f64, Vec<PlayerId>)> {
    let name = name_of(g, c);
    // (in a planner's copy only the planner's player acts: nobody answers its spells, so nobody rates them)
    if g.in_search || !is_piece_name(name) {
        return vec![];
    }
    (0..all().len()).filter_map(|i| line_threat(g, p, c, x, i)).collect()
}

/// line i as `combo_threats` rates spell c, a piece of it: None when it is no part of it or cannot take anyone out
pub fn line_threat(g: &Game, p: PlayerId, c: CardId, x: Option<i32>, i: usize) -> Option<(f64, Vec<PlayerId>)> {
    let name = name_of(g, c);
    let cmb = all()[i];
    if quiet(cmb) || !cmb.groups.iter().any(|grp| grp.contains(&name)) {
        return None;
    }
    let heliod = cmb.groups.iter().any(|grp| grp.contains(&"Heliod, Sun-Crowned"));
    let others = || cmb.groups.iter().copied().filter(|grp| !grp.contains(&name));
    // (whatever else is out: a Ballista cast for too little dies as it enters)
    if !x_enough(name, x, heliod) {
        return None;
    }
    // what the engine itself would do past the cards that stop lines, when any is out; else what the pieces' own
    // texts allow: a piece that cannot do its part, with no other card for it, and the combo cannot happen
    match past_stoppers(g, p, c, i) {
        Some(false) => return None,
        Some(true) => {}
        None => {
            if !cast_piece_works(g, p, c, x, heliod)
                || others().any(|grp| grp.iter().all(|n| !piece_works(g, p, n, heliod)))
            {
                return None;
            }
        }
    }
    let all_out = others().all(|grp| grp.iter().any(|n| piece_in_place(g, p, n, heliod)));
    let imp = if all_out || spell_fetches_the_rest(g, p, c, x, i) {
        // Heliod's lifelink costs {1}{W}: without it now (and no lifelink already), the win waits a turn
        if heliod && !heliod_lifelink(g, p) { crate::engine::cast::LIKELY_IMP } else { crate::engine::cast::WIN_IMP }
    } else {
        let hidden = others().filter(|grp| !visible_piece(g, p, grp)).count();
        if !(hidden == 0 || (hidden == 1 && deck_combos(g, p).contains(&i))) {
            return None;
        }
        7.0
    };
    // (no kill as it goes off: the table still has a turn. A real lock leaves it none)
    let slow = cmb.takes.is_none() && cmb.name != KARN_LOCK;
    let imp = if slow { imp.min(crate::engine::cast::LIKELY_IMP) } else { imp };
    let reach = line_reach(g, p, cmb);
    (!reach.is_empty()).then_some((imp, reach))
}

/// the card named n of p's list that spell c itself searches p's library for, as it resolves or enters. Public: p's
/// list, and that the card lies in nobody's graveyard, exile or battlefield
fn spell_searches_for(g: &Game, p: PlayerId, c: CardId, x: Option<i32>, n: &str) -> bool {
    let pl = g.player(p);
    let Some(t) = pl.deck_names.iter().copied().chain(pl.commanders()).find(|&t| name_of(g, t) == n) else {
        return false;
    };
    let d = g.db.get(t);
    let wanted = match name_of(g, c) {
        "Godo, Bandit Warlord" => d.has_subtype("equipment"),
        "Goblin Engineer" => d.types.has(crate::cards::Types::ARTIFACT),
        "Finale of Devastation" => d.creature && d.cmc <= x.unwrap_or(0).max(0) as u32,
        _ => false,
    };
    wanted
        && !g.players.iter().any(|q| {
            q.gy.contains(&t)
                || q.exile.contains(&t)
                || q.perms.iter().chain(&q.lands).any(|&m| g.perm(m).cd == Some(t))
        })
}

/// line i with the pieces that are not out still in p's library, where spell c finds them: does the engine's `ready`
/// say it goes through? (nobody may limit or take over p's search)
fn spell_fetches_the_rest(g: &Game, p: PlayerId, c: CardId, x: Option<i32>, i: usize) -> bool {
    let cmb = all()[i];
    let name = name_of(g, c);
    let heliod = cmb.groups.iter().any(|grp| grp.contains(&"Heliod, Sun-Crowned"));
    let fed = cmb
        .groups
        .iter()
        .filter(|grp| !grp.contains(&name) && !grp.iter().any(|n| piece_in_place(g, p, n, heliod)))
        .all(|grp| grp.iter().any(|n| spell_searches_for(g, p, c, x, n)));
    if !fed || crate::engine::hooks::min_search_limit(g, p).is_some() || crate::engine::zones::agent_for(g, p).is_some()
    {
        return false;
    }
    let mut probe = g.clone();
    probe.humans = crate::control::Humans::none();
    probe.log = None;
    probe_spell(&mut probe, p, c, i, false, 0);
    ready_and_castable(&probe, p, cmb)
}

/// the engine's `ready` on a probe, and the casts it names can be made one after another
fn ready_and_castable(probe: &Game, p: PlayerId, cmb: &Combo) -> bool {
    let (ok, _, casts) = (cmb.ready)(probe, p);
    ok && {
        let zone = |x: CardId| {
            let pl = probe.player(p);
            if pl.cmd_zone_of(x) {
                "cmd"
            } else if pl.gy.contains(&x) {
                "gy"
            } else {
                "hand"
            }
        };
        casts_in_a_row(probe, p, &casts.iter().map(|&x| (x, zone(x))).collect::<Vec<_>>())
    }
}

/// Would p's line i go through once p's spell c has resolved? Asked of copies of the game in which p's hand and library
/// are made up again from what everyone knows (`public_hand`), with and without whatever could stop it: no list of
/// cards, the engine's own `ready` and cast checks say what stops. Some(true): it would; Some(false): only without them,
/// so they stop it; None: nothing that could stop it is out, or it is not ready even without them (the pieces' own texts
/// then decide)
fn past_stoppers(g: &Game, p: PlayerId, c: CardId, i: usize) -> Option<bool> {
    let cmb = all()[i];
    let line_card = |n: &str| cmb.groups.iter().any(|grp| grp.contains(&n));
    // every permanent of an opponent
    let theirs: Vec<PermId> = g
        .players
        .iter()
        .filter(|q| q.alive && q.id != p)
        .flat_map(|q| q.perms.iter().chain(&q.lands).copied())
        .filter(|&m| !g.perm(m).phased)
        .collect();
    // and p's own, no part of the line: one that may stop is taken away alone (Urza makes its Cursed Totem a mana source
    // too), and all together those that are no source of mana
    let own: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| !g.perm(m).phased && !line_card(g.perm(m).name)).collect();
    let mana: Vec<PermId> = crate::engine::mana::mana_units(g, p, false)
        .iter()
        .filter_map(|u| match u.src {
            crate::engine::mana::Source::Perm(m) => Some(m),
            _ => None,
        })
        .collect();
    let idle: Vec<PermId> = own.iter().copied().filter(|m| !mana.contains(m)).collect();
    let own_may: Vec<PermId> = own.iter().copied().filter(|&m| may_stop(g, m)).collect();
    let grace = crate::sym::intern("stax_grace");
    let graced: Vec<PlayerId> =
        g.opps(p).filter(|&q| g.player(q).flag_turn.get(&grace) == Some(&g.turn_stamp())).collect();
    let locked = g.silence.is_some_and(|(st, q)| st == g.turn_stamp() && q != p) || !g.player(p).cast_locks.is_empty();
    // nothing that could stop it is out: the permanents, and what the engine asks by name (a needle on a piece, an
    // opponent that cannot lose or does not at 0 life, who searches for p and how much)
    if own_may.is_empty()
        && graced.is_empty()
        && !locked
        && !theirs.iter().any(|&m| may_stop(g, m))
        && !cmb.groups.iter().any(|grp| grp.iter().any(|n| needled(g, n)))
        && g.opps(p).all(|q| {
            !g.player(q).alive || crate::impls::line_check::can_lose(g, q) && !crate::impls::tymna_cards::unlife(g, q)
        })
        && crate::engine::zones::agent_for(g, p).is_none()
        && crate::engine::hooks::min_search_limit(g, p).is_none()
    {
        return None;
    }
    // two boards: c still to be cast by the line itself, and c already resolved. `without`: the opponents' permanents
    // and this turn's locks are gone. `off`: those of p's own are too
    let goes = |without: bool, off: &[PermId], held: u8| {
        // (an instant or sorcery leaves nothing on the battlefield: one board)
        [false, true].into_iter().take(1 + usize::from(g.db.get(c).perm)).any(|resolved| {
            let mut probe = g.clone();
            probe.humans = crate::control::Humans::none();
            probe.log = None;
            if without {
                // had Rest in Peace not been there, what it exiled would lie in the graveyard
                if crate::engine::repl::no_graveyard(&probe, p) {
                    let pl = probe.player_mut(p);
                    let back = pl.exile.to_vec();
                    pl.gy.extend(back);
                    pl.exile.clear();
                }
                theirs.iter().for_each(|&m| probe.perm_mut(m).phased = true);
                for &q in &graced {
                    probe.player_mut(q).flag_turn.shift_remove(&grace);
                }
                probe.silence = None;
                probe.player_mut(p).cast_locks.clear();
            }
            off.iter().for_each(|&m| probe.perm_mut(m).phased = true);
            probe_board(&mut probe, p, c, i, resolved, held);
            ready_and_castable(&probe, p, cmb)
        })
    };
    // the fewest assumptions first: the payoffs in the library and the mana that is there; then a payoff may be in p's
    // hand, and last any card nobody sees (`public_hand`). Only when nothing is ready that way, with or without the
    // stoppers, is mana taken out of the question (a probe with plenty skips the sources a stopper could be stopping)
    // the fewest assumptions first: the payoffs in the library; then a payoff may be in p's hand, and last any card
    // nobody sees (`public_hand`)
    for held in 0..3 {
        // p's own one at a time (a line may need the others: the Zombie for Gravecrawler), then all of them
        let stoppers_gone = goes(true, &[], held)
            || own_may.iter().any(|&m| goes(true, &[m], held))
            || !own_may.is_empty() && idle.len() > 1 && goes(true, &idle, held);
        // (what is not ready with the stoppers gone is not ready with them out)
        if stoppers_gone {
            return Some(goes(false, &[], held));
        }
    }
    None
}

/// could permanent m stop a line: it has a hook, a replacement effect or a static tag that can stop a cast, a search, a
/// trigger, an activation, a draw, a graveyard's use, damage or a loss
fn may_stop(g: &Game, m: PermId) -> bool {
    use crate::hooks::Event as E;
    // (a `draw` hook hears draws; the ones that stop or take them are `skip_draw`, `steal_draw` and the Narset tag)
    const STOPS: [E; 15] = [
        E::CanCast,
        E::CastCounter,
        E::Cost,
        E::MinCost,
        E::SearchLimit,
        E::TriggerCopies,
        E::ManaLock,
        E::NoCreatureMana,
        E::NoArtifactMana,
        E::NoGraveyard,
        E::Sba,
        E::SkipDraw,
        E::StealDraw,
        E::PlayerHexproof,
        E::PreventDamage,
    ];
    let x = g.perm(m);
    crate::engine::repl::stops_lines(g, m)
        || x.cd.is_some_and(|c| {
            let d = g.db.get(c);
            d.tag(Tag::Narset) || g.registry.get(c).is_some_and(|i| STOPS.iter().any(|&e| i.handles(e)))
        })
}

/// is an ability of the card named `name` shut by a Needle, a Revoker or a Flute
fn needled(g: &Game, name: &str) -> bool {
    crate::engine::values::stopped(g, name) || crate::impls::t6_stax::needle_stops(g, name)
}

/// the one line that takes nobody out and still ends the game: a lock on every opponent
const KARN_LOCK: &str = "Karn, the Great Creator + Mycosynth Lattice";

/// the cards a line may win through, besides its own pieces
const PAYOFFS: [&str; 10] = [
    "Thassa's Oracle",
    "Laboratory Maniac",
    "Walking Ballista",
    "Staff of Domination",
    "Stroke of Genius",
    "Aetherflux Reservoir",
    "Finale of Devastation",
    "Craterhoof Behemoth",
    "Gray Merchant of Asphodel",
    "Mycosynth Lattice",
];

/// p's hand and library in a probe, from what everyone knows. Which cards are in neither's sight is public (p's list less
/// every card in plain sight); how they are split between hand and library, and the library's order, are not. So the
/// two zones are pooled, sorted, and dealt again: the library keeps its size. `held`: 0, the hand holds only what
/// `probe_board` adds; 1, the unseen payoffs too; 2, every unseen nonland card
fn public_hand(probe: &mut Game, p: PlayerId, c: CardId, i: usize, held: u8) {
    let pl = probe.player(p);
    let unseen: Vec<CardId> = pl.hand.iter().chain(&pl.library).copied().filter(|&x| x != c).collect();
    let size = pl.library.len();
    let payoff = |x: CardId| {
        let n = name_of(probe, x);
        PAYOFFS.contains(&n) || SINK_TUTORS.iter().any(|t| t.0 == n)
    };
    let (mut hand, mut library): (Vec<CardId>, Vec<CardId>) = unseen.into_iter().partition(|&x| held == 1 && payoff(x));
    if held == 2 {
        hand.extend(library.iter().copied().filter(|&x| !probe.db.get(x).land));
    }
    // (the pieces and payoffs are the last to be left out of the library)
    let other = |x: CardId| {
        let n = name_of(probe, x);
        !payoff(x) && !is_piece_name(n) && !all()[i].groups.iter().any(|grp| grp.contains(&n))
    };
    hand.sort_unstable_by_key(|x| x.0);
    library.sort_by_cached_key(|&x| (other(x), x.0));
    library.truncate(size);
    let pl = probe.player_mut(p);
    pl.hand.clear();
    pl.hand.extend(hand);
    pl.library.clear();
    pl.library.extend(library);
}

/// a probe's p: hand and library made up from its list (`public_hand`), spell c off the stack and back in hand, or
/// (`resolved`, a permanent) out. What was paid for a c that is cast once more is back in the pool
fn probe_spell(probe: &mut Game, p: PlayerId, c: CardId, i: usize, resolved: bool, held: u8) {
    let casting = probe.stack.iter().any(|it| it.card == Some(c));
    probe.stack.retain(|it| it.card != Some(c));
    // (c was cast: it is cast once more below, so its first cast is not counted against it)
    if let Some((_, cs)) = &mut probe.player_mut(p).turn_casts
        && let Some(k) = cs.iter().rposition(|&x| x == c)
    {
        cs.remove(k);
    }
    public_hand(probe, p, c, i, held);
    let pl = probe.player(p);
    let out = pl.perms.iter().chain(&pl.lands).any(|&m| probe.perm(m).cd == Some(c));
    let held_back = !out && !pl.cmds_in_zone().any(|x| x == c);
    // (a permanent spell that resolved is on the battlefield already)
    if held_back && !(resolved && probe.db.get(c).perm && crate::engine::zones::place_quietly(probe, p, c).is_ok()) {
        probe.player_mut(p).hand.push(c);
        if casting {
            let cost = crate::engine::mana::cost_of(probe, p, c);
            probe.player_mut(p).mana.add(crate::engine::pool::Kind::Any, cost.total());
        }
    }
}

/// `past_stoppers`'s board: `probe_spell`, and a card of p's list in hand for each part of line i that is neither out, in
/// hand nor in the command zone
fn probe_board(probe: &mut Game, p: PlayerId, c: CardId, i: usize, resolved: bool, held: u8) {
    probe_spell(probe, p, c, i, resolved, held);
    for grp in all()[i].groups {
        let pl = probe.player(p);
        let has = |x: CardId| grp.contains(&name_of(probe, x));
        if grp.iter().any(|n| prereq::live_perm(probe, p, n).is_some())
            || pl.hand.iter().copied().chain(pl.cmds_in_zone()).any(has)
        {
            continue;
        }
        // (the card stays in the library too: a piece another card of the line searches for is found there)
        let found = pl.deck_names.iter().copied().chain(pl.commanders()).find(|&x| has(x));
        probe.player_mut(p).hand.extend(found);
    }
}

/// is spell c of p's the part of a two-card line of p's deck that q can stop now but not later: c waits on the
/// battlefield for the other part, which is not there yet, and a counterspell q could cast at c now can counter none of
/// the cards that would be the other part (a Red Elemental Blast at the Oracle, whose exile spell is black)
pub(crate) fn last_chance_part(g: &Game, q: PlayerId, p: PlayerId, c: CardId) -> bool {
    let name = name_of(g, c);
    if !g.db.get(c).perm || !is_piece_name(name) {
        return false;
    }
    let held = g.player(q).hand.iter().copied();
    let mine: Vec<CardId> = held
        .chain(crate::engine::gycast::gy_counters(g, q).into_iter().map(|x| x.0))
        .filter(|&x| g.db.get(x).tag(Tag::Ctr) && crate::engine::stack::counter_ok(g, x, c))
        .filter(|&x| crate::engine::stack::pick_counter_only(g, q, c, Some(name_of(g, x))).is_some())
        .collect();
    if mine.is_empty() {
        return false;
    }
    deck_combos(g, p).iter().any(|&i| {
        let cmb = all()[i];
        if quiet(cmb) || cmb.groups.len() != 2 || !cmb.groups.iter().any(|grp| grp.contains(&name)) {
            return false;
        }
        let Some(other) = cmb.groups.iter().find(|grp| !grp.contains(&name)) else { return false };
        if other.iter().any(|n| piece_in_place(g, p, n, false)) {
            return false; // c completes the line: it is rated as the win it is
        }
        let pl = g.player(p);
        let partners: Vec<CardId> =
            pl.deck_names.iter().copied().chain(pl.commanders()).filter(|&x| other.contains(&name_of(g, x))).collect();
        !partners.is_empty()
            && !partners.iter().any(|&x| g.db.get(x).land)
            && cast_piece_works(g, p, c, None, false)
            && !line_reach(g, p, cmb).is_empty()
            && mine.iter().any(|&ctr| !partners.iter().any(|&x| crate::engine::stack::counter_ok(g, ctr, x)))
    })
}

/// Pieces whose part is an enters trigger (their own, or a copy's): nothing under Elesh Norn or Hushbringer
const ENTERS_PIECES: &[&str] = &[
    "Thassa's Oracle",
    "Zealous Conscripts",
    "Felidar Guardian",
    "Restoration Angel",
    "Pestermite",
    "Deceiver Exarch",
    "Peregrine Drake",
    "Cloud of Faeries",
    "Archaeomancer",
    "Agent of Treachery",
    "Shrieking Drake",
    "Whitemane Lion",
    "Kor Skyfisher",
    "Man-o'-War",
    "Astral Dragon",
    "Priest of Gix",
];
/// pieces whose part is a dies trigger: nothing under Hushbringer
const DIES_PIECES: &[&str] = &[
    "Mikaeus, the Unhallowed",
    "Geralf's Messenger",
    "Butcher Ghoul",
    "Young Wolf",
    "Nether Traitor",
    "Hancock, Ghoulish Mayor",
    "Pitiless Plunderer",
    "Pawn of Ulamog",
    "Sifter of Skulls",
    "Zulaport Cutthroat",
    "Blood Artist",
    "Marionette Apprentice",
];
/// pieces whose part is an activated ability: nothing while Null Rod, Cursed Totem, a Needle or the like stop it
const ACTIVATED_PIECES: &[&str] = &[
    "Basalt Monolith",
    "Grim Monolith",
    "Isochron Scepter",
    "Kiki-Jiki, Mirror Breaker",
    "Walking Ballista",
    "Staff of Domination",
    "Thornbite Staff",
    "Ashnod's Altar",
    "Phyrexian Altar",
    "Goblin Bombardment",
    "Skirk Prospector",
    "Sensei's Divining Top",
    "Lion's Eye Diamond",
    "Yawgmoth, Thran Physician",
    "Urza, Lord High Artificer",
    "Helm of the Host",
];

/// can the card `name` do its part at all, wherever it is now (the triggers it needs are not shut off)?
fn piece_works(g: &Game, p: PlayerId, name: &str, heliod: bool) -> bool {
    if ENTERS_PIECES.contains(&name) && !prereq::etb_fires(g, p) {
        return false;
    }
    if DIES_PIECES.contains(&name) && repl::hushed(g) {
        return false;
    }
    if heliod && name == "Walking Ballista" && repl::solemnity(g) {
        return false;
    }
    // a permanent of p's that is there but cannot: stopped, or (Ballista for Heliod) without two counters, or (the
    // Oracle) on the battlefield with its trigger long resolved. Another copy elsewhere is not counted
    let Some(m) = prereq::live_perm(g, p, name) else {
        let locked = || g.db.id(name).is_some_and(|c| crate::impls::rules::card_ability_locked(g, p, c));
        return !(ACTIVATED_PIECES.contains(&name) && locked());
    };
    if ACTIVATED_PIECES.contains(&name)
        && (crate::engine::values::stopped(g, name) || crate::cardcode::ability_locked(g, m, p))
    {
        return false;
    }
    if heliod && name == "Walking Ballista" && g.perm(m).plus < 2 {
        return false;
    }
    name != "Thassa's Oracle" || prereq::oracle_pending(g, p)
}

/// can the piece being cast do its part: its triggers and abilities, and a Ballista enough counters to live
fn cast_piece_works(g: &Game, p: PlayerId, c: CardId, x: Option<i32>, heliod: bool) -> bool {
    let name = name_of(g, c);
    if ENTERS_PIECES.contains(&name) && !prereq::etb_fires(g, p)
        || DIES_PIECES.contains(&name) && repl::hushed(g)
        || ACTIVATED_PIECES.contains(&name)
            && (crate::engine::values::stopped(g, name) || crate::impls::rules::card_ability_locked(g, p, c))
    {
        return false;
    }
    if name == "Walking Ballista" {
        return !repl::solemnity(g) && x_enough(name, x, heliod);
    }
    true
}

/// a Ballista needs counters to live (two beside Heliod, to ping and live)
fn x_enough(name: &str, x: Option<i32>, heliod: bool) -> bool {
    name != "Walking Ballista" || x.is_none_or(|x| x >= if heliod { 2 } else { 1 })
}

/// is the piece `name` in place: a spell on the stack, or a permanent that is there and can do its part
fn piece_in_place(g: &Game, p: PlayerId, name: &str, heliod: bool) -> bool {
    on_stack(g, p, name) || prereq::live_perm(g, p, name).is_some() && piece_works(g, p, name, heliod)
}

/// can the Heliod player give the Ballista lifelink now: it has it, or {1}{W} is open
fn heliod_lifelink(g: &Game, p: PlayerId) -> bool {
    prereq::live_perm(g, p, "Walking Ballista").is_some_and(|m| crate::dsl::has_kw(g, m, "lifelink"))
        || can_pay(g, p, 1, "W", false)
}

/// is a card of the piece group `grp` where everyone sees it: on the battlefield, in p's graveyard, or p's commander
fn visible_piece(g: &Game, p: PlayerId, grp: &[&str]) -> bool {
    let pl = g.player(p);
    grp.iter().any(|n| {
        prereq::live_perm(g, p, n).is_some()
            || on_stack(g, p, n)
            || pl.gy.iter().any(|&c| name_of(g, c) == *n)
            || pl.commanders().any(|c| pl.cmd_zone_of(c) && name_of(g, c) == *n)
    })
}

/// is p's card `name` a spell on the stack (an ability of it is not the card), and not countered?
fn on_stack(g: &Game, p: PlayerId, name: &str) -> bool {
    prereq::spell_on_stack(g, p, name)
}

/// does q's deck have a modeled combo built on the card `name` (public: what a player knows of that commander's deck)
pub fn deck_has_line(g: &Game, q: PlayerId, name: &str) -> bool {
    deck_combos(g, q).iter().any(|&i| all()[i].groups.iter().any(|grp| grp.contains(&name)))
}

/// the creatures whose combo taps them the turn they arrive ({T} or {Q}: summoning sickness stops both, rule 302.6).
/// No modeled combo needs the cast creature itself to attack without haste (the copies that attack are hasty)
const TAPS_AT_ONCE: [&str; 9] = [
    "Krenko, Mob Boss",
    "Brass Squire",
    "Jaxis, the Troublemaker",
    "Marwyn, the Nurturer",
    "Priest of Titania",
    "Elvish Archdruid",
    "Circle of Dreams Druid",
    "Bloom Tender",
    "Doctor Doom, Unrivaled",
];

/// Does the creature spell c, paid with `generic` and `pips`, complete a combo that needs it to have haste?
pub(crate) fn combo_needs_haste(g: &Game, p: PlayerId, c: CardId, cost: &Cost) -> bool {
    let name = name_of(g, c);
    // (Jaxis blitzed, {1}{R}, has haste as she is)
    let blitz = name == "Jaxis, the Troublemaker" && cost.generic() == 1 && cost.pips() == "R";
    if blitz || !TAPS_AT_ONCE.contains(&name) || combo_imp(g, p, c) < 9.0 {
        return false;
    }
    // (haste from elsewhere: Shang-Chi, a Fervor)
    let mut h = g.clone();
    let m = h.new_perm(p, Some(c), crate::sym::intern(""), 0, 0);
    h.perm_mut(m).on_bf = true;
    h.player_mut(p).perms.push(m);
    h.bf_ver += 1;
    crate::engine::combat::tap_sick(&h, m)
}
thread_local! {
    /// search._DECK_COMBOS: each deck's combos, by deck key (fixed per deck)
    static DECK_COMBOS: RefCell<HashMap<&'static str, Vec<usize>>> = RefCell::new(HashMap::new());
}

/// search.deck_combos: the modeled combos (indices in COMBOS) whose pieces are all in q's deck. Python reads the
/// deck from its zones the first time (`full_deck_names` and the commander); its whole list is the same thing.
pub fn deck_combos(g: &Game, q: PlayerId) -> Vec<usize> {
    let key = g.player(q).key;
    if let Some(v) = DECK_COMBOS.with(|m| m.borrow().get(key).cloned()) {
        return v;
    }
    let pl = g.player(q);
    let mut names: Vec<&str> = pl.deck_names.iter().map(|&c| name_of(g, c)).collect();
    names.extend(pl.commanders().map(|c| name_of(g, c))); // `| {q.cmd.name}`
    let v: Vec<usize> = all()
        .iter()
        .enumerate()
        .filter(|(_, c)| c.groups.iter().all(|grp| grp.iter().any(|n| names.contains(n))))
        .map(|x| x.0)
        .collect();
    DECK_COMBOS.with(|m| m.borrow_mut().insert(key, v.clone()));
    v
}

/// search.combo_progress: the share of q's closest combo that q holds (in hand, on the battlefield, or the
/// commander in the command zone), squared: the last pieces count most. 0 for a deck without a modeled combo.
pub fn combo_progress(g: &Game, q: PlayerId) -> f64 {
    combo_progress_seen(g, q, q)
}

/// `combo_progress` of q as `viewer` reads it (in the look-ahead's evaluation, `viewer` is the player deciding).
/// The Tier 6 reading (below) is a cEDH pod's: a Tier 6 viewer reads a Tier 6 player that way, itself included. A viewer
/// of any other tier reads a Tier 6 player by the generic rule, as it reads anyone (JD, 2026-11-01).
pub fn combo_progress_seen(g: &Game, viewer: PlayerId, q: PlayerId) -> f64 {
    // --- t6 quiet progress: a Tier 6 deck reads its quiet (stepped) lines too, by their real groups (`lines_of`), and
    // its land pieces on the battlefield (Gaea's Cradle). Other decks are unchanged (`deck_combos`). The generic
    // executor (`combo_options`) never reads this.
    let t6 = crate::impls::t6_plans::is_t6(g, q) && crate::impls::t6_plans::is_t6(g, viewer);
    let cmbs: Vec<usize> = if t6 { lines_of(g, q).to_vec() } else { deck_combos(g, q) };
    if cmbs.is_empty() {
        return 0.0;
    }
    let pl = g.player(q);
    let mut have: Vec<&str> = pl
        .perms
        .iter()
        .filter(|&&m| !g.perm(m).phased)
        .filter_map(|&m| g.perm(m).cd)
        .chain(pl.hand.iter().copied())
        .map(|c| name_of(g, c))
        .collect();
    for c in pl.cmds_in_zone() {
        have.push(name_of(g, c));
    }
    if t6 {
        have.extend(pl.lands.iter().filter(|&&l| g.perm(l).on_bf).map(|&l| name_of(g, g.perm(l).card())));
    }
    let mut best = 0.0f64; // --- t6 quiet progress: (was -inf) every line skipped is 0, not inf
    for i in cmbs {
        let grps = real_groups(all()[i]); // the whole list for a line that is not quiet
        if quiet(all()[i]) && grps.len() < 2 {
            continue; // a quiet line of the commander alone (Dack Fayden) is always "held": no progress to read
        }
        let n = grps.iter().filter(|grp| grp.iter().any(|x| have.contains(x))).count();
        best = best.max(n as f64 / grps.len() as f64);
    }
    best * best
}

// ================================================================== the combos
/// infinite hasty copies: they win by attacking, so only before combat on p's turn (the tokens are sacrificed at
/// the end step)
fn kiki_takes(g: &Game, p: PlayerId) -> Takes {
    check::token_attack(g, p, true)
}

fn kiki(g: &Game, p: PlayerId) -> Ready {
    // (the Reflection of Kiki-Jiki is no substitute: its copy costs {1} each time)
    let Some(k) = on_bf_with(g, p, KIKI, true, true).filter(|&k| check::works(g, p, k)) else { return NOT_READY() };
    // each copy's enters trigger untaps Kiki
    if kiki_takes(g, p).is_empty() || !check::enters_work(g, p, true) {
        return NOT_READY();
    }
    // Felidar Guardian and Restoration Angel flicker Kiki, who does not come back past Containment Priest
    let untaps: &[&str] = match repl::contained(g) {
        true => &["Zealous Conscripts", "Pestermite", "Deceiver Exarch"],
        false => KIKI_TARGETS,
    };
    if let Some(t) = any_bf(g, p, untaps) {
        return (true, vec![k, t], vec![]);
    }
    if let Some(c) = any_hand(g, p, untaps)
        && can_pay_cost(g, p, c)
        && casts_in_a_row(g, p, &[(c, "hand")])
    {
        return (true, vec![k], vec![c]);
    }
    NOT_READY()
}

/// infinite mana with 3+ mana from nonland permanents; wins with a mana sink (Walking Ballista, Urza)
fn scepter_plan(g: &Game, p: PlayerId) -> Option<(Vec<PermId>, Vec<CardId>, Takes)> {
    let sc = on_bf(g, p, "Isochron Scepter");
    let mut casts = vec![];
    match sc {
        Some(m) => {
            if g.perm(m).tapped || !check::works(g, p, m) {
                return None; // its {2}, {T} starts the loop
            }
            let imprinted = match g.perm(m).data.get(DataKey::Imprint) {
                Some(Val::Str(s)) => *s == "Dramatic Reversal",
                Some(Val::Card(c)) => name_of(g, *c) == "Dramatic Reversal",
                _ => false,
            };
            if !imprinted {
                return None;
            }
        }
        None => {
            // cast the Scepter now and imprint the Reversal from hand (its enters trigger)
            let c = in_hand(g, p, "Isochron Scepter")?;
            in_hand(g, p, "Dramatic Reversal")?;
            if stopped_once_out(g, p, "Isochron Scepter", false)
                || !check::enters_work(g, p, false)
                || repl::would_enter_tapped(g, p, true)
            {
                return None; // (it taps the turn it enters)
            }
            casts.push(c);
        }
    }
    let generic: u32 = casts.iter().map(|&c| g.db.get(c).generic).sum();
    if nonland_mana(g, p, false) < 3 || !can_pay(g, p, 2 + generic, "", false) {
        return None;
    }
    // each turn of the loop casts a copy of the Reversal from exile, for no mana, while the Scepter's ability resolves:
    // two of them stand for the loop
    let imprinted = sc.and_then(|m| match g.perm(m).data.get(DataKey::Imprint) {
        Some(Val::Card(c)) => Some(*c),
        _ => g.db.id("Dramatic Reversal"),
    });
    let reversal = imprinted.or_else(|| in_hand(g, p, "Dramatic Reversal"))?;
    if !check::instant_speed_ok(g, p) || !check::free_cast_ok(g, p, reversal, "exile") {
        return None;
    }
    // (a tax on the free copy comes out of what the sources make each time round: the activation takes {2} of it, and
    // one at least has to be left over)
    let tax = check::loop_tax(g, p, reversal, true);
    let made = nonland_mana(g, p, false);
    if tax.is_none_or(|t| t as i32 > made - 3) {
        return None;
    }
    let mut line: Vec<(CardId, &'static str)> = casts.iter().map(|&c| (c, "hand")).collect();
    line.extend([(reversal, "exile"); 2]);
    // the untapped nonland sources are untapped again each turn: what the first activation takes from them is not spent
    let supply = Supply {
        start: (2 + generic).saturating_sub(nonland_mana(g, p, true) as u32),
        unlimited: nonland_colours(g, p),
        ..Supply::default()
    };
    if !casts_in_a_row(g, p, &line) {
        return None;
    }
    let takes = mana_sink(g, p, &supply, &line);
    (!takes.is_empty()).then(|| (sc.into_iter().collect(), casts, takes))
}

fn scepter(g: &Game, p: PlayerId) -> Ready {
    scepter_plan(g, p).map_or_else(NOT_READY, |(keys, casts, _)| (true, keys, casts))
}

fn scepter_takes(g: &Game, p: PlayerId) -> Takes {
    scepter_plan(g, p).map_or_else(Takes::none, |x| x.2)
}

/// the colours p's nonland permanents make: the untap loop makes each of them without limit
fn nonland_colours(g: &Game, p: PlayerId) -> Colors {
    let mut all = g.clone();
    for m in all.player(p).perms.clone() {
        all.perm_mut(m).tapped = false;
    }
    crate::engine::mana::mana_units(&all, p, false)
        .iter()
        .filter(|u| matches!(u.src, crate::engine::mana::Source::Perm(m) if check::mana_works(g,p,m)))
        .fold(Colors::NONE, |c, u| c.union(u.cols))
}

/// combos.nonland_mana: mana p's nonland permanents make, tapped or not (Dramatic Reversal untaps them all), or
/// (`untapped`) only those that can be tapped now
fn nonland_mana(g: &Game, p: PlayerId, untapped: bool) -> i32 {
    if !untapped {
        let perms: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| check::mana_works(g, p, m)).collect();
        return check::untap_yield(g, p, &perms, perms.len()).min(i32::MAX as u32) as i32;
    }
    crate::engine::mana::units_for(g, p, None, false)
        .iter()
        .filter(|w| {
            w.shape != crate::engine::mana::Shape::Convoke
                && matches!(w.src, crate::engine::mana::Source::Perm(m) if check::mana_works(g, p, m))
        })
        .map(|w| w.amt)
        .sum::<u32>()
        .min(i32::MAX as u32) as i32
}

/// combos.SINK_TUTORS: tutors that put Walking Ballista into hand (not to the top of the library, like Enlightened
/// Tutor, and not an instant or sorcery, like Mystical Tutor and Spellseeker)
const SINK_TUTORS: [(&str, &str); 5] = [
    ("Recruiter of the Guard", "W"),
    ("Demonic Tutor", "B"),
    ("Diabolic Intent", "B"),
    ("Fabricate", "U"),
    ("Trinket Mage", "U"),
];

/// infinite colourless mana; wins with Urza / Walking Ballista. Two routes, tried over every usable (partner, Monolith)
/// pair so that an unusable first one does not hide a good second:
/// - Power Artifact on the Monolith (`power_artifact::loop_valid`: the Aura is attached to that Monolith, which is p's,
///   able to tap and not locked): Basalt's {3} untap costs {1}, Grim's {4} costs {2}, so each tap and untap nets mana. An
///   untapped Monolith starts from its own mana; a tapped one needs the reduced untap from elsewhere.
/// - Rings of Brighthearth on Basalt Monolith, as before (the Rings route is unchanged).
fn monolith_plan(g: &Game, p: PlayerId) -> Option<(Vec<PermId>, Takes)> {
    let named =
        |n: &str| -> Vec<PermId> { g.player(p).perms.iter().copied().filter(|&m| on_bf_with_id(g, m, n)).collect() };
    let monos: Vec<PermId> = named("Basalt Monolith").into_iter().chain(named("Grim Monolith")).collect();
    if monos.is_empty() {
        return None;
    }
    for pa in named("Power Artifact") {
        for &mono in &monos {
            let Some(need) = crate::impls::power_artifact::loop_valid(g, p, pa, mono) else { continue };
            if need > 0 && crate::engine::mana::total_mana(g, p, false) < need {
                continue;
            }
            // (the sink does not depend on the pair)
            let takes = mana_sink(g, p, &Supply { start: need, ..Supply::default() }, &[]);
            return (!takes.is_empty()).then(|| (vec![pa, mono], takes));
        }
    }
    // the first loop (Rust only; Python started it with no mana): Basalt taps for {C}{C}{C}, {3} untaps it and Rings' copy
    // costs {2}, so the copy and the original untap it twice and it taps twice more: {6} for {5}, one more mana each loop. It
    // takes {5} in all (Basalt's own three, untapped, plus {2} from elsewhere; or {5} from elsewhere when it is tapped).
    let rings = named("Rings of Brighthearth").first().copied()?;
    let basalt = named("Basalt Monolith").first().copied()?;
    // (Basalt's mana and its {3} untap are both abilities of an artifact)
    if !check::works(g, p, basalt)
        || !check::mana_works(g, p, basalt)
        || crate::engine::mana::total_mana(g, p, false) < 5
    {
        return None;
    }
    let takes = mana_sink(g, p, &Supply { start: 5, ..Supply::default() }, &[]);
    (!takes.is_empty()).then(|| (vec![rings, basalt], takes))
}

fn power_artifact(g: &Game, p: PlayerId) -> Ready {
    monolith_plan(g, p).map_or_else(NOT_READY, |(keys, _)| (true, keys, vec![]))
}

fn monolith_takes(g: &Game, p: PlayerId) -> Takes {
    monolith_plan(g, p).map_or_else(Takes::none, |x| x.1)
}

/// m is a permanent named `name` that is not phased out
fn on_bf_with_id(g: &Game, m: PermId, name: &str) -> bool {
    let x = g.perm(m);
    check::live(g, m) && x.cd.is_some_and(|c| name_of(g, c) == name)
}

/// Kinnan's extra mana makes Basalt Monolith net one colourless per untap: infinite colourless mana (a tapped
/// Monolith needs {3} to start); wins with Urza / Walking Ballista
fn kinnan_basalt_plan(g: &Game, p: PlayerId) -> Option<(Vec<PermId>, Takes)> {
    let k = on_bf(g, p, "Kinnan, Bonder Prodigy")?;
    let b = on_bf(g, p, "Basalt Monolith")?;
    // --- c1-t6-lines: the loop is Monolith's untap and Kinnan's ability: Collector Ouphe, Cursed Totem and a Needle stop them
    if crate::cardcode::ability_locked(g, b, p) || crate::cardcode::ability_locked(g, k, p) {
        return None;
    }
    let supply = Supply { start: if g.perm(b).tapped { 3 } else { 0 }, ..Supply::default() };
    if g.perm(b).tapped && !can_pay(g, p, 3, "", false) {
        return None;
    }
    let takes = mana_sink(g, p, &supply, &[]);
    (!takes.is_empty()).then(|| (vec![k, b], takes))
}

fn kinnan_basalt(g: &Game, p: PlayerId) -> Ready {
    kinnan_basalt_plan(g, p).map_or_else(NOT_READY, |(keys, _)| (true, keys, vec![]))
}

fn kinnan_basalt_takes(g: &Game, p: PlayerId) -> Takes {
    kinnan_basalt_plan(g, p).map_or_else(Takes::none, |x| x.1)
}

/// the aura goes on a mana creature that makes blue: two mana with Kinnan, {U} to untap it, so infinite mana; wins
/// with Urza / Walking Ballista
fn kinnan_aura_plan(g: &Game, p: PlayerId) -> Option<(Vec<PermId>, Takes)> {
    let k = on_bf(g, p, "Kinnan, Bonder Prodigy")?;
    // the Aura's untap is an activated ability, the creature's tap a mana ability
    let a = any_bf(g, p, &["Freed from the Real", "Pemmin's Aura"]).filter(|&a| check::works(g, p, a))?;
    let d = g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        !x.phased
            && g.is_creature(m)
            && (!x.sick || crate::dsl::has_kw(g, m, "haste"))
            && x.cd.is_some_and(|c| g.db.get(c).tags.str(Tag::Dork).is_some_and(|s| s.contains(['U', 'A'])))
            && check::mana_works(g, p, m)
    })?;
    let makes = g.perm(d).cd.and_then(|c| g.db.get(c).tags.str(Tag::Dork)).unwrap_or("");
    let unlimited = Colors::from_letters(if makes.contains('A') { "WUBRG" } else { makes });
    let takes = mana_sink(g, p, &Supply { unlimited, ..Supply::default() }, &[]);
    (!takes.is_empty()).then(|| (vec![k, a, d], takes))
}

fn kinnan_aura(g: &Game, p: PlayerId) -> Ready {
    kinnan_aura_plan(g, p).map_or_else(NOT_READY, |(keys, _)| (true, keys, vec![]))
}

fn kinnan_aura_takes(g: &Game, p: PlayerId) -> Takes {
    kinnan_aura_plan(g, p).map_or_else(Takes::none, |x| x.1)
}

/// The finish of a Chulane draw loop. The loop draws the library, deploys creatures and plays lands, and drawing is no
/// win: a finisher it draws must get through and be paid for. `repeat`: the cost the loop pays each round, when p's
/// creatures untap each time (Intruder Alarm), so what they make beyond it is unlimited; None: the casts are free
/// (Aluren). Thassa's Oracle or Laboratory Maniac win outright; else one attack behind Finale of Devastation (X = 10:
/// +X/+X and haste) or Craterhoof Behemoth takes whom it can.
pub(crate) fn draw_finish(g: &Game, p: PlayerId, repeat: Option<(u32, &str)>) -> Takes {
    if !draws_freely(g, p) || !check::enters_work(g, p, true) {
        return Takes::none();
    }
    let pl = g.player(p);
    let aluren = on_bf(g, p, "Aluren").is_some();
    let free = |c: CardId| aluren && g.db.get(c).creature && g.db.get(c).cmc <= 3;
    const FINISHERS: [&str; 4] =
        ["Thassa's Oracle", "Laboratory Maniac", "Finale of Devastation", "Craterhoof Behemoth"];
    let mut found = [None; 4];
    for &c in pl.hand.iter().chain(&pl.library) {
        if let Some(i) = FINISHERS.iter().position(|&n| name_of(g, c) == n) {
            found[i].get_or_insert(c);
        }
    }
    if repl::contained(g) {
        found[2] = None; // Finale puts Craterhoof onto the battlefield uncast
    }
    // the finisher the loop draws to, if it can be cast
    let drawn = |i: usize| {
        found[i].filter(|&c| casts_in_a_row(g, p, &[(c, "hand")]) && (!free(c) || check::free_cast_ok(g, p, c, "hand")))
    };
    // the mana the loop leaves: what is untapped now, the lands it puts into play, and the untapping creatures' surplus
    let mana = std::cell::OnceCell::new();
    let pays = |c: CardId, x: i32| {
        let units = mana.get_or_init(|| {
            let mut units = crate::engine::mana::mana_units(g, p, false);
            units.retain(|u| match u.src {
                crate::engine::mana::Source::Perm(m) => check::mana_works(g, p, m),
                _ => true,
            });
            if let Some((gn, pips)) = repeat {
                let creature = |u: &crate::engine::mana::Unit| {
                    matches!(u.src, crate::engine::mana::Source::Perm(m) if g.is_creature(m))
                };
                let made: u32 = units.iter().filter(|u| creature(u)).map(|u| u.amt).sum();
                if made > gn + pips.len() as u32 {
                    let more: Vec<_> = units.iter().filter(|u| creature(u)).copied().collect();
                    units.extend(more.iter().copied().cycle().take(40));
                }
            }
            // A land that asks for life is paid for while p has life to spare (`turn::pays_for_land`'s limit, one budget
            // for them all). What it would let p cast is not asked: that estimate (`engine::shock`) reads p's options,
            // this line among them, and would come back here for every land.
            let mut spare = if pl.life_locked { 0 } else { pl.life - 11 };
            let mut untapped = |l: CardId| match crate::engine::turn::shock_cost(g, p, l) {
                Some(n) if spare >= n => {
                    spare -= n;
                    true
                }
                Some(_) => false,
                None => !crate::engine::turn::land_enters_tapped(g, p, l),
            };
            units.extend(
                pl.hand
                    .iter()
                    .chain(&pl.library)
                    .copied()
                    .filter(|&l| g.db.get(l).land && untapped(l))
                    .map(|l| crate::engine::mana::land_card_unit(g, p, l)),
            );
            units
        });
        let cost = if x > 0 { cost_of_x(g, p, c, x) } else { cost_of(g, p, c) };
        crate::engine::mana::plan_pay(g, units, cost.generic(), cost.pips()).is_some()
    };
    for i in [0, 1] {
        if let Some(c) = drawn(i)
            && (free(c) || pays(c, 0))
        {
            let win = check::outright(g, p);
            if !win.is_empty() {
                return win;
            }
        }
    }
    let finale = drawn(2).filter(|&c| pays(c, 10));
    let hoof = drawn(3).filter(|&c| pays(c, 0));
    if finale.is_none() && hoof.is_none() {
        return Takes::none();
    }
    // what attacks: the creatures that can now, and (with haste) the creature cards the loop can put into play
    let here = pl.perms.iter().copied().filter(|&m| check::live(g, m) && g.is_creature(m));
    let attacks = |m: PermId| {
        // (under Intruder Alarm every creature entering untaps them all; a creature the AI keeps home attacks once it is
        // pumped, as in combat)
        !crate::dsl::has_kw(g, m, "defender") && (repeat.is_some() || !g.perm(m).tapped)
    };
    let mut new: Vec<CardId> = pl
        .hand
        .iter()
        .chain(&pl.library)
        .copied()
        .filter(|&c| g.db.get(c).creature && (free(c) || repeat.is_some()))
        .collect();
    let mut here: Vec<PermId> = here.collect();
    // Aluren's loop casts a bouncer each round, and the last one's trigger must return a creature p controls: with no
    // other free creature to cast after it, one of those bouncers ends in the hand
    if repeat.is_none() {
        let forced = |c: CardId| match name_of(g, c) {
            "Shrieking Drake" | "Whitemane Lion" => true,
            "Man-o'-War" => !g.opps(p).any(|q| g.player(q).perms.iter().any(|&m| g.is_creature(m))),
            _ => false,
        };
        let out: Vec<(PermId, CardId)> =
            here.iter().filter_map(|&m| g.perm(m).cd.filter(|_| !g.perm(m).token).map(|c| (m, c))).collect();
        let other = new.iter().any(|&c| !forced(c)) || out.iter().any(|&(_, c)| free(c) && !forced(c));
        if !other {
            let held = new.iter().copied().filter(|&c| forced(c)).min_by_key(|&c| g.db.get(c).pow);
            match held {
                Some(c) => new.retain(|&x| x != c),
                None => {
                    if let Some(&(m, _)) = out.iter().filter(|x| forced(x.1)).min_by_key(|x| g.db.get(x.1).pow) {
                        here.retain(|&x| x != m);
                    }
                }
            }
        }
    }
    let mut takes = check::attacked(g, p, true);
    // the loop draws the library a creature at a time
    let entries = pl.library.len() + new.len();
    if finale.is_some() {
        // +10/+10 and haste, no trample of its own
        let mut pool = attackers(g, p, here.iter().copied().filter(|&m| attacks(m)), 10, false);
        pool.extend(new.iter().map(|&c| Attacker::card(g, p, c, 10, false)));
        split_attack(g, p, &mut takes, pool, repeat.is_some(), entries, false);
    } else {
        // Craterhoof: +X/+X and trample for X creatures; it has haste, the others that came with the loop do not
        let x = (here.len() + new.len() + usize::from(!hoof.is_some_and(|c| new.contains(&c)))) as i64;
        let ready: Vec<PermId> = here.iter().copied().filter(|&m| attacks(m) && !g.perm(m).sick).collect();
        let mut pool = attackers(g, p, ready.iter().copied(), x, true);
        pool.extend(hoof.map(|c| Attacker::card(g, p, c, x, true)));
        split_attack(g, p, &mut takes, pool, repeat.is_some(), entries, false);
    }
    takes
}

/// a creature as it would attack after the finisher's pump
#[derive(Clone, Copy)]
pub(crate) struct Attacker {
    pow: i64,
    tgh: i64,
    trample: bool,
    first: bool,
    dt: bool,
    /// no one creature can block it (CR 702.111b)
    menace: bool,
    /// on the battlefield now, or a card still to be put there (then whether it flies)
    on: Option<PermId>,
    flies: bool,
}

impl Attacker {
    /// is it no worse in an attack than `other`, both still to be put in?
    pub(crate) fn covers(&self, other: &Attacker) -> bool {
        self.pow >= other.pow
            && self.tgh >= other.tgh
            && self.flies >= other.flies
            && self.trample >= other.trample
            && self.first >= other.first
            && self.dt >= other.dt
            && self.menace >= other.menace
    }

    /// no more power or toughness than the pump alone gives: what a creature has on top of so large a pump decides
    /// nothing, and the found creatures are told apart by what does. (Less never claims a kill that more would not)
    pub(crate) fn capped(mut self, pump: i64) -> Self {
        (self.pow, self.tgh) = (self.pow.min(pump), self.tgh.min(pump));
        self
    }

    /// the likelier to get through, the higher
    pub(crate) fn rank(&self) -> (bool, i64) {
        (self.flies, self.pow)
    }

    pub(crate) fn on_board(g: &Game, p: PlayerId, m: PermId, pump: i64, trample: bool) -> Self {
        let kw = |k: &str| crate::dsl::has_kw(g, m, k);
        let trample = trample
            || g.player(p).trample
            || g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(Tag::Trample))
            || kw("trample")
            || has(g, p, Tag::Uprising);
        // (toughness and first strike only matter to what a blocker takes of trample damage)
        Attacker {
            pow: (i64::from(crate::engine::values::epow(g, m)) + pump).max(0),
            tgh: if trample { i64::from(crate::engine::values::etgh(g, m)) + pump } else { 0 },
            trample,
            first: trample && (kw("first strike") || kw("double strike")),
            dt: g.perm(m).dt,
            menace: kw("menace"),
            on: Some(m),
            flies: g.perm(m).fly,
        }
    }

    pub(crate) fn card(g: &Game, p: PlayerId, c: CardId, pump: i64, trample: bool) -> Self {
        let d = g.db.get(c);
        Attacker {
            pow: i64::from(d.pow.max(0)) + pump,
            tgh: i64::from(d.tgh) + pump,
            trample: trample
                || g.player(p).trample
                || has(g, p, Tag::Uprising)
                || d.tag(Tag::Trample)
                || d.has_kw("trample"),
            first: d.has_kw("first strike") || d.has_kw("double strike"),
            dt: d.tag(Tag::Dt) || d.has_kw("deathtouch"),
            menace: d.has_kw("menace"),
            on: None,
            flies: d.tag(Tag::Fly) || d.has_kw("flying"),
        }
    }
}

/// the permanents that have something attached to them
fn hosts(g: &Game) -> Vec<PermId> {
    g.players.iter().flat_map(|q| q.perms.iter().chain(&q.lands)).filter_map(|&m| g.perm(m).attached).collect()
}

/// two permanents no rule can tell apart: they block, are blocked and attack alike
fn alike(g: &Game, hosts: &[PermId], x: PermId, y: PermId) -> bool {
    let (a, b) = (g.perm(x), g.perm(y));
    a.owner == b.owner
        && a.cd == b.cd
        && a.name == b.name
        && (a.token, a.tapped, a.sick, a.fly, a.dt, a.vig, a.lifelink)
            == (b.token, b.tapped, b.sick, b.fly, b.dt, b.vig, b.lifelink)
        && (a.pow, a.tgh, a.plus, a.eot_pt, a.neutered, a.loss_time, a.phys, a.exc)
            == (b.pow, b.tgh, b.plus, b.eot_pt, b.neutered, b.loss_time, b.phys, b.exc)
        && (a.colors, &a.ttypes, &a.born_types, &a.eot_kw) == (b.colors, &b.ttypes, &b.born_types, &b.eot_kw)
        && [x, y].into_iter().all(|m| {
            let z = g.perm(m);
            z.data == Default::default()
                && z.attached.is_none()
                && !hosts.contains(&m)
                && g.player(z.owner).ring_bearer != Some(m)
        })
}

/// these creatures as attackers after the pump; creatures that are alike are read once
pub(crate) fn attackers(
    g: &Game,
    p: PlayerId,
    ms: impl Iterator<Item = PermId>,
    pump: i64,
    trample: bool,
) -> Vec<Attacker> {
    let hosts = hosts(g);
    let mut pool: Vec<Attacker> = vec![];
    for m in ms {
        let same = pool.iter().find(|a| a.on.is_some_and(|x| alike(g, &hosts, x, m))).copied();
        pool.push(match same {
            Some(a) => Attacker { on: Some(m), ..a },
            None => Attacker::on_board(g, p, m, pump, trample),
        });
    }
    pool
}

/// the most damage (and lifelink life) q's blockers can take off these attackers, one blocker to an attacker as the
/// engine's combat has it: `worth[b][a]` is what blocker b takes off attacker a. Exact while the smaller side is at most
/// 14; beyond that an upper bound, so that no win is claimed that a block stops.
fn best_blocks(worth: &[Vec<i64>], attackers: usize) -> i64 {
    let blockers = worth.len();
    if blockers == 0 || attackers == 0 {
        return 0;
    }
    if attackers.min(blockers) > 14 {
        let by_blocker: i64 = worth.iter().map(|w| w.iter().copied().max().unwrap_or(0)).sum();
        let by_attacker: i64 = (0..attackers).map(|a| worth.iter().map(|w| w[a]).max().unwrap_or(0)).sum();
        return by_blocker.min(by_attacker);
    }
    // the smaller side as the set already matched
    let swap = blockers < attackers;
    let (bits, rows) = if swap { (blockers, attackers) } else { (attackers, blockers) };
    let at = |row: usize, bit: usize| if swap { worth[bit][row] } else { worth[row][bit] };
    let mut best = vec![0i64; 1 << bits];
    for row in 0..rows {
        for set in (0..1usize << bits).rev() {
            for bit in 0..bits {
                if set & 1 << bit != 0 {
                    best[set] = best[set].max(best[set ^ 1 << bit] + at(row, bit));
                }
            }
        }
    }
    best.into_iter().max().unwrap_or(0)
}

/// a creature that may block in that attack, with what about it the attacker doesn't change
#[derive(Clone, Copy)]
struct Blocker {
    m: PermId,
    /// the first of the same creatures, whose blocks are this one's
    kind: usize,
    power: i64,
    toughness: i64,
    /// the life its controller gains as it deals damage
    gain: i64,
}

impl Blocker {
    fn new(g: &Game, q: PlayerId, m: PermId, kind: usize) -> Self {
        let power = i64::from(crate::engine::values::epow(g, m).max(0));
        Blocker {
            m,
            kind,
            power,
            toughness: i64::from(crate::engine::values::etgh(g, m).max(0)),
            gain: if crate::engine::life::has_lifelink(g, m) && check::can_gain(g, q) { power } else { 0 },
        }
    }

    fn can_block(&self, g: &Game, a: &Attacker) -> bool {
        let b = self.m;
        match a.on {
            Some(m) => crate::engine::combat::can_block(g, b, m),
            None => {
                !a.flies
                    || g.perm(b).fly
                    || crate::dsl::has_kw(g, b, "flying")
                    || crate::dsl::has_kw(g, b, "reach")
                    || g.perm(b).cd.is_some_and(|c| g.db.get(c).tag(Tag::Reach))
                    || g.player(g.perm(b).owner).elspeth_emblem
            }
        }
    }

    /// what blocking `a` takes off its damage, and gains: 0 where it can't block it
    fn stops(&self, g: &Game, a: &Attacker) -> i64 {
        let b = self.m;
        if !self.can_block(g, a) {
            return 0;
        }
        let first = a.trample
            && !a.first
            && (crate::dsl::has_kw(g, b, "first strike") || crate::dsl::has_kw(g, b, "double strike"))
            && (g.perm(b).dt && self.power > 0 || self.power >= a.tgh);
        let soak = if !a.trample || first {
            a.pow
        } else {
            a.pow.min(if a.dt { self.toughness.min(1) } else { self.toughness })
        };
        soak + self.gain
    }
}

/// q's creatures that could block the attack
fn walls(g: &Game, q: PlayerId, untaps: bool) -> Vec<PermId> {
    g.player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && (untaps || !g.perm(m).tapped))
        .collect()
}

/// keep the opponents one attack by `pool` takes out, each creature attacking one of them. An attacker without trample
/// that is blocked deals nothing; with it the blocker takes its own toughness (1 from deathtouch, whatever protects it:
/// CR 702.19b), all of the damage when its first strike kills the attacker first. A blocker with lifelink gains its
/// controller what it deals (CR 702.15). The defender blocks as well as it can.
/// `entries`: how many creatures p puts onto the battlefield before the attack; an opponent's Soul Warden or Authority
/// of the Consuls gives them that much life each time first. `any`: the question is only whether it takes anyone: the
/// first opponent found is enough
pub(crate) fn split_attack(
    g: &Game,
    p: PlayerId,
    takes: &mut Takes,
    mut pool: Vec<Attacker>,
    untaps: bool,
    entries: usize,
    any: bool,
) {
    let life = |q: PlayerId| {
        let each = g.player(q).perms.iter().filter(|&&m| {
            check::works(g, q, m) && crate::engine::values::card_name(g, m).is_some_and(|n| GAINS_ON_ENTRY.contains(&n))
        });
        let gained = if check::can_gain(g, q) { each.count() * entries } else { 0 };
        let life = i64::from(g.player(q).life) + gained as i64;
        // (Phyrexian Unlife at 0 or less: ten poison counters to go; gained back above 0, one attack can't do it)
        if g.player(q).life_locked {
            i64::MAX / 4 // a life total that can't change: no attack takes it
        } else if !crate::impls::tymna_cards::unlife(g, q) {
            life
        } else if life <= 0 {
            (10 - i64::from(g.player(q).poison)).max(1)
        } else {
            i64::MAX / 4
        }
    };
    // a creature still to be put onto the battlefield can't attack where it would enter tapped
    if pool.iter().any(|a| a.on.is_none()) && crate::engine::repl::would_enter_tapped(g, p, false) {
        pool.retain(|a| a.on.is_some());
    }
    pool.sort_by_key(|a| std::cmp::Reverse(a.pow));
    // creatures no rule can tell apart block and are blocked alike: each pair of kinds is judged once, and only when
    // a split asks for it
    let hosts = hosts(g);
    let alike = |x: PermId, y: PermId| alike(g, &hosts, x, y);
    let same = |x: &Attacker, y: &Attacker| {
        (x.pow, x.tgh, x.trample, x.first, x.dt, x.menace, x.flies)
            == (y.pow, y.tgh, y.trample, y.first, y.dt, y.menace, y.flies)
            && match (x.on, y.on) {
                (Some(x), Some(y)) => alike(x, y),
                (x, y) => x.is_none() && y.is_none(),
            }
    };
    let like: Vec<usize> = (0..pool.len()).map(|i| (0..i).find(|&j| same(&pool[j], &pool[i])).unwrap_or(i)).collect();
    let mut order: Vec<(i64, PlayerId, Vec<Blocker>)> = takes
        .who
        .iter()
        .map(|&q| {
            let mut ws: Vec<Blocker> = vec![];
            for b in walls(g, q, untaps) {
                let at = ws.len();
                let w = match ws.iter().find(|w| alike(w.m, b)) {
                    Some(w) => Blocker { m: b, ..*w },
                    None => Blocker::new(g, q, b, at),
                };
                ws.push(w);
            }
            let size: i64 = ws.iter().map(|w| w.toughness.min(1000)).sum();
            (size.saturating_add(life(q)), q, ws)
        })
        .collect();
    order.sort_by_key(|x| (x.0, x.1.0));
    let known: Vec<Vec<std::cell::Cell<Option<i64>>>> =
        order.iter().map(|x| vec![Default::default(); x.2.len() * pool.len()]).collect();
    // what the b-th blocker of the k-th opponent takes off attacker a
    let worth = |k: usize, b: usize, a: usize| -> i64 {
        let w = &order[k].2[b];
        let at = &known[k][w.kind * pool.len() + like[a]];
        at.get().unwrap_or_else(|| {
            // menace with fewer than two that could block it: nothing does. With more, one blocker is counted against
            // it as against any other, which may miss a kill
            let alone = pool[a].menace && order[k].2.iter().filter(|x| x.can_block(g, &pool[a])).take(2).count() < 2;
            let v = if alone { 0 } else { w.stops(g, &pool[a]) };
            at.set(Some(v));
            v
        })
    };
    // these attackers (indices into the pool) kill the k-th opponent through its best blocks. The blocks are bounded
    // from both sides first, and matched exactly only where the bounds leave it open
    let lives: Vec<i64> = order.iter().map(|x| life(x.1)).collect();
    // the fewest attackers that can kill the k-th opponent: where each of its blockers stops any of them whole, more
    // than it has blockers
    let whole = pool.iter().all(|a| !a.trample && !a.menace && a.pow > 0);
    let need: Vec<usize> = (0..order.len())
        .map(|k| {
            let ws = &order[k].2;
            if whole && (0..ws.len()).all(|b| (0..pool.len()).all(|a| worth(k, b, a) > 0)) { ws.len() + 1 } else { 1 }
        })
        .collect();
    let kills = |k: usize, sent: &[usize]| {
        if sent.len() < need[k] {
            return false;
        }
        let total: i64 = sent.iter().map(|&a| pool[a].pow).sum();
        let spare = total - lives[k];
        if sent.is_empty() || spare < 0 {
            return false;
        }
        let ws = &order[k].2;
        // (each blocker stops one attacker, of which it takes at most its power and what the blocker gains: the pool is
        // in order of power)
        let mut free = sent.to_vec();
        free.sort_unstable();
        let at_most: i64 = free.iter().take(ws.len()).map(|&a| pool[a].pow).sum();
        if at_most + ws.iter().map(|w| w.gain).sum::<i64>() <= spare {
            return true;
        }
        // one block assignment that exists: each blocker the best attacker still unblocked
        let mut taken = 0;
        for (b, w) in ws.iter().enumerate() {
            let mut best = (0, None);
            for (i, &a) in free.iter().enumerate() {
                if best.0 >= pool[a].pow + w.gain {
                    break;
                }
                let v = worth(k, b, a);
                if v > best.0 {
                    best = (v, Some(i));
                }
            }
            if let (v, Some(i)) = best {
                taken += v;
                free.remove(i);
                if taken > spare {
                    return false;
                }
            }
        }
        // (and each attacker at most what the best blocker for it takes: nothing where none can block it)
        let mut most: Vec<i64> =
            sent.iter().map(|&a| (0..ws.len()).map(|b| worth(k, b, a)).max().unwrap_or(0)).collect();
        most.sort_unstable_by_key(|&x| std::cmp::Reverse(x));
        if most.iter().take(ws.len()).sum::<i64>() <= spare {
            return true;
        }
        let w: Vec<Vec<i64>> = (0..ws.len()).map(|b| sent.iter().map(|&a| worth(k, b, a)).collect()).collect();
        best_blocks(&w, sent.len()) <= spare
    };
    // (an attacker no blocker can stop goes first where the biggest ones don't do it)
    let stoppable = |k: usize, a: usize| (0..order[k].2.len()).any(|b| worth(k, b, a) > 0);
    let all: Vec<usize> = (0..pool.len()).collect();
    let dead = match (0..order.len()).find(|&k| any && kills(k, &all)) {
        Some(k) => vec![k],
        None => most_killed(&need, &like, &stoppable, &kills),
    };
    let out: Vec<PlayerId> = dead.into_iter().map(|k| order[k].1).collect();
    takes.who.retain(|q| out.contains(q));
}

/// "whenever another creature enters, you gain 1 life" of the pool, seen from across the table
const GAINS_ON_ENTRY: [&str; 4] = ["Authority of the Consuls", "Soul Warden", "Soul's Attendant", "Auriok Champion"];

/// the split is tried out in full while the attackers, those that are the same taken as one, leave no more than this
/// many ways to send some of them; beyond it only the quick splits are read, which may miss a kill and claim none
const SPLIT_STATES: usize = 1024;

/// the most opponents that disjoint groups of attackers kill, the earlier ones first among equals. `need`: for each
/// opponent, the fewest attackers that can kill it. `like`: for each
/// attacker the first one that is the same to every defender; `stoppable`: can the k-th opponent block it
fn most_killed(
    need: &[usize],
    like: &[usize],
    stoppable: &dyn Fn(usize, usize) -> bool,
    kills: &dyn Fn(usize, &[usize]) -> bool,
) -> Vec<usize> {
    let (opps, n) = (need.len(), like.len());
    // the quick splits: the weakest opponent first, the biggest attackers or first those it has nothing to block with
    let mut left: Vec<usize> = (0..n).collect();
    let mut quick = vec![];
    for k in 0..opps {
        let first = |o: &[usize]| (1..=o.len()).find(|&n| kills(k, &o[..n])).map(|n| o[..n].to_vec());
        let mut used = first(&left);
        if used.as_ref().is_none_or(|u| u.len() > 1) {
            let mut evading = left.clone();
            evading.sort_by_cached_key(|&a| stoppable(k, a));
            used = used.into_iter().chain(first(&evading)).min_by_key(Vec::len);
        }
        if let Some(used) = used {
            left.retain(|a| !used.contains(a));
            quick.push(k);
        }
    }
    if quick.len() == opps {
        return quick;
    }
    // attackers that are the same are one kind: what is sent is how many of each
    let mut kinds: Vec<Vec<usize>> = vec![];
    for (a, &first) in like.iter().enumerate() {
        match kinds.iter_mut().find(|k| k[0] == first) {
            Some(k) => k.push(a),
            None => kinds.push(vec![a]),
        }
    }
    let states = kinds.iter().try_fold(1usize, |s, k| s.checked_mul(k.len() + 1).filter(|&s| s <= SPLIT_STATES));
    let Some(states) = states else { return quick };
    // a set of attackers as a number with a digit for each kind: how many of it are in
    let step: Vec<usize> = kinds
        .iter()
        .scan(1, |s, k| {
            let at = *s;
            *s *= k.len() + 1;
            Some(at)
        })
        .collect();
    let digits: Vec<Vec<usize>> =
        (0..states).map(|s| kinds.iter().zip(&step).map(|(k, &at)| s / at % (k.len() + 1)).collect()).collect();
    let mut known: Vec<Vec<Option<bool>>> = vec![vec![None; states]; opps];
    let mut killing = |k: usize, m: usize| {
        *known[k][m].get_or_insert_with(|| {
            let sent: Vec<usize> = kinds.iter().zip(&digits[m]).flat_map(|(x, &d)| x[..d].iter().copied()).collect();
            kills(k, &sent)
        })
    };
    let mut groups: Vec<Vec<usize>> =
        (0..1usize << opps).map(|s| (0..opps).filter(|&k| s & 1 << k != 0).collect()).collect();
    groups.sort_by_key(|g| (std::cmp::Reverse(g.len()), g.clone()));
    groups
        .into_iter()
        .take_while(|group| *group != quick)
        .filter(|group| group.iter().map(|&k| need[k]).sum::<usize>() <= n)
        .find(|group| {
            // the sets of attackers that can have been sent once each of these opponents is dead
            let mut sent = vec![false; states];
            sent[0] = true;
            for &k in group {
                let mut next = vec![false; states];
                for used in (0..states).filter(|&u| sent[u]) {
                    let free: Vec<usize> = kinds.iter().zip(&digits[used]).map(|(x, &d)| x.len() - d).collect();
                    // every way to take some of what is left, counted up as the digits of a number
                    let (mut take, mut m) = (vec![0; kinds.len()], 0);
                    while let Some(i) = (0..kinds.len()).find(|&i| take[i] < free[i]) {
                        for j in 0..i {
                            m -= take[j] * step[j];
                            take[j] = 0;
                        }
                        take[i] += 1;
                        m += step[i];
                        if !next[used + m] && killing(k, m) {
                            next[used + m] = true;
                        }
                    }
                }
                if !next.contains(&true) {
                    return false;
                }
                sent = next;
            }
            true
        })
        .unwrap_or(quick)
}

/// the Aluren loop: free casts only
fn aluren_takes(g: &Game, p: PlayerId) -> Takes {
    draw_finish(g, p, None)
}

/// free creatures bounce themselves: infinite draws, land drops and ETBs
fn aluren(g: &Game, p: PlayerId) -> Ready {
    aluren_plan(g, p).map_or_else(NOT_READY, |(keys, casts, _)| (true, keys, casts))
}

fn aluren_plan(g: &Game, p: PlayerId) -> Option<(Vec<PermId>, Vec<CardId>, Takes)> {
    let a = on_bf(g, p, "Aluren")?;
    let ch = on_bf(g, p, "Chulane, Teller of Tales")?;
    // the bounce is an enters trigger, and each round casts the bouncer again, free
    // (no mana is made in a round: a tax of any size ends it)
    let goes = |c: CardId| {
        check::recasts(g, p, c, "hand")
            && check::free_cast_ok(g, p, c, "hand")
            && check::loop_tax(g, p, c, true) == Some(0)
    };
    let casts = match any_bf(g, p, BOUNCERS) {
        Some(b) => g.perm(b).cd.is_some_and(goes).then(Vec::new)?,
        None => vec![any_hand(g, p, BOUNCERS).filter(|&c| goes(c))?],
    };
    let takes = aluren_takes(g, p);
    (!takes.is_empty() && check::enters_work(g, p, true)).then(|| (vec![a, ch], casts, takes))
}

/// what starts the drain loop now: a creature sacrificed for a death drain (or to Goblin Bombardment's damage), a
/// Walking Ballista counter, or a Gray Merchant to cast
enum Starter {
    Sacrifice(PermId, PermId),
    Ping(PermId),
    Cast(CardId),
}

/// the opponents the loop takes out once `casts` are out and `gone` has left: it needs a drain, a feeder and p able to
/// gain life, and reaches each opponent who can die through one of the drains ("target opponent" drains must target them)
fn drain_takes(g: &Game, p: PlayerId, casts: &[CardId], gone: Option<PermId>) -> Takes {
    use crate::impls::t4::{DRAINERS, FEEDERS};
    let names: Vec<&str> = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| Some(m) != gone && !g.perm(m).phased && !g.perm(m).neutered)
        .filter_map(|&m| g.perm(m).cd)
        .chain(casts.iter().copied())
        .map(|c| name_of(g, c))
        .collect();
    let each = names.iter().any(|n| ["Marauding Blight-Priest", "Starscape Cleric", "South Wind Avatar"].contains(n));
    let drain = names.iter().any(|n| DRAINERS.contains(n));
    if !drain || !names.iter().any(|n| FEEDERS.contains(n)) || !check::can_gain(g, p) {
        return Takes::none();
    }
    // an opponent who loses life for ever without losing makes it a draw (CR 104.4b): never start that, unless p can
    // break the loop
    // (read once a seat: whether it may be targeted)
    let reach =
        g.opps(p).filter(|&q| !each && crate::impls::t4::drain_targets(g, p, q)).fold(0u64, |m, q| m | 1 << q.0);
    let reaches = |q: PlayerId| reach & (1 << q.0) != 0;
    let endless =
        g.opps(p).any(|q| !g.player(q).life_locked && (each || reaches(q)) && !crate::impls::t4::can_die(g, q));
    if endless && crate::impls::t4::loop_break(g, p, casts).is_none() {
        return Takes::none();
    }
    let mut takes = check::drained(g, p, each);
    if !each {
        takes.who.retain(|&q| reaches(q));
    }
    takes
}

/// what makes the first life change; `casts`: the halves of the loop still to cast. A creature the loop needs is never
/// the one sacrificed
fn bond_starter(g: &Game, p: PlayerId, casts: &[CardId]) -> Option<Starter> {
    let payoff = loop_payoff(g, p);
    let takes = drain_takes(g, p, casts, None).who.len();
    // an opponent a ping can start the loop on
    let pingable = !check::pinged(g, p).is_empty();
    // a death starts it only where deaths trigger
    let deaths = payoff.is_some() && check::deaths_work(g, p);
    let half = |m: PermId| {
        use crate::impls::t4::{DRAINERS, FEEDERS};
        g.perm(m).cd.is_some_and(|c| DRAINERS.contains(&name_of(g, c)) || FEEDERS.contains(&name_of(g, c)))
    };
    for outlet in crate::impls::common::outlets(g, p) {
        let bombardment = g.perm(outlet).cd.is_some_and(|c| name_of(g, c) == "Goblin Bombardment");
        if !crate::impls::t4::outlet_usable(g, p, outlet) || !deaths && !(bombardment && pingable) {
            continue;
        }
        let fodder = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                g.is_creature(m)
                    && !g.perm(m).phased
                    && (bombardment || Some(m) != payoff)
                    && !g.perm(m).is_cmd
                    && !crate::engine::values::no_sac(g, m)
                    && (!half(m) || drain_takes(g, p, casts, Some(m)).who.len() == takes)
            })
            .min_by(|&a, &b| pval(g, a).total_cmp(&pval(g, b)));
        if let Some(m) = fodder {
            return Some(Starter::Sacrifice(outlet, m));
        }
    }
    if pingable
        && let Some(m) = on_bf(g, p, "Walking Ballista").filter(|&m| g.perm(m).plus > 0 && check::works(g, p, m))
    {
        return Some(Starter::Ping(m));
    }
    // the Merchant drains as it enters
    in_hand(g, p, "Gray Merchant of Asphodel").filter(|_| check::enters_work(g, p, true)).map(Starter::Cast)
}

/// infinite drain on any life change: the two halves, and something that makes the first life change
fn bond(g: &Game, p: PlayerId) -> Ready {
    bond_halves(g, p).map_or_else(NOT_READY, |pair| with_starter(g, p, pair))
}

/// Sanguine Bond and Exquisite Blood: one out, the other out or in hand
fn bond_halves(g: &Game, p: PlayerId) -> Option<Ready> {
    let halves = ["Sanguine Bond", "Exquisite Blood"];
    let out: Vec<PermId> = halves.iter().filter_map(|n| on_bf(g, p, n)).collect();
    let casts: Vec<CardId> =
        halves.iter().filter(|n| on_bf(g, p, n).is_none()).filter_map(|n| in_hand(g, p, n)).collect();
    (out.len() + casts.len() >= 2 && !out.is_empty()).then_some((true, out, casts))
}

fn bond_takes(g: &Game, p: PlayerId) -> Takes {
    bond_halves(g, p).map_or_else(Takes::none, |x| drain_takes(g, p, &x.2, None))
}

/// the opponents a drain loop takes out whose halves are `casts` to be cast and the rest out
pub(crate) fn loop_takes(g: &Game, p: PlayerId, casts: &[CardId]) -> Takes {
    drain_takes(g, p, casts, None)
}

/// a drain loop whose halves are `pair` (out or in hand): ready only when it takes an opponent out, something starts
/// it and the cards it casts get through the locks
pub(crate) fn with_starter(g: &Game, p: PlayerId, pair: Ready) -> Ready {
    started(g, p, pair).map_or_else(NOT_READY, |(keys, casts, _)| (true, keys, casts))
}

/// `with_starter`, with whom the loop takes out (the halves' own casts, not the starter's)
fn started(g: &Game, p: PlayerId, pair: Ready) -> Option<(Vec<PermId>, Vec<CardId>, Takes)> {
    let (_, out, mut casts) = pair;
    let takes = drain_takes(g, p, &casts, None);
    if takes.is_empty() {
        return None;
    }
    if let Starter::Cast(c) = bond_starter(g, p, &casts)? {
        casts.push(c);
    }
    let line: Vec<(CardId, &'static str)> = casts.iter().map(|&c| (c, "hand")).collect();
    casts_in_a_row(g, p, &line).then_some((out, casts, takes))
}

/// make the first life change (a Gray Merchant cast has already made it)
pub(crate) fn bond_start(g: &mut Game, p: PlayerId) -> Res {
    // the whole loop is one shortcut: those it would take out answer it first
    for q in drain_takes(g, p, &[], None).who {
        if !crate::engine::zones::loop_window(g, p, q)? {
            return Ok(());
        }
    }
    match bond_starter(g, p, &[]) {
        Some(Starter::Sacrifice(outlet, m)) => crate::impls::common::sac_through(g, p, outlet, m)?,
        Some(Starter::Ping(m)) => {
            // damage: an opponent it can be dealt to
            let can = check::pinged(g, p).who;
            let pick = crate::impls::t4::bond_pick(g, p, 1).filter(|q| can.contains(q));
            let Some(q) = pick.or_else(|| can.first().copied()) else { return Ok(()) };
            g.perm_mut(m).plus -= 1;
            lose_life(g, q, 1, Some(p), "drain", Some(true))?;
        }
        _ => {}
    }
    check_state(g)
}

/// exile the library, then Oracle wins; both are spells (counterable)
fn oracle(g: &Game, p: PlayerId) -> Ready {
    // its enters trigger must work, and the exile spell is cast in response to it
    if check::outright(g, p).is_empty() || !check::enters_work(g, p, true) {
        return NOT_READY();
    }
    let o = in_hand(g, p, "Thassa's Oracle");
    let t = any_hand(g, p, &["Demonic Consultation", "Tainted Pact"]).or_else(|| {
        // flashback until end of turn (Snapcaster Mage): the exile spell cast from the graveyard (`t6_combos_extra::cast_exiler`)
        crate::impls::snapcaster::marked(g, p)
            .into_iter()
            .find(|&c| matches!(name_of(g, c), "Demonic Consultation" | "Tainted Pact"))
    });
    let (Some(o), Some(t)) = (o, t) else { return NOT_READY() };
    if name_of(g, t) == "Tainted Pact" {
        let lib = &g.player(p).library;
        let mut distinct: Vec<CardId> = lib.clone();
        distinct.sort_unstable();
        distinct.dedup();
        if distinct.len() < lib.len() {
            return NOT_READY(); // Pact stops at the first duplicate name (two Islands): no win
        }
    }
    // the Oracle first, the exile spell with its trigger on the stack: and Oracle's {U}{U} is paid before the {1}
    let zone = if g.player(p).hand.contains(&t) { "hand" } else { "gy" };
    let order = if check::instant_speed_ok(g, p) { [(o, "hand"), (t, zone)] } else { [(t, zone), (o, "hand")] };
    if !casts_in_a_row(g, p, &order) {
        return NOT_READY();
    }
    (true, vec![], order.iter().map(|x| x.0).collect())
}

/// combos.oracle_devotion: p's devotion to blue
pub(crate) fn oracle_devotion(g: &Game, p: PlayerId) -> usize {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| !g.perm(m).phased)
        .filter_map(|&m| g.perm(m).cd)
        .filter(|&c| g.db.get(c).perm)
        .map(|c| g.db.get(c).devotion_to("U"))
        .sum()
}

/// ETB: look at the top X (devotion to blue), win if X is at least the library size; otherwise keep the best one on
/// top. Cast alone only when that wins, otherwise held for Demonic Consultation / Tainted Pact.
fn oracle_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src || g.combo_spell {
        return Ok(()); // in the combo the exile spell comes next
    }
    if crate::human::is_human(g, p) {
        return crate::human::thanos::oracle_etb(g, p, src); // the trigger waits on the stack for a Consultation or Pact
    }
    // the trigger goes on the stack whether or not it would win now (worth countering when it would); X and the
    // library are read as it resolves (CR 608.2h: a permanent destroyed in response no longer counts)
    let imp = if oracle_devotion(g, p) >= g.player(p).library.len() { 9.0 } else { 0.0 };
    if !crate::engine::stack::trigger_window(
        g,
        p,
        Some(src),
        "look at the top cards: win with an empty library",
        Some(imp),
    )? || g.over
        || !g.player(p).alive
    {
        return Ok(());
    }
    let x = oracle_devotion(g, p);
    if x >= g.player(p).library.len() {
        return crate::ai::win(g, p, "combo", Some(false));
    }
    let lib = &mut g.player_mut(p).library;
    let k = x.min(lib.len());
    let mut top: Vec<CardId> = (0..k).map(|_| lib.pop().unwrap()).collect();
    if let Some(best) = max_by(&top, |c| card_worth(g, p, c, false)) {
        let i = top.iter().position(|&c| c == best).unwrap();
        top.remove(i);
        g.rng.shuffle(&mut top);
        let lib = &mut g.player_mut(p).library;
        lib.splice(0..0, top);
        lib.push(best);
    }
    Ok(())
}

/// would casting card c win the game by its own enters ability (Thassa's Oracle and a small enough library)?
pub fn wins_on_its_own(g: &Game, p: PlayerId, c: CardId) -> bool {
    &*g.db.get(c).name == "Thassa's Oracle" && oracle_devotion(g, p) + 2 >= g.player(p).library.len()
}

/// Thassa's Oracle: cast when it wins on its own
fn oracle_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    if super::doomsday::hold_oracle(g, p) {
        return 0; // the pile waits for Silence first
    }
    if wins_on_its_own(g, p, c) { 85 } else { 0 }
}

/// a fresh Celebrant each combat: infinite combats
fn helm_takes(g: &Game, p: PlayerId) -> Takes {
    check::attacked(g, p, false)
}

fn helm(g: &Game, p: PlayerId) -> Ready {
    let (Some(h), Some(c)) = (on_bf(g, p, "Helm of the Host"), on_bf(g, p, "Combat Celebrant")) else {
        return NOT_READY();
    };
    if g.perm(h).attached != Some(c) || g.player(p).combat_no > 0 || helm_takes(g, p).is_empty() {
        return NOT_READY();
    }
    if !can_pay(g, p, 0, "", false) {
        return NOT_READY();
    }
    (true, vec![c], vec![])
}

fn gravecrawler_takes(g: &Game, p: PlayerId) -> Takes {
    check::death_takes(g, p, false)
}

/// infinite death triggers
fn gravecrawler(g: &Game, p: PlayerId) -> Ready {
    let Some(altar) = on_bf(g, p, "Phyrexian Altar").filter(|&m| check::mana_works(g, p, m)) else {
        return NOT_READY();
    };
    // on the battlefield the Altar pays for the first recast; from the graveyard it needs its own {B}
    let gc = on_bf(g, p, "Gravecrawler").is_some()
        || g.player(p).gy.iter().any(|&c| name_of(g, c) == "Gravecrawler") && can_pay(g, p, 0, "B", false);
    if !gc || !check::deaths_work(g, p) || gravecrawler_takes(g, p).is_empty() {
        return NOT_READY();
    }
    let zombies = check::has_creature_type(g, p, "zombie", "Gravecrawler");
    let Some(payoff) = loop_payoff(g, p) else { return NOT_READY() };
    // Gravecrawler is cast from the graveyard again each time: two casts stand for the loop
    let crawler = on_bf(g, p, "Gravecrawler")
        .and_then(|m| g.perm(m).cd)
        .or_else(|| g.player(p).gy.iter().copied().find(|&c| name_of(g, c) == "Gravecrawler"));
    // (the Altar's one mana for the Zombie is the {B}; what else its death leaves pays a tax)
    let spare = check::death_yield(g, p, 1);
    let goes = |c| check::recasts(g, p, c, "gy") && check::loop_tax(g, p, c, false).is_some_and(|t| t <= spare);
    if !zombies || !crawler.is_some_and(goes) {
        return NOT_READY();
    }
    (true, vec![altar, payoff], vec![])
}

/// the opponents the loop's drains take out before p runs out of cards or life: the most any pair of the `loopers`
/// takes. Each turn of the loop sacrifices one of the two (paying 1 life), which returns, and draws a card.
fn yawg_victims(g: &Game, p: PlayerId, loopers: &[PermId]) -> Vec<PlayerId> {
    let mut best: Vec<PlayerId> = vec![];
    let all_of_them = g.opps(p).filter(|&q| g.player(q).alive).count();
    for (i, &a) in loopers.iter().enumerate() {
        for &b in &loopers[i + 1..] {
            let who = yawg_pair_takes(g, p, a, b);
            if who.len() > best.len() {
                best = who;
                if best.len() == all_of_them {
                    return best; // no pair takes more
                }
            }
        }
    }
    best
}

/// `yawg_victims` with the two creatures a and b: the death payoffs drain each time (one that says "another creature"
/// and is one of the two misses its own deaths), and a Gray Merchant or Geralf's Messenger among the two on every other
/// turn as it returns
fn yawg_pair_takes(g: &Game, p: PlayerId, a: PermId, b: PermId) -> Vec<PlayerId> {
    let called = |m: PermId, n: &str| g.perm(m).cd.is_some_and(|c| name_of(g, c) == n);
    let another = |m: PermId| {
        [
            "Syr Konrad, the Grim",
            "Poison-Tip Archer",
            "Elas il-Kor, Sadistic Pilgrim",
            "Marionette Apprentice",
            "Vindictive Vampire",
        ]
        .iter()
        .any(|n| called(m, n))
    };
    // the one sacrificed first (and on every odd turn): the Messenger, else the Merchant, else the one whose partner is
    // the payoff that only sees the other's deaths
    let swap = if called(a, "Geralf's Messenger") || called(b, "Geralf's Messenger") {
        called(b, "Geralf's Messenger")
    } else if called(a, "Gray Merchant of Asphodel") || called(b, "Gray Merchant of Asphodel") {
        called(b, "Gray Merchant of Asphodel")
    } else {
        another(a) && !another(b)
    };
    let (a, b) = if swap { (b, a) } else { (a, b) };
    let messenger = called(a, "Geralf's Messenger");
    let merchant = if called(a, "Gray Merchant of Asphodel") || called(b, "Gray Merchant of Asphodel") {
        crate::impls::rules2::devotion(g, p, 'B') as i64
    } else {
        0
    };
    // what each payoff does at each death it sees (`line_check::payoff_of`), and the looper it is, if it misses its own
    // deaths
    let payoffs: Vec<([i64; 5], Option<PermId>)> = g
        .player(p)
        .perms
        .iter()
        .filter_map(|&m| check::payoff_of(g, p, m).map(|per| (per, (another(m) && (m == a || m == b)).then_some(m))))
        .collect();
    // the totals after `turns` sacrifices
    let totals = |turns: i64| {
        let (first, second) = ((turns + 1) / 2, turns / 2);
        payoffs.iter().fold([0i64; 5], |mut t, &(per, own)| {
            let seen = match own {
                Some(m) if m == a => second, // it sees the other's deaths
                Some(_) => first,
                None => turns,
            };
            for (sum, v) in t.iter_mut().zip(per) {
                *sum += v * seen;
            }
            t
        })
    };
    // the last card can be drawn, and the sacrifice after it still drains before its draw fails
    let mut turns = g.player(p).library.len() as i64 + 1;
    let life = i64::from(g.player(p).life);
    if merchant == 0 {
        while turns > 0 && turns - totals(turns)[4] > life - 1 {
            turns -= 1;
        }
    }
    let [each, each_dmg, one, one_dmg, _] = totals(turns);
    let (first, second) = ((turns + 1) / 2, turns / 2);
    let by_messenger = if messenger { 2 * first } else { 0 };
    let by_merchant = merchant * if messenger { second } else { first };
    // what the drains on each opponent leave, for the targeted ones to take
    let (mut who, mut short) = (vec![], vec![]);
    for q in g.opps(p) {
        if !can_kill(g, p, q, Kill::LifeLoss) {
            continue;
        }
        let hurt = can_kill(g, p, q, Kill::Damage);
        let rest = i64::from(g.player(q).life) - each - by_merchant - if hurt { each_dmg } else { 0 };
        if rest <= 0 {
            who.push(q);
        } else if targets(g, p, q) {
            short.push((rest, hurt, q));
        }
    }
    // the targeted drains, on those closest to dying first; `loss` is the part that is not damage
    short.sort_by_key(|x| x.0);
    let (mut any, mut loss) = (one + one_dmg + by_messenger, one + by_messenger);
    for (rest, hurt, q) in short {
        if rest <= any && (hurt || rest <= loss) {
            any -= rest;
            if !hurt {
                loss -= rest;
            }
            who.push(q);
        }
    }
    who
}

/// the loop with a death payoff takes out whom it can drain; while an opponent is left it also kills every opposing
/// creature and draws ten
fn yawg_finish(g: &mut Game, p: PlayerId) -> Res {
    let takes = yawg_takes(g, p);
    if !takes.is_empty() {
        crate::ai::win_over(g, p, &takes, "combo")?;
        if g.over {
            return Ok(());
        }
    }
    for q in g.opps(p).collect::<Vec<_>>() {
        // the rest of the loop is a shortcut: a player it does not take out answers it before their creatures die
        if !takes.who.contains(&q) && g.player(q).perms.iter().any(|&m| g.is_creature(m)) {
            if !crate::engine::zones::loop_window(g, p, q)? {
                return Ok(()); // the loop is broken: the rest of the shortcut does not happen
            }
        }
        for m in g.player(q).perms.clone() {
            if g.is_creature(m) && !g.perm(m).phased && !untargetable(g, m) {
                g.perm_mut(m).plus -= 99;
                die(g, m, "sba")?;
            }
        }
    }
    let n = 10.min(g.player(p).library.len().saturating_sub(5)) as u32;
    draw(g, p, n, false)?;
    lose_life(g, p, 5, Some(p), "other", None)?;
    let pl = g.player_mut(p);
    pl.yawg_loop = Some(pl.turns);
    pl.combo_turn = None; // a payoff drawn by the loop lets it go again this turn (ready() stops a second loop short of a win)
    crate::glog!(g, "    Yawgmoth loop: opposing creatures die, {} draws", g.player(p).name);
    Ok(())
}

/// Yawgmoth's loop: (its key pieces, the opponents its drains take out). Without enough drain to take anyone out it is
/// still worth going for, once a turn: it kills every opposing creature and draws ten
fn yawg_plan(g: &Game, p: PlayerId) -> Option<(Vec<PermId>, Takes)> {
    let y = on_bf(g, p, "Yawgmoth, Thran Physician")?;
    if !check::works(g, p, y) {
        return None; // Cursed Totem, a Needle: the loop is his ability
    }
    let pl = g.player(p);
    // undying is a death trigger of a card in the graveyard
    if pl.life < 12 || !check::deaths_work(g, p) || repl::contained(g) {
        return None;
    }
    let mik = on_bf(g, p, "Mikaeus, the Unhallowed");
    let und: Vec<PermId> = pl
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            check::live(g, m) && g.is_creature(m)
                && m != y
                && !g.perm(m).token
                && g.perm(m).orig == p // another player's card returns to them: it loops once
                && (g.perm(m).cd.is_some_and(|c| g.db.get(c).has_kw("undying"))
                    || (mik.is_some() && Some(m) != mik && !crate::engine::chars::is_human_creature(g, m)))
        })
        .collect();
    if und.len() < 2 {
        return None;
    }
    let takes = Takes::life(yawg_victims(g, p, &und));
    let mut keys = vec![y];
    keys.extend(mik);
    if takes.full(g, p) {
        return Some((keys, takes));
    }
    // looped already this turn: only a win goes again
    if pl.yawg_loop == Some(pl.turns) {
        return None;
    }
    let creatures = g.opps(p).any(|q| g.player(q).perms.iter().any(|&m| g.is_creature(m)));
    (creatures || !takes.is_empty()).then_some((keys, takes))
}

/// sacrifice / -1/-1 counter loop: draws and drains (without a payoff: wipes their creatures, draws ten)
fn yawg(g: &Game, p: PlayerId) -> Ready {
    yawg_plan(g, p).map_or_else(NOT_READY, |(keys, _)| (true, keys, vec![]))
}

fn yawg_takes(g: &Game, p: PlayerId) -> Takes {
    yawg_plan(g, p).map_or_else(Takes::none, |x| x.1)
}

/// each Goblin sacrificed untaps Krenko: infinite Goblins (summoning sick). They win through an outlet that makes
/// mana for the Staff's {2} ping or deals damage itself, or through a death payoff; Viscera Seer alone only scries.
fn staff_takes(g: &Game, p: PlayerId) -> Takes {
    let outlet = |n: &str| free_outlet(g, p, Some(&[n]));
    // Thornbite Staff untaps on a death
    if !check::deaths_work(g, p) {
        return Takes::none();
    }
    let ping = outlet("Goblin Bombardment").is_some_and(|m| check::works(g, p, m))
        || ["Skirk Prospector", "Ashnod's Altar", "Phyrexian Altar"]
            .iter()
            .any(|n| outlet(n).is_some_and(|m| check::mana_works(g, p, m)));
    let pinged = if ping { check::pinged(g, p) } else { Takes::none() };
    let dies = if free_outlet(g, p, None).is_some() { check::death_takes(g, p, false) } else { Takes::none() };
    Takes { alt: false, alt_who: vec![], ..pinged.and(dies) }
}

fn staff(g: &Game, p: PlayerId) -> Ready {
    let k = on_bf_with(g, p, "Krenko, Mob Boss", true, true);
    let st = on_bf(g, p, "Thornbite Staff");
    let (Some(k), Some(st)) = (k, st) else { return NOT_READY() };
    if g.perm(st).attached != Some(k) || !check::works(g, p, k) || staff_takes(g, p).is_empty() {
        return NOT_READY();
    }
    (true, vec![k], vec![])
}

/// lock: every permanent is an artifact and opponents can't activate artifacts (their lands)
fn lock_lattice(g: &mut Game, p: PlayerId) -> Res {
    g.lattice_lock = Some(p);
    crate::glog!(g, "    Karn + Mycosynth Lattice: opponents can't use mana from permanents");
    Ok(())
}

fn karn(g: &Game, p: PlayerId) -> Ready {
    if g.lattice_lock == Some(p) {
        return NOT_READY();
    }
    let Some(k) = on_bf(g, p, "Karn, the Great Creator") else { return NOT_READY() };
    if let Some(lat) = on_bf(g, p, "Mycosynth Lattice") {
        return (true, vec![k, lat], vec![]);
    }
    if let Some(c) = in_hand(g, p, "Mycosynth Lattice").filter(|&c| casts_in_a_row(g, p, &[(c, "hand")])) {
        return (true, vec![k], vec![c]);
    }
    NOT_READY()
}

/// Heliod gives the Ballista lifelink ({1}{W}); each ping gains life, which adds a counter: unlimited pings
fn heliod_takes(g: &Game, p: PlayerId) -> Takes {
    check::pinged(g, p)
}

fn heliod(g: &Game, p: PlayerId) -> Ready {
    let Some(h) = on_bf(g, p, "Heliod, Sun-Crowned").filter(|&h| check::works(g, p, h)) else { return NOT_READY() };
    if repl::solemnity(g) || !check::can_gain(g, p) || heliod_takes(g, p).is_empty() {
        return NOT_READY(); // --- Tiers 4/5 (heliod-zur): Solemnity: the Ballista gets no counters
    }
    let b = g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        // two counters: paying "remove a counter" for the first ping leaves one, and the Ballista dies with none left
        x.cd.is_some_and(|c| name_of(g, c) == "Walking Ballista") && x.plus >= 2 && !x.phased
    });
    if let Some(b) = b {
        return if check::works(g, p, b) { (true, vec![h, b], vec![]) } else { NOT_READY() };
    }
    if let Some(c) = in_hand(g, p, "Walking Ballista")
        && !stopped_once_out(g, p, "Walking Ballista", true)
        && casts_in_a_row(g, p, &[(c, "hand")])
    {
        return (true, vec![h], vec![c]);
    }
    NOT_READY()
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let oracle = r.card(db, "Thassa's Oracle")?;
    oracle.etb = Some(oracle_etb);
    oracle.prio = Some(oracle_prio);
    *oracle = oracle.at_once(crate::hooks::Event::Etb).enter_trigger(crate::hooks::Event::Etb); // its enters trigger, run at once
    Ok(())
}

// ------------------------------------------------------------------ Tier 6 table reading (ai/t6_table.rs)
/// a line's real piece groups (a quiet line's first group is the `QUIET` marker, not a card)
fn real_groups(c: &Combo) -> &[&'static [&'static str]] {
    if quiet(c) { &c.groups[1..] } else { &c.groups[..] }
}

/// a piece the table can see is live: on q's battlefield, or one of q's commanders in the command zone that q can
/// cast now from its open mana (a commander is public, but a line of one commander alone is not "ready" while it
/// can't be cast)
fn public_piece(g: &Game, q: PlayerId, grp: &[&str]) -> bool {
    let pl = g.player(q);
    grp.iter().any(|n| {
        on_bf(g, q, n).is_some()
            || pl.commanders().any(|c| {
                pl.cmd_zone_of(c) && name_of(g, c) == *n && {
                    let cost = cost_of(g, q, c);
                    can_pay_price(g, q, c, &cost, false) // (`cost_of` has the commander's tax)
                }
            })
    })
}

/// How far q's best modeled line is, read from public information only (opponents can't see q's hand): (the largest
/// fraction of its piece groups on the battlefield, whether some line has every group public). Only lines whose every
/// group is somewhere in q's cards count; quiet lines count too (this is the Tier 6 reading, which needs them).
pub fn line_progress(g: &Game, q: PlayerId) -> (f64, bool) {
    let (mut best, mut ready) = (0.0f64, false);
    for i in lines_of(g, q).iter().copied() {
        let grps = real_groups(all()[i]);
        let on = grps.iter().filter(|grp| grp.iter().any(|n| on_bf(g, q, n).is_some())).count();
        best = best.max(on as f64 / grps.len() as f64);
        ready |= grps.iter().all(|grp| public_piece(g, q, grp));
    }
    (best, ready)
}

/// How far the card named `name` would take q's best line if it resolved now: the largest fraction of a line's piece
/// groups that would be on the battlefield (or a castable commander) with it, over the lines whose groups include it
/// (quiet lines too). 0.0 when it is no piece of q's lines. Public information only: q's hand is not read.
pub fn piece_gain(g: &Game, q: PlayerId, name: &str) -> f64 {
    let mut best = 0.0f64;
    for i in lines_of(g, q).iter().copied() {
        let grps = real_groups(all()[i]);
        if !grps.iter().any(|grp| grp.contains(&name)) {
            continue;
        }
        let on = grps.iter().filter(|grp| grp.contains(&name) || public_piece(g, q, grp)).count();
        best = best.max(on as f64 / grps.len() as f64);
    }
    best
}

/// the indices in `all()` of the lines whose every piece group has a card in q's deck (or commanders), cached per
/// deck key
fn lines_of(g: &Game, q: PlayerId) -> std::rc::Rc<Vec<usize>> {
    thread_local! {
        static CACHE: RefCell<HashMap<(&'static str, usize), std::rc::Rc<Vec<usize>>>> = RefCell::new(HashMap::new());
    }
    let pl = g.player(q);
    let key = (pl.key, pl.deck_names.len());
    if let Some(v) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return v;
    }
    let mut deck: std::collections::HashSet<&str> = pl.deck_names.iter().map(|&c| name_of(g, c)).collect();
    deck.extend(pl.commanders().map(|c| name_of(g, c)));
    let v: Vec<usize> = all()
        .iter()
        .enumerate()
        .filter(|(_, cmb)| {
            !real_groups(cmb).is_empty() && real_groups(cmb).iter().all(|grp| grp.iter().any(|n| deck.contains(n)))
        })
        .map(|(i, _)| i)
        .collect();
    let v = std::rc::Rc::new(v);
    CACHE.with(|c| c.borrow_mut().insert(key, v.clone()));
    v
}

// --- phase4-rules
/// the piece groups of each of q's catalogued lines (`lines_of`, quiet markers left out) that has a group naming this
/// card (the combo guard, `ai::rules::combo_ok`)
pub fn deck_lines_with(g: &Game, q: PlayerId, name: &str) -> Vec<&'static [&'static [&'static str]]> {
    lines_of(g, q)
        .iter()
        .map(|&i| real_groups(all()[i]))
        .filter(|grps| grps.iter().any(|grp| grp.contains(&name)))
        .collect()
}

/// how many answerable steps the line has: its declared steps that are not plain permanents, else its spells to cast
pub fn answerable_steps(cmb: &Combo, casts: &[CardId]) -> usize {
    if cmb.steps.is_empty() {
        casts.len().max(1)
    } else {
        cmb.steps.iter().filter(|s| s.kind != StepKind::Engine).count().max(1)
    }
}

// ------------------------------------------------------------------ windows for lines played out by normal actions
/// A Tier 6 player's action with `acting` (an equip, an activation, a trigger such as Helm of the Host's) that works on a
/// piece of one of its modeled lines whose every piece group is already on the battlefield is a win step like any step
/// of `attempt`: each opponent may answer a piece of the line with instant-speed removal or bounce. Normal play never
/// goes through `attempt`, so without this nobody could answer Godo + Helm of the Host played out turn by turn.
/// True: the line was stopped, the action does not happen. Not used while the player is in `attempt` (its steps have
/// their own windows).
pub fn normal_play_window(g: &mut Game, p: PlayerId, acting: PermId) -> Res<bool> {
    if g.over || g.trig_probe || g.t6_going == Some(p) || !crate::impls::t6_plans::is_t6(g, p) || !g.perm(acting).on_bf
    {
        return Ok(false);
    }
    let Some(cd) = g.perm(acting).cd else { return Ok(false) };
    let an = name_of(g, cd).to_string();
    let mut found: Option<(&'static str, Vec<PermId>)> = None;
    for i in lines_of(g, p).iter().copied() {
        let grps = real_groups(all()[i]);
        if !grps.iter().any(|grp| grp.contains(&an.as_str())) {
            continue;
        }
        let keys: Vec<PermId> = grps.iter().filter_map(|grp| grp.iter().find_map(|n| on_bf(g, p, n))).collect();
        if keys.len() == grps.len() {
            found = Some((all()[i].name, keys));
            break;
        }
    }
    let Some((line, keys)) = found else { return Ok(false) };
    g.last_counter = None;
    if interrupted(g, p, &keys)? {
        crate::glog!(g, "    ...{} is stopped", line);
        g.player_mut(p).stat("combo_stopped", 1);
        let by = crate::t6stats::last_counter_name(g);
        crate::t6stats::combo_stop(g, p, line, &by);
        return Ok(true);
    }
    Ok(false)
}

// ------------------------------------------------------------------ Tier 6 speed measurement (stats only)
/// For the Tier 6 speed project: at each main-phase decision of a Tier 6 player, note the first round one of its deck's
/// lines was ready (every piece in hand or in play and the mana to run it, now) and the first round one was a tutor
/// away (exactly one piece group missing, a piece of it in the library, a tutor in hand, mana for tutor + that piece +
/// the line). Hidden information is used: this is a measurement. Writes only `sp|` stats; no decisions, no RNG.
fn t6_measure(g: &mut Game, p: PlayerId) -> Vec<(usize, (Ready, Option<Takes>))> {
    use crate::t6stats::{speed_flag, speed_mark};
    let st = |g: &Game, k: &str| g.player(p).stats.contains_key(&crate::sym::intern(k));
    let (has_ready, gone) = (st(g, "sp|ready"), st(g, "sp|go"));
    let mut read = vec![];
    if has_ready && gone {
        return read;
    }
    let mut any_ready = false;
    let mut reach = false; // one tutor away now (checked at every decision, for `sp|away_now`)
    // --- t6 rograkh-thrasios: `lines_of` (real groups), not `deck_combos`, whose `QUIET` group is in no deck
    let mine = lines_of(g, p);
    let held: std::collections::HashSet<&str> = {
        let pl = g.player(p);
        let mut s: std::collections::HashSet<&str> = pl.hand.iter().map(|&c| name_of(g, c)).collect();
        s.extend(pl.perms.iter().filter(|&&m| !g.perm(m).phased).filter_map(|&m| g.perm(m).cd).map(|c| name_of(g, c)));
        s
    };
    for (i, &cmb) in all().iter().enumerate() {
        // the same gate as `combo_options` (a piece held, or a stepped line), plus the lines of p's deck
        let in_deck = mine.contains(&i);
        if !in_deck && !cmb.groups.iter().any(|grp| grp.iter().any(|n| held.contains(n))) && cmb.steps.is_empty() {
            continue;
        }
        read.push((i, ready_and_takes(g, p, cmb)));
        let Some((_, ((ok, _, casts), _))) = read.last() else { continue };
        if *ok && playable(g, p, cmb, casts) {
            any_ready = true;
            break;
        }
        if in_deck && !reach {
            reach = one_tutor_away(g, p, cmb);
        }
    }
    speed_flag(g, p, any_ready && !gone);
    crate::t6stats::away_flag(g, p, reach && !any_ready && !gone);
    if any_ready {
        speed_mark(g, p, "ready");
        speed_mark(g, p, "reach");
    } else if reach {
        speed_mark(g, p, "reach");
    }
    read
}

// --- ai-audit: read-only accessors for the goldfish loss accounting (gf_audit.rs), stats only
/// the first line that is ready and affordable for p now, by the same test as `t6_measure`
pub fn audit_ready(g: &Game, p: PlayerId) -> Option<&'static str> {
    let mine = lines_of(g, p);
    let held: std::collections::HashSet<&str> = {
        let pl = g.player(p);
        let mut s: std::collections::HashSet<&str> = pl.hand.iter().map(|&c| name_of(g, c)).collect();
        s.extend(pl.perms.iter().filter(|&&m| !g.perm(m).phased).filter_map(|&m| g.perm(m).cd).map(|c| name_of(g, c)));
        s
    };
    for (i, &cmb) in all().iter().enumerate() {
        if !mine.contains(&i)
            && !cmb.groups.iter().any(|grp| grp.iter().any(|n| held.contains(n)))
            && cmb.steps.is_empty()
        {
            continue;
        }
        let (ok, _, casts) = (cmb.ready)(g, p);
        if ok && playable(g, p, cmb, &casts) {
            return Some(cmb.name);
        }
    }
    None
}

// --- ai-fix: D
/// every line ready and affordable for p now (the test `audit_ready` makes), each with its mana need and the cards in
/// hand it uses (its pieces and casts): what a forced play must leave payable
pub fn ready_lines(g: &Game, p: PlayerId) -> Vec<((u32, String), Vec<CardId>)> {
    let mine = lines_of(g, p);
    let held: std::collections::HashSet<&str> = {
        let pl = g.player(p);
        let mut s: std::collections::HashSet<&str> = pl.hand.iter().map(|&c| name_of(g, c)).collect();
        s.extend(pl.perms.iter().filter(|&&m| !g.perm(m).phased).filter_map(|&m| g.perm(m).cd).map(|c| name_of(g, c)));
        s
    };
    let mut out = vec![];
    for (i, &cmb) in all().iter().enumerate() {
        let piece_held = cmb.groups.iter().any(|grp| grp.iter().any(|n| held.contains(n)));
        if !mine.contains(&i) && !piece_held && cmb.steps.is_empty() {
            continue;
        }
        let (ok, _, casts) = (cmb.ready)(g, p);
        if ok && playable(g, p, cmb, &casts) {
            out.push((mana_need(g, p, cmb, &casts), line_cards(g, p, cmb, &casts)));
        }
    }
    out
}

/// the catalogued lines of p's deck (indices into `all()`)
pub fn audit_lines(g: &Game, p: PlayerId) -> Vec<usize> {
    lines_of(g, p).to_vec()
}

/// a line's piece groups (a quiet line's marker left out)
pub fn audit_groups(i: usize) -> &'static [&'static [&'static str]] {
    real_groups(all()[i])
}

/// a line's own loop mana
pub fn audit_mana(i: usize) -> u32 {
    all()[i].mana.0
}

/// --- ai-planner: a line's own loop mana, its coloured part
pub fn audit_loop_pips(i: usize) -> &'static str {
    all()[i].mana.1
}

pub fn audit_name(i: usize) -> &'static str {
    all()[i].name
}

/// is permanent m a piece of one of p's own catalogued lines (`lines_of`)?
pub fn line_piece(g: &Game, p: PlayerId, m: PermId) -> bool {
    let Some(c) = g.perm(m).cd else { return false };
    let n = name_of(g, c);
    lines_of(g, p).iter().any(|&i| real_groups(all()[i]).iter().any(|grp| grp.contains(&n)))
}

// --- ai-fix: G
/// The cards in p's hand to keep as pieces of p's own catalogued lines (`lines_of`), each with the share of its
/// line's piece groups p holds (the closest line's pieces rank first). A group already held on the battlefield, among
/// p's lands or as a commander in the command zone needs nothing from the hand; otherwise its cheapest card in hand is
/// kept, and a second card of the same group is spare.
pub fn line_keepers(g: &Game, p: PlayerId) -> Vec<(CardId, f64)> {
    let pl = g.player(p);
    let mut out_names: std::collections::HashSet<&str> =
        pl.perms.iter().filter(|&&m| !g.perm(m).phased).filter_map(|&m| g.perm(m).cd).map(|c| name_of(g, c)).collect();
    out_names.extend(pl.lands.iter().filter(|&&l| g.perm(l).on_bf).map(|&l| name_of(g, g.perm(l).card())));
    out_names.extend(pl.cmds_in_zone().map(|c| name_of(g, c)));
    let in_hand = |grp: &[&str]| -> Option<CardId> {
        pl.hand.iter().copied().filter(|&c| grp.contains(&name_of(g, c))).min_by_key(|&c| g.db.get(c).cmc)
    };
    let mut keep: Vec<(CardId, f64)> = vec![];
    for i in lines_of(g, p).iter().copied() {
        let grps = real_groups(all()[i]);
        let out = |grp: &[&str]| grp.iter().any(|n| out_names.contains(n));
        let held = grps.iter().filter(|grp| out(grp) || in_hand(grp).is_some()).count();
        let share = held as f64 / grps.len() as f64;
        for grp in grps.iter().filter(|grp| !out(grp)) {
            let Some(c) = in_hand(grp) else { continue };
            match keep.iter_mut().find(|x| x.0 == c) {
                Some(x) => x.1 = x.1.max(share),
                None => keep.push((c, share)),
            }
        }
    }
    keep
}

/// --- c1-t6-lines: can tutor `t` in p's hand take one of the `cards` (in p's library) by its own rule? Some(true/false)
/// for a tutor the planner models (`ai::planner::tutor_rule` / `xtutor_rule`), None for a card it doesn't model as one.
pub fn tutor_finds(g: &Game, p: PlayerId, t: CardId, cards: &[CardId]) -> Option<bool> {
    use crate::ai::planner::{tutor_targets, xtutor_rule};
    if let Some((_, legal)) = tutor_targets(g, p, t) {
        return Some(cards.iter().any(|c| legal.contains(c)));
    }
    xtutor_rule(g, t).map(|ok| cards.iter().any(|&c| ok(c)))
}

/// --- thrasios-tutor-measure: is card `t` in p's hand a tutor that can take one of `piece` (the speed measure's
/// `one_tutor_away` and `useful_tutors`)? A tutor the planner models: by its own rule (`tutor_finds`). Otherwise a
/// card tagged as a tutor (`tut`, or an `xtutor` spell with no rule, like Reshape) counts as one. A permanent tagged
/// `xtutor` with no rule searches nothing (Walking Ballista, Genesis Hydra): before this, Ballista made every hand
/// with one piece of a line "one tutor away".
pub fn tutor_for_piece(g: &Game, p: PlayerId, t: CardId, piece: &[CardId]) -> bool {
    let d = g.db.get(t);
    if d.land {
        return false;
    }
    match tutor_finds(g, p, t, piece) {
        Some(finds) => finds,
        None => d.tags.has(Tag::Tut) || (d.tags.has(Tag::Xtutor) && !d.perm),
    }
}

/// --- c1-t6-lines: tutors in p's hand that can find the one missing piece of a line of its deck that is one piece
/// away (the tutors the speed report lists when the deck passes; a tutor that can't take a missing piece is not held
/// back, it has nothing to find). A card tagged as a tutor that the planner doesn't model counts as one
/// (`tutor_for_piece`).
pub fn useful_tutors(g: &Game, p: PlayerId) -> Vec<CardId> {
    let pl = g.player(p);
    let mut out: Vec<CardId> = vec![];
    for i in lines_of(g, p).iter().copied() {
        let miss: Vec<&[&str]> = real_groups(all()[i]).iter().copied().filter(|grp| !group_held(g, p, grp)).collect();
        if miss.len() != 1 {
            continue;
        }
        let piece: Vec<CardId> = pl.library.iter().copied().filter(|&c| miss[0].contains(&name_of(g, c))).collect();
        if piece.is_empty() {
            continue;
        }
        for &t in &pl.hand {
            if !out.contains(&t) && tutor_for_piece(g, p, t, &piece) {
                out.push(t);
            }
        }
    }
    out
}

/// is `cmb` one tutor away for p (see `t6_measure`)?
fn one_tutor_away(g: &Game, p: PlayerId, cmb: &Combo) -> bool {
    let pl = g.player(p);
    let cmd_in_zone: Vec<&str> = pl.cmds_in_zone().map(|c| name_of(g, c)).collect();
    // --- t6 rograkh-thrasios: the real groups (a quiet line's `QUIET` marker is never held, so no quiet line was
    // ever one tutor away), and a land piece on the battlefield is held (lands are not on `perms`: Gaea's Cradle)
    let land_out =
        |grp: &[&str]| pl.lands.iter().any(|&l| g.perm(l).on_bf && grp.contains(&name_of(g, g.perm(l).card())));
    let miss: Vec<&[&str]> = real_groups(cmb)
        .iter()
        .copied()
        .filter(|grp| !has_piece(g, p, grp) && !land_out(grp) && !grp.iter().any(|n| cmd_in_zone.contains(n)))
        .collect();
    if miss.len() != 1 {
        return false;
    }
    let piece: Vec<CardId> = pl.library.iter().copied().filter(|&c| miss[0].contains(&name_of(g, c))).collect();
    if piece.is_empty() {
        return false;
    }
    let pc = piece.iter().map(|&c| cost_of(g, p, c)).min_by_key(Cost::total).unwrap();
    for &t in &pl.hand {
        // --- c1-t6-lines: a tutor that can't legally take the missing piece (Mystical Tutor for the Oracle, Green Sun's
        // Zenith for Basalt Monolith) is no tutor for this line; nor is a card that searches nothing (`tutor_for_piece`)
        if !tutor_for_piece(g, p, t, &piece) {
            continue;
        }
        let tc = cost_of(g, p, t);
        let (gn, pips) =
            (tc.generic() + pc.generic() + cmb.mana.0, format!("{}{}{}", tc.pips(), pc.pips(), cmb.mana.1));
        if can_pay(g, p, gn, &pips, false) {
            return true;
        }
    }
    false
}

// --- ai-planner: read-only accessors for the line planner (`ai::planner`)
/// The lines p could go for now, as `combo_options` offers them: a piece held (or a stepped line that is ready), not
/// gone for this turn, ready and affordable (rituals in hand counted), and at Tier 6 cleared by the table and the plan
/// slot (`go_ok`) when `table` is true. Each comes with the cards in p's hand it uses (its pieces and casts).
pub fn plan_lines(g: &Game, p: PlayerId, table: bool) -> Vec<(usize, Vec<CardId>)> {
    let touched = touched_lines(g, p);
    let t6 = crate::impls::t6_plans::is_t6(g, p);
    let mut out = vec![];
    for (i, cmb) in all().iter().enumerate() {
        if !touched[i] && (cmb.steps.is_empty() || !(cmb.ready)(g, p).0) {
            continue;
        }
        if g.player(p).combo_turn == Some((g.player(p).turns, cmb.name)) {
            continue;
        }
        let ((ok, _, casts), takes) = ready_and_takes(g, p, cmb);
        if !ok || !playable(g, p, cmb, &casts) || line_value(g, p, cmb, &casts, takes).is_none() {
            continue;
        }
        if table && t6 && !crate::ai::t6_table::go_ok(g, p, cmb.name) {
            continue;
        }
        out.push((i, line_cards(g, p, cmb, &casts)));
    }
    out
}

/// is a card of this piece group held by p: on the battlefield, in hand, among its lands, or a commander in the
/// command zone (the line's own `ready` decides whether it can be used)
pub fn group_held(g: &Game, p: PlayerId, grp: &[&str]) -> bool {
    has_piece(g, p, grp) || g.player(p).cmds_in_zone().any(|c| grp.contains(&name_of(g, c)))
}

/// is a card of this piece group on p's battlefield (a permanent, or a land)
pub fn group_out(g: &Game, p: PlayerId, grp: &[&str]) -> bool {
    grp.iter().any(|n| on_bf(g, p, n).is_some())
        || g.player(p).lands.iter().any(|&l| g.perm(l).on_bf && grp.contains(&name_of(g, g.perm(l).card())))
}

/// the mana cards a tutor should fetch for a line complete but for its mana (`mana_for_lines`)
pub fn plan_mana_targets(g: &Game, p: PlayerId) -> Vec<CardId> {
    mana_for_lines(g, p)
}

/// --- engine-followups (2026-11-06): how close q is to one of its catalogued combos from what the table can see: the
/// largest share of a combo's piece groups that are on q's battlefield or are q's commander ready to cast
/// (`public_piece`). q's hand is not read. Any deck (`deck_combos`), not only Tier 6's lines.
pub fn public_progress(g: &Game, q: PlayerId) -> f64 {
    let mut best = 0.0f64;
    for i in deck_combos(g, q) {
        let grps = real_groups(all()[i]);
        if grps.is_empty() {
            continue;
        }
        let on = grps.iter().filter(|grp| public_piece(g, q, grp)).count();
        best = best.max(on as f64 / grps.len() as f64);
    }
    best
}

/// public combo progress at which an opponent counts as near a combo for the counter and hold rules (half the pieces)
pub const PUBLIC_NEAR: f64 = 0.5;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{hand, lands, perm, table_with};

    /// P0's loop stands on `keys`; P1 holds Wear // Tear with `mana` open. The response is fused, or the half that hits
    /// the piece, at that way's cost (CR 702.102). Returns which of the keys are left and how many lands P1 tapped
    fn answered(keys: &[&str], mana: &[&str]) -> (Vec<bool>, usize) {
        let (p, q) = (PlayerId(0), PlayerId(1));
        for seed in 1..20 {
            let mut g = table_with(&["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange"], seed, 40);
            for x in &mut g.players {
                x.hand.clear();
            }
            g.active = Some(p);
            g.step = TurnStep::Main1;
            let ks: Vec<PermId> = keys.iter().map(|n| perm(&mut g, p, n)).collect();
            let ls: Vec<PermId> = mana.iter().flat_map(|n| lands(&mut g, q, n, 1, false)).collect();
            hand(&mut g, q, &["Wear // Tear"]);
            if interrupted(&mut g, p, &ks).unwrap() {
                let tapped = ls.iter().filter(|&&l| g.perm(l).tapped).count();
                return (ks.iter().map(|&k| g.perm(k).on_bf).collect(), tapped);
            }
        }
        panic!("never answered: {keys:?} {mana:?}");
    }

    #[test]
    fn a_combo_response_with_wear_tear_can_be_fused() {
        let open = ["Mountain", "Mountain", "Plains"];
        assert_eq!(answered(&["Sol Ring", "Rhystic Study"], &open), (vec![false, false], 3));
    }

    /// Tear alone costs {W}, not Wear's {1}{R}
    #[test]
    fn a_combo_response_with_tear_pays_tears_cost() {
        assert_eq!(answered(&["Sylvan Library"], &["Plains"]), (vec![false], 1));
        assert_eq!(answered(&["Sylvan Library"], &["Mountain", "Mountain", "Plains"]), (vec![false], 1));
    }
}
