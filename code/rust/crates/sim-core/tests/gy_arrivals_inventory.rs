//! Every place the source pushes a card straight into a graveyard vector (`.gy.push(`, `.gy.extend(`, `.gy.insert(`,
//! `.gy.append(`) instead of going through the routed arrival points (`zones::put_in_gy`, `mill`, `surveil_bin`,
//! `to_zone_card_inner`), classified by hand. A card that is "put into a graveyard from anywhere" has two rules the routed
//! points apply and a direct push does not: Darksteel and Blightsteel Colossus's replacement (shuffled into the library
//! instead) and the "its owner shuffles their graveyard into their library" trigger of Kozilek, Butcher of Truth and
//! Ulamog, the Infinite Gyre (`zones::gy_arrival`). The inventory bounds what skips them (named limit ELD-INV, proposed).
//!
//! `tests/gy_arrivals_inventory.txt`, one row per (source file, enclosing `fn`): `file | fn | count | class | note`.
//!   routed         the arrival helper itself
//!   resolved-spell an instant or sorcery card that resolved: never a card with either rule
//!   own-card       the card moves itself, or a named card with neither rule (the note says which)
//!   ticket         may move any card and is not routed (limit ELD-INV)
//! The test fails on a (file, fn) with no row, a count that changed, a row that no longer matches a site, and an unknown
//! class. `GY_INV_PRINT=<file>` writes the current rows, every one as `ticket`, to start the file.

use std::collections::BTreeMap;

const CLASSES: [&str; 4] = ["routed", "resolved-spell", "own-card", "ticket"];
const NEEDLES: [&str; 4] = [".gy.push(", ".gy.extend(", ".gy.insert(", ".gy.append("];

/// `text` with comments, string literals and char literals replaced by spaces (newlines kept)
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

/// (start of `fn name`, end of its body, name) for every fn in the blanked text
fn fns(s: &str) -> Vec<(usize, usize, String)> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut from = 0;
    while let Some(k) = s[from..].find("fn ") {
        let at = from + k;
        from = at + 3;
        if at > 0 && (b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_') {
            continue;
        }
        let name: String = s[at + 3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        if name.is_empty() {
            continue;
        }
        // the body: the first `{` after the signature (a `;` first means no body), to its matching brace
        let rest = &s[at..];
        let Some(open) = rest.find(['{', ';']) else { continue };
        if rest.as_bytes()[open] == b';' {
            continue;
        }
        let (mut depth, mut end) = (0i32, None);
        for (j, ch) in rest[open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(at + open + j);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(e) = end {
            out.push((at, e, name));
        }
    }
    out
}

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// (file under src/, enclosing fn) -> number of direct graveyard pushes
fn sites() -> BTreeMap<(String, String), usize> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    walk(&root, &mut files);
    files.sort();
    let mut out = BTreeMap::new();
    for f in files {
        let text = blank(&std::fs::read_to_string(&f).unwrap());
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().to_string();
        let all = fns(&text);
        for n in NEEDLES {
            let mut from = 0;
            while let Some(k) = text[from..].find(n) {
                let at = from + k;
                from = at + n.len();
                // the innermost fn that holds it
                let name = all
                    .iter()
                    .filter(|(s, e, _)| *s < at && at < *e)
                    .max_by_key(|(s, _, _)| *s)
                    .map_or("(outside any fn)".to_string(), |x| x.2.clone());
                *out.entry((rel.clone(), name)).or_insert(0) += 1;
            }
        }
    }
    out
}

#[test]
fn print_rows() {
    let Ok(path) = std::env::var("GY_INV_PRINT") else { return };
    let mut s = String::new();
    for ((file, name), n) in sites() {
        s += &format!("{file} | {name} | {n} | ticket |\n");
    }
    std::fs::write(path, s).unwrap();
}

#[test]
fn gy_arrivals_inventory_is_complete() {
    let now = sites();
    let mut rows: BTreeMap<(String, String), (usize, String)> = BTreeMap::new();
    for (n, line) in include_str!("gy_arrivals_inventory.txt").lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('|').map(str::trim).collect();
        assert!(f.len() >= 4, "line {}: file | fn | count | class [| note]", n + 1);
        let count: usize = f[2].parse().unwrap_or_else(|_| panic!("line {}: the count is a number", n + 1));
        assert!(CLASSES.contains(&f[3]), "line {}: class {:?} is none of {CLASSES:?}", n + 1, f[3]);
        if f[3] == "own-card" {
            assert!(f.get(4).is_some_and(|x| !x.is_empty()), "line {}: an own-card row needs a note", n + 1);
        }
        assert!(
            rows.insert((f[0].to_string(), f[1].to_string()), (count, f[3].to_string())).is_none(),
            "line {}: a second row for {} {}",
            n + 1,
            f[0],
            f[1]
        );
    }
    let mut bad = vec![];
    for (k, n) in &now {
        match rows.get(k) {
            None => bad.push(format!("{} :: {} has {n} direct graveyard push(es) and no row", k.0, k.1)),
            Some((c, _)) if c != n => bad.push(format!("{} :: {} has {n} (the row says {c})", k.0, k.1)),
            _ => {}
        }
    }
    for k in rows.keys() {
        if !now.contains_key(k) {
            bad.push(format!("{} :: {} has a row and no site (stale)", k.0, k.1));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
