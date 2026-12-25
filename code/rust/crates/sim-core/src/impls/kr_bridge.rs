//! Planar Bridge, for JD's Karn, Legacy Reforged deck (2026-12-05).
//!
//! **Planar Bridge** ({6} legendary artifact; "{8}, {T}: Search your library for a permanent card, put it onto the
//! battlefield, then shuffle."):
//! - *The cost*: {8} (Forensic Gadgeteer's and Power Artifact's reductions apply, `act_cost`) and {T}. Karn, Legacy
//!   Reforged's upkeep mana pays it: it can't be spent on nonartifact spells, but every ability cost is open to it
//!   (`mana::restr_ok`), for the AI and for a person's pool alike. The Bridge is not a creature, so it has no summoning
//!   sickness, unless something animates it: then `combat::tap_sick` applies (CR 302.6) and it can't pay {T} the turn it
//!   came under its controller's control, for the AI and for a person.
//! - *The fetch*: any permanent card (a land, planeswalker, creature, artifact or enchantment; not an instant or a
//!   sorcery) goes onto the battlefield, then the library is shuffled. It is **not cast**: the card enters through
//!   `zones::enter` with `was_cast: false` (a land through `t12_windgrace::land_onto_bf`), so no cast trigger, counterspell,
//!   commander tax or "cast from hand" rider sees it (Kozilek draws nothing, Emrakul untaps no lands, Ulamog's exile
//!   trigger does not happen), while its enters effects, as-enters replacements and the legend rule do run. A creature
//!   comes in summoning sick.
//! - *The AI* (`bridge_options`): it activates when the {8} is payable and the best card in the library is worth it
//!   (`MIN_VALUE`), at any of its windows, in its own turn or at the end step before it (a creature put in then can attack
//!   at once). `fetch_value` is the whole policy, a value out of 100 for each card (0 = never):
//!   1. the missing half of Dark Depths + Thespian's Stage when the other half is on the battlefield (100), or in hand (60);
//!      Dark Depths with no Thespian's Stage on the battlefield or in hand is never fetched (0), nor is a Stage with no Depths;
//!   2. Blightsteel Colossus (an opponent alive): 95 when Lightning Greaves is on the battlefield or Swiftfoot Boots is
//!      and {1} is left over for the equip, 85 at the end step before p's turn (it attacks first thing), else 40;
//!   3. Platinum Angel while the table threatens to win (the incoming damage is half of p's life or more, or an opponent
//!      is a catalogued combo away: `Situation::danger` and `combo_near`): 90, else 25;
//!   4. Darksteel Forge when an opponent's board or graveyard holds a destroy sweeper and p has four or more artifacts:
//!      80, else 6 (it never pays for itself alone);
//!   5. Mycosynth Lattice or Karn, the Great Creator for the lock when the other half is on the battlefield: 75
//!      (Lattice with no Karn out is 0; Karn alone is an ordinary planeswalker);
//!   6. the finishers: Emrakul, the Exigent Doom 56 and Kozilek, Butcher of Truth 54, 15 more when the creature could
//!      attack at once (as for Blightsteel), then Wurmcoil Engine 40; Ulamog, the Defiler 58 only while a card of mana value
//!      six or more is in exile (the counters and annihilator X it gets are its mana value), else 0;
//!   never The One Ring (its protection is only for a cast) or Walking Ballista (X is 0), nor a legendary card that
//!   would leave a twin to the legend rule; any other permanent but a land by `generic_value` (capped under the named
//!   cards, 35); any other land is not fetched by the AI.
//! - *A person* (`human/karn.rs` `planar_bridge`): the {8} from the pool, the permanent card from the whole library
//!   (`choices::search`, "find nothing" allowed), put in by `put_onto_battlefield`.

use crate::cards::CardDb;
use crate::engine::life::check_state;
use crate::engine::mana::{can_pay, total_mana};
use crate::engine::stack::ability_run;
use crate::engine::tutors::card_worth;
use crate::engine::zones::{Enter, enter, max_by, searchable};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;
use crate::tag::Tag;

