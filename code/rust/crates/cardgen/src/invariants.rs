//! `data/knowledge/deck_invariants.toml`: counts a deck's plan relies on, each with a floor, a cap or both. `census`
//! reports them and what a package does to them. A deck's list is a draft until it has JD's `confirmed` date: a draft
//! is shown and decides nothing. See README.md ("Census"); the format is in the file's header.
//!
//! The whole file is checked on every read, not only the section of the deck asked for, so that a mistyped deck key or
//! card name cannot sit unnoticed.

use crate::census::{self, FAMILIES};
use crate::data::{self, Project};
use crate::knowledge::{Card, Index, MULTI_WORD_SUBTYPES, fold};
use crate::{ownership, roles};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const FILE: &str = "data/knowledge/deck_invariants.toml";

/// said for a deck with no list, with the guide's path after it
const NOT_RECORDED: &str = "invariants are not recorded for this deck, so no swap is checked against them: read the \
     counts the plan relies on from the deck guide";
const DRAFT: &str = "draft, not confirmed by JD";

const FORMS: &str = "cards, subtype:X, type:X, role:ID, family:ID, lands, basics, nonbasic-lands, game-changers";

enum Count {
    /// the named cards, in the order of the file
    Cards(Vec<u32>),
    Subtype(String),
    Type(String),
    Role(String),
    Family(String),
    Lands,
    Basics,
    NonbasicLands,
    GameChangers,
}

struct Invariant {
    name: String,
    /// `count` as written
    counted: String,
    count: Count,
    min: Option<u64>,
    max: Option<u64>,
    why: String,
    source: String,
}

/// the invariants of one deck
pub(crate) struct List {
    /// JD's date; `None`: a draft
    confirmed: Option<String>,
    invariants: Vec<Invariant>,
}

/// what a card is read with
pub(crate) struct Cards<'a> {
    pub index: &'a Index,
    /// every subtype of the catalog, lower case
    pub subtypes: &'a BTreeSet<String>,
    /// the subtypes a changeling has
    pub creature_types: &'a BTreeSet<String>,
    /// every word before the dash of a type line (card types and supertypes), lower case
    pub type_words: &'a BTreeSet<String>,
}

// ------------------------------------------------------------------------------------------------ the file

