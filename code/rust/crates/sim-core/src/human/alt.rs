//! "Play it another way" for a person: the alternative costs and the graveyard and land abilities that card code keeps
//! in the `hand_options`, `gy_options` and `land_options` hooks, which only the AI's `brain` read. The person gets the
//! hook's own options as extra ways to use the card, labelled with the hook's label. Each runs the AI's play
//! (`ai::act::perform`), so what it asks of the person is whatever that play asks (the AI's choices inside it), except
//! for the cards with their own person path in `cards.rs` / `abilities.rs`.
//!
//! The AI's affordability test (`can_pay`) already reads the person's mana pool, so the options appear once the person
//! has tapped the mana. Nothing here runs for an AI seat.

use super::{choices, legal};
use crate::flow::Res;
use crate::hooks::{Action, CardOptionsFn, CardUse, Opt, PlanFn};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

pub type Why = Option<String>;

/// is this option just the plain cast of card c (which the person already has)?
fn plain_cast(o: &Opt, c: CardId) -> bool {
    matches!(o.act, Some(Action::Cast { card, .. }) if card == c)
}

/// a label that starts with the card's name
fn named(g: &Game, c: CardId, label: &str) -> String {
    let n = &*g.db.get(c).name;
    let short = n.split(" // ").next().unwrap_or(n);
    if label.contains(short) { label.to_string() } else { format!("{short}: {label}") }
}

fn timing_ok(g: &Game, p: PlayerId, c: CardId) -> bool {
    legal::instant_speed(g, p, c) || legal::sorcery_timing(g, p).is_none()
}

/// what an option does with its card without casting it (None: it casts the card)
pub fn use_of(o: &Opt) -> Option<CardUse> {
    match o.act {
        Some(Action::Use { how, .. }) => Some(how),
        _ => None,
    }
}

/// may p take option `o` of card c (in `zone`) now: the timing and the locks of what it does
fn open_use(g: &Game, p: PlayerId, c: CardId, zone: &str, o: &Opt) -> bool {
    let how = use_of(o);
    let sorcery = || legal::sorcery_timing(g, p).is_none();
    let timing = match how {
        None | Some(CardUse::Suspend) => timing_ok(g, p, c), // at the card's own casting speed
        Some(CardUse::Ability) => true,
        Some(CardUse::Foretell) => g.active == Some(p),
        Some(CardUse::SorceryAbility | CardUse::Plot | CardUse::Land) => sorcery(),
    };
    // (the engine's cast functions ask too, but only after the payment)
    timing && crate::engine::cast::use_allowed(g, p, c, zone, how)
}

/// What a card's hook offers. A hook also judges when the AI would take a play (after combat, at the end of a turn): a
/// person is offered the uses of the card whenever the rules let them (`open_use`), so a use the hook only offers
/// at another time is taken too. (A cast is offered as the hook offers it now.)
fn in_any_phase(g: &mut Game, f: CardOptionsFn, c: CardId, p: PlayerId) -> Res<Vec<Opt>> {
    let mut out = f(g, c, p, Some(false))?;
    for post in [Some(true), None] {
        let seen: Vec<CardUse> = out.iter().filter_map(use_of).collect();
        out.extend(f(g, c, p, post)?.into_iter().filter(|o| use_of(o).is_some_and(|how| !seen.contains(&how))));
    }
    Ok(out)
}

/// Why p can't activate an ability of card c (`how` is what the option does with the card). Every hand-activation entry
/// point asks this before a cost is paid; a cast, a special action and a land drop are never stopped by it.
pub(crate) fn hand_activation_problem(g: &Game, p: PlayerId, c: CardId, how: Option<CardUse>) -> Option<String> {
    if !how.is_some_and(CardUse::activated) {
        return None;
    }
    if crate::impls::t6_stax::needle_stops(g, &g.db.get(c).name) {
        return Some(format!(
            "Pithing Needle or Phyrexian Revoker names {}: its activated abilities can't be activated.",
            g.db.get(c).name
        ));
    }
    (crate::engine::cast::abilities_locked(g, p) || crate::engine::cast::split_second_up(g))
        .then(|| format!("{}'s activated abilities can't be activated.", g.db.get(c).name))
}

/// The hook options for a card in p's hand, as (label, option).
pub fn hand_alts(g: &mut Game, p: PlayerId, c: CardId) -> Res<Vec<(String, Opt)>> {
    let Some(f) = g.registry.get(c).and_then(|i| i.hand_options) else { return Ok(vec![]) };
    // (a card whose two halves or modes a person is asked about as they cast it: the hook is only the AI's plan)
    if crate::impls::vivi_cards::ai_own_options(g, c) {
        return Ok(vec![]);
    }
    let mut offered = in_any_phase(g, f, c, p)?;
    if super::specs::spec(&g.db.get(c).name).is_some() {
        // its own cast asks the person (specs.rs): the hook's casts are only the AI's plan for that cast; a use of the
        // card that isn't a cast (Razorgrass Field as a land, Dizzy Spell's transmute) is offered
        offered.retain(|o| use_of(o).is_some());
    }
    let mut out: Vec<(String, Opt)> = offered
        .into_iter()
        .filter(|o| o.act.is_some() && !plain_cast(o, c) && open_use(g, p, c, "hand", o))
        .map(|o| (named(g, c, &o.label), o))
        .collect();
    if out.is_empty() {
        out.extend(forced_hand(&g.db.get(c).name, c).filter(|(_, o)| open_use(g, p, c, "hand", o)));
    }
    Ok(out)
}

