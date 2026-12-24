//! `ai::guards::PUNISHERS` against the pool's card texts: a permanent that takes life from an opponent for what they do
//! (draw, cast, discard, have a land or creature enter, die or be sacrificed) is in the list, or named here with why a
//! play need not be tried out beside it.

use sim_core::ai::guards::{DEATH_CODE, PUNISHERS, Takes, compiled_death, death_take};
use std::collections::BTreeSet;
use std::path::Path;

/// takes life, but not for a play of the player it takes it from (or not by one of the events above)
const NOT: &[(&str, &str)] = &[
    ("Archfiend of Despair", "at the end step, for life already lost"),
    ("Wound Reflection", "at the end step, for life already lost"),
    ("Seizan, Perverter of Truth", "at each upkeep: no play of the player's"),
    ("Asylum Visitor", "its own controller's life"),
    ("Hawkeye, Avenging Archer", "its controller draws; the damage was dealt before"),
];

fn data(name: &str) -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// the lines of a card's text that punish: a trigger on what another player does, and life taken from that player
fn punishes(text: &str) -> bool {
    text.lines().any(|line| {
        let l = line.to_lowercase();
        let Some(at) = l.find("whenever ") else { return false };
        let trigger = &l[at..];
        let whose = [
            "whenever a player ",
            "whenever an opponent ",
            "whenever a creature an opponent controls ",
            "whenever a land an opponent controls ",
        ];
        let event = ["casts", "draws", "discards", "enters", "dies", "sacrifices"];
        let head = trigger.split(',').next().unwrap();
        whose.iter().any(|w| head.starts_with(w))
            && event.iter().any(|e| head.contains(e))
            && (l.contains("loses") && l.contains("life") || l.contains("damage"))
    })
}

#[test]
fn every_punisher_in_the_pool_is_tried_out_beside() {
    let (cards, cache) = (data("cards.json"), data("scryfall_cache.json"));
    let mut found = BTreeSet::new();
    for c in cards["cards"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let rec = &cache[name.to_lowercase()];
        let mut text = rec["oracle_text"].as_str().unwrap_or("").to_string();
        for f in rec["card_faces"].as_array().into_iter().flatten() {
            text = format!("{text}\n{}", f["oracle_text"].as_str().unwrap_or(""));
        }
        if punishes(&text) {
            found.insert(name.to_string());
        }
    }
    let known: BTreeSet<&str> = PUNISHERS.iter().map(|x| x.0).chain(NOT.iter().map(|x| x.0)).collect();
    let new: Vec<&String> = found.iter().filter(|n| !known.contains(n.as_str())).collect();
    assert!(new.is_empty(), "NEW PUNISHER: {new:?}");
    // the list's own names are cards of the pool, so a typing slip can't hide one
    let names: BTreeSet<&str> =
        cards["cards"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    let gone: Vec<&str> = known.iter().copied().filter(|n| !names.contains(n)).collect();
    assert!(gone.is_empty(), "NO LONGER FOUND: {gone:?}");
}

/// takes life, or looks like it in the text, but not for a death: nothing to try out
const NOT_DEATH: &[(&str, &str)] = &[
    ("Hawkeye, Avenging Archer", "its controller draws; the damage was dealt before"),
    ("Jaxis, the Troublemaker", "its token draws"),
    ("Ob Nixilis, the Adversary", "the Devil token's death trigger is not modelled"),
    ("Polluted Cistern // Dim Oubliette", "cards milled from its controller's library, not a death"),
];

/// a card's text takes life when something dies or leaves the battlefield
fn takes_for_a_death(text: &str) -> bool {
    text.lines().any(|line| {
        let l = line.to_lowercase();
        let Some(at) = l.find("whenever ").or_else(|| l.find("when ")) else { return false };
        let Some((head, does)) = l[at..].split_once(',') else { return false };
        let gone = head.contains(" dies")
            || head.contains("leaves the battlefield")
            || head.contains("leave the battlefield")
            || head.contains("put into a graveyard from the battlefield");
        let loses = |w: &str| does.split(w).skip(1).any(|x| x.split('.').next().unwrap().contains("life"));
        let harm = does.contains("damage") || loses("lose ") || loses("loses ");
        gone && harm
    })
}

/// every card of the pool whose text takes life for a death is read by `death_take` (or counted in `PUNISHERS` by
/// its controller's opponents' creatures); and nothing is read that its text does not say
#[test]
fn every_death_that_takes_life_is_read() {
    let (cards, cache) = (data("cards.json"), data("scryfall_cache.json"));
    let db = sim_core::testkit::db();
    let (mut unread, mut wrong) = (vec![], vec![]);
    let mut named = BTreeSet::new();
    for c in cards["cards"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        named.insert(name);
        let rec = &cache[name.to_lowercase()];
        let mut text = rec["oracle_text"].as_str().unwrap_or("").to_string();
        for f in rec["card_faces"].as_array().into_iter().flatten() {
            text = format!("{text}\n{}", f["oracle_text"].as_str().unwrap_or(""));
        }
        let d = db.get(db.id(name).unwrap());
        let listed = PUNISHERS.iter().any(|x| x.0 == name && matches!(x.1, Takes::Deaths(_)));
        let other = NOT_DEATH.iter().any(|x| x.0 == name);
        if takes_for_a_death(&text) {
            if death_take(d).is_none() && !listed && !other {
                unread.push(name);
            }
        } else if death_take(d).is_some() {
            wrong.push(name);
        }
        if DEATH_CODE.iter().any(|x| x.0 == name) && compiled_death(d).is_some() {
            wrong.push(name); // a compiled ability says it: no line in the list
        }
    }
    assert!(unread.is_empty() && wrong.is_empty(), "NOT READ: {unread:?}; READ WRONGLY OR TWICE: {wrong:?}");
    let gone: Vec<&str> =
        DEATH_CODE.iter().map(|x| x.0).chain(NOT_DEATH.iter().map(|x| x.0)).filter(|n| !named.contains(n)).collect();
    assert!(gone.is_empty(), "NO LONGER FOUND: {gone:?}");
}
