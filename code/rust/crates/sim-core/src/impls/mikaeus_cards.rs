//! Cards of the Mikaeus deck that are not part of its combat or recursion engines: Volrath's Stronghold, Dread Presence
//! and Priest of Yawgmoth. Each card's Oracle text is in the doc comment above its code. Every AI number here is a
//! PROVISIONAL named constant: no sim has tuned it (JD 2026-12-11: no sims for the new decks until they are modelled).
//!
//! - **Volrath's Stronghold** (legendary land, `{T}: Add {C}` is the `c=C` tag): "{1}{B}, {T}: Put target creature card
//!   from your graveyard on top of your library." A person activates it from the land's abilities
//!   (`human::abilities::land_abilities`: the creature card is chosen as the ability is activated, and a Rings of
//!   Brighthearth copy may choose a new one); the AI uses it in the end-of-turn window (`stronghold_options`).
//! - **Dread Presence** ({3}{B} 3/3): "Whenever a Swamp you control enters, choose one: You draw a card and you lose 1
//!   life; or this creature deals 2 damage to any target and you gain 2 life." (`dread_land`, on the land-enters event,
//!   written converted: the mode and the target are chosen as the trigger goes on the stack, `impls::push_choice`.)
//! - **Priest of Yawgmoth** ({1}{B} 1/2): "{T}, Sacrifice an artifact: Add an amount of {B} equal to the sacrificed
//!   artifact's mana value." A mana ability with a sacrifice as part of its cost: `engine::mana::units` offers it as
//!   `Source::Priest(priest, artifact)` units (the AI one unit per Priest, a person one per artifact they could
//!   sacrifice), and `engine::mana::spend_unit` taps the Priest and sacrifices the artifact (`priest_sacrifice`).

use crate::cards::CardDb;
use crate::engine::choice::{self, Modes, Slot, Spec, Tgt, TrigChoice};
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::stack::{ability_window_card, target_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{is_artifact_perm, no_sac};
use crate::engine::zones::{die, draw};
use crate::flow::Res;
use crate::hooks::{Action, Call, Event, LandOptionsFn, Opt, Registry, Sacrificed, Src, TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;
use crate::tag::Tag;

pub const STRONGHOLD: &str = "Volrath's Stronghold";
pub const DREAD: &str = "Dread Presence";
pub const PRIEST: &str = "Priest of Yawgmoth";

fn live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased
}

// ================================================================== Volrath's Stronghold
/// the creature cards in p's graveyard: what the Stronghold may target
pub fn stronghold_targets(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect()
}

/// the ability's effect for card `c`: it goes on top of its owner's library if it is still in the graveyard (the target
/// is gone otherwise, and the ability does nothing: CR 608.2b)
pub fn stronghold_put(g: &mut Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player_mut(p);
    let Some(i) = pl.gy.iter().position(|&x| x == c) else { return false };
    pl.gy.remove(i);
    pl.library.push(c); // the top of the library is the end of the list
    crate::glog!(g, "    {} goes on top of {}'s library (Volrath's Stronghold)", g.db.get(c).name, g.player(p).name);
    true
}

/// The AI puts a creature card on top only if it costs at least this much (a cheaper one is not worth a guaranteed draw
/// over a random one), and at most the lands it will have next turn (one more than it has now): it must be castable
/// when drawn. PROVISIONAL.
const STRONGHOLD_MIN_MV: u32 = 3;

/// the creature card the AI wants to draw next: the most expensive one in its graveyard it can cast next turn
/// (`STRONGHOLD_MIN_MV` and up), the better `card_worth` first on a tie
fn stronghold_pick(g: &Game, p: PlayerId) -> Option<CardId> {
    let cap = g.player(p).lands.len() as u32 + 1;
    stronghold_targets(g, p).into_iter().filter(|&c| (STRONGHOLD_MIN_MV..=cap).contains(&g.db.get(c).cmc)).max_by(
        |&a, &b| {
            let key = |c: CardId| (g.db.get(c).cmc, card_worth(g, p, c, false));
            let (ka, kb) = (key(a), key(b));
            ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
        },
    )
}

/// {1}{B}, {T}: the AI's use, in the end-of-turn window with spare mana: the creature card in its graveyard it wants
/// to draw next goes on top. Never under Pithing Needle or Blood Moon (no abilities).
fn stronghold_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some()
        || crate::human::is_human(g, p)
        || !g.player(p).lands.contains(&l)
        || g.perm(l).tapped
        || crate::engine::combat::tap_sick(g, l) // a creature land's {T} (CR 302.6)
        || crate::engine::mana::moon_land(g, l)
        || crate::impls::t6_stax::needle_stops(g, STRONGHOLD)
        || !crate::impls::lands::can_pay_without(g, p, l, 1, "B")
    {
        return Ok(vec![]);
    }
    let Some(c) = stronghold_pick(g, p) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: 1.5,
        label: "Volrath's Stronghold".into(),
        act: Some(Action::Plan { f: stronghold_go, arg: l.0 as i64 | (c.0 as i64) << 32 }),
    }])
}