/// The hook options for a card in p's graveyard. `normal`: the person can already cast it the usual way (so its
/// plain cast is left out).
pub fn gy_alts(g: &mut Game, p: PlayerId, c: CardId) -> Res<Vec<(String, Opt)>> {
    let Some(f) = g.registry.get(c).and_then(|i| i.gy_options) else { return Ok(vec![]) };
    // (an ability is not cast: "can't cast" does not stop it, and most of these may be used at any time: `open_use`)
    let offered = in_any_phase(g, f, c, p)?;
    let mut out: Vec<(String, Opt)> = offered
        .into_iter()
        .filter(|o| o.act.is_some() && !plain_cast(o, c) && open_use(g, p, c, "gy", o))
        .map(|o| (named(g, c, &o.label), o))
        .collect();
    if out.is_empty() {
        out.extend(forced_gy(&g.db.get(c).name, c).filter(|(_, o)| open_use(g, p, c, "gy", o)));
    }
    Ok(out)
}

/// The hook options of land l.
pub fn land_alts(g: &mut Game, p: PlayerId, l: PermId) -> Res<Vec<(String, Opt)>> {
    if super::karn::owns_land(g, l) {
        return Ok(vec![]); // the Karn deck's lands list every ability themselves (karn.rs)
    }
    if crate::engine::mana::moon_land(g, l) || g.perm(l).tapped {
        return Ok(vec![]);
    }
    let Some(f) = g.registry.get(g.perm(l).card()).and_then(|i| i.land_options) else { return Ok(vec![]) };
    let mut out: Vec<(String, Opt)> =
        f(g, l, p, Some(false))?.into_iter().filter(|o| o.act.is_some()).map(|o| (o.label.clone(), o)).collect();
    if out.is_empty() {
        out.extend(forced_land(g, l));
    }
    Ok(out)
}

/// Does the card have a hook the person's menus should look at? (a cheap test for the page)
pub fn hand_hook(g: &Game, c: CardId) -> bool {
    // (`hand_alts` sorts out a card that specs.rs casts)
    !crate::impls::vivi_cards::ai_own_options(g, c) && g.registry.get(c).is_some_and(|i| i.hand_options.is_some())
}
pub fn gy_hook(g: &Game, c: CardId) -> bool {
    g.registry.get(c).is_some_and(|i| i.gy_options.is_some())
}
pub fn land_hook(g: &Game, l: PermId) -> bool {
    g.registry.get(g.perm(l).card()).is_some_and(|i| i.land_options.is_some())
}

/// Run one hook option for the person. Ok(None) when it was done (or the person backed out); else why not.
pub fn run(g: &mut Game, p: PlayerId, c: CardId, o: &Opt) -> Res<Why> {
    if let Some(why) = hand_activation_problem(g, p, c, use_of(o)) {
        return Ok(Some(why));
    }
    let Some(a) = &o.act else { return Ok(None) };
    let did = crate::ai::act::perform(g, p, a)?;
    crate::engine::life::check_state(g)?;
    if !did {
        let n = &*g.db.get(c).name;
        return Ok(Some(format!("Couldn't do that with {n}: check the mana in your pool and what it needs.")));
    }
    Ok(None)
}

/// The person picks one of `ways` (label, option) and it is run; a single way is run at once.
pub fn pick_and_run(g: &mut Game, p: PlayerId, c: CardId, ways: Vec<(String, Opt)>) -> Res<Why> {
    let k = if ways.len() > 1 {
        let labels: Vec<String> = ways.iter().map(|w| w.0.clone()).collect();
        let n = g.db.get(c).name.to_string();
        let Some(k) = choices::choose(g, p, "choose", &format!("{n}: which?"), &labels, Some("cancel"), None)? else {
            return Ok(None);
        };
        k
    } else {
        0
    };
    run(g, p, c, &ways[k].1)
}

// ------------------------------------------------------------------ plays the AI's hooks hold back
/// Some hooks only offer a play when the AI's own judgement likes it (a target worth it, life to spare ...). The
/// person decides for themselves, so for these cards the play's own code (`*_go`, which checks that it can be paid and
/// done) is offered whenever the hook offers nothing.
fn forced(label: &str, f: PlanFn, arg: i64) -> (String, Opt) {
    (label.to_string(), Opt { utility: 0.0, label: label.to_string(), act: Some(Action::Plan { f, arg }) })
}

/// `forced` for an activated ability that may be used at any time
fn ability(label: &str, f: PlanFn, arg: i64) -> (String, Opt) {
    (label.to_string(), Opt::uses(0.0, label.to_string(), CardUse::Ability, f, arg))
}