/// the keys of every deck of `data/decks.json`
fn deck_keys(project: &Project) -> Result<BTreeSet<String>, String> {
    let path = project.data("decks.json");
    let v: Value = serde_json::from_str(&data::read(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(["mine", "pool"]
        .iter()
        .flat_map(|group| v[group].as_array().into_iter().flatten())
        .filter_map(|d| d["key"].as_str().map(String::from))
        .collect())
}

fn unknown_field(table: &toml::Table, known: &[&str]) -> Result<(), String> {
    match table.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(format!("unknown field '{k}' (one of {})", known.join(", "))),
        None => Ok(()),
    }
}

fn text(table: &toml::Table, field: &str) -> Result<String, String> {
    match table.get(field) {
        // the report prints it on one line
        Some(toml::Value::String(s)) if s.trim().contains(char::is_control) => {
            Err(format!("{field} must be one line, with no tab or other control character"))
        }
        Some(toml::Value::String(s)) if !s.trim().is_empty() => Ok(s.trim().to_string()),
        Some(_) => Err(format!("{field} must be a text that is not empty")),
        None => Err(format!("{field} is missing")),
    }
}

fn bound(table: &toml::Table, field: &str) -> Result<Option<u64>, String> {
    match table.get(field) {
        None => Ok(None),
        Some(toml::Value::Integer(n)) if *n >= 0 => Ok(Some(*n as u64)),
        Some(other) => Err(format!("{field} must be a whole number of 0 or more, got {other}")),
    }
}

/// the named cards of `count = "cards"`
fn named(table: &toml::Table, ctx: &Cards) -> Result<Vec<u32>, String> {
    let need = "count = \"cards\" needs cards = [\"Name\", ...]";
    let names = table.get("cards").and_then(|c| c.as_array()).filter(|a| !a.is_empty()).ok_or(need)?;
    let mut out = vec![];
    for n in names {
        let i = census::resolve_one(ctx.index, n.as_str().ok_or(need)?)?;
        if out.contains(&i) {
            return Err(format!("cards names {} twice", ctx.index.cards[i as usize].raw.name));
        }
        out.push(i);
    }
    Ok(out)
}

fn count_of(table: &toml::Table, ctx: &Cards) -> Result<(String, Count), String> {
    let written = text(table, "count")?;
    let (form, value) = match written.split_once(':') {
        Some((f, v)) => (f.trim(), Some(v.trim().to_lowercase())),
        None => (written.as_str(), None),
    };
    let count = match (form, value) {
        ("cards", None) => Count::Cards(named(table, ctx)?),
        ("lands", None) => Count::Lands,
        ("basics", None) => Count::Basics,
        ("nonbasic-lands", None) => Count::NonbasicLands,
        ("game-changers", None) => Count::GameChangers,
        ("subtype", Some(v)) if ctx.subtypes.contains(&v) => Count::Subtype(v),
        ("subtype", Some(v)) => return Err(format!("count: no card of the catalog has the subtype '{v}'")),
        ("type", Some(v)) if ctx.type_words.contains(&v) => Count::Type(v),
        ("type", Some(v)) => {
            return Err(format!(
                "unknown count form '{written}': no card has the word '{v}' before the dash of its type line"
            ));
        }
        ("role", Some(v)) if roles::IDS.contains(&v.as_str()) => Count::Role(v),
        ("role", Some(v)) => return Err(format!("count: unknown role '{v}'")),
        // a family of the slot rule, or a role named in none, which is its own family
        ("family", Some(v))
            if FAMILIES.iter().any(|f| f.0 == v) || (roles::IDS.contains(&v.as_str()) && census::family(&v) == v) =>
        {
            Count::Family(v)
        }
        ("family", Some(v)) => return Err(format!("count: unknown role family '{v}'")),
        _ => return Err(format!("unknown count form '{written}' (one of {FORMS})")),
    };
    if !matches!(count, Count::Cards(_)) && table.contains_key("cards") {
        return Err("cards is only read with count = \"cards\"".into());
    }
    Ok((written, count))
}

fn invariant(table: &toml::Table, ctx: &Cards) -> Result<Invariant, String> {
    unknown_field(table, &["name", "count", "cards", "min", "max", "why", "source"])?;
    let (name, why, source) = (text(table, "name")?, text(table, "why")?, text(table, "source")?);
    let (min, max) = (bound(table, "min")?, bound(table, "max")?);
    match (min, max) {
        (None, None) => return Err("no min and no max: give at least one".into()),
        (Some(a), Some(b)) if a > b => return Err(format!("min {a} is above max {b}")),
        _ => {}
    }
    let (counted, count) = count_of(table, ctx)?;
    Ok(Invariant { name, counted, count, min, max, why, source })
}

/// one `[deck.KEY]` section; the error says which invariant, when it is one
fn section(value: &toml::Value, ctx: &Cards) -> Result<List, String> {
    let table = value.as_table().ok_or(": must be a table")?;
    unknown_field(table, &["confirmed", "invariant"]).map_err(|e| format!(": {e}"))?;
    let confirmed = match table.get("confirmed") {
        None => None,
        Some(toml::Value::String(s)) if ownership::valid_date(s) => Some(s.clone()),
        Some(other) => return Err(format!(": confirmed must be a quoted \"YYYY-MM-DD\" date, got {other}")),
    };
    let entries = match table.get("invariant") {
        None => &[][..],
        Some(toml::Value::Array(a)) => a.as_slice(),
        Some(_) => return Err(": invariant must be written as [[deck.KEY.invariant]] tables".into()),
    };
    let mut invariants: Vec<Invariant> = vec![];
    for (n, entry) in entries.iter().enumerate() {
        let table = entry.as_table();
        let called = table.and_then(|t| t.get("name")).and_then(|v| v.as_str());
        let which = called.map_or_else(|| format!("{}", n + 1), |s| format!("'{s}'"));
        let at = |e: String| format!(", invariant {which}: {e}");
        let read = invariant(table.ok_or_else(|| at("must be a table".into()))?, ctx).map_err(at)?;
        if invariants.iter().any(|i| fold(&i.name) == fold(&read.name)) {
            return Err(at("duplicate name".into()));
        }
        invariants.push(read);
    }
    Ok(List { confirmed, invariants })
}

/// the list of a deck; `None`: no file, no section or a section with no invariant
pub(crate) fn load(project: &Project, ctx: &Cards, key: &str) -> Result<Option<List>, String> {
    let path = project.data("knowledge").join("deck_invariants.toml");
    let bad = |e: String| format!("{}: {e}", path.display());
    let written = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(bad(e.to_string())),
    };
    let root: toml::Table = written.parse().map_err(|e: toml::de::Error| bad(format!("malformed TOML: {e}")))?;
    unknown_field(&root, &["deck"]).map_err(bad)?;
    let decks = match root.get("deck") {
        None => return Ok(None),
        Some(v) => v.as_table().ok_or_else(|| bad("deck must be a table of [deck.KEY] sections".into()))?,
    };
    let keys = deck_keys(project)?;
    let mut found = None;
    for (deck, value) in decks {
        if !keys.contains(deck) {
            return Err(bad(format!("deck {deck}: unknown deck key: no such deck in data/decks.json")));
        }
        let list = section(value, ctx).map_err(|e| bad(format!("deck {deck}{e}")))?;
        if deck == key && !list.invariants.is_empty() {
            found = Some(list);
        }
    }
    Ok(found)
}