pub fn stronghold_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId((arg & 0xFFFF_FFFF) as u32);
    let c = CardId((arg >> 32) as u16);
    if !g.player(p).lands.contains(&l)
        || g.perm(l).tapped
        || crate::engine::combat::tap_sick(g, l)
        || !g.player(p).gy.contains(&c)
        || !crate::impls::lands::pay_without(g, p, l, 1, "B")?
    {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} uses Volrath's Stronghold", g.player(p).name);
    let what = format!("{} on top of the library", g.db.get(c).name);
    if ability_window_card(g, p, g.perm(l).card(), &what, None, None)? {
        stronghold_put(g, p, c);
    }
    Ok(true)
}

// ================================================================== Dread Presence
/// the AI draws unless its life is below this (the draw costs 1 life)
const DREAD_MIN_LIFE: i32 = 6;
/// the importance the trigger shows the AI's stack code
const DREAD_IMP: f64 = 4.0;

fn is_swamp(g: &Game, m: PermId) -> bool {
    crate::engine::chars::land_types(g, m).has('B') // Blood Moon, Urborg: layer 4
}

/// The AI's choice (PROVISIONAL): 2 damage when it kills a creature worth taking (`any_target_pick`'s own bar), ends an
/// opponent (2 life or less), or when its own life is below `DREAD_MIN_LIFE` (it gains 2) or its library is empty (a
/// draw would lose the game); otherwise it draws a card and loses 1 life.
fn dread_pick(g: &Game, o: PlayerId, src: PermId) -> Option<TrigChoice> {
    let hit = crate::impls::t2::any_target_pick(g, o, 2, Some(src)).and_then(|c| c.slot(0).next());
    let damage = match hit {
        Some(Tgt::Perm(_)) => true,
        Some(Tgt::Player(q)) => {
            crate::engine::life::damage_kills(g, Some(o), Some(src), q, 2)
                || g.player(o).life < DREAD_MIN_LIFE
                || g.player(o).library.is_empty()
        }
        _ => false,
    };
    match hit {
        Some(t) if damage => Some(TrigChoice::with_modes(0b10).and(0, t)),
        _ => Some(TrigChoice::with_modes(0b01)),
    }
}

/// **Dread Presence**'s trigger: a Swamp that entered under its controller's control after it did (a land that was
/// already there is not counted).
///
/// A land that enters is judged as it enters. `dread_land` runs now, on the land-enters event (`at_once` and
/// `enter_queues`: the dispatcher still blanks it under an opponent's Elesh Norn and adds no copies, `dread_event` adds
/// the doublers' own): it checks what the event is about, a Swamp you control that came after Dread Presence, and queues
/// one `Etb` trigger of this card for each time the ability triggers. That is the whole of the qualification: a
/// triggered ability exists apart from its source (CR 113.7a) and the land was a Swamp as it entered, so Dread Presence
/// leaving, or Urborg leaving, before the trigger goes on the stack changes nothing. (A token copy of a land fires the
/// `Etb` event itself, so it needs no queuing here and is judged as that trigger is handled; `dread_etb` ignores the
/// `Etb` of every other permanent.)
fn dread_land(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if p != o || m.0 <= src.0 || g.perm(m).token || !is_swamp(g, m) {
        return Ok(());
    }
    let copies = 1 + crate::engine::hooks::enter_copies(g, o, Some(m)) as usize;
    let entries = (0..copies)
        .map(|k| Trigger {
            repeat: k > 0,
            ..Trigger::new(o, Some(src), TrigAct::Hook { event: Event::Etb, call: Call::Etb { p, m } })
        })
        .collect();
    crate::engine::stack::queue_triggers(g, entries)
}