pub const BRIDGE: &str = "Planar Bridge";
/// the printed activation cost
pub const COST: u32 = 8;
/// the least value (out of 100) the AI fetches for: below it the {8} is better spent or held
pub const MIN_VALUE: f64 = 30.0;

const DEPTHS: &str = "Dark Depths";
const STAGE: &str = "Thespian's Stage";
const BLIGHTSTEEL: &str = "Blightsteel Colossus";
const ANGEL: &str = "Platinum Angel";
const FORGE: &str = "Darksteel Forge";
const LATTICE: &str = "Mycosynth Lattice";
const KARN_GC: &str = "Karn, the Great Creator";
const EMRAKUL: &str = "Emrakul, the Exigent Doom";
const KOZILEK: &str = "Kozilek, Butcher of Truth";
const WURMCOIL: &str = "Wurmcoil Engine";
const ULAMOG: &str = "Ulamog, the Defiler";
/// never fetched by the AI
const NEVER: [&str; 2] = ["The One Ring", "Walking Ballista"];
/// the `wipe=` kinds that destroy (or deal damage): Darksteel Forge's indestructible saves an artifact from them
const DESTROY_WIPES: [&str; 5] = ["destroy", "austere", "austere2", "vandal", "dmg13"];

fn live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased
}

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

/// p controls a permanent (or land) of this name
fn on_bf(g: &Game, p: PlayerId, name: &str) -> bool {
    let pl = g.player(p);
    pl.perms.iter().chain(pl.lands.iter()).any(|&m| live(g, m) && crate::engine::values::card_name(g, m) == Some(name))
}

fn in_hand(g: &Game, p: PlayerId, name: &str) -> bool {
    crate::engine::values::hand_proper(g, p).iter().any(|&c| cname(g, c) == name)
}

/// the activation cost p pays for the Bridge `src`
pub fn cost(g: &Game, p: PlayerId, src: PermId) -> u32 {
    crate::impls::t45_urza_yawgmoth::act_cost(g, p, src, COST, 0)
}

/// is the Bridge p's, on the battlefield, untapped, not summoning-sick (only an animated one can be), with its abilities on
fn ready(g: &Game, p: PlayerId, src: PermId) -> bool {
    live(g, src)
        && g.perm(src).owner == p
        && !g.perm(src).tapped
        && !crate::engine::combat::tap_sick(g, src)
        && !g.perm(src).neutered
        && !crate::cardcode::ability_locked(g, src, p)
}

/// a permanent card: not an instant or a sorcery
pub fn is_permanent_card(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    !d.instant && !d.sorcery
}

