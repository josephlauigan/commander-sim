//! Every one of JD's decks is named after its commander (JD, 2026-12-21: "A new commander renames the deck" in CLAUDE.md and
//! AGENTS.md): the deck key in `code/data/my_decks.toml` is made of words from the commander's name, and every file named
//! after the key (guide, printings, Spellbook file, audit folder, plan, `ownership.toml` table) carries that key. Reads the
//! repository's real files; no catalog, no network.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// the repository root (`code/rust/crates/cardgen` is four levels down)
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// lowercase, every non-alphanumeric character a separator: "Jin-Gitaxias, Progress Tyrant" => jin gitaxias progress tyrant
fn words(name: &str) -> BTreeSet<String> {
    name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// the keys `refused_key` (sim-cli `decks.rs`) refuses: the old keys of JD's decks. Read from the source so the two stay in step.
/// Every match arm is read: comments are removed from its pattern, `"a" | "b"` gives both keys, `_` is the fallback, and any
/// other pattern stops the test, so a key can never be skipped without a failure.
fn refused_keys() -> Vec<String> {
    let src = read(&root().join("code/rust/crates/sim-cli/src/decks.rs"));
    let body = src.split("pub fn refused_key").nth(1).expect("refused_key in decks.rs");
    let body = body.split("#[cfg(test)]").next().unwrap();
    let mut keys = vec![];
    for line in body.lines().filter(|l| l.contains("=>")) {
        let mut pat = line.split("=>").next().unwrap().to_string();
        while let (Some(a), Some(b)) = (pat.find("/*"), pat.find("*/")) {
            if b < a {
                break;
            }
            pat.replace_range(a..b + 2, " ");
        }
        let pat = pat.trim();
        if pat == "_" {
            continue;
        }
        for alt in pat.split('|').map(str::trim) {
            let key = alt.strip_prefix('"').and_then(|a| a.strip_suffix('"'));
            match key {
                Some(k) if !k.is_empty() && !k.contains('"') => keys.push(k.to_string()),
                _ => panic!(
                    "refused_key: cannot read the match arm `{}`; keep each arm as \"old_key\" => ...",
                    line.trim()
                ),
            }
        }
    }
    keys
}

#[test]
fn deck_names_follow_the_commander() {
    let root = root();
    let data = root.join("code/data");
    let decks: toml::Table = read(&data.join("my_decks.toml")).parse().expect("my_decks.toml parses");
    let ownership: toml::Table = read(&data.join("ownership.toml")).parse().expect("ownership.toml parses");
    let owned = ownership.get("deck").and_then(|d| d.as_table()).expect("[deck.*] tables in ownership.toml");
    let mut bad: Vec<String> = vec![];

    assert!(!decks.is_empty(), "my_decks.toml lists no decks");
    for (key, v) in &decks {
        let t = v.as_table().unwrap_or_else(|| panic!("[{key}] in my_decks.toml is not a table"));
        let text = |f: &str| t.get(f).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let (commander, commander2, file) = (text("commander"), text("commander2"), text("file"));

        // a. every word of the key is a word of a commander's name
        let have: BTreeSet<String> = words(&commander).union(&words(&commander2)).cloned().collect();
        for w in key.split('_') {
            if !have.contains(w) {
                bad.push(format!(
                    "deck key `{key}`: the word `{w}` is not in the commander's name ({commander}{}); rename the deck to a key made \
                     from the new commander's name (see CLAUDE.md, \"A new commander renames the deck\")",
                    if commander2.is_empty() { String::new() } else { format!(" + {commander2}") }
                ));
            }
        }

        // b. the guide is JD/<key>_<theme>.md and exists
        let ok_name =
            file.strip_prefix(&format!("JD/{key}_")).is_some_and(|rest| rest.len() > 3 && rest.ends_with(".md"));
        if !ok_name {
            bad.push(format!(
                "deck `{key}`: `file = \"{file}\"` in my_decks.toml must be `JD/{key}_<theme>.md`; `git mv` the guide"
            ));
        } else if !root.join("decklists").join(&file).is_file() {
            bad.push(format!(
                "deck `{key}`: the guide decklists/{file} does not exist; `git mv` the guide to match my_decks.toml"
            ));
        }

        // c. the other files named after the key, and the ownership table
        for (rel, what) in [
            (format!("code/data/printings/{key}.txt"), "the printings file"),
            (format!("code/data/spellbook/{key}.json"), "the Spellbook file"),
            (format!("documents/audit/{key}/FINDINGS.md"), "the audit folder"),
        ] {
            if !root.join(&rel).is_file() {
                bad.push(format!("deck `{key}`: {what} {rel} is missing; `git mv` it to the key"));
            }
        }
        if !owned.contains_key(key) {
            bad.push(format!(
                "deck `{key}`: no `[deck.{key}]` table in code/data/ownership.toml; rename the table to the key"
            ));
        }

        // d. the plan file is optional; when it exists its `deck =` is the key
        let plan = data.join(format!("plans/{key}.toml"));
        if plan.is_file() {
            let p: toml::Table =
                read(&plan).parse().unwrap_or_else(|e| panic!("{} does not parse: {e}", plan.display()));
            let deck = p.get("deck").and_then(|x| x.as_str()).unwrap_or("");
            if deck != key {
                bad.push(format!(
                    "deck `{key}`: code/data/plans/{key}.toml has `deck = \"{deck}\"`; set it to \"{key}\""
                ));
            }
        }
    }

    // e. no file is still named after an old key of JD's (the keys `refused_key` refuses)
    let old = refused_keys();
    assert!(old.iter().any(|k| k == "emiel"), "refused_key keys were not read: {old:?}");
    for k in &old {
        if decks.contains_key(k) {
            bad.push(format!(
                "`{k}` is refused by refused_key but is a live deck key in my_decks.toml; rename the deck's key"
            ));
        }
        for rel in [
            format!("code/data/printings/{k}.txt"),
            format!("code/data/spellbook/{k}.json"),
            format!("code/data/plans/{k}.toml"),
            format!("documents/audit/{k}"),
        ] {
            if root.join(&rel).exists() {
                bad.push(format!(
                    "old deck key `{k}` (refused by refused_key) still names {rel}; `git mv` it to the deck's new key"
                ));
            }
        }
        if owned.contains_key(k) {
            bad.push(format!("old deck key `{k}` still has a `[deck.{k}]` table in code/data/ownership.toml; rename it to the deck's new key"));
        }
    }

    assert!(bad.is_empty(), "deck names do not follow the commander:\n  {}", bad.join("\n  "));
}
