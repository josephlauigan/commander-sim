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
use crate::hooks::{Action, Opt, PlanFn};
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

/// Pithing Needle (or Phyrexian Revoker) names card c: the activated abilities of c, in any zone, can't be activated
fn needled(g: &Game, c: CardId) -> bool {
    crate::impls::t6_stax::needle_stops(g, &g.db.get(c).name)
}

/// a hook option that is an activated ability (unearth, cycling ...) and not a way to cast the card
/// an activated ability of the card, not a way to cast it
pub fn activated_label(label: &str) -> bool {
    let l = label.to_lowercase();
    if l.starts_with("cast ") {
        return false;
    }
    // Whole mechanic words: a card name such as Cyclonic Rift is not cycling.
    let mechanic = l.split(|c: char| !c.is_ascii_alphabetic()).any(|w| {
        matches!(
            w,
            "unearth"
                | "encore"
                | "cycling"
                | "cycle"
                | "landcycling"
                | "plainscycling"
                | "islandcycling"
                | "swampcycling"
                | "mountaincycling"
                | "forestcycling"
                | "plainscycle"
                | "channel"
                | "transmute"
        )
    });
    mechanic
        || matches!(
            l.as_str(),
            "put talon gates onto the battlefield"
                | "put it onto the battlefield ({4}, at instant speed)"
                | "radiant solar (discard: venture, gain 3)"
                | "return reassembling skeleton"
                | "{1}{b}: return it to the battlefield tapped"
                | "gryff's boon (graveyard)"
                | "multani (graveyard)"
                | "otharri, suns' glory (return from the graveyard)"
                | "return crown of skemfar to hand"
                | "postmortem professor (return)"
                | "earthquake dragon: back to hand"
        )
        || label == crate::impls::exigent_doom::LABEL
}

/// a card whose cast asks the person (specs.rs) and whose hand hook is only the AI's plan for that cast. Dizzy Spell
/// (transmute) and Razorgrass Ambush (its land face) have another way from the hand besides.
fn own_cast_only(g: &Game, c: CardId) -> bool {
    let name = &g.db.get(c).name;
    crate::impls::vivi_cards::ai_own_options(g, c)
        || super::specs::spec(name).is_some()
            && !matches!(&**name, "Dizzy Spell" | "Razorgrass Ambush // Razorgrass Field")
}

/// All hand-activation entry points check the same restrictions before spending costs.
pub(crate) fn hand_activation_problem(g: &Game, p: PlayerId, c: CardId, label: &str) -> Option<String> {
    if activated_label(label) && needled(g, c) {
        return Some(format!(
            "Pithing Needle or Phyrexian Revoker names {}: its activated abilities can't be activated.",
            g.db.get(c).name
        ));
    }
    if activated_label(label)
        && (needled(g, c) || crate::engine::cast::abilities_locked(g, p) || crate::engine::cast::split_second_up(g))
    {
        Some(format!("{}'s activated abilities can't be activated.", g.db.get(c).name))
    } else {
        None
    }
}

/// The hook options for a card in p's hand, as (label, option).
pub fn hand_alts(g: &mut Game, p: PlayerId, c: CardId) -> Res<Vec<(String, Opt)>> {
    let Some(f) = g.registry.get(c).and_then(|i| i.hand_options) else { return Ok(vec![]) };
    if own_cast_only(g, c) {
        return Ok(vec![]); // its own cast asks the person (specs.rs); the hook is only the AI's plan for that cast
    }
    // a "can't cast spells" effect (Conqueror's Flail) leaves the activated abilities: cycling and channel
    let silenced = crate::engine::values::silenced(g, p);
    // cycling and channel are activated abilities from the hand: any time the person has priority, not only at the
    // card's own casting speed
    let on_time = timing_ok(g, p, c);
    let mut out: Vec<(String, Opt)> = f(g, c, p, Some(false))?
        .into_iter()
        .filter(|o| o.act.is_some() && !plain_cast(o, c) && hand_activation_problem(g, p, c, &o.label).is_none())
        .filter(|o| (on_time && !silenced) || instant_ability(&o.label))
        .map(|o| (named(g, c, &o.label), o))
        .collect();
    if out.is_empty() && on_time && !silenced {
        out.extend(forced_hand(g, c));
    }
    Ok(out)
}

/// a hook option that is cycling or channel: an activated ability of a card in the hand, at instant speed
fn instant_ability(label: &str) -> bool {
    let l = label.to_lowercase();
    l.contains("cycling") || l.contains("channel") || l.contains("exile this card")
}