// ------------------------------------------------------------------ the fetch
/// card `c` (already out of the library) goes onto p's battlefield, not cast: a land with its enter effect and landfall, any
/// other permanent through `zones::enter` (`was_cast` stays false), then the state check (the legend rule)
pub fn put_onto_battlefield(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<PermId>> {
    crate::glog!(g, "    {} puts {} onto the battlefield (Planar Bridge)", g.player(p).name, cname(g, c));
    if g.db.get(c).land {
        // the land's own "enters tapped" rule applies (it is put in, not played, and not tapped by the Bridge)
        let tapped = crate::engine::turn::land_enters_tapped(g, p, c);
        crate::impls::t12_windgrace::land_onto_bf(g, p, c, tapped)?;
        check_state(g)?;
        return Ok(g.player(p).lands.last().copied());
    }
    let m = enter(g, p, c, Enter::default())?;
    check_state(g)?;
    Ok(Some(m))
}

/// take card `c` out of p's library, if it is there
fn take_from_library(g: &mut Game, p: PlayerId, c: CardId) -> bool {
    let lib = &mut g.player_mut(p).library;
    match lib.iter().position(|&x| x == c) {
        Some(i) => {
            lib.remove(i);
            true
        }
        None => false,
    }
}

// ------------------------------------------------------------------ what the AI wants
/// the facts the AI's choice reads, taken once
#[derive(Debug, Clone, Copy)]
pub struct Ctx {
    /// the end step before p's turn: a creature put in now can attack in p's turn
    pub eot: bool,
    /// a creature put in would attack at once: Lightning Greaves out, or Swiftfoot Boots out with {1} left to equip it
    pub haste: bool,
    /// the table threatens to win: the damage that could come at p is half its life or more, or a combo is near
    pub danger: bool,
    /// an opponent's board or graveyard holds a destroy sweeper
    pub wipe: bool,
    /// the greatest mana value among the cards in exile (every player's)
    pub exile_mv: u32,
    /// p's artifacts (permanents)
    pub arts: usize,
    /// an opponent is alive
    pub opps: bool,
}

/// the context of p's choice; `spare` is the mana left after the {8} is paid
pub fn context(g: &Game, p: PlayerId, eot: bool, spare: u32) -> Ctx {
    let haste = on_bf(g, p, "Lightning Greaves") || (on_bf(g, p, "Swiftfoot Boots") && spare >= 1);
    let s = crate::ai::brain::Situation::new(g, p);
    let wipe = g.opps(p).any(|q| {
        let pl = g.player(q);
        let kind = |c: CardId| g.db.get(c).tags.str(Tag::Wipe).is_some_and(|k| DESTROY_WIPES.contains(&k));
        pl.gy.iter().copied().any(kind)
            || pl.perms.iter().filter(|&&m| live(g, m)).filter_map(|&m| g.perm(m).cd).any(kind)
    });
    let exile_mv = g.players.iter().flat_map(|q| q.exile.iter().copied()).map(|c| g.db.get(c).cmc).max().unwrap_or(0);
    // the deck's own artifact count (Karn's upkeep mana uses it): artifact permanents, artifact tokens (Treasure, Clue,
    // Food, Blood) and artifact lands. A size proxy for Darksteel Forge, not what a destroy sweeper would really spare.
    let arts = crate::impls::karn::artifacts(g, p) as usize;
    Ctx { eot, haste, danger: s.danger >= 0.5 || s.combo_near, wipe, exile_mv, arts, opps: g.opps(p).next().is_some() }
}

/// a permanent card the list above does not name: its worth, its enters value and half its power, capped under the named
/// cards
fn generic_value(g: &Game, p: PlayerId, c: CardId) -> f64 {
    let d = g.db.get(c);
    (12.0 + card_worth(g, p, c, false) / 10.0 + crate::dsl::etb_value(g, c) as f64 + d.pow as f64 / 2.0).min(35.0)
}

/// how much p's AI wants card `c` from the Bridge, out of 100 (0: never); see the module's list
pub fn fetch_value(g: &Game, p: PlayerId, c: CardId, x: &Ctx) -> f64 {
    let d = g.db.get(c);
    let name = &*d.name;
    if !is_permanent_card(g, c) || NEVER.contains(&name) {
        return 0.0;
    }
    // a legendary card whose twin p already controls would only leave one of them to the legend rule
    if d.tag(Tag::Leg) && on_bf(g, p, name) {
        return 0.0;
    }
    let fast = |base: f64| if x.haste || x.eot { base + 15.0 } else { base };
    match name {
        DEPTHS => {
            if on_bf(g, p, STAGE) {
                100.0
            } else if in_hand(g, p, STAGE) {
                60.0
            } else {
                0.0
            }
        }
        STAGE => {
            if on_bf(g, p, DEPTHS) {
                100.0
            } else if in_hand(g, p, DEPTHS) {
                60.0
            } else {
                0.0
            }
        }
        BLIGHTSTEEL if !x.opps => 0.0,
        BLIGHTSTEEL => {
            if x.haste {
                95.0
            } else if x.eot {
                85.0
            } else {
                40.0
            }
        }
        ANGEL => {
            if x.danger {
                90.0
            } else {
                25.0
            }
        }
        FORGE => {
            if x.wipe && x.arts >= 4 {
                80.0
            } else {
                6.0
            }
        }
        LATTICE => {
            if on_bf(g, p, KARN_GC) {
                75.0
            } else {
                0.0
            }
        }
        KARN_GC if on_bf(g, p, LATTICE) => 75.0,
        EMRAKUL => fast(56.0),
        KOZILEK => fast(54.0),
        WURMCOIL => 40.0,
        ULAMOG => {
            if x.exile_mv >= 6 {
                fast(58.0)
            } else {
                0.0
            }
        }
        _ if d.land => 0.0,
        _ => generic_value(g, p, c),
    }
}

/// the card p's AI fetches now and its value: the best of the searchable cards with a value above 0 (the library's order
/// breaks a tie)
pub fn best_fetch(g: &Game, p: PlayerId, x: &Ctx) -> Option<(CardId, f64)> {
    let cands: Vec<(CardId, f64)> =
        searchable(g, p).into_iter().map(|c| (c, fetch_value(g, p, c, x))).filter(|&(_, v)| v > 0.0).collect();
    max_by(&cands, |c| c.1)
}

/// `best_fetch` for a Bridge about to be paid for: the mana left after its cost counts for Swiftfoot Boots
fn pick_now(g: &Game, p: PlayerId, src: PermId, eot: bool) -> Option<(CardId, f64)> {
    let spare = total_mana(g, p, false).saturating_sub(cost(g, p, src));
    best_fetch(g, p, &context(g, p, eot, spare))
}

/// the AI's windows: its own main phases, and the end-of-turn window (`post` None) before its turn
fn eot_window(g: &Game, p: PlayerId, post: Option<bool>) -> bool {
    post.is_none() && g.active != Some(p)
}

fn bridge_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if crate::human::is_human(g, p)
        || !ready(g, p, src)
        || g.player(p).library.is_empty()
        || !crate::engine::mana::can_pay_tapping(g, p, &[src], cost(g, p, src), "")
    {
        return Ok(vec![]);
    }
    let Some((c, v)) = pick_now(g, p, src, eot_window(g, p, post)) else { return Ok(vec![]) };
    if v < MIN_VALUE {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: (2.0 + v / 10.0).min(12.0),
        label: format!("{BRIDGE}: {}", cname(g, c)),
        act: Some(Action::Ability { src, f: bridge_go, arg: c.0 as i64 }),
    }])
}