/// The queued trigger: it chooses the mode and the target as it goes on the stack (CR 603.3c, 603.3d: the damage mode
/// needs a legal target, and every "any target" has one while an opponent is in the game) and checks the target again as
/// it resolves (CR 608.2b: with it gone the whole mode does nothing, the 2 life included). The 2 damage is Dread
/// Presence's even when it has left the battlefield by then (its last known information).
fn dread_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    // only a land (one of this card's own queued triggers, or a token land copy's `Etb`), under its controller's control
    // and newer than Dread Presence: what cannot change after the event. A token land copy is judged now, as its own
    // `Etb` trigger is handled; the others were judged as they entered (`dread_land`).
    let o = crate::engine::hooks::trigger_controller(g, src);
    if !g.player(p).lands.contains(&m) || p != o || m.0 <= src.0 {
        return Ok(());
    }
    if g.perm(m).token && !is_swamp(g, m) {
        return Ok(());
    }
    let cands = |g: &Game| choice::any_target(g, o, Some(src));
    let legal = |g: &Game, t: Tgt| choice::any_target_legal(g, o, Some(src), t);
    let slots = [Slot::one("Dread Presence: 2 damage to which target?", &cands, &legal).in_mode(1)];
    let modes = Modes {
        labels: &[
            "You draw a card and you lose 1 life",
            "Dread Presence deals 2 damage to any target and you gain 2 life",
        ],
        min: 1,
        max: 1,
        each: "",
    };
    let ai = |g: &Game| dread_pick(g, o, src);
    let Some(ch) = target_window(
        g,
        o,
        Some(src),
        "draw a card and lose 1 life, or 2 damage to any target and gain 2 life",
        Some(DREAD_IMP),
        &Spec::modal(modes, &slots),
        &ai,
    )?
    else {
        return Ok(());
    };
    if ch.mode(1) {
        if ch.slot(0).next().is_none() {
            return Ok(()); // the target is no longer legal: the ability does nothing
        }
        crate::impls::t2::any_target_apply(g, o, &ch, 2, Some(src))?;
        gain(g, o, 2)?;
    } else {
        draw(g, o, 1, false)?;
        lose_life(g, o, 1, Some(o), "other", Some(false))?;
    }
    check_state(g)
}

// ================================================================== Priest of Yawgmoth
/// the AI sacrifices no artifact worth less than this mana value ({B} equal to it; a cheaper one is kept). PROVISIONAL.
const PRIEST_MIN_MV: u32 = 2;
/// artifacts the AI keeps whatever they cost: engines and outlets of the Mikaeus deck. PROVISIONAL.
const PRIEST_KEEP: [&str; 6] =
    ["Skullclamp", "Bolas's Citadel", "Eldrazi Monument", "Jet Medallion", "Nim Deathmantle", "Mana Vault"];

/// the mana value of an artifact permanent (a token, or a copy with no card: 0)
pub fn artifact_mv(g: &Game, a: PermId) -> u32 {
    crate::engine::values::mv_of(g, a)
}

/// What a Priest of Yawgmoth sacrifices: an artifact permanent (an artifact land too), or one of the Treasure, Food, Clue
/// or Blood tokens the engine keeps as a number on the player (each has mana value 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sac {
    Perm(PermId),
    Token(&'static str),
}

const TOKEN_KINDS: [&str; 4] = ["Treasure", "Food", "Clue", "Blood"];

fn token_count(g: &Game, p: PlayerId, kind: &str) -> u32 {
    let pl = g.player(p);
    match kind {
        "Treasure" => pl.treasures,
        "Food" => pl.foods,
        "Clue" => pl.clues,
        _ => pl.bloods,
    }
}

/// the name a person sees for what the Priest would sacrifice
pub fn sac_name(g: &Game, s: Sac) -> String {
    match s {
        Sac::Perm(a) => g.perm(a).name.to_string(),
        Sac::Token(k) => k.to_string(),
    }
}

/// The artifacts p's Priest `m` could sacrifice, with the mana each makes. A person may sacrifice any artifact they
/// control (a land that is an artifact, a token, a Treasure, Food, Clue or Blood, or a cost of 0: it makes no mana, and
/// its sacrifice still triggers what it triggers). The AI sacrifices only an artifact it can spare: not a mana source, a
/// sacrifice outlet or a card in `PRIEST_KEEP`, costing at least `PRIEST_MIN_MV`, and not one `taken` already by another
/// of its Priests (an artifact is sacrificed once); its one unit is the cheapest of those (the planner takes a unit
/// whole).
pub fn priest_fodder(g: &Game, p: PlayerId, m: PermId, person: bool, taken: &[Sac]) -> Vec<(Sac, u32)> {
    let mut out: Vec<(Sac, u32)> = vec![];
    let pl = g.player(p);
    let lands: &[PermId] = if person { &pl.lands } else { &[] };
    for &a in pl.perms.iter().chain(lands) {
        if !live(g, a)
            || !is_artifact_perm(g, a)
            || no_sac(g, a)
            || g.sac_reserved == Some(a)
            || out.iter().any(|f| f.0 == Sac::Perm(a))
        {
            continue;
        }
        let mv = artifact_mv(g, a);
        if !person {
            let Some(c) = g.perm(a).cd else { continue };
            let d = g.db.get(c);
            if a == m
                || taken.contains(&Sac::Perm(a))
                || g.perm(a).is_cmd
                || mv < PRIEST_MIN_MV
                || d.tag(Tag::Rock)
                || d.tag(Tag::Chromemox)
                || d.tag(Tag::Dork)
                || crate::impls::common::is_sac_outlet(&d.name)
                || PRIEST_KEEP.contains(&&*d.name)
            {
                continue;
            }
        }
        out.push((Sac::Perm(a), mv));
    }
    if person {
        for k in TOKEN_KINDS {
            if token_count(g, p, k) > 0 {
                out.push((Sac::Token(k), 0));
            }
        }
    } else {
        out.sort_by_key(|&(_, mv)| mv);
        out.truncate(1);
    }
    out
}

