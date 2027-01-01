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
//!   text has the template is in `PUSH_CHOICE` or has a line in `push_choice_exempt.txt` (`card | reason`). It is
//!   matched by (card, event): the words of the template's trigger clause name the events it may be (`clause_events`),
//!   and each queued hook on one of them is listed for that event. A clause whose words name no queued event of the
//!   card is matched by card.
//! - Reverse: every `PUSH_CHOICE` card has the template, its hook is marked for the listed event, and no other card is
//!   marked.
//! - Static: the listed function (`PUSH_CHOICE`'s fourth field) exists, calls a target window, and before its first
//!   window reads no `trig_probe`, asks no person (`pick_perm`, `choices::choose*`, `choose_one`, `yes_no`) and opens no
//!   may-window; a listed hook that never calls a window would choose late with no audit entry.
//! - The exempt file: only the reasons below, and no stale line (no queued hook, no template match, or listed after all).
//!
//! `PUSH_CHOICE_GEN=1 cargo test --release -p sim-core --test push_choice_coverage -- --nocapture` prints the lines the
//! exempt file is missing, under the temporary `pending 2a-5: ` reason.

use sim_core::hooks::{Event, TRIGGER_EVENTS};
use sim_core::impls::push_choice::PUSH_CHOICE;
use sim_core::testkit::*;
use std::collections::{BTreeMap, BTreeSet};

/// the reasons an exempt line may give, each followed by what the line adds
const REASONS: [&str; 6] = [
    "the hook is another ability: ",
    "random choice, not a player's: ",
    "not a choice on push: ",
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
    // (a trigger line written after its ability word, or an Infinity Stone's "∞ — ", is a trigger line like any other)
    let plain = |l: &str| {
        let l = ["∞ — ", "Survey the Realm — ", "Opus — "].iter().find_map(|w| l.strip_prefix(w)).unwrap_or(l);
        strip_reminder(l)
    };
    Some(text.lines().map(plain).filter(|l| !l.is_empty()).collect())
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

/// the events a trigger clause's words allow, `None` when it names none of the words
fn clause_events(clause: &str) -> Option<Vec<Event>> {
    let words: [(&[&str], &[Event]); 12] = [
        (&["upkeep"], &[Event::Upkeep]),
        (&["end step"], &[Event::EndStep]),
        (&["enters"], &[Event::Etb, Event::LandEnters, Event::Landfall, Event::TokenCreated]),
        (&["dies"], &[Event::Dies, Event::SelfDies, Event::CreatureToGy]),
        (&["cast"], &[Event::Cast]),
        (&["attack"], &[Event::Attack]),
        (&["combat damage"], &[Event::CombatDamage]),
        (&["gain life", "gains life"], &[Event::GainLife]),
        (&["discard"], &[Event::Discard, Event::DiscardBatch]),
        (&["beginning of combat"], &[Event::CombatStart, Event::EachCombat]),
        (&["draw"], &[Event::Draw]),
        (&["leaves"], &[Event::Leaves]),
    ];
    let mut out = vec![];
    for (ws, es) in words {
        if ws.iter().any(|w| clause.contains(w)) {
            out.extend_from_slice(es);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// the source of every file under `src/` (the hooks live in `src/impls` and `src/engine`), comments and string and char
/// literals blanked, so a brace or a word in them does not count
fn sources() -> Vec<String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(blank(&std::fs::read_to_string(&p).unwrap()));
            }
        }
    }
    let mut out = vec![];
    walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    out
}