/// the AI's activation: everything is checked again, {8} is paid (Karn's mana included), the Bridge taps, and the search
/// resolves as an ability (the table may answer it): the chosen card if it is still in the library, else the best one
pub fn bridge_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let cost = cost(g, p, src);
    if !ready(g, p, src) || !can_pay(g, p, cost, "", false) {
        return Ok(false);
    }
    // a stale action (the library changed since the option was built) must still be worth the {8}
    let eot = g.active != Some(p);
    if !pick_now(g, p, src, eot).is_some_and(|(_, v)| v >= MIN_VALUE) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], cost, "")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true; // the {T} cost
    ability_run(g, p, Some(src), None, "search for a permanent card", Some(7.0), None, |g| {
        let chosen = CardId(arg as u16);
        let perms: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| g.db.get(c).perm).collect();
        if crate::engine::zones::agent_search(g, p, &perms, 1, "search for a permanent card", false)? {
            return Ok(());
        }
        let pick = if searchable(g, p).contains(&chosen) && fetch_value(g, p, chosen, &context(g, p, eot, 0)) > 0.0 {
            Some(chosen)
        } else {
            let spare = total_mana(g, p, false);
            best_fetch(g, p, &context(g, p, eot, spare)).map(|b| b.0)
        };
        // the library is shuffled before the card enters: `ability_run` holds no triggers, so an enters trigger that draws
        // or searches would otherwise run on the unshuffled library (CR 603.3: it waits until the search has finished)
        let got = pick.filter(|&c| take_from_library(g, p, c));
        let got = crate::engine::zones::searched(g, p, got.into_iter().collect()).first().copied();
        if let Some(c) = got {
            put_onto_battlefield(g, p, c)?;
        }
        Ok(())
    })?;
    Ok(true)
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, BRIDGE)?.options = Some(bridge_options);
    Ok(())
}