pub const DARK_RITES: &str = "Master of Dark Rites";

/// The creatures p's Master of Dark Rites `m` could sacrifice. A person may give up any other creature of theirs; the AI
/// only a creature token of power 1 or less, the weakest, not one `taken` already
pub fn rites_fodder(g: &Game, p: PlayerId, m: PermId, person: bool, taken: &[Sac]) -> Vec<Sac> {
    let pl = g.player(p);
    let mut out: Vec<(Sac, i32)> = vec![];
    for &a in pl.perms.iter().chain(&pl.lands) {
        if a == m
            || !live(g, a)
            || !g.is_creature(a)
            || no_sac(g, a)
            || g.sac_reserved == Some(a)
            || out.iter().any(|f| f.0 == Sac::Perm(a))
        {
            continue;
        }
        let power = crate::engine::chars::power(g, a);
        if !person && (!g.perm(a).token || power > 1 || g.perm(a).is_cmd || taken.contains(&Sac::Perm(a))) {
            continue;
        }
        out.push((Sac::Perm(a), power));
    }
    if !person {
        out.sort_by_key(|&(_, power)| power);
        out.truncate(1);
    }
    out.into_iter().map(|f| f.0).collect()
}

/// the sacrifice half of the Priest's (and Master of Dark Rites') cost, once the unit of `m` is paid with: what it
/// sacrificed goes if p still has it (a trigger during the payment may have taken it: the mana was made all the same)
pub fn priest_sacrifice(g: &mut Game, p: PlayerId, m: PermId, s: Sac) -> Res {
    let to = g.perm(m).name;
    match s {
        Sac::Perm(a) => {
            let is_land = g.player(p).lands.contains(&a);
            if !live(g, a) || !(is_land || g.player(p).perms.contains(&a)) {
                return Ok(());
            }
            crate::glog!(g, "    {} sacrifices {} to {to}", g.player(p).name, g.perm(a).name);
            if is_land && !g.is_creature(a) {
                // a land goes to the graveyard as a land: its sacrifice and its leaving are both events
                let cd = g.perm(a).real_card();
                let went = crate::engine::turn::remove_land(g, p, a, Some(crate::engine::zones::Zone::Gy));
                if !g.hooks.is_empty() {
                    let what = Call::Sacrifice { p, what: Sacrificed::Card(cd) };
                    crate::engine::hooks::fire_trigger_for_land(g, a, Event::Sacrifice, what)?;
                    if went {
                        let gone = Call::Cards { p, cards: vec![cd] };
                        crate::engine::hooks::fire_trigger_for_land(g, a, Event::LandGy, gone)?;
                    }
                }
            } else {
                die(g, a, "sac")?;
            }
        }
        Sac::Token(k) => {
            if token_count(g, p, k) == 0 {
                return Ok(());
            }
            crate::glog!(g, "    {} sacrifices a {k} token to {to}", g.player(p).name);
            let pl = g.player_mut(p);
            match k {
                "Treasure" => pl.sac_treasure(),
                "Food" => pl.foods -= 1,
                "Clue" => pl.clues -= 1,
                _ => pl.bloods -= 1,
            }
            if !g.hooks.is_empty() {
                let what = Call::Sacrifice { p, what: Sacrificed::Token(k) };
                crate::engine::hooks::fire_trigger(g, Event::Sacrifice, what)?;
            }
        }
    }
    Ok(())
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let opts: LandOptionsFn = stronghold_options;
    r.card(db, STRONGHOLD)?.land_options = Some(opts);
    let dread = r.card(db, DREAD)?;
    dread.land_enters = Some(dread_land);
    dread.etb = Some(dread_etb);
    // `dread_land` runs as the land enters and queues the real triggers, which are `dread_etb`
    *dread = dread.at_once(Event::LandEnters).enter_queues(Event::LandEnters);
    Ok(())
}
