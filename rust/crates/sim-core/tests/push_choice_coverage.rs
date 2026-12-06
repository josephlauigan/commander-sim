//! T-tgt (CR 601.2c, 603.3c, 603.3d): a triggered ability with a target or a mode choice chooses it as it goes on the
//! stack. The hooks that do are marked `CardImpl::push_choice` (`impls::push_choice::PUSH_CHOICE`). This test keeps that
//! list complete and honest against the Oracle text in `data/scryfall_cache.json`.
//!
//! The template, with no regex: a line (reminder text in parentheses dropped) that starts with `When `, `Whenever ` or
//! `At `, whose effect (the text after its first `, `) either names a target (the word `target`, other than in "the
//! target of", "becomes the target", "is the target" or "targets") or makes a mode choice (`choose one`, `choose two`,
//! `choose any number`, `choose up to`).
//!
//! - Forward: every card with a queued trigger hook (`handles(e) && e.is_trigger() && !runs_at_once(e)`) whose Oracle
//!   text has the template is in `PUSH_CHOICE` or has a line in `push_choice_exempt.txt` (`card | reason`).
//! - Reverse: every `PUSH_CHOICE` card has the template, its hook is marked for the listed event, and no other card is
//!   marked.
//! - The exempt file: only the reasons below, and no stale line (no queued hook, no template match, or listed after all).
//!
//! `PUSH_CHOICE_GEN=1 cargo test --release -p sim-core --test push_choice_coverage -- --nocapture` prints the lines the
//! exempt file is missing, under the temporary `pending 2a-5: ` reason.

use sim_core::hooks::{Event, TRIGGER_EVENTS};
use sim_core::impls::push_choice::PUSH_CHOICE;
use sim_core::testkit::*;
use std::collections::{BTreeMap, BTreeSet};

/// the reasons an exempt line may give, each followed by what the line adds
const REASONS: [&str; 5] = [
    "the hook is another ability: ",
    "random choice, not a player's: ",
    "no Oracle text in scryfall_cache.json",
    "compiled: ",
    "pending 2a-5: ",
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

/// the effect text names a target or makes a mode choice
fn chooses(effect: &str) -> bool {
    let mut e = effect.to_lowercase();
    for w in ["the target of", "becomes the target", "become the target", "is the target", "targets", "that target"] {
        e = e.replace(w, "");
    }
    let target = e.split(|c: char| !c.is_alphabetic()).any(|w| w == "target");
    let mode = ["choose one", "choose two", "choose any number", "choose up to"].iter().any(|m| e.contains(m));
    target || mode
}

/// the trigger lines that choose, as their trigger clause
fn choosing_lines(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|l| l.starts_with("When ") || l.starts_with("Whenever ") || l.starts_with("At "))
        .filter_map(|l| {
            let (clause, rest) = l.split_once(", ")?;
            chooses(rest).then(|| clause.to_lowercase())
        })
        .collect()
}

fn queued(imp: &sim_core::hooks::CardImpl, e: Event) -> bool {
    imp.handles(e) && e.is_trigger() && !imp.runs_at_once(e)
}

/// `card | reason` lines of the exempt file
fn exempt() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/push_choice_exempt.txt")).unwrap();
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
fn every_hook_that_chooses_on_push_is_listed_or_exempt() {
    let cache: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    let db = db();
    let reg = registry();
    let exempt = exempt();
    let gen_mode = std::env::var("PUSH_CHOICE_GEN").is_ok();
    let listed: BTreeSet<&str> = PUSH_CHOICE.iter().map(|&(n, _, _)| n).collect();
    assert!(listed.len() == PUSH_CHOICE.len(), "a card is listed twice in PUSH_CHOICE");
    let mut problems: Vec<String> = vec![];
    let mut seen_exempt: BTreeSet<&str> = BTreeSet::new();
    let mut no_oracle = 0;
    let mut missing: Vec<String> = vec![];

    // forward
    for def in db.iter() {
        let Some(imp) = reg.get(def.id) else { continue };
        let events: Vec<Event> = TRIGGER_EVENTS.iter().copied().filter(|&e| queued(imp, e)).collect();
        if events.is_empty() {
            continue;
        }
        let name: &str = &def.name;
        let is_listed = listed.contains(name);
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
                let matched = !choosing_lines(&lines).is_empty();
                if let Some(r) = ex {
                    seen_exempt.insert(name);
                    if r.starts_with("no Oracle text") {
                        problems.push(format!("{name}: exempt as having no Oracle text, but the cache has it"));
                    } else if !matched {
                        problems.push(format!("{name}: a stale exempt line: its Oracle text has no target or mode"));
                    } else if is_listed {
                        problems.push(format!("{name}: exempt and listed both"));
                    }
                } else if matched && !is_listed {
                    missing.push(format!("{name} | pending 2a-5: {:?}", choosing_lines(&lines)));
                    problems.push(format!(
                        "{name}: a target or mode choice ({:?}) with a queued hook {events:?}: list it in impls/push_choice.rs or in push_choice_exempt.txt",
                        choosing_lines(&lines)
                    ));
                }
            }
        }
    }
    if gen_mode {
        for m in &missing {
            println!("{m}");
        }
    }
    if no_oracle > 20 {
        problems.push(format!("{no_oracle} queued-hook cards have no Oracle text in the cache: report"));
    }
    for card in exempt.keys() {
        if !seen_exempt.contains(card.as_str()) {
            problems.push(format!("{card}: a stale exempt line: no queued trigger hook"));
        }
    }

    // reverse
    for &(name, e, _) in PUSH_CHOICE {
        let Some(lines) = oracle_lines(&cache, name) else {
            problems.push(format!("{name}: listed, but the cache has no Oracle text"));
            continue;
        };
        if choosing_lines(&lines).is_empty() {
            problems.push(format!("{name}: listed, but its Oracle text has no target or mode"));
        }
        let marked = db.id(name).and_then(|id| reg.get(id)).is_some_and(|c| c.chooses_on_push(e));
        if !marked {
            problems.push(format!("{name}: listed on {e:?}, but its hook is not marked push_choice"));
        }
    }
    // no hook is marked that is not listed
    for def in db.iter() {
        let Some(imp) = reg.get(def.id) else { continue };
        let name: &str = &def.name;
        for e in TRIGGER_EVENTS {
            if imp.chooses_on_push(e) && !PUSH_CHOICE.iter().any(|&(n, ev, _)| n == name && ev == e) {
                problems.push(format!("{name}: marked push_choice on {e:?} but not listed in PUSH_CHOICE"));
            }
        }
    }
    assert!(
        problems.is_empty() || gen_mode && problems.iter().all(|p| p.contains("list it in impls")),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