fn forced_hand(name: &str, c: CardId) -> Option<(String, Opt)> {
    use crate::impls::{bulk_white, kefka, sheoldred};
    let n = c.0 as i64;
    Some(match name {
        "Exalted Angel" | "Forum Familiar" | "Unyielding Gatekeeper" | "Exit Specialist" => {
            forced("cast it face down for {3} (morph / disguise)", bulk_white::cast_down, n)
        }
        "Susurian Voidborn" => {
            forced("warp {B}: cast it for {B}; exiled at the end of the turn", kefka::voidborn_warp, n)
        }
        "Haliya, Guided by Light" => forced(
            "warp {W}: cast it for {W}; exiled at the end of the turn",
            crate::impls::t45_heliod_zur::haliya_warp,
            n,
        ),
        "Perigee Beckoner" => {
            forced("warp {1}{B}: cast it for {1}{B}; exiled at the end of the turn", sheoldred::warp_go, n)
        }
        _ => return None,
    })
}

fn forced_gy(name: &str, c: CardId) -> Option<(String, Opt)> {
    use crate::impls::{kefka, t3};
    let n = c.0 as i64;
    Some(match name {
        "Demonic Embrace" => {
            forced("cast it from your graveyard (pay 3 life, discard a card)", super::cards::embrace_person, n)
        }
        "Scarlet Spider, Kaine" => {
            forced("mayhem {B}: cast it from your graveyard (discarded this turn)", kefka::mayhem_go, n)
        }
        "Reassembling Skeleton" => ability("{1}{B}: return it to the battlefield tapped", t3::skeleton_go, n),
        "Earthquake Dragon" => ability("Earthquake Dragon: back to hand", crate::impls::t45_miirym::earthquake_go, n),
        "Multani, Yavimaya's Avatar" => ability("Multani (graveyard)", crate::impls::partials::multani_go, n),
        "Crown of Skemfar" => ability("return Crown of Skemfar to hand", crate::impls::t12_lathril::crown_go, n),
        "Otharri, Suns' Glory" => {
            ability("Otharri, Suns' Glory (return from the graveyard)", crate::impls::t12_isshin::otharri_return, n)
        }
        "Postmortem Professor" => ability("Postmortem Professor (return)", kefka::professor_go, n),
        "Archfiend of Sorrows" => {
            let label = "unearth Archfiend of Sorrows";
            let go = crate::impls::partials::archfiend_go;
            (label.to_string(), Opt::uses(0.0, label.to_string(), CardUse::SorceryAbility, go, n))
        }
        _ => return None,
    })
}

fn forced_land(g: &Game, l: PermId) -> Option<(String, Opt)> {
    use crate::impls::{lands, legends, sheoldred, t6_lands};
    let n = l.0 as i64;
    Some(match &*g.db.get(g.perm(l).card()).name {
        "Command Beacon" => forced("{T}, sacrifice: put your commander into your hand", legends::beacon_go, n),
        "Karn's Bastion" => forced("{4}, {T}: proliferate", lands::bastion_go, n),
        "Castle Locthwain" => forced(
            "{1}{B}{B}, {T}: draw a card, then lose life equal to the cards in your hand",
            lands::locthwain_go,
            n,
        ),
        "Geier Reach Sanitarium" => {
            forced("{2}, {T}: each player draws a card, then discards a card", sheoldred::geier_go, n)
        }
        "Mikokoro, Center of the Sea" => forced("{2}, {T}: each player draws a card", sheoldred::mikokoro_go, n),
        "Abstergo Entertainment" => forced(
            "{3}, {T}, exile it: return a historic card from your graveyard to your hand, exile all graveyards",
            t6_lands::abstergo_go,
            n,
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod use_tests {
    // (the two label tests of the merged branch, on the options themselves: what an option does is `CardUse`, not words
    // in its label. Radiant Solar and Gryff's Boon say so in their own hooks: practice_rings_probe)
    use super::{forced_gy, forced_hand, use_of};
    use crate::hooks::CardUse;
    use crate::ids::CardId;

    #[test]
    fn cast_descriptions_are_not_activated_abilities() {
        let hand = ["Exalted Angel", "Susurian Voidborn", "Haliya, Guided by Light", "Perigee Beckoner"];
        for name in hand {
            assert!(use_of(&forced_hand(name, CardId(0)).unwrap().1).is_none(), "{name}");
        }
        for name in ["Demonic Embrace", "Scarlet Spider, Kaine"] {
            assert!(use_of(&forced_gy(name, CardId(0)).unwrap().1).is_none(), "{name}");
        }
    }

    #[test]
    fn nonkeyword_graveyard_activations_are_recognized() {
        for name in [
            "Reassembling Skeleton",
            "Earthquake Dragon",
            "Multani, Yavimaya's Avatar",
            "Crown of Skemfar",
            "Otharri, Suns' Glory",
            "Postmortem Professor",
            "Archfiend of Sorrows",
        ] {
            let how = use_of(&forced_gy(name, CardId(0)).unwrap().1);
            assert!(how.is_some_and(CardUse::activated), "{name}");
        }
    }
}