/// The hook options for a card in p's graveyard. `normal`: the person can already cast it the usual way (so its
/// plain cast is left out).
pub fn gy_alts(g: &mut Game, p: PlayerId, c: CardId) -> Res<Vec<(String, Opt)>> {
    let Some(f) = g.registry.get(c).and_then(|i| i.gy_options) else { return Ok(vec![]) };
    let (on_time, silenced) = (timing_ok(g, p, c), crate::engine::values::silenced(g, p));
    let options = f(g, c, p, Some(false))?;
    // an ability is not cast: "can't cast" does not stop it, and most of these may be used at any time
    let usable = |g: &Game, label: &str| {
        let timing = if activated_label(label) { on_time || !sorcery_ability(label) } else { on_time && !silenced };
        timing && hand_activation_problem(g, p, c, label).is_none()
    };
    let mut out: Vec<(String, Opt)> = options
        .into_iter()
        .filter(|o| o.act.is_some() && !plain_cast(o, c) && usable(g, &o.label))
        .map(|o| (named(g, c, &o.label), o))
        .collect();
    if out.is_empty() {
        out.extend(forced_gy(g, c).filter(|(_, o)| usable(g, &o.label)));
    }
    Ok(out)
}

/// the graveyard abilities that are used only as a sorcery (unearth and encore by their rules, Gryff's Boon by its text)
fn sorcery_ability(label: &str) -> bool {
    let l = label.to_lowercase();
    l.split(|c: char| !c.is_ascii_alphabetic()).any(|w| matches!(w, "unearth" | "encore"))
        || l == "gryff's boon (graveyard)"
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
    !own_cast_only(g, c) && g.registry.get(c).is_some_and(|i| i.hand_options.is_some())
}
pub fn gy_hook(g: &Game, c: CardId) -> bool {
    g.registry.get(c).is_some_and(|i| i.gy_options.is_some())
}
pub fn land_hook(g: &Game, l: PermId) -> bool {
    g.registry.get(g.perm(l).card()).is_some_and(|i| i.land_options.is_some())
}

/// Run one hook option for the person. Ok(None) when it was done (or the person backed out); else why not.
pub fn run(g: &mut Game, p: PlayerId, c: CardId, o: &Opt) -> Res<Why> {
    if let Some(why) = hand_activation_problem(g, p, c, &o.label) {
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

fn forced_hand(g: &Game, c: CardId) -> Option<(String, Opt)> {
    use crate::impls::{bulk_white, kefka, sheoldred};
    let n = c.0 as i64;
    Some(match &*g.db.get(c).name {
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

fn forced_gy(g: &Game, c: CardId) -> Option<(String, Opt)> {
    use crate::impls::{kefka, t3};
    let n = c.0 as i64;
    Some(match &*g.db.get(c).name {
        "Demonic Embrace" => {
            forced("cast it from your graveyard (pay 3 life, discard a card)", super::cards::embrace_person, n)
        }
        "Scarlet Spider, Kaine" => {
            forced("mayhem {B}: cast it from your graveyard (discarded this turn)", kefka::mayhem_go, n)
        }
        "Reassembling Skeleton" => forced("{1}{B}: return it to the battlefield tapped", t3::skeleton_go, n),
        "Earthquake Dragon" => forced("Earthquake Dragon: back to hand", crate::impls::t45_miirym::earthquake_go, n),
        "Multani, Yavimaya's Avatar" => forced("Multani (graveyard)", crate::impls::partials::multani_go, n),
        "Crown of Skemfar" => forced("return Crown of Skemfar to hand", crate::impls::t12_lathril::crown_go, n),
        "Otharri, Suns' Glory" => {
            forced("Otharri, Suns' Glory (return from the graveyard)", crate::impls::t12_isshin::otharri_return, n)
        }
        "Postmortem Professor" => forced("Postmortem Professor (return)", kefka::professor_go, n),
        "Archfiend of Sorrows" => forced("unearth Archfiend of Sorrows", crate::impls::partials::archfiend_go, n),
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
mod label_tests {
    use super::activated_label;
    #[test]
    fn cast_descriptions_are_not_activated_abilities() {
        for label in [
            "Cyclonic Rift (overloaded)",
            "cast it and put it onto the battlefield",
            "cast Unearth",
            "cast it face down for {3} (morph / disguise)",
            "Demonic Embrace (graveyard)",
            "escape Uro",
            "Twinned Vision (flashback)",
            "Rona, Sheoldred's Faithful (graveyard, discarding two cards)",
        ] {
            assert!(!activated_label(label), "{label}");
        }
    }
    #[test]
    fn nonkeyword_hand_and_graveyard_activations_are_recognized() {
        for label in [
            "Radiant Solar (discard: venture, gain 3)",
            "return Reassembling Skeleton",
            "{1}{B}: return it to the battlefield tapped",
            "Gryff's Boon (graveyard)",
            "Multani (graveyard)",
            "Otharri, Suns' Glory (return from the graveyard)",
            "return Crown of Skemfar to hand",
            "Postmortem Professor (return)",
        ] {
            assert!(activated_label(label), "{label}");
        }
    }
}