// ------------------------------------------------------------------------------------------------ counting

/// whether a card's front face has the subtype (a subtype of two words, `Time Lord`, is one)
fn has_subtype(c: &Card, want: &str) -> bool {
    let mut subs = census::front_type(c).split_once('—').map_or("", |x| x.1).to_lowercase();
    for m in MULTI_WORD_SUBTYPES {
        let m = m.to_lowercase();
        subs = subs.replace(&m, &m.replace(' ', "_"));
    }
    let want = want.replace(' ', "_");
    subs.split_whitespace().any(|s| s == want)
}

impl Invariant {
    /// whether a copy of the card is counted
    fn counts(&self, ctx: &Cards, i: u32) -> bool {
        let c = &ctx.index.cards[i as usize];
        let roles = || ctx.index.roles(i).map_or(&[][..], |a| a.roles.as_slice()).iter();
        match &self.count {
            Count::Cards(named) => named.contains(&i),
            // `creature_types` holds single words, so both words of `time lord` are asked for
            Count::Subtype(w) => {
                has_subtype(c, w)
                    || (census::is_every_creature_type(c) && w.split(' ').all(|x| ctx.creature_types.contains(x)))
            }
            Count::Type(w) => census::has_type(c, w),
            Count::Role(r) => roles().any(|x| x == r),
            Count::Family(f) => roles().any(|x| census::family(x) == f),
            Count::Lands => census::is_land(c),
            Count::Basics => census::is_basic_land(c),
            Count::NonbasicLands => census::is_land(c) && !census::is_basic_land(c),
            Count::GameChangers => c.raw.game_changer,
        }
    }

    fn outside(&self, n: usize) -> Option<&'static str> {
        let n = n as u64;
        match () {
            _ if self.min.is_some_and(|m| n < m) => Some("below min"),
            _ if self.max.is_some_and(|m| n > m) => Some("above max"),
            _ => None,
        }
    }

    /// which limit lies between the two counts; a limit that is broken comes before one that is met again
    fn crossed(&self, before: usize, after: usize) -> Option<&'static str> {
        match (self.outside(before), self.outside(after)) {
            (was, Some("below min")) if was != Some("below min") => Some("now below min"),
            (was, Some("above max")) if was != Some("above max") => Some("now above max"),
            (Some("below min"), None) => Some("back to min"),
            (Some("above max"), None) => Some("back to max"),
            _ => None,
        }
    }

    /// `deck` is the whole deck, commanders and every copy
    fn state(&self, ctx: &Cards, deck: &[u32]) -> State {
        let name = |&i: &u32| ctx.index.cards[i as usize].raw.name.clone();
        let cards: Vec<String> = deck.iter().filter(|&&i| self.counts(ctx, i)).map(name).collect();
        let not_in_deck = match &self.count {
            Count::Cards(named) => named.iter().filter(|i| !deck.contains(i)).map(name).collect(),
            _ => vec![],
        };
        State { count: cards.len(), outside: self.outside(cards.len()), cards, not_in_deck }
    }
}

// ------------------------------------------------------------------------------------------------ the report

/// one invariant in one list
#[derive(Serialize)]
pub(crate) struct State {
    pub count: usize,
    /// `below min` or `above max`
    pub outside: Option<&'static str>,
    pub cards: Vec<String>,
    /// named cards the deck does not have
    pub not_in_deck: Vec<String>,
}

pub(crate) struct Row {
    pub name: String,
    pub counted: String,
    pub min: Option<u64>,
    pub max: Option<u64>,
    pub why: String,
    pub source: String,
    pub before: State,
    pub after: Option<State>,
    pub crossed: Option<&'static str>,
}

