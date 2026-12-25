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
//! review state of an unchanged card and sends a "read" card with a change or a new finding back to "unread". It never
//! takes a card out of "faulty", never drops a reason and never writes "read". A person settles one card: `--mark CARD
//! --repaired REASON` takes one named reason away ([`repaired`]), and `--mark CARD read|unread|faulty` ([`mark`]) says
//! what the card is; "read" and "unread" are refused while a reason is left. A merge conflict in the file is resolved by
//! hand, one line per card.

use crate::audit::{Audit, engine_db_from};
use crate::cd::Cd;
use crate::dsl_parse;
use crate::export::{Inputs, card_record};
use crate::json::J;
use crate::re::is;
use serde::de::{Deserializer, Error as _, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use sim_core::cards::{CardDb, CardDef, Colors, EnterRule};
use sim_core::hooks::{CardImpl, EVENTS, Registry};
use sim_core::impls::common::AuraSpec;
use sim_core::tag::Tag;
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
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
    /// a "read" card in no deck: the hashes of the findings it was read with, its strings being gone
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seen: Vec<String>,
    #[serde(flatten, skip_serializing_if = "Digest::is_empty")]
    pub digest: Digest,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Baseline {
    /// card -> findings
    #[serde(deserialize_with = "one_line_each")]
    pub strings: BTreeMap<String, BTreeSet<String>>,
    /// card -> review state and digest
    #[serde(deserialize_with = "one_line_each")]
    pub cards: BTreeMap<String, Reviewed>,
}

/// A map that refuses a name written twice: a plain map keeps the last line and drops the other unsaid.
fn one_line_each<'de, D: Deserializer<'de>, V: Deserialize<'de>>(d: D) -> Result<BTreeMap<String, V>, D::Error> {
    struct OneLineEach<V>(PhantomData<V>);
    impl<'de, V: Deserialize<'de>> Visitor<'de> for OneLineEach<V> {
        type Value = BTreeMap<String, V>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("one line per card")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((name, value)) = map.next_entry::<String, V>()? {
                if out.contains_key(&name) {
                    return Err(A::Error::custom(format!("{name} is on two lines")));
                }
                out.insert(name, value);
            }
            Ok(out)
        }
    }
    d.deserialize_map(OneLineEach(PhantomData))
}

