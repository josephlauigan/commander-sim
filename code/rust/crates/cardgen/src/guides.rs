//! A deck guide in `decklists/JD/` describes only the current list (JD, 2026-12-22): dates, swaps, former cards and
//! old names go to `decklists/CHANGELOG.md` or the deck's `FINDINGS.md`. `cardgen validate` runs this on every guide
//! there; `decklists/pool/` is not scanned. It catches the clear forms only: history worded some other way passes.

use crate::data::Project;
use crate::re;
use std::path::PathBuf;

/// one piece of change history in a guide: the line it starts on and the text that matched
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub matched: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "line {}: {:?} is change history; a guide describes only the current list: move it to decklists/CHANGELOG.md \
             (or the deck's FINDINGS.md)",
            self.line, self.matched
        )
    }
}

/// an ISO date (Spellbook variant ids such as 1580-2034-4871 are not dates)
const DATE: &str = r"(?<![0-9])[0-9]{4}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12][0-9]|3[01])(?![0-9])";
/// `Out => In` between card names: the word before the arrow, then a capitalised one
const SWAP: &str = r"[^\s|(]*[\p{L})\]*`] ?=> ?[*`\[]*\p{Lu}[^\s|,.;:)]*";
const PHRASES: &str = r"(?i)\b(?:left the list|joined the list|was (?:the|its) commander until|(?:was|were) replaced by|it replaced|swapped (?:in|out)|rebuilt from|renamed (?:to|from))\b";

/// Every piece of change history in a guide's text, in line order. A phrase that wraps onto the next line of the same
/// paragraph or quote is found on the line it starts on.
pub fn problems(text: &str) -> Vec<Problem> {
    // the text with its wrapping undone: quote markers and runs of spaces gone, a paragraph per line
    let mut joined = String::new();
    let mut starts: Vec<usize> = vec![];
    for line in text.lines() {
        let words: Vec<&str> =
            line.trim_start_matches(|c: char| c == '>' || c.is_whitespace()).split_whitespace().collect();
        if !joined.is_empty() && !joined.ends_with('\n') {
            joined.push(if words.is_empty() { '\n' } else { ' ' });
        }
        starts.push(joined.len());
        joined.push_str(&words.join(" "));
    }
    let mut found: Vec<(usize, String)> = vec![];
    for m in re::finditer(DATE, &joined) {
        // the one date a guide may hold: Wizards' own rules update
        let (before, after) = (&joined[..m.start()], &joined[m.end()..]);
        let wizards = (before.ends_with("Wizards' ") || before.ends_with("Wizards’ "))
            && [" Brackets update", " update", " list"].iter().any(|s| after.starts_with(s));
        if !wizards {
            found.push((m.start(), m.all().to_string()));
        }
    }
    for pat in [SWAP, PHRASES] {
        found.extend(re::finditer(pat, &joined).iter().map(|m| (m.start(), m.all().to_string())));
    }
    found.sort();
    found.into_iter().map(|(at, matched)| Problem { line: starts.partition_point(|s| *s <= at), matched }).collect()
}

/// the guides of JD's decks: every markdown file in `decklists/JD/`, by name
pub fn guide_files(project: &Project) -> Result<Vec<PathBuf>, String> {
    let dir = project.decklists().join("JD");
    let fail = |e: std::io::Error| format!("{}: {e}", dir.display());
    let mut out = vec![];
    for entry in std::fs::read_dir(&dir).map_err(fail)? {
        let path = entry.map_err(fail)?.path();
        if path.extension().is_some_and(|x| x == "md") {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

/// the guides that hold history, each with its path as shown to people
pub fn check(project: &Project) -> Result<Vec<(String, Vec<Problem>)>, String> {
    let mut out = vec![];
    for path in guide_files(project)? {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let found = problems(&text);
        if !found.is_empty() {
            out.push((sim_core::layout::display_rel(&project.root, &path), found));
        }
    }
    Ok(out)
}