impl Row {
    /// `None` without a package
    pub fn change(&self) -> Option<i64> {
        self.after.as_ref().map(|a| a.count as i64 - self.before.count as i64)
    }

    /// `min 12`, `max 3`, `min 1, max 3`
    pub fn limits(&self) -> String {
        let show = |word: &str, n: Option<u64>| n.map(|n| format!("{word} {n}"));
        [show("min", self.min), show("max", self.max)].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    fn json(&self) -> Result<Value, String> {
        let mut v = json!({"name": self.name, "counted": self.counted, "min": self.min, "max": self.max,
            "why": self.why, "source": self.source});
        let state = |s: &State| serde_json::to_value(s).map_err(|e| e.to_string());
        match &self.after {
            None => {
                if let (Value::Object(v), Value::Object(s)) = (&mut v, state(&self.before)?) {
                    v.extend(s);
                }
            }
            Some(after) => {
                v["before"] = state(&self.before)?;
                v["after"] = state(after)?;
                v["change"] = json!(self.change());
                v["moves"] = json!(self.change() != Some(0));
                v["crossed"] = json!(self.crossed);
            }
        }
        Ok(v)
    }
}

/// the section of the report
pub(crate) enum Section {
    /// why there is nothing to show
    NotRecorded(String),
    Listed {
        confirmed: Option<String>,
        rows: Vec<Row>,
    },
}

impl Section {
    /// `confirmed <date>`, or that the list is a draft
    pub fn status(confirmed: &Option<String>) -> String {
        confirmed.as_ref().map_or_else(|| DRAFT.to_string(), |d| format!("confirmed {d}"))
    }

    pub fn json(&self) -> Result<Value, String> {
        Ok(match self {
            Section::NotRecorded(note) => json!({"recorded": false, "note": note}),
            Section::Listed { confirmed, rows } => json!({
                "recorded": true,
                "confirmed": confirmed,
                "status": Section::status(confirmed),
                "list": rows.iter().map(Row::json).collect::<Result<Vec<_>, _>>()?,
            }),
        })
    }
}

/// both decks are whole (commanders included) and sorted by name
pub(crate) fn section_of(
    list: Option<&List>,
    ctx: &Cards,
    before: &[u32],
    after: Option<&[u32]>,
    guide: Option<&str>,
) -> Section {
    let Some(list) = list else {
        let guide = guide.map(|g| format!(" ({g})")).unwrap_or_default();
        return Section::NotRecorded(format!("{NOT_RECORDED}{guide}."));
    };
    let rows = list
        .invariants
        .iter()
        .map(|i| {
            let was = i.state(ctx, before);
            let now = after.map(|a| i.state(ctx, a));
            Row {
                name: i.name.clone(),
                counted: i.counted.clone(),
                min: i.min,
                max: i.max,
                why: i.why.clone(),
                source: i.source.clone(),
                crossed: now.as_ref().and_then(|n| i.crossed(was.count, n.count)),
                before: was,
                after: now,
            }
        })
        .collect();
    Section::Listed { confirmed: list.confirmed.clone(), rows }
}

// ------------------------------------------------------------------------------------------------ one pair

/// an invariant whose count one pair changes on its own
#[derive(Serialize)]
pub(crate) struct Moved {
    pub name: String,
    pub change: i64,
    /// shown, but the list is not confirmed: it does not decide
    pub draft: bool,
    /// a named card goes out and the card in is not among the names: it may do the same job (not judged here)
    pub names_may_need_update: bool,
}

pub(crate) fn moved(list: Option<&List>, ctx: &Cards, out: u32, inc: u32) -> Vec<Moved> {
    let Some(list) = list else { return vec![] };
    list.invariants
        .iter()
        .filter_map(|i| {
            let change = i64::from(i.counts(ctx, inc)) - i64::from(i.counts(ctx, out));
            (change != 0).then(|| Moved {
                name: i.name.clone(),
                change,
                draft: list.confirmed.is_none(),
                names_may_need_update: change < 0 && matches!(i.count, Count::Cards(_)),
            })
        })
        .collect()
}

/// what the slot rule says about invariants for this deck
pub(crate) fn slot_clause(list: Option<&List>) -> &'static str {
    match list {
        None => "no invariant moves (not checked)",
        Some(List { confirmed: None, .. }) => "no invariant moves (this list is a draft: shown, not deciding)",
        Some(_) => "no confirmed invariant moves",
    }
}