impl Baseline {
    pub fn parse(text: &str) -> Result<Baseline, String> {
        const BY_HAND: &str = "resolve it by hand, line by line: one line per card in each block, and where both sides edited a card \
                               combine the reasons of both on its one line; taking one side and regenerating drops the \
                               other side's reviews";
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
    /// the name the card cache gives it (the full name of a double-faced card that a deck lists by its front face)
    pub known_as: String,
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

/// Cards whose `resolve` hook runs the compiled spell (`dsl::resolve_spell`), so their spell lines are what runs. The
/// test `every_hook_that_runs_the_compiled_spell_is_listed` compares this with the engine's source.
pub const DELEGATES: [&str; 3] = ["Baleful Mastery", "Cornered by Black Mages", "Damn"];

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
        let resolves = imp.is_some_and(|i| i.resolve.is_some()) && !DELEGATES.contains(&name.as_str());
        let mut missing = if cd.dsl.as_ref() == Some(&compiled) {
            missing_in(&name, front_text, &cd.types, loyalty, &words, resolves)
        } else {
            vec![]
        };
        // the engine's table of fetch lands holds the types the search line prints; other lines keep their words
        let fetched = fetch_types(&name, front_text);
        let in_search = |m: &str| m.to_lowercase().contains("search your library");
        missing.retain(|m| !in_search(m) || !fetched.iter().any(|t| m.starts_with(&format!("missing word: \"{t}\" "))));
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
            known_as: rec.s("name").unwrap_or(&name).to_string(),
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
            if w == "r" && hashes == 1 && word(at(i + 1)) {
                i += 1; // a raw identifier: `r#name` is the name
                continue;
            }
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

/// The ignored tests of a source file, each with its modules (`mod::test`, as the test binary lists it): a `fn` under an
/// `ignore` attribute (or a `cfg_attr` that ignores it), and the name given to an `open!` macro.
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
    let mut braces: Vec<Option<&str>> = vec![]; // one per open brace: the module's name, if a module's
    while i < t.len() {
        let named = |braces: &[Option<&str>], name: &str| {
            braces.iter().flatten().chain([&name]).copied().collect::<Vec<_>>().join("::")
        };
        if is(i, '{') {
            braces.push(if i >= 2 && word(i - 2) == Some("mod") { word(i - 1) } else { None });
        } else if is(i, '}') {
            braces.pop();
        }
        if is(i, '#') && is(i + 1, '[') {
            let end = past(i + 1);
            let has_ignore = (i + 3..end).any(|j| word(j) == Some("ignore"));
            ignored |= word(i + 2) == Some("ignore") || word(i + 2) == Some("cfg_attr") && has_ignore;
            i = end;
            continue;
        }
        match word(i) {
            Some("open") if is(i + 1, '!') => out.extend(word(i + 3).map(|n| named(&braces, n))),
            Some("fn") if ignored => out.extend(word(i + 1).map(|n| named(&braces, n))),
            _ => {}
        }
        match word(i) {
            Some("pub") if is(i + 1, '(') => i = past(i + 1), // (no braces inside)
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

/// The rest of a `why` line that starts with the word "witness", however it is spaced or capitalised.
fn witness_words(why: &str) -> Option<Vec<&str>> {
    let mut words = why.split_whitespace();
    words.next()?.eq_ignore_ascii_case("witness").then(|| words.collect())
}

/// The witness a `why` line names.
fn witness(why: &str) -> Option<&str> {
    match witness_words(why)?[..] {
        [test] => Some(test),
        _ => None,
    }
}

/// What a witness that is no longer open leaves behind, until a person settles the card.
const GONE: &str = " is gone: check and edit by hand";

/// What a gone witness's line becomes once a person has marked the card again.
const FORMER: &str = "the fault of the former witness ";

/// The test a `why` line speaks of: as a witness, or in the words a witness that was gone left behind.
fn named(why: &str) -> Option<&str> {
    let gone = || why.strip_prefix("witness ")?.strip_suffix(GONE);
    witness(why).or_else(gone).or_else(|| why.strip_prefix(FORMER).filter(|w| !w.contains(' ')))
}

/// The open test a `why` line stands for, in whatever words: a gone witness that is open again counts as before.
fn held<'a>(why: &str, open: &'a BTreeSet<String>) -> Option<&'a str> {
    let name = named(why)?;
    open.get(name).or_else(|| open.iter().find(|t| t.eq_ignore_ascii_case(name))).map(String::as_str)
}

/// `s` as one word of a shell command line: in double quotes when nothing in it means something there, else in single
/// quotes.
fn quoted(s: &str) -> String {
    if s.contains(['"', '$', '`', '\\', '!']) { format!("'{}'", s.replace('\'', r"'\''")) } else { format!("\"{s}\"") }
}

/// The command that settles a card.
pub fn settle_command(name: &str, state: &str) -> String {
    format!("cardgen audit --unread --mark {} {state}", quoted(name))
}

/// The command that takes one repaired reason away. It names the reason by its text: a number would be another
/// reason's as soon as one before it went.
fn repaired_command(name: &str, reason: &str) -> String {
    format!("cardgen audit --unread --mark {} --repaired {}", quoted(name), quoted(reason))
}

/// A card's reasons.
pub fn listed(why: &[String]) -> String {
    why.iter().map(|w| format!("\n    - {w}")).collect()
}

/// A card's reasons, each with the command that takes it away once it is repaired; an open test has none.
fn commands(name: &str, why: &[String], open: &BTreeSet<String>) -> String {
    let line = |w: &String| match held(w, open) {
        Some(_) => format!("\n    - {w}\n      (its test is open: repair the card first)"),
        None => format!("\n    - {w}\n      {}", repaired_command(name, w)),
    };
    why.iter().map(line).collect()
}

/// The front face of a name.
fn front(name: &str) -> &str {
    name.split(" // ").next().unwrap_or(name)
}

/// The front face of a name in any letter case.
fn loose_front(name: &str) -> String {
    front(name).to_lowercase()
}

/// The entry that holds a card's review: under its name, or under another form of it (its front face, the full name of a
/// double-faced card, the card cache's own name), or one of these in another letter case.
pub fn entry_key<'a>(entries: &'a BTreeMap<String, Reviewed>, name: &str, known_as: &str) -> Option<&'a String> {
    let exact = |n: &str| entries.get_key_value(n).map(|x| x.0);
    let face = |n: &str| entries.keys().find(|k| front(k) == front(n));
    let loose = |n: &str| {
        let want = loose_front(n);
        entries.keys().find(|k| loose_front(k) == want)
    };
    exact(name)
        .or_else(|| exact(known_as))
        .or_else(|| face(name))
        .or_else(|| face(known_as))
        .or_else(|| loose(name))
        .or_else(|| loose(known_as))
}