/// `text` with comments, string literals and char literals replaced by spaces
fn blank(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c[i] == '"' {
            out.push(' ');
            i += 1;
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' {
                    out.push(' ');
                    i += 1;
                }
                out.push(if c.get(i) == Some(&'\n') { '\n' } else { ' ' });
                i += 1;
            }
            out.push(' ');
            i += 1;
        } else if c[i] == '\''
            && (c.get(i + 2) == Some(&'\'') || (c.get(i + 1) == Some(&'\\') && c.get(i + 3) == Some(&'\'')))
        {
            // a char literal ('{', '\n'), not a lifetime
            let end = if c[i + 1] == '\\' { i + 3 } else { i + 2 };
            for _ in i..=end {
                out.push(' ');
            }
            i = end + 1;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

/// the body of `fn name(` in the sources (`None`: not found, or found twice)
fn body_of(sources: &[String], name: &str) -> Option<String> {
    let pat = format!("fn {name}(");
    let mut found = vec![];
    for s in sources {
        let mut from = 0;
        while let Some(k) = s[from..].find(&pat) {
            let at = from + k;
            from = at + pat.len();
            // a whole word: not `fn xname(`
            if s[..at].chars().last().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let open = s[at..].find('{')? + at;
            let (mut depth, mut end) = (0, None);
            for (j, ch) in s[open..].char_indices() {
                match ch {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(open + j);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            found.push(s[open..end?].to_string());
        }
    }
    (found.len() == 1).then(|| found.remove(0))
}

/// the calls that open a choice window; the function that has one chooses
const WINDOWS: [&str; 4] = ["target_window(", "ability_target_window(", "may_target_window(", "any_target_window("];
/// what asks a person, or reads the probe flag; none may come before the window
const BEFORE_WINDOW: [&str; 7] =
    ["trig_probe", "pick_perm(", "choices::choose", "choose_one(", "yes_no(", "may_window(", "may_window_ask("];

/// the problems of the listed function `f` of `card`: it calls a window, and asks no one and reads no probe flag before it
fn static_problems(sources: &[String], card: &str, f: &str) -> Vec<String> {
    let Some(body) = body_of(sources, f) else {
        return vec![format!("{card}: the listed function `{f}` is not found exactly once in src/")];
    };
    let first = WINDOWS.iter().filter_map(|w| body.find(w).map(|k| (k, *w))).min();
    let Some((at, _)) = first else {
        return vec![format!("{card}: `{f}` never calls a target window, so it would choose late with no audit entry")];
    };
    BEFORE_WINDOW
        .iter()
        .filter(|w| body[..at].contains(**w))
        .map(|w| format!("{card}: `{f}` uses `{w}` before its window"))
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
    let listed_ev: BTreeSet<(&str, Event)> = PUSH_CHOICE.iter().map(|&(n, e, _, _)| (n, e)).collect();
    assert!(listed_ev.len() == PUSH_CHOICE.len(), "a (card, event) is listed twice in PUSH_CHOICE");
    let listed: BTreeSet<&str> = PUSH_CHOICE.iter().map(|&(n, _, _, _)| n).collect();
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
                let chosen = choosing_lines(&lines);
                let matched = !chosen.is_empty();
                // by (card, event): the queued events a choosing clause names; a clause that names none of them is matched by card
                let mut needs: BTreeSet<Event> = BTreeSet::new();
                let mut unplaced = false;
                for clause in &chosen {
                    let named: Vec<Event> =
                        clause_events(clause).unwrap_or_default().into_iter().filter(|e| events.contains(e)).collect();
                    if named.is_empty() {
                        unplaced = true;
                    }
                    needs.extend(named);
                }
                let unlisted: Vec<Event> = needs.iter().copied().filter(|&e| !listed_ev.contains(&(name, e))).collect();
                if let Some(r) = ex {
                    seen_exempt.insert(name);
                    if r.starts_with("no Oracle text") {
                        problems.push(format!("{name}: exempt as having no Oracle text, but the cache has it"));
                    } else if !matched {
                        problems.push(format!("{name}: a stale exempt line: its Oracle text has no target or mode"));
                    } else if is_listed {
                        problems.push(format!("{name}: exempt and listed both"));
                    }
                } else if matched && (!is_listed || !unlisted.is_empty() || (unplaced && !is_listed)) {
                    missing.push(format!("{name} | pending 2a-5: {chosen:?}"));
                    problems.push(format!(
                        "{name}: a target or mode choice ({chosen:?}) with a queued hook {events:?} (not listed on {unlisted:?}): list it in impls/push_choice.rs or in push_choice_exempt.txt",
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
    for &(name, e, _, _) in PUSH_CHOICE {
        let Some(lines) = oracle_lines(&cache, name) else {
            problems.push(format!("{name}: listed, but the cache has no Oracle text"));
            continue;
        };
        // (a Saga's chapter line, "II — ..." or "I, II — ...", is a triggered ability too)
        let numeral = |n: &str| n.starts_with('I') && n.chars().all(|c| "IV, ".contains(c));
        let chapter = |l: &String| l.split_once(" — ").is_some_and(|(n, t)| numeral(n) && chooses(t));
        if choosing_lines(&lines).is_empty() && !lines.iter().any(chapter) {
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
            if imp.chooses_on_push(e) && !listed_ev.contains(&(name, e)) {
                problems.push(format!("{name}: marked push_choice on {e:?} but not listed in PUSH_CHOICE"));
            }
        }
    }
    // static
    let src = sources();
    for &(name, _, _, f) in PUSH_CHOICE {
        problems.extend(static_problems(&src, name, f));
    }
    assert!(
        problems.is_empty() || gen_mode && problems.iter().all(|p| p.contains("list it in impls")),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
