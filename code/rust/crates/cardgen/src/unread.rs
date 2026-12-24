//! The unread-text check: Oracle coverage diagnostics and the ratchet over them. Reads the committed deck/card exports;
//! no network, exports or status changes. A finding is a review candidate, never proof that the code misses a clause.
//!
//! Two records per card, both in `cardgen/tests/fixtures/unread_known.json`:
//! - **strings**: every piece of Oracle text the compiler did not read, every [`missing_words`] candidate and every data
//!   fault. A finding that is no longer found fails too, so they shrink with each repair.
//! - **cards**: a review [`State`] and a [`Digest`] of the Oracle text, printed fields, tags, compiled abilities, enters
//!   rule, hook names and the card code's data, for every card. Notes are not part of it. A faulty or read card that
//!   leaves every deck keeps its entry (with no strings) until it comes back.
//!
//! **Regenerate the baseline** after reviewing what failed: `cardgen audit --unread --write-baseline`. It keeps the
//! review state of an unchanged card and sends a changed "read" card back to "unread". It never takes a card out of
//! "faulty" and never writes "read". A person settles one card with `cardgen audit --unread --mark CARD STATE`
//! ([`mark`]): after reading it clause by clause, or after repairing it. A merge conflict in the file is resolved by hand,
//! line by line.

use crate::audit::{Audit, engine_db_from};
use crate::cd::Cd;
use crate::dsl_parse;
use crate::export::{Inputs, card_record};
use crate::json::J;
use crate::re::is;
use serde::{Deserialize, Serialize};
use sim_core::cards::{CardDb, CardDef, Colors, EnterRule};
use sim_core::hooks::{CardImpl, EVENTS, Registry};
use sim_core::impls::common::AuraSpec;
use sim_core::tag::Tag;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The baseline file, from the project root.
pub const BASELINE: &str = "rust/crates/cardgen/tests/fixtures/unread_known.json";

/// What a card is made of. Text, printed fields and abilities are hashed; the short parts are kept readable, so a
/// failure can show what changed. All empty: a card that was in no deck when its entry was written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Digest {
    pub oracle: String,
    pub printed: String,
    pub tags: String,
    pub dsl: String,
    pub enters: String,
    pub hooks: String,
    /// the data the card's code holds beside its functions ([`code_data`])
    pub data: String,
}

impl Digest {
    pub fn is_empty(&self) -> bool {
        *self == Digest::default()
    }