/// The card a person means by `asked`, as the decks or the entries name it: exact, then front face, then in any case,
/// then by the card cache's own name (`cached`), which also names a card that has no entry yet.
pub fn resolve_name(cards: &[CardText], base: &Baseline, asked: &str, cached: Option<&str>) -> Option<String> {
    let names = || cards.iter().map(|c| c.name.as_str()).chain(base.cards.keys().map(String::as_str));
    let loose = |n: &str| n.trim().to_lowercase();
    let find = |want: &str| {
        names()
            .find(|n| *n == want)
            .or_else(|| names().find(|n| front(n) == front(want)))
            .or_else(|| names().find(|n| loose(n) == loose(want)))
            .or_else(|| names().find(|n| loose(front(n)) == loose(front(want))))
            .map(String::from)
    };
    find(asked).or_else(|| cached.map(|c| find(c).unwrap_or_else(|| c.to_string())))
}

/// The findings of a card that its entry has not seen: neither in the baseline's strings, nor, for a "read" card that
/// was in no deck, among those it was read with.
fn new_findings(c: &CardText, key: Option<&String>, base: &Baseline) -> Vec<String> {
    let known = |f: &String| {
        [Some(&c.name), key].into_iter().flatten().any(|k| base.strings.get(k).is_some_and(|s| s.contains(f)))
            || key.and_then(|k| base.cards.get(k)).is_some_and(|r| r.seen.contains(&hash(f)))
    };
    c.findings().into_iter().filter(|f| !known(f)).collect()
}

/// The ratchet over every card of every deck: what must be reviewed, and what must leave the baseline. Empty: passes.
pub fn check(cards: &[CardText], base: &Baseline, open: &BTreeSet<String>) -> Vec<String> {
    let mut out = vec![];
    let none = BTreeSet::new();
    let names: BTreeSet<&String> = cards.iter().map(|c| &c.name).collect();
    let mut by_front: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    for k in base.cards.keys() {
        by_front.entry(loose_front(k)).or_default().push(k);
    }
    let mut used = BTreeSet::new();
    for c in cards {
        let name = &c.name;
        let key = entry_key(&base.cards, name, &c.known_as);
        used.extend(key);
        let now = c.findings();
        let known = base.strings.get(name).unwrap_or(&none);
        out.extend(new_findings(c, key, base).iter().map(|s| format!("{name} | new: {s}")));
        out.extend(
            known.difference(&now).map(|s| format!("{name} | no longer found, remove it from the baseline: {s}")),
        );
        let Some((key, r)) = key.map(|k| (k, &base.cards[k])) else {
            out.push(format!("{name} | no reviewed digest"));
            continue;
        };
        let fronts = BTreeSet::from([loose_front(name), loose_front(&c.known_as)]);
        let others = fronts.iter().filter_map(|f| by_front.get(f)).flatten();
        for other in others.filter(|k| **k != key && !names.contains(**k)) {
            out.push(format!("{name} | two entries: \"{key}\" and \"{other}\": put their reasons on one line"));
        }
        if key != name {
            out.push(format!(
                "{name} | its entry is under \"{key}\", {} ({}): `--write-baseline` moves it",
                r.state.name(),
                r.why.join("; ")
            ));
        }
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
                    line += &format!(
                        "; it is faulty: take each reason this repairs away with its command, and once none is left \
                         read it and `{}`. Reasons:{}",
                        settle_command(name, "read"),
                        commands(name, &r.why, open)
                    );
                }
                out.push(line);
            }
        }
    }
    for (name, r) in &base.cards {
        if r.state == State::Faulty && r.why.is_empty() {
            out.push(format!("{name} | faulty with no reason given"));
        }
        if r.state != State::Faulty && !r.why.is_empty() {
            out.push(format!(
                "{name} | {}, but reasons are left: mark it faulty (`{} --why TEXT`) or take each away with its \
                 command. Reasons:{}",
                r.state.name(),
                settle_command(name, "faulty"),
                commands(name, &r.why, open)
            ));
        }
        for w in r.why.iter().filter(|w| held(w, open).is_none()) {
            let settle = || {
                let read = settle_command(name, "read");
                let read = if names.contains(name) {
                    format!("read the card and `{read}`")
                } else {
                    format!("it is unread: it is in no deck, so it can't be read until a deck holds it (then `{read}`)")
                };
                format!(
                    "if that fault is repaired, run\n      {}\n    if not, `{} --why TEXT`. Once no reason is left, \
                     {read}. Reasons:{}",
                    repaired_command(name, w),
                    settle_command(name, "faulty"),
                    listed(&r.why)
                )
            };
            if let Some(t) = witness(w) {
                out.push(format!("{name} | witness {t} is no longer an open test: {}", settle()));
            } else if w.ends_with(GONE) {
                out.push(format!("{name} | {w}: {}", settle()));
            } else if witness_words(w).is_some() {
                out.push(format!("{name} | \"{w}\" starts with \"witness\" and names no open test: {}", settle()));
            }
        }
    }
    let faulty = base.cards.values().filter(|r| r.state == State::Faulty);
    let claimed: BTreeSet<&str> = faulty.flat_map(|r| r.why.iter().filter_map(|w| held(w, open))).collect();
    out.extend(open.iter().filter(|w| !claimed.contains(w.as_str())).map(|w| {
        format!("witness {w} | an open test that no faulty entry names: `--mark CARD faulty --why \"witness {w}\"`")
    }));
    // a card in no deck: its findings go; its entry stays when somebody reviewed it
    let kept = |n: &String| base.cards.get(n).is_some_and(|r| r.state != State::Unread || !r.why.is_empty());
    let with_strings = base.strings.keys().filter(|n| !names.contains(n));
    out.extend(with_strings.map(|n| format!("{n} | in no deck any more, remove its findings from the baseline")));
    let unreviewed = base.cards.keys().filter(|n| !names.contains(n) && !used.contains(n) && !kept(n));
    out.extend(
        unreviewed
            .filter(|n| !base.strings.contains_key(*n))
            .map(|n| format!("{n} | in no deck any more and reviewed by nobody: `--write-baseline` drops its digest")),
    );
    out
}

