//! PR4 (T6, CR 603.4): the no-response path probes only the hooks marked `checks_on_trigger`, the ones whose ability has
//! an intervening "if" (`impls::intervening_if::INTERVENING_IF`). This test keeps that list complete and honest against
//! the Oracle text in `data/scryfall_cache.json`.
//!
//! The template is the CR 603.4 form, with no regex: a line (reminder text in parentheses dropped) that starts with
//! `When `, `Whenever ` or `At ` and whose text after its first `, ` starts with `if `.
//!
//! - Forward: every card with a queued trigger hook (`handles(e) && e.is_trigger() && !runs_at_once(e)`) whose Oracle
//!   text has the template has a flagged event, or a line in `intervening_if_exempt.txt` (`card | reason`).
//! - Reverse: every `INTERVENING_IF` card has the template.
//! - Event: where the matching line names an event word, the flagged event is one of its events.
//! - The exempt file: only the reasons below, and no stale line (the card has no queued hook, no template match, or
//!   is flagged after all).

use sim_core::hooks::{Event, TRIGGER_EVENTS};
use sim_core::impls::intervening_if::INTERVENING_IF;
use sim_core::testkit::*;
use std::collections::{BTreeMap, BTreeSet};

/// the reasons an exempt line may give, each followed by what the line adds
const REASONS: [&str; 7] = [
    "fixed at the event: \"",
    "can only turn false: \"",
    "the hook is another ability: ",
    "windowless until PR3",
    "windowless, not probeable in PR4 (ticket T6s): ",
    "no Oracle text in scryfall_cache.json",
    "unresolved T6 residual: ",
];

/// the lines of a card's Oracle text, reminder text dropped; `None` when the cache has no entry
fn oracle_lines(cache: &serde_json::Value, name: &str) -> Option<Vec<String>> {
    let lower = name.to_lowercase();
    let entry = cache.get(&lower).or_else(|| cache.get(lower.split(" // ").next().unwrap()))?;
    let text = match entry.get("oracle_text").and_then(|t| t.as_str()) {
        Some(t) => t.to_string(),
        None => entry
            .get("card_faces")?
            .as_array()?
            .iter()
            .filter_map(|f| f.get("oracle_text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    Some(text.lines().map(strip_reminder).filter(|l| !l.is_empty()).collect())
}

/// drop each parenthesised piece
fn strip_reminder(line: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// the lines with an intervening "if" (CR 603.4), as their trigger clause (the text before the first ", ")
fn intervening_lines(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|l| l.starts_with("When ") || l.starts_with("Whenever ") || l.starts_with("At "))
        .filter_map(|l| {
            let (clause, rest) = l.split_once(", ")?;
            rest.starts_with("if ").then(|| clause.to_lowercase())
        })
        .collect()
}

/// the events a trigger clause's words allow, `None` when it names none of the words
fn clause_events(clause: &str) -> Option<Vec<Event>> {
    let words: [(&[&str], &[Event]); 8] = [
        (&["upkeep"], &[Event::Upkeep]),
        (&["end step"], &[Event::EndStep]),
        (&["enters"], &[Event::Etb, Event::LandEnters, Event::Landfall, Event::TokenCreated]),
        (&["dies"], &[Event::Dies, Event::SelfDies, Event::CreatureToGy]),
        (&["cast"], &[Event::Cast]),
        (&["attack"], &[Event::Attack]),
        (&["combat damage"], &[Event::CombatDamage]),
        (&["gain life", "gains life"], &[Event::GainLife]),
    ];
    let mut out = vec![];
    for (ws, es) in words {
        if ws.iter().any(|w| clause.contains(w)) {
            out.extend_from_slice(es);
        }
    }
    (!out.is_empty()).then_some(out)
}

fn queued(imp: &sim_core::hooks::CardImpl, e: Event) -> bool {
    imp.handles(e) && e.is_trigger() && !imp.runs_at_once(e)
}

/// `card | reason` lines of the exempt file
fn exempt() -> BTreeMap<String, String> {
    let text =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/intervening_if_exempt.txt")).unwrap();
    let mut out = BTreeMap::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (card, reason) =
            line.split_once(" | ").unwrap_or_else(|| panic!("an exempt line is `card | reason`: {line:?}"));
        assert!(REASONS.iter().any(|r| reason.starts_with(r)), "an exempt line needs one of the reasons: {line:?}");
        assert!(out.insert(card.to_string(), reason.to_string()).is_none(), "{card} is listed twice");
    }
    out
}

#[test]
fn every_hook_with_an_intervening_if_is_flagged_or_exempt() {
    let cache: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    let db = db();
    let reg = registry();
    let exempt = exempt();
    let flagged: BTreeSet<&str> = INTERVENING_IF.iter().map(|&(n, _)| n).collect();
    let mut problems: Vec<String> = vec![];
    let mut seen_exempt: BTreeSet<&str> = BTreeSet::new();
    let mut no_oracle = 0;

    // forward
    for def in db.iter() {
        let Some(imp) = reg.get(def.id) else { continue };
        let events: Vec<Event> = TRIGGER_EVENTS.iter().copied().filter(|&e| queued(imp, e)).collect();
        if events.is_empty() {
            continue;
        }
        let name: &str = &def.name;
        let is_flagged = events.iter().any(|&e| imp.is_checked_on_trigger(e));
        let ex = exempt.get(name);
        match oracle_lines(&cache, name) {
            None => {
                no_oracle += 1;
                match ex {
                    Some(r) if r.starts_with("no Oracle text") => {
                        seen_exempt.insert(name);
                    }
                    _ => problems
                        .push(format!("{name}: a queued hook {events:?} and no Oracle text in the cache; list it")),
                }
            }
            Some(lines) => {
                let matched = !intervening_lines(&lines).is_empty();
                if let Some(r) = ex {
                    seen_exempt.insert(name);
                    if r.starts_with("no Oracle text") {
                        problems.push(format!("{name}: exempt as having no Oracle text, but the cache has it"));
                    } else if !matched {
                        problems
                            .push(format!("{name}: a stale exempt line: its Oracle text has no intervening \"if\""));
                    } else if is_flagged {
                        problems.push(format!("{name}: exempt and flagged both"));
                    }
                } else if matched && !is_flagged {
                    problems.push(format!(
                        "{name}: an intervening \"if\" ({:?}) with a queued hook {events:?}: flag it in impls/intervening_if.rs or list it in intervening_if_exempt.txt",
                        intervening_lines(&lines)
                    ));
                }
            }
        }
    }
    if no_oracle > 20 {
        problems.push(format!(
            "{no_oracle} queued-hook cards have no Oracle text in the cache: report, do not list them all"
        ));
    }
    for card in exempt.keys() {
        if !seen_exempt.contains(card.as_str()) {
            problems.push(format!("{card}: a stale exempt line: no queued trigger hook"));
        }
    }

    // reverse and event
    for &(name, e) in INTERVENING_IF {
        let Some(lines) = oracle_lines(&cache, name) else {
            problems.push(format!("{name}: flagged, but the cache has no Oracle text"));
            continue;
        };
        let clauses = intervening_lines(&lines);
        if clauses.is_empty() {
            problems.push(format!("{name}: flagged, but its Oracle text has no intervening \"if\""));
            continue;
        }
        let fits = clauses.iter().any(|c| clause_events(c).is_none_or(|es| es.contains(&e)));
        if !fits {
            problems.push(format!("{name}: flagged on {e:?}, but its intervening \"if\" is {clauses:?}"));
        }
    }
    assert!(flagged.len() == INTERVENING_IF.len(), "a card is listed twice in INTERVENING_IF");
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}