    /// The components that differ, each as `name` or `name ('old' -> 'new')`.
    pub fn changes(&self, now: &Digest) -> Vec<String> {
        let readable = |n: &str, a: &str, b: &str| (a != b).then(|| format!("{n} ('{a}' -> '{b}')"));
        let hashed = |n: &str, a: &str, b: &str| (a != b).then(|| n.to_string());
        [
            hashed("Oracle text", &self.oracle, &now.oracle),
            hashed("printed fields", &self.printed, &now.printed),
            readable("tags", &self.tags, &now.tags),
            hashed("compiled dsl", &self.dsl, &now.dsl),
            readable("enters rule", &self.enters, &now.enters),
            readable("hooks", &self.hooks, &now.hooks),
            readable("card code data", &self.data, &now.data),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// a known open fault (`why` says which)
    Faulty,
    /// a person read every clause against the code and found no fault
    Read,
    /// neither
    #[default]
    Unread,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Faulty => "faulty",
            State::Read => "read",
            State::Unread => "unread",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reviewed {
    pub state: State,
    /// why it is faulty; `witness <file>::<test>` names an ignored test in `sim-core/tests/card_text_*.rs`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub why: Vec<String>,
    #[serde(flatten, skip_serializing_if = "Digest::is_empty")]
    pub digest: Digest,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Baseline {
    /// card -> findings
    pub strings: BTreeMap<String, BTreeSet<String>>,
    /// card -> review state and digest
    pub cards: BTreeMap<String, Reviewed>,
}

impl Baseline {
    pub fn parse(text: &str) -> Result<Baseline, String> {
        const BY_HAND: &str = "resolve it by hand, line by line (one line is one card: keep both sides' edits); taking one \
                               side and regenerating drops the other side's reviews";
        if text.lines().any(|l| l.starts_with("<<<<<<<") || l.starts_with(">>>>>>>")) {
            return Err(format!("unread baseline: merge conflict markers: {BY_HAND}"));
        }
        serde_json::from_str(text).map_err(|e| format!("unread baseline: {e}: {BY_HAND}"))
    }

    /// One card per line, so a diff names the cards; a blank line between them, so that two branches' edits of
    /// neighbouring cards merge.
    pub fn render(&self) -> String {
        fn block<V: Serialize>(map: &BTreeMap<String, V>) -> String {
            let line = |(k, v): (&String, &V)| {
                format!("  {}: {}", serde_json::to_string(k).unwrap(), serde_json::to_string(v).unwrap())
            };
            map.iter().map(line).collect::<Vec<_>>().join(",\n\n")
        }
        format!(
            "{{\n \"strings\": {{\n{}\n }},\n \"cards\": {{\n{}\n }}\n}}\n",
            block(&self.strings),
            block(&self.cards)
        )
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CardText {
    pub name: String,
    /// Owned-deck status when applicable, otherwise pool status; `deck_status` disambiguates shared cards.
    pub status: String,
    pub deck_status: BTreeMap<String, String>,
    pub note: String,
    pub decks: Vec<String>,
    /// "owned", "cEDH" (a t6 pool deck), "other pool"
    pub groups: BTreeSet<String>,
    pub origins: Vec<String>,
    pub oracle: String,
    /// Compiler candidates, including clauses delegated to tags and the mana system. Code-bearing cards must
    /// be checked by a person; a rule slot is not evidence that all the words in an ability are implemented.
    pub unread: Vec<String>,
    /// words of the text that the compiled abilities do not depend on
    pub missing: Vec<String>,
    pub data_faults: Vec<String>,
    pub code_review_required: bool,
    /// run by card code, hand tags or an override: the compiler candidates say little about what runs
    pub by_digest: bool,
    pub digest: Digest,
    /// filled from the baseline by [`annotate`]
    pub review: State,
    pub why: Vec<String>,
}

impl CardText {
    /// The findings the baseline holds for this card.
    pub fn findings(&self) -> BTreeSet<String> {
        self.unread.iter().chain(&self.missing).chain(&self.data_faults).cloned().collect()
    }
}

fn face(rec: &J) -> &J {
    rec.get("card_faces").and_then(J::as_arr).and_then(|f| f.first()).unwrap_or(rec)
}

fn data_faults(cd: &Cd, d: &CardDef, rec: &J) -> Vec<String> {
    let front = face(rec);
    let tl = front.s("type_line").or_else(|| rec.s("type_line")).unwrap_or("");
    let mut out = vec![];
    if tl.contains("Legendary") && !cd.tags.contains("leg") {
        out.push("legendary without leg tag".into());
    }
    let letters: String = [
        ("Creature", 'C'),
        ("Instant", 'I'),
        ("Sorcery", 'S'),
        ("Artifact", 'A'),
        ("Enchantment", 'E'),
        ("Planeswalker", 'P'),
        ("Land", 'L'),
    ]
    .iter()
    .filter(|(t, _)| tl.split('—').next().unwrap_or("").split_whitespace().any(|w| w == *t))
    .map(|(_, c)| *c)
    .collect();
    let set = |s: &str| s.chars().collect::<BTreeSet<_>>();
    if set(&letters) != set(&cd.types) {
        out.push(format!("types {} vs Oracle {tl} ({letters})", cd.types));
    }
    // For split cards the exported cost describes the front spell, while the record's cmc is the sum.
    if rec.s("layout") != Some("split") {
        if let Some(n) = rec.get("cmc").and_then(|v| match v {
            J::Int(i) => Some(*i as f64),
            J::Float(f) => Some(*f),
            _ => None,
        }) {
            if d.cmc as f64 != n {
                out.push(format!("mana value {} vs Oracle {n}", d.cmc));
            }
        }
    }
    for (key, actual) in [("power", cd.pow), ("toughness", cd.tgh)] {
        if cd.creature() {
            if let Some(n) = front.s(key).and_then(|s| s.parse::<i64>().ok()) {
                if actual != n {
                    out.push(format!("{key} {actual} vs Oracle {n}"));
                }
            }
        }
    }
    // The cache's slim face records often omit colours. An empty top-level colours list on a double-faced card
    // does not describe either face; do not manufacture a colour fault from absent face data.
    let color_record = if rec.get("card_faces").is_some() { front } else { rec };
    if color_record.get("colors").is_some() {
        let colors = color_record.strs("colors");
        let expected = Colors::from_letters(&colors.concat());
        if d.colors != expected && !d.kws.iter().any(|s| &**s == "devoid") && d.named.is_none() {
            out.push(format!("colours {:?} vs Oracle {:?}", d.colors, colors));
        }
    }
    out
}

/// Only exact delegated clauses with an identifiable live executor are covered here. A mana tag cannot cover
/// the rest of a land's text, and a draw tag cannot cover a life-loss clause.
fn delegated_covered(reader: &str, text: &str, cd: &Cd, d: &CardDef) -> bool {
    match reader {
        "keyword delegation" => {
            let k = text.to_lowercase();
            if matches!(
                k.as_str(),
                "flash"
                    | "infect"
                    | "convoke"
                    | "prowess"
                    | "defender"
                    | "changeling"
                    | "undying"
                    | "persist"
                    | "partner"
            ) {
                return d.kws.iter().any(|s| **s == k);
            }
            if is(r"^toxic \d+$", &k) {
                return cd
                    .dsl
                    .as_ref()
                    .is_some_and(|v| v.iter().any(|a| a.get("static").and_then(J::as_str) == Some("toxic")));
            }
            if is(r"^ward \{\d+\}$", &k) {
                return d.ward > 0;
            }
            false
        }
        "mana delegation" => {
            // Unconditional, tap-only production. Coloured filtering, depletion/sacrifice and spending conditions
            // require a code review even if the autotagger found produced_mana.
            is(
                r"^\{t\}: add (?:(?:\{[wubrgc]\})+|one mana of any color|two mana of any one color|three mana of any one color)$",
                text,
            ) && (d.land || d.tags.has(Tag::Rock) || d.tags.has(Tag::Dork))
        }
        "note" | "land delegation" => {
            (text == "~ enters tapped" && cd.tags.contains("t"))
                || (text.starts_with("as ~ enters, you may pay 2 life") && d.enters_rule.is_some())
                || (text == "~ enters tapped unless you control two or more basic lands"
                    && d.enters_rule == Some(EnterRule::Basics(2)))
        }
        _ => false,
    }
}

/// The land types a true fetch names, lower case, when the engine's table (`turn::true_fetch`, what its search follows
/// for the AI and a person) says what the card's own text says. Empty otherwise, so a wrong table keeps the findings.
fn fetch_types(name: &str, oracle: &str) -> Vec<&'static str> {
    let letters = sim_core::engine::turn::true_fetch(name).unwrap_or("");
    let types: Vec<&str> = letters
        .chars()
        .filter_map(|c| {
            [('W', "plains"), ('U', "island"), ('B', "swamp"), ('R', "mountain"), ('G', "forest")]
                .iter()
                .find(|x| x.0 == c)
                .map(|x| x.1)
        })
        .collect();
    let text = oracle.to_lowercase();
    let says = |a: &str, b: &str| {
        ["a", "an"].iter().any(|art| text.contains(&format!("search your library for {art} {a} or {b} card")))
    };
    match types[..] {
        [a, b] if says(a, b) || says(b, a) => types,
        _ => vec![],
    }
}

// ------------------------------------------------------------------ words the compiled abilities do not depend on

/// Creature, land and other subtypes named by any cached card, lower case.
fn subtypes(inp: &Inputs) -> BTreeSet<String> {
    // words that are also ordinary English in rules text
    const PLAIN: [&str; 7] = ["time", "lord", "case", "class", "role", "lesson", "point"];
    let mut out = BTreeSet::new();
    for name in inp.cache.names() {
        let Some(rec) = inp.cache.get(&name) else { continue };
        let faces = rec.get("card_faces").and_then(J::as_arr);
        for r in std::iter::once(rec).chain(faces.into_iter().flatten()) {
            for part in r.s("type_line").unwrap_or("").split("//") {
                if let Some((_, sub)) = part.split_once('—') {
                    out.extend(sub.split_whitespace().map(str::to_lowercase).filter(|w| !PLAIN.contains(&w.as_str())));
                }
            }
        }
    }
    out
}

/// The words that narrow what an ability touches: the vocabulary of [`missing_words`].
pub fn vocabulary(inp: &Inputs) -> fancy_regex::Regex {
    narrowing_words(&subtypes(inp))
}

fn narrowing_words(subtypes: &BTreeSet<String>) -> fancy_regex::Regex {
    let mut words: Vec<String> = [
        "white|blue|black|red|green|colorless|multicolored|monocolored",
        "non-?(?:token|land|creature|artifact|enchantment|basic|legendary|snow)|non-[a-z]+",
        "legendary|basic|snow|attacking|blocking|tapped|untapped|other|another|artifact|enchantment",
        "flying|trample|haste|vigilance|deathtouch|lifelink|first strike|double strike|menace|reach|hexproof|indestructible",
        "elves|wolves|dwarves|allies",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    words.extend(subtypes.iter().map(|s| format!("{}(?:e?s)?", fancy_regex::escape(s))));
    // longest first: "elves" before "elf", "non-human" before "human"
    words.sort_by_key(|w| std::cmp::Reverse(w.len()));
    fancy_regex::Regex::new(&format!(r"(?i)(?<![\w-])(?:{})(?![\w-])", words.join("|"))).unwrap()
}

/// The line with one word cut out, its article put right.
fn without(line: &str, start: usize, end: usize) -> String {
    let (mut head, tail) = (line[..start].to_string(), line[end..].trim_start());
    let vowel = tail.starts_with(['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U']);
    for (from, to) in if vowel { [("a ", "an "), ("A ", "An ")] } else { [("an ", "a "), ("An ", "A ")] } {
        if head == from || head.ends_with(&format!(" {from}")) {
            head.truncate(head.len() - from.len());
            head.push_str(to);
        }
    }
    format!("{head}{tail}")
}

/// The words of the text that the compiler's abilities do not depend on: each narrowing word is cut out of its line,
/// and the line compiled again. A word is reported when the abilities come out the same, or when one static ability of
/// the line comes out the same while another changes ("Nontoken creatures you control get +1/+1 and have vigilance":
/// the pump reads "Nontoken", the vigilance does not). A line the compiler reads nothing from is already a finding.
pub fn missing_words(
    name: &str,
    oracle: &str,
    types: &str,
    loyalty: Option<&str>,
    words: &fancy_regex::Regex,
) -> Vec<String> {
    missing_in(name, oracle, types, loyalty, words, false)
}

/// The "another" of a "Sacrifice another ..." cost: the engine never offers the source for a compiled sacrifice cost,
/// so nothing is lost with the word.
fn sacrifice_another(line: &str, start: usize, end: usize) -> bool {
    line[start..end].eq_ignore_ascii_case("another")
        && line[..start].to_lowercase().trim_end().ends_with("sacrifice")
        && line.find(':').is_some_and(|colon| colon > end)
}

/// [`missing_words`]; `resolves`: a `resolve` hook runs the spell, so its compiled spell lines are not what runs.
fn missing_in(
    name: &str,
    oracle: &str,
    types: &str,
    loyalty: Option<&str>,
    words: &fancy_regex::Regex,
    resolves: bool,
) -> Vec<String> {
    let compile = |line: &str| dsl_parse::compile_card_unread(name, line, types, loyalty).0;
    let text = crate::re::sub(r"\([^)]*\)", "", &dsl_parse::strip_name(oracle, name));
    let mut out = BTreeSet::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let found: Vec<_> = words.find_iter(line).filter_map(Result::ok).collect();
        if found.is_empty() {
            continue;
        }
        let base = compile(line);
        if base.is_empty() || resolves && base.iter().any(|a| a.get("type").and_then(J::as_str) == Some("spell")) {
            continue;
        }
        for m in found.into_iter().filter(|m| !sacrifice_another(line, m.start(), m.end())) {
            let other = compile(&without(line, m.start(), m.end()));
            let word = m.as_str().to_lowercase();
            if other == base {
                out.insert(format!("missing word: \"{word}\" changes no compiled ability: {line}"));
                continue;
            }
            for a in base.iter().filter(|a| a.contains("filter") && other.contains(a)) {
                let part = a.get("keyword").or_else(|| a.get("static")).and_then(J::as_str).unwrap_or("another");
                out.insert(format!("missing word: \"{word}\" is not in the {part} ability: {line}"));
            }
        }
    }
    out.into_iter().collect()
}

// ------------------------------------------------------------------ digests

/// JSON with its keys sorted, so the digest does not move when a table is written in another order.
fn canonical(v: &J) -> String {
    match v {
        J::Obj(o) => {
            let mut keys: Vec<_> = o.0.iter().map(|(k, v)| (k, canonical(v))).collect();
            keys.sort();
            format!("{{{}}}", keys.iter().map(|(k, v)| format!("{k:?}:{v}")).collect::<Vec<_>>().join(","))
        }
        J::Arr(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => crate::json::dumps(other, None, false),
    }
}

fn hash(s: &str) -> String {
    format!("{:016x}", crate::bulk::fnv1a64(s.as_bytes()))
}

/// Scryfall's rules text and printed values of every face (not its prices or legalities).
fn printed_text(rec: &J) -> String {
    const KEYS: [&str; 13] = [
        "name",
        "layout",
        "type_line",
        "oracle_text",
        "mana_cost",
        "cmc",
        "power",
        "toughness",
        "loyalty",
        "defense",
        "colors",
        "color_indicator",
        "keywords",
    ];
    let faces = rec.get("card_faces").and_then(J::as_arr);
    std::iter::once(rec)
        .chain(faces.into_iter().flatten())
        .map(|r| {
            KEYS.iter().filter_map(|k| r.get(k).map(|v| format!("{k}={}", canonical(v)))).collect::<Vec<_>>().join(";")
        })
        .collect::<Vec<_>>()
        .join("|")
}

/// Everything a card's registry entry holds that is not a function body and changes play: the pval number, an Aura's
/// values, a walker's loyalty costs and labels, and how each hook runs (the eight event masks). The slot names are in
/// the digest's `hooks`.
fn code_data(imp: Option<&CardImpl>) -> String {
    let Some(i) = imp else { return "-".into() };
    let mut out = vec![];
    if let Some(v) = i.pval {
        out.push(format!("pval={v}"));
    }
    if let Some(a) = i.aura {
        // every field by name, so that a new one stops the build here
        let AuraSpec {
            pow,
            tgh,
            kws,
            bonus,
            umbra,
            prot,
            target,
            on_etb,
            when_enters,
            host_ok,
            back,
            host_pick,
            host_dies,
            host_exiled,
            host,
            cast_target,
        } = *a;
        let has: Vec<&str> = [
            (bonus.is_some(), "bonus"),
            (on_etb.is_some(), "on_etb"),
            (when_enters.is_some(), "when_enters"),
            (host_ok.is_some(), "host_ok"),
            (host_pick.is_some(), "host_pick"),
            (host_dies.is_some(), "host_dies"),
            (umbra, "umbra"),
            (host_exiled, "host_exiled"),
            (cast_target, "cast_target"),
        ]
        .into_iter()
        .filter_map(|(yes, n)| yes.then_some(n))
        .collect();
        out.push(format!(
            "aura {pow:+}/{tgh:+} kws={} prot={prot} target={target} host={host:?} back={} [{}]",
            kws.join(","),
            back.unwrap_or("-"),
            has.join(",")
        ));
    }
    if let Some(w) = i.walker {
        let abilities: Vec<String> = w.iter().map(|a| format!("{:+} {}", a.delta, a.label)).collect();
        out.push(format!("walker {}", abilities.join(" | ")));
    }
    for (mask, bits) in [
        ("at_once", i.at_once),
        ("enter_trigger", i.enter_trigger),
        ("enter_queues", i.enter_queues),
        ("enter_setup", i.enter_setup),
        ("late", i.late),
        ("first", i.first),
        ("checks_on_trigger", i.checks_on_trigger),
        ("push_choice", i.push_choice),
    ] {
        if bits != 0 {
            let events: Vec<&str> = EVENTS.iter().filter(|(e, _)| bits >> (*e as u32) & 1 == 1).map(|x| x.1).collect();
            out.push(format!("{mask}={}", events.join(",")));
        }
    }
    if out.is_empty() { "-".into() } else { out.join("; ") }
}

fn digest(inp: &Inputs, cd: &Cd, rec: &J, hooks: &[String], imp: Option<&CardImpl>) -> Digest {
    let J::Obj(record) = card_record(cd, &inp.cache, inp.hooks.get(&cd.name)) else { unreachable!() };
    let part = |k: &str| record.get(k).map(canonical).unwrap_or_default();
    // not the card: where the record came from, the parser's leftovers, the bracket flag
    let other =
        ["tags", "bomb", "dsl", "enters_rule", "python_hooks", "spell_prio", "source", "unparsed", "game_changer"];
    let printed: Vec<String> = record
        .0
        .iter()
        .filter(|(k, _)| !other.contains(&k.as_str()))
        .map(|(k, v)| format!("{k}={}", canonical(v)))
        .collect();
    let mut tags: Vec<String> = cd.tag_string().split_whitespace().map(String::from).collect();
    tags.sort();
    if cd.bomb != 0 && !cd.tags.contains("bomb") {
        tags.push(format!("bomb={}", cd.bomb));
    }
    let mut hooks = hooks.to_vec();
    if let Some(h) = inp.hooks.get(&cd.name) {
        hooks.extend(h.events.iter().map(|e| format!("event {e}")));
        if h.prio {
            hooks.push("spell prio".into());
        }
    }
    hooks.sort();
    let enters = part("enters_rule");
    Digest {
        oracle: hash(&printed_text(rec)),
        printed: hash(&printed.join(";")),
        tags: tags.join(" "),
        dsl: hash(&part("dsl")),
        enters: if enters == "null" { "-".into() } else { enters },
        hooks: hooks.join(", "),
        data: code_data(imp),
    }
}

/// Every string literal of the engine's source (test modules and the test kit left out): a card named there has code
/// of its own even without a registry slot.
fn names_in_code(inp: &Inputs) -> Result<BTreeSet<String>, String> {
    fn walk(dir: &Path, out: &mut BTreeSet<String>) -> Result<(), String> {
        for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                walk(&p, out)?;
            } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("testkit.rs") {
                let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                let code = text.split("\n#[cfg(test)]").next().unwrap_or("");
                out.extend(crate::paths::string_literals(code));
            }
        }
        Ok(())
    }
    let mut out = BTreeSet::new();
    walk(&inp.project.root.join("rust/crates/sim-core/src"), &mut out)?;
    Ok(out)
}

/// Report every distinct card named in the committed exports, including commanders. Owned deck membership is
/// taken from decks.json; --mine is a filter, never a different definition of which clauses matter.
pub fn collect(
    inp: &Inputs,
    built: &BTreeMap<String, Cd>,
    mine: bool,
    deck: Option<&str>,
) -> Result<Vec<CardText>, String> {
    let raw = crate::data::read(&inp.project.data("cards.json"))?;
    let (db, reg) = engine_db_from(&raw)?;
    collect_with(inp, built, &db, &reg, mine, deck)
}

/// [`collect`] with the engine's card database and card-code registry given.
pub fn collect_with(
    inp: &Inputs,
    built: &BTreeMap<String, Cd>,
    db: &CardDb,
    reg: &Registry,
    mine: bool,
    deck: Option<&str>,
) -> Result<Vec<CardText>, String> {
    let text = crate::data::read(&inp.project.data("decks.json"))?;
    let decks: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let audit = Audit::new(inp, built)?;
    let words = vocabulary(inp);
    let named = names_in_code(inp)?;
    let mut membership: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut groups: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut owned = BTreeSet::new();
    for group in ["mine", "pool"] {
        if mine && group != "mine" {
            continue;
        }
        for dk in decks[group].as_array().ok_or(format!("decks.json: missing {group}"))? {
            let key = dk["key"].as_str().ok_or("deck without key")?;
            if deck.is_some_and(|s| !key.starts_with(s)) {
                continue;
            }
            if group == "mine" {
                owned.insert(key.to_string());
            }
            let label = match group {
                "mine" => "owned",
                _ if dk["tier"].as_str() == Some("t6") => "cEDH",
                _ => "other pool",
            };
            let cards = dk["cards"].as_array().ok_or("deck without cards")?;
            for n in
                cards.iter().filter_map(|v| v.as_str()).chain(dk["commander"].as_str()).chain(dk["commander2"].as_str())
            {
                membership.entry(n.into()).or_default().insert(key.into());
                groups.entry(n.into()).or_default().insert(label.into());
            }
        }
    }
    if membership.is_empty() {
        return Err("no decks matched --unread selection".into());
    }
    let mut out = vec![];
    for (name, decks) in membership {
        let cd = built.get(&name).ok_or(format!("{name}: missing card data"))?;
        let d = db.id(&name).map(|id| db.get(id)).ok_or(format!("{name}: absent from cards.json"))?;
        let rec = inp.cache.get(&name).ok_or(format!("{name}: absent from scryfall_cache.json (audit is offline)"))?;
        let front = face(rec);
        let front_text = front.s("oracle_text").or_else(|| rec.s("oracle_text")).unwrap_or("");
        let loyalty = cd.start_loyalty.as_deref();
        let mut oracle = front_text.to_string();
        let (compiled, residual) = dsl_parse::compile_card_unread(&name, front_text, &cd.types, loyalty);
        // only where the compiler's abilities are what runs (an override's own abilities are read in its digest)
        let imp = reg.get(d.id);
        let resolves = imp.is_some_and(|i| i.resolve.is_some());
        let mut missing = if cd.dsl.as_ref() == Some(&compiled) {
            missing_in(&name, front_text, &cd.types, loyalty, &words, resolves)
        } else {
            vec![]
        };
        let fetched = fetch_types(&name, front_text);
        missing.retain(|m| !fetched.iter().any(|t| m.starts_with(&format!("missing word: \"{t}\" "))));
        let mut cp = crate::paths::card_paths(d, imp, "", false, None);
        let default_land = imp.is_some_and(sim_core::impls::t6_lands::is_default_land_etb);
        if default_land {
            cp.rule.retain(|s| *s != "land_etb");
        }
        let code = !cp.rule.is_empty() || !cp.ai.is_empty() || d.named.is_some() || d.repl.is_some();
        let mut hooks: Vec<String> = cp.rule.iter().chain(&cp.ai).map(|s| s.to_string()).collect();
        for (there, label) in [(d.named.is_some(), "named effect"), (d.repl.is_some(), "replacement")] {
            if there {
                hooks.push(label.into());
            }
        }
        let in_code = named.contains(&name);
        if in_code {
            hooks.push("named in engine code".into());
        }
        let edited = inp.overrides.iter().any(|(n, e)| {
            *n == name
                && (e.is_override()
                    || !e.add_tags.is_empty()
                    || !e.pool_add_tags.is_empty()
                    || !e.pool_remove_tags.is_empty()
                    || e.kws.is_some()
                    || e.ward.is_some()
                    || e.loyalty.is_some())
        });
        let by_digest = code || in_code || edited || cd.source == "manual" || cd.pool_override;
        let mut origins = vec![];
        if code {
            origins.push(format!("hand-written code (rule: {}; AI: {})", cp.rule.join(","), cp.ai.join(",")));
        }
        if !cp.dsl.is_empty() {
            origins.push(format!("compiled: {}", cp.dsl.join(",")));
        }
        if !cp.tags.is_empty() {
            origins.push(format!("tag: {}", cp.tags.join(",")));
        }
        if !cd.tags.is_empty() {
            origins.push(format!("all tags (includes AI hints): {}", cd.tag_string()));
        }
        if cd.land() {
            origins.push("land default / mana system".into());
        }
        if origins.is_empty() {
            origins.push("body / keywords only".into());
        }
        let searched = |u: &str| !fetched.is_empty() && u.starts_with(&format!("{} [unread:", fetched.join(" or ")));
        let mut unread: Vec<String> = residual
            .into_iter()
            .filter(|u| !delegated_covered(u.reader, &u.text, cd, d))
            .filter(|u| !(u.reader == "search filter" && searched(&u.text)))
            .map(|u| format!("{}: {}", u.reader, u.text))
            .collect();
        if let Some(faces) = rec.get("card_faces").and_then(J::as_arr) {
            for back in faces.iter().skip(1) {
                let label = back.s("name").unwrap_or("back face");
                let text = back.s("oracle_text").unwrap_or("");
                oracle.push_str(&format!("\n// {label}\n{text}"));
                for clause in crate::dsl_parse::strip_name(text, label).lines().map(str::trim).filter(|s| !s.is_empty())
                {
                    unread.push(format!("back face review ({label}): {clause}"));
                }
            }
        }
        unread.sort();
        unread.dedup();
        let deck_status = decks.iter().map(|k| (k.clone(), audit.card_status(&name, owned.contains(k)).0)).collect();
        let (status, note) = audit.card_status(&name, decks.iter().any(|k| owned.contains(k)));
        let mut faults = data_faults(cd, d, rec);
        // without the note's words: rewording a note is not a new finding
        if matches!(status.as_str(), "Full" | "Full-auto")
            && is(
                r"(?i)\b(?:not modeled|not modelled|unmodeled|unmodelled|not implemented|ignored|omitted|missing|approximation|approximate|simplified|known gap|limits?)\b",
                &note,
            )
        {
            faults.push(format!("status/note review: {status}, but its note names a gap or limit"));
        }
        out.push(CardText {
            digest: digest(inp, cd, rec, &hooks, imp),
            groups: groups.remove(&name).unwrap_or_default(),
            name,
            status,
            deck_status,
            note,
            decks: decks.into_iter().collect(),
            origins,
            oracle,
            unread,
            missing,
            data_faults: faults,
            code_review_required: code,
            by_digest,
            review: State::Unread,
            why: vec![],
        });
    }
    Ok(out)
}

/// A token of a Rust source file, as far as finding ignored tests needs: comments and spaces are gone, and a literal's
/// content can't be taken for code.
#[derive(Debug, PartialEq)]
enum Tok {
    Word(String),
    Punct(char),
    Literal,
}

fn tokens(src: &str) -> Vec<Tok> {
    let s: Vec<char> = src.chars().collect();
    let at = |i: usize| s.get(i).copied().unwrap_or('\0');
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let (mut i, mut out) = (0, vec![]);
    while i < s.len() {
        let c = s[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && at(i + 1) == '/' {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && at(i + 1) == '*' {
            let mut depth = 0;
            while i < s.len() {
                if at(i) == '/' && at(i + 1) == '*' {
                    (depth, i) = (depth + 1, i + 2);
                } else if at(i) == '*' && at(i + 1) == '/' {
                    (depth, i) = (depth - 1, i + 2);
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if c == '"' || c == '\'' && (at(i + 1) == '\\' || at(i + 2) == '\'') {
            i += 1;
            while i < s.len() && s[i] != c {
                i += if s[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
            out.push(Tok::Literal);
        } else if word(c) {
            let start = i;
            while word(at(i)) {
                i += 1;
            }
            let w: String = s[start..i].iter().collect();
            let hashes = (i..).take_while(|&j| at(j) == '#').count();
            if matches!(w.as_str(), "r" | "br" | "cr") && at(i + hashes) == '"' {
                i += hashes + 1; // a raw string ends at a quote followed by as many #
                while i < s.len() && !(s[i] == '"' && (1..=hashes).all(|k| at(i + k) == '#')) {
                    i += 1;
                }
                i += hashes + 1;
                out.push(Tok::Literal);
            } else {
                out.push(Tok::Word(w));
            }
        } else {
            out.push(Tok::Punct(c));
            i += 1;
        }
    }
    out
}

/// The ignored tests of a source file: a `fn` under an `ignore` attribute (or a `cfg_attr` that ignores it), and the
/// name given to an `open!` macro.
fn ignored_tests(src: &str) -> Vec<String> {
    let t = tokens(src);
    let is = |i: usize, c: char| t.get(i) == Some(&Tok::Punct(c));
    let word = |i: usize| match t.get(i) {
        Some(Tok::Word(w)) => Some(w.as_str()),
        _ => None,
    };
    // the index past the bracket that closes the one opening at i
    let past = |mut i: usize| {
        let mut depth = 0;
        while i < t.len() {
            match t[i] {
                Tok::Punct('(' | '[' | '{') => depth += 1,
                Tok::Punct(')' | ']' | '}') => depth -= 1,
                _ => {}
            }
            i += 1;
            if depth == 0 {
                break;
            }
        }
        i
    };
    let (mut i, mut ignored, mut out) = (0, false, vec![]);
    while i < t.len() {
        if is(i, '#') && is(i + 1, '[') {
            let end = past(i + 1);
            let has_ignore = (i + 3..end).any(|j| word(j) == Some("ignore"));
            ignored |= word(i + 2) == Some("ignore") || word(i + 2) == Some("cfg_attr") && has_ignore;
            i = end;
            continue;
        }
        match word(i) {
            Some("open") if is(i + 1, '!') => out.extend(word(i + 3).map(String::from)),
            Some("fn") if ignored => out.extend(word(i + 1).map(String::from)),
            _ => {}
        }
        match word(i) {
            Some("pub") if is(i + 1, '(') => i = past(i + 1),
            Some("pub" | "async" | "unsafe" | "const") => i += 1,
            _ => {
                ignored = false;
                i += 1;
            }
        }
    }
    out
}

/// The open (ignored) tests in `sim-core/tests/card_text_*.rs`, each as `file::test`.
pub fn open_tests(root: &Path) -> Result<BTreeSet<String>, String> {
    let dir: PathBuf = root.join("rust/crates/sim-core/tests");
    let mut out = BTreeSet::new();
    for e in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let p = e.map_err(|e| e.to_string())?.path();
        let Some(file) = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".rs")) else { continue };
        if !file.starts_with("card_text_") {
            continue;
        }
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        out.extend(ignored_tests(&text).into_iter().map(|test| format!("{file}::{test}")));
    }
    Ok(out)
}

/// The witness a `why` line names.
fn witness(why: &str) -> Option<&str> {
    why.strip_prefix("witness ").filter(|w| !w.contains(' '))
}

/// What a witness that is no longer open leaves behind, until a person settles the card.
const GONE: &str = " is gone: check and edit by hand";

/// The command that settles a card.
fn settle_command(name: &str, state: &str) -> String {
    format!("cardgen audit --unread --mark \"{name}\" {state}")
}

/// The ratchet over every card of every deck: what must be reviewed, and what must leave the baseline. Empty: passes.
pub fn check(cards: &[CardText], base: &Baseline, open: &BTreeSet<String>) -> Vec<String> {
    let mut out = vec![];
    let none = BTreeSet::new();
    for c in cards {
        let name = &c.name;
        let now = c.findings();
        let known = base.strings.get(name).unwrap_or(&none);
        out.extend(now.difference(known).map(|s| format!("{name} | new: {s}")));
        out.extend(
            known.difference(&now).map(|s| format!("{name} | no longer found, remove it from the baseline: {s}")),
        );
        let Some(r) = base.cards.get(name) else {
            out.push(format!("{name} | no reviewed digest"));
            continue;
        };
        if r.digest.is_empty() {
            out.push(format!(
                "{name} | now in a deck, and its entry counts: {} ({})",
                r.state.name(),
                r.why.join("; ")
            ));
        } else {
            let changed = r.digest.changes(&c.digest);
            if !changed.is_empty() {
                let mut line = format!("{name} | changed since its digest was reviewed: {}", changed.join(", "));
                if r.state == State::Faulty {
                    let how = settle_command(name, "read");
                    line += &format!("; it is faulty: if this repairs it, `{how}`");
                }
                out.push(line);
            }
        }
        if r.state == State::Faulty && r.why.is_empty() {
            out.push(format!("{name} | faulty with no reason given"));
        }
        let settle = || {
            format!(
                "if the fault is repaired, remove it from the baseline with `{}`; if not, `{} --why TEXT`",
                settle_command(name, "read"),
                settle_command(name, "faulty")
            )
        };
        for w in &r.why {
            if let Some(w) = witness(w).filter(|w| !open.contains(*w)) {
                out.push(format!("{name} | witness {w} is no longer an open test: {}", settle()));
            } else if w.ends_with(GONE) {
                out.push(format!("{name} | {w}: {}", settle()));
            }
        }
    }
    let names: BTreeSet<&String> = cards.iter().map(|c| &c.name).collect();
    let kept = |n: &String| base.cards.get(n).is_some_and(|r| r.state != State::Unread);
    let gone: BTreeSet<&String> =
        base.strings.keys().chain(base.cards.keys().filter(|n| !kept(n))).filter(|n| !names.contains(n)).collect();
    out.extend(gone.iter().map(|n| format!("{n} | in no deck any more, remove it from the baseline")));
    out
}

/// A review carried into a new baseline: a faulty card stays faulty (a witness that is gone stays as a reason).
fn carried(mut r: Reviewed, open: &BTreeSet<String>) -> Reviewed {
    if r.state != State::Faulty {
        r.why.clear();
    }
    for w in &mut r.why {
        if let Some(t) = witness(w).filter(|t| !open.contains(*t)) {
            *w = format!("witness {t}{GONE}");
        }
    }
    r
}

/// The baseline for the cards as they are now, keeping the reviews that still hold (see the module doc).
pub fn regenerate(cards: &[CardText], old: &Baseline, open: &BTreeSet<String>) -> Baseline {
    let mut out = Baseline::default();
    for c in cards {
        let now = c.findings();
        if !now.is_empty() {
            out.strings.insert(c.name.clone(), now);
        }
        let mut r = old.cards.get(&c.name).cloned().unwrap_or_default();
        if r.state == State::Read && r.digest != c.digest {
            r.state = State::Unread;
        }
        r = carried(r, open);
        r.digest = c.digest.clone();
        out.cards.insert(c.name.clone(), r);
    }
    // a card in no deck keeps a review somebody made, for when it comes back
    for (name, r) in &old.cards {
        if r.state != State::Unread && !out.cards.contains_key(name) {
            out.cards.insert(name.clone(), carried(r.clone(), open));
        }
    }
    out
}

/// A person's word on one card, and nothing else changes. `read` and `unread` are refused while a witness it names is
/// still open; `faulty` needs a reason, which is added to the card's (a gone witness's line is dropped). A card that is
/// in no deck can only be marked faulty or unread.
pub fn mark(
    cards: &[CardText],
    base: &Baseline,
    open: &BTreeSet<String>,
    name: &str,
    state: State,
    why: Option<&str>,
) -> Result<Baseline, String> {
    let mut out = base.clone();
    let card = cards.iter().find(|c| c.name == name);
    let mut r = out.cards.get(name).cloned().unwrap_or_default();
    let why = why.map(str::trim).filter(|w| !w.is_empty());
    if state == State::Faulty {
        let why = why.ok_or("marking a card faulty needs --why TEXT")?;
        if let Some(w) = witness(why).filter(|w| !open.contains(*w)) {
            return Err(format!("{w} is not an open test"));
        }
        r.why.retain(|w| !w.ends_with(GONE) && w != why);
        r.why.push(why.into());
    } else {
        if why.is_some() {
            return Err("--why goes with faulty".into());
        }
        if let Some(w) = r.why.iter().filter_map(|w| witness(w)).find(|w| open.contains(*w)) {
            return Err(format!("{name}: witness {w} is still open: repair the card and un-ignore the test first"));
        }
        r.why.clear();
    }
    r.state = state;
    match card {
        Some(c) => {
            r.digest = c.digest.clone();
            let now = c.findings();
            if now.is_empty() {
                out.strings.remove(name);
            } else {
                out.strings.insert(name.into(), now);
            }
        }
        None if state == State::Read => {
            return Err(format!("{name} is in no deck: there is nothing to read it against"));
        }
        None => {
            out.strings.remove(name);
        }
    }
    if card.is_none() && state == State::Unread {
        out.cards.remove(name);
    } else {
        out.cards.insert(name.into(), r);
    }
    Ok(out)
}

/// Put each card's review state on it. A "read" card that changed since it was read is not read.
pub fn annotate(cards: &mut [CardText], base: &Baseline) {
    for c in cards {
        if let Some(r) = base.cards.get(&c.name) {
            c.review = if r.state == State::Read && r.digest != c.digest { State::Unread } else { r.state };
            c.why = r.why.clone();
        }
    }
}

/// The review states per group of decks. A card played in two groups counts in both.
pub fn counts(cards: &[CardText]) -> String {
    let mut out = format!(
        "\nReview states (faulty / read / unread)\n{:<12}{:>28}{:>28}\n",
        "", "code, tags or override", "compiler alone"
    );
    for group in ["owned", "cEDH", "other pool", "all"] {
        let mut row = format!("{group:<12}");
        for by_digest in [true, false] {
            let n = |s: State| {
                let of = |c: &&CardText| {
                    c.by_digest == by_digest && c.review == s && (group == "all" || c.groups.contains(group))
                };
                cards.iter().filter(of).count()
            };
            let cell = format!("{} / {} / {}", n(State::Faulty), n(State::Read), n(State::Unread));
            row.push_str(&format!("{cell:>28}"));
        }
        out.push_str(&row);
        out.push('\n');
    }
    out
}

pub fn report(cards: &[CardText]) -> String {
    let mut out = format!(
        "Oracle coverage: {} distinct cards; {} run by code, tags or an override; {} with compiler candidates; {} need code review.\nCompiler candidates are not confirmed defects in handwritten implementations.\n",
        cards.len(),
        cards.iter().filter(|c| c.by_digest).count(),
        cards.iter().filter(|c| !c.unread.is_empty()).count(),
        cards.iter().filter(|c| c.code_review_required).count()
    );
    for c in cards {
        out.push_str(&format!(
            "\n{} | {} | decks: {}\n  origin: {}\n  note: {}\n",
            c.name,
            c.status,
            c.decks.join(", "),
            c.origins.join("; "),
            c.note
        ));
        out.push_str(&format!(
            "  status by deck: {}\n",
            c.deck_status.iter().map(|(k, s)| format!("{k}: {s}")).collect::<Vec<_>>().join("; ")
        ));
        let why = if c.why.is_empty() { String::new() } else { format!(" ({})", c.why.join("; ")) };
        out.push_str(&format!("  review: {}{why}\n", c.review.name()));
        if c.code_review_required {
            out.push_str("  REVIEW: compare every clause with handwritten code\n");
        }
        for u in &c.unread {
            out.push_str(&format!("  unread candidate: {u}\n"));
        }
        for f in &c.missing {
            out.push_str(&format!("  {f}\n"));
        }
        for f in &c.data_faults {
            out.push_str(&format!("  data/note candidate: {f}\n"));
        }
    }
    out.push_str(&counts(cards));
    out
}