/// A review carried into a new baseline: a faulty card stays faulty (a witness that is gone stays as a reason, and one
/// that is open again is a witness again), and no reason is dropped.
fn carried(mut r: Reviewed, open: &BTreeSet<String>) -> Reviewed {
    for w in &mut r.why {
        if let Some(t) = held(w, open) {
            *w = format!("witness {t}");
        } else if let Some(t) = witness(w) {
            *w = format!("witness {t}{GONE}");
        }
    }
    one_each_witness(&mut r.why);
    r
}

/// A witness named twice (it was gone, and was named again) is one reason.
fn one_each_witness(why: &mut Vec<String>) {
    let mut seen = BTreeSet::new();
    why.retain(|w| witness(w).is_none() || seen.insert(w.clone()));
}

/// The baseline for the cards as they are now, keeping the reviews that still hold (see the module doc).
pub fn regenerate(cards: &[CardText], old: &Baseline, open: &BTreeSet<String>) -> Baseline {
    let mut out = Baseline::default();
    let mut used = BTreeSet::new();
    for c in cards {
        let now = c.findings();
        if !now.is_empty() {
            out.strings.insert(c.name.clone(), now);
        }
        let key = entry_key(&old.cards, &c.name, &c.known_as);
        used.extend(key);
        let mut r = key.map(|k| old.cards[k].clone()).unwrap_or_default();
        if r.state == State::Read && (r.digest != c.digest || !new_findings(c, key, old).is_empty()) {
            r.state = State::Unread;
        }
        r = carried(r, open);
        r.seen.clear();
        r.digest = c.digest.clone();
        out.cards.insert(c.name.clone(), r);
    }
    // a card in no deck keeps a review somebody made, for when it comes back
    for (name, r) in &old.cards {
        if (r.state != State::Unread || !r.why.is_empty()) && !out.cards.contains_key(name) && !used.contains(name) {
            let mut r = carried(r.clone(), open);
            if let Some(s) = old.strings.get(name).filter(|_| r.state == State::Read) {
                r.seen = s.iter().map(|f| hash(f)).collect();
            }
            out.cards.insert(name.clone(), r);
        }
    }
    out
}

/// The entry of `name` in `base`, moved under that name when it was under another form of it that no card goes by.
fn take_entry(base: &mut Baseline, cards: &[CardText], name: &str) -> Reviewed {
    let known_as = cards.iter().find(|c| c.name == name).map_or(name, |c| &c.known_as);
    let Some(key) = entry_key(&base.cards, name, known_as).cloned() else { return Reviewed::default() };
    if key != name && !cards.iter().any(|c| c.name == key) {
        base.cards.remove(&key).unwrap()
    } else {
        base.cards[&key].clone()
    }
}

