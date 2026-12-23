//! A deck guide in `decklists/JD/` describes only the current list (JD, 2026-12-22): dates, swaps, former cards and
//! old names go to `decklists/CHANGELOG.md` or the deck's `FINDINGS.md`. `cardgen validate` runs this on every guide
//! there; `decklists/pool/` is not scanned. It is strict: a guide can always be reworded, so it flags some ordinary
//! sentences rather than miss a swap. It is still a list of forms: history worded some other way passes.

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
/// `=>`, `->` or an arrow sign, whatever stands on either side of it (the match takes the two
/// neighbouring words, to show where)
const ARROW: &str = r"[^\s|(]* ?(?:[=-]+>|[→⇒⟶➜]) ?[^\s|,.;:)]*";
const PHRASES: &str = r"(?i)\b(?:left the list|joined the list|was (?:the|its) commander until|used to be the commander|used to run|now in the 99|(?:was|were) replaced by|it replaced|swapped (?:in|out)|land swaps|earlier list left|took the slot of|rebuilt (?:from|around)|renamed (?:to|from))\b";
/// `took Mishra's Foundry's place`
const TOOK_PLACE: &str = r"(?i)\btook [^.;:\n]{1,60}?(?:['’]s|s['’]) place\b";
/// `left on December 20`, `left on 12/20` (an ISO date is caught as a date)
const LEFT_ON: &str = r"(?i)\bleft on (?:[0-9]{1,2}/[0-9]{1,2}|(?:[0-9]{1,2} )?(?:January|February|March|April|May|June|July|August|September|October|November|December|Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept?|Oct|Nov|Dec)\b(?: [0-9]{1,2})?)";

/// A guide's text with its wrapping and markup undone: no quote markers, no emphasis or code marks, single spaces, and
/// one line per Markdown block (a paragraph, list item, heading or table row). With it, where each source line starts.
fn unwrap_blocks(text: &str) -> (String, Vec<usize>) {
    let mut joined = String::new();
    let mut starts = vec![];
    let (mut depth_before, mut closed) = (0, false);
    for line in text.lines() {
        let mut rest = line.trim_start();
        let mut depth = 0;
        while let Some(inner) = rest.strip_prefix('>') {
            depth += 1;
            rest = inner.trim_start();
        }
        // a heading, a table row or a code fence is a block of its own; a list item starts one
        let alone = ["#", "|", "```"].iter().any(|m| rest.starts_with(m));
        let number = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let item = ["- ", "* ", "+ "].iter().any(|m| rest.starts_with(m))
            || (number.len() < rest.len() && (number.starts_with(". ") || number.starts_with(") ")));
        let plain: String = rest.chars().filter(|c| !matches!(c, '*' | '_' | '`')).collect();
        let words: Vec<&str> = plain.split_whitespace().collect();
        if !joined.is_empty() && !joined.ends_with('\n') {
            let breaks = words.is_empty() || alone || item || closed || depth != depth_before;
            joined.push(if breaks { '\n' } else { ' ' });
        }
        (depth_before, closed) = (depth, alone);
        starts.push(joined.len());
        joined.push_str(&words.join(" "));
    }
    (joined, starts)
}

/// Every piece of change history in a guide's text, in line order. A phrase that wraps onto the next line of the same
/// block is found on the line it starts on; the matched text is shown without its markup.
pub fn problems(text: &str) -> Vec<Problem> {
    let (joined, starts) = unwrap_blocks(text);
    let mut found: Vec<(usize, String)> = vec![];
    for m in re::finditer(DATE, &joined) {
        // the one date a guide may hold: Wizards' own rules update, "Wizards' <date> Brackets update"
        let (before, after) = (&joined[..m.start()], &joined[m.end()..]);
        let wizards =
            (before.ends_with("Wizards' ") || before.ends_with("Wizards’ ")) && after.starts_with(" Brackets update");
        if !wizards {
            found.push((m.start(), m.all().to_string()));
        }
    }
    for pat in [ARROW, PHRASES, TOOK_PLACE, LEFT_ON] {
        found.extend(re::finditer(pat, &joined).iter().map(|m| (m.start(), m.all().trim().to_string())));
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