/// Puts a settled card back: its digest and strings as the card is now; an entry of a card in no deck with nothing to
/// say goes.
fn put_entry(base: &mut Baseline, cards: &[CardText], name: &str, mut r: Reviewed) {
    r.seen.clear();
    match cards.iter().find(|c| c.name == name) {
        Some(c) => {
            r.digest = c.digest.clone();
            let now = c.findings();
            if now.is_empty() {
                base.strings.remove(name);
            } else {
                base.strings.insert(name.into(), now);
            }
            base.cards.insert(name.into(), r);
        }
        None => {
            base.strings.remove(name);
            if r.state == State::Unread && r.why.is_empty() {
                base.cards.remove(name);
            } else {
                base.cards.insert(name.into(), r);
            }
        }
    }
}

/// A person's word on one card, and nothing else changes. `read` and `unread` are refused while the card has a reason
/// left ([`repaired`] takes them away one by one). `faulty` needs a reason in words, which is added to the card's; a
/// witness that is gone stays as the fault it stood for. A card that is in no deck can only be marked faulty or unread.
pub fn mark(
    cards: &[CardText],
    base: &Baseline,
    open: &BTreeSet<String>,
    name: &str,
    state: State,
    why: Option<&str>,
) -> Result<Baseline, String> {
    let mut out = base.clone();
    let mut r = take_entry(&mut out, cards, name);
    let why = why.map(str::trim).filter(|w| !w.is_empty());
    if state == State::Faulty {
        let why = why.ok_or("marking a card faulty needs --why TEXT")?;
        if !why.chars().any(char::is_alphabetic) {
            return Err(format!("--why {why:?} is no reason: say what is wrong in words"));
        }
        let test = witness(why).and_then(|_| held(why, open));
        if test.is_none() && witness_words(why).is_some() {
            let w = witness(why).unwrap_or(why);
            return Err(format!("{w} is not an open test"));
        }
        let why = test.map_or_else(|| why.to_string(), |t| format!("witness {t}"));
        for w in &mut r.why {
            if let Some(t) = held(w, open) {
                *w = format!("witness {t}");
            } else if let Some(t) = witness(w).or_else(|| w.strip_suffix(GONE)?.strip_prefix("witness ")) {
                *w = format!("{FORMER}{t}");
            }
        }
        one_each_witness(&mut r.why);
        r.why.retain(|w| *w != why);
        r.why.push(why);
    } else {
        if why.is_some() {
            return Err("--why goes with faulty".into());
        }
        if state == State::Read && !cards.iter().any(|c| c.name == name) {
            return Err(format!("{name} is in no deck: there is nothing to read it against"));
        }
        if let Some(w) = r.why.iter().find_map(|w| held(w, open)) {
            return Err(format!("{name}: witness {w} is still open: repair the card and un-ignore the test first"));
        }
        if !r.why.is_empty() {
            return Err(format!(
                "{name} still has reasons: once one is repaired, take it away with its command. Reasons:{}",
                commands(name, &r.why, open)
            ));
        }
    }
    r.state = state;
    put_entry(&mut out, cards, name, r);
    Ok(out)
}

/// Takes one repaired reason off a card: `which` is its whole text. Refused for a witness that is still open. With the
/// last one gone the card is "unread": "read" is a separate word. Returns the reason.
pub fn repaired(
    cards: &[CardText],
    base: &Baseline,
    open: &BTreeSet<String>,
    name: &str,
    which: &str,
) -> Result<(Baseline, String), String> {
    let mut out = base.clone();
    let mut r = take_entry(&mut out, cards, name);
    let Some(at) = r.why.iter().position(|w| w == which) else {
        return Err(format!("{name} has no reason {which:?} (give its whole text). Reasons:{}", listed(&r.why)));
    };
    if let Some(w) = held(&r.why[at], open) {
        return Err(format!("{name}: witness {w} is still open: repair the card and un-ignore the test first"));
    }
    let taken = r.why.remove(at);
    if r.why.is_empty() {
        r.state = State::Unread;
    }
    put_entry(&mut out, cards, name, r);
    Ok((out, taken))
}

/// Put each card's review state on it. A "read" card with a change or a new finding is not read.
pub fn annotate(cards: &mut [CardText], base: &Baseline) {
    for c in cards {
        let key = entry_key(&base.cards, &c.name, &c.known_as);
        if let Some(r) = key.map(|k| &base.cards[k]) {
            let stale = r.digest != c.digest || !new_findings(c, key, base).is_empty();
            c.review = if r.state == State::Read && stale { State::Unread } else { r.state };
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
    let quiet = cards.iter().filter(|c| c.review == State::Unread && c.findings().is_empty()).count();
    out.push_str(&format!("unread, nothing flagged: {quiet}\n"));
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
