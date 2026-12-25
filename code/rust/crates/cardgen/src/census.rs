//! `cardgen census --deck KEY [--swap "Out=>In" ...]`: what a deck is made of, and what a package of swaps changes.
//! Read-only. It counts and flags; it gives no verdict on a card. See README.md ("Census").
//!
//! The deck is `data/decks.json`, the cards are the catalog (`oracle.json`) with its role table (`roles.json`), the
//! ownership is `data/ownership.toml`. Cards are read by their front face. Commanders are not in the library: they are
//! named apart and are in no count of odds, curve, types, mana or pips (the Limits section does read them).

use crate::data::{self, Project, front_face};
use crate::decks::gc_rules;
use crate::digest::{self, Review, Table};
use crate::facts;
use crate::knowledge::{self, Card, Index, Legal, fold};
use crate::ownership::{self, DeckRecord};
use crate::{map, roles};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::PathBuf;

pub const USAGE: &str =
    "usage: cardgen census --deck KEY [--swap \"Out=>In\" ...] [--seen N] [--json] [--data-dir DIR]";

/// cards seen by default: about turn 5
pub const DEFAULT_SEEN: usize = 12;

/// the role families of the slot rule (Slot rule v2); a role named in none is its own family
pub const FAMILIES: [(&str, &[&str]); 6] = [
    ("mana", &["ramp", "fixing"]),
    ("answer", &["removal", "wipe", "counter"]),
    ("cards", &["draw", "selection"]),
    ("find", &["tutor"]),
    ("graveyard", &["recursion", "reanimate"]),
    ("drain", &["drain", "lifegain"]),
];

/// the roles that are counted apart for lands and for nonlands (the mana family)
const SPLIT: [&str; 2] = ["ramp", "fixing"];

const COLOURS: [char; 6] = ['W', 'U', 'B', 'R', 'G', 'C'];
const CARD_TYPES: [&str; 8] =
    ["creature", "artifact", "enchantment", "instant", "sorcery", "planeswalker", "battle", "land"];

const ODDS_RULE: &str = "odds = the chance of at least one of the cards among the cards seen from the library \
     (hypergeometric); commanders are not in the library";
const TUTOR_RULE: &str = "tutors = cards of the library with the tutor role that are not already counted and whose \
     search (read from Oracle text: card type, subtype, supertype, colour, mana value, name) can find one of the cards; \
     a search limit that cannot be read is listed apart, not counted";
const SOURCE_RULE: &str = "a card is a source of a colour when the catalog's produced_mana has it (so an 'any color' \
     card is a source of every colour, and so are Treasure makers, filters, restricted mana and a card that gives the \
     mana to an opponent); a land with no produced_mana that searches for a land (a fetchland) is a source of the \
     colours of the lands of this library it can find; a nonland whose only land is another face is listed apart; \
     effects that change other lands (Urborg, Chromatic Lantern) and nonland land searches are not counted";
const PIP_RULE: &str = "coloured symbols in the front-face mana costs of the nonland cards; a hybrid symbol counts for \
     each of its colours, a {2/W} for W and a Phyrexian symbol for its colour (both for a hybrid Phyrexian one)";
const INVARIANTS_NOTE: &str = "invariants are not recorded yet, so no swap is checked against them: read the counts \
     the plan relies on from the deck guide";
const SLOT_RULE: &str = "Slot rule v2, a heuristic over role tags: land for land; nonlands share a role family; mana \
     value in at most mana value out plus one; type is shown, not gating; no invariant moves (not checked)";
const ENGINE_NOTE: &str = "Engine status is not a reason for or against a card.";

// ------------------------------------------------------------------------------------------------ one card

/// the type line of the front face
fn front_type(c: &Card) -> &str {
    c.raw.type_line.split(" // ").next().unwrap_or("")
}

/// the lower-case words before and after the dash of a type line
fn type_words(line: &str) -> (Vec<String>, Vec<String>) {
    let (head, subs) = line.split_once('—').unwrap_or((line, ""));
    let words = |s: &str| s.split_whitespace().map(str::to_lowercase).collect();
    (words(head), words(subs))
}

fn has_type(c: &Card, word: &str) -> bool {
    type_words(front_type(c)).0.iter().any(|w| w == word)
}

fn is_land(c: &Card) -> bool {
    has_type(c, "land")
}

fn is_basic_land(c: &Card) -> bool {
    is_land(c) && has_type(c, "basic")
}

/// a card that is not a land by its front face but has a land on another face
fn has_land_face(c: &Card) -> bool {
    !is_land(c)
        && c.raw.card_faces.iter().flatten().skip(1).any(|f| type_words(&f.type_line).0.iter().any(|w| w == "land"))
}

/// the mana cost of the front face (empty for a land)
fn front_cost(c: &Card) -> &str {
    match c.raw.card_faces.as_deref().and_then(|f| f.first()).and_then(|f| f.mana_cost.as_deref()) {
        Some(cost) => cost,
        None => c.raw.mana_cost.as_deref().unwrap_or("").split(" // ").next().unwrap_or(""),
    }
}

/// the symbols of a mana cost without their braces
fn symbols(cost: &str) -> impl Iterator<Item = &str> {
    cost.split('{').filter_map(|p| p.split_once('}').map(|x| x.0))
}

/// the mana value of the front face (X is 0); a split card counts its first half
fn mana_value(c: &Card) -> f32 {
    if c.raw.layout != "split" {
        return c.cmc;
    }
    symbols(front_cost(c))
        .map(|s| match s.parse::<u32>() {
            Ok(n) => n as f32,
            Err(_) if s == "X" || s == "Y" || s == "Z" => 0.0,
            Err(_) if s.starts_with("2/") => 2.0,
            Err(_) => 1.0,
        })
        .sum()
}

/// the colours of the front face's cost (empty: colourless)
fn colours(c: &Card) -> BTreeSet<char> {
    if c.raw.keywords.iter().any(|k| k == "Devoid") {
        return BTreeSet::new();
    }
    symbols(front_cost(c)).flat_map(|s| s.chars()).filter(|ch| "WUBRG".contains(*ch)).collect()
}

fn produced(c: &Card) -> BTreeSet<char> {
    c.raw.produced_mana.iter().flatten().filter_map(|s| s.chars().next()).filter(|ch| COLOURS.contains(ch)).collect()
}

fn card_roles(index: &Index, i: u32) -> &[String] {
    index.roles(i).map_or(&[], |a| a.roles.as_slice())
}

fn has_role(index: &Index, i: u32, role: &str) -> bool {
    card_roles(index, i).iter().any(|r| r == role)
}

fn family(role: &str) -> &str {
    FAMILIES.iter().find(|(_, roles)| roles.contains(&role)).map_or(role, |(name, _)| name)
}

fn name(index: &Index, i: u32) -> String {
    index.cards[i as usize].raw.name.clone()
}

fn names(index: &Index, ids: &[u32]) -> Vec<String> {
    ids.iter().map(|&i| name(index, i)).collect()
}

fn unreviewed(index: &Index, table: &Table, i: u32) -> bool {
    let legal = index.cards[i as usize].legal == Legal::Legal;
    index.roles(i).is_some_and(|a| digest::review_card(a, table.merged, legal) == Review::Uncertain)
}

// ------------------------------------------------------------------------------------------------ tutors and fetches

#[derive(Debug, Clone, PartialEq)]
enum Term {
    Type(String),
    Permanent,
    Super(String),
    Not(String),
    Colour(char),
    Colourless,
    Multicoloured,
    Subtype(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Value0 {
    Any,
    AtMost(f32),
    AtLeast(f32),
    Exactly(f32),
}

/// one `search your library for ... card` of a card
#[derive(Debug, Clone)]
struct Search {
    /// any one of these (each a conjunction; an empty one is "a card")
    any_of: Vec<Vec<Term>>,
    value: Value0,
    named: Option<String>,
}

const COLOUR_WORDS: [(&str, char); 5] = [("white", 'W'), ("blue", 'U'), ("black", 'B'), ("red", 'R'), ("green", 'G')];
const COUNT_WORDS: [&str; 15] =
    ["a", "an", "one", "two", "three", "four", "five", "six", "seven", "x", "up", "to", "any", "number", "of"];
const BASIC_TYPES: [&str; 5] = ["plains", "island", "swamp", "mountain", "forest"];

fn term(word: &str, subtypes: &BTreeSet<String>) -> Option<Term> {
    Some(match word {
        "creature" | "artifact" | "enchantment" | "instant" | "sorcery" | "planeswalker" | "land" | "battle" => {
            Term::Type(word.into())
        }
        "permanent" => Term::Permanent,
        "legendary" | "basic" | "snow" => Term::Super(word.into()),
        "nonlegendary" => Term::Not("legendary".into()),
        "noncreature" | "nonland" | "nonartifact" | "nonenchantment" => Term::Not(word[3..].into()),
        "colorless" => Term::Colourless,
        "multicolored" => Term::Multicoloured,
        _ => match COLOUR_WORDS.iter().find(|(w, _)| *w == word) {
            Some((_, c)) => Term::Colour(*c),
            None if subtypes.contains(word) => Term::Subtype(word.into()),
            None => return None,
        },
    })
}

/// the mana value limit and the name after the word `card` of a search; `None`: a limit that cannot be read
fn limits(rest: &str, own_value: f32) -> Option<(Value0, Option<String>)> {
    let rest = rest.trim();
    if let Some(n) = rest.strip_prefix("named ") {
        let n = n.split(',').next().unwrap_or("").split(" and ").next().unwrap_or("");
        return Some((Value0::Any, Some(fold(n))));
    }
    if rest.starts_with("that ") {
        return None;
    }
    let Some(with) = rest.strip_prefix("with ") else { return Some((Value0::Any, None)) };
    if with.starts_with("different names") {
        return Some((Value0::Any, None));
    }
    if with.starts_with("the same mana value as this card") {
        return Some((Value0::Exactly(own_value), None));
    }
    if with.starts_with("mana cost {0} or {1}") {
        return Some((Value0::AtMost(1.0), None));
    }
    let v = with.strip_prefix("mana value ")?;
    if v.starts_with("x ") || v.starts_with("equal to ") || v.starts_with("less than or equal to ") {
        return Some((Value0::Any, None));
    }
    let (number, after) = v.split_once(' ').unwrap_or((v, ""));
    let n: f32 = number.trim_end_matches([',', '.']).parse().ok()?;
    Some(match after {
        a if a.starts_with("or less") => (Value0::AtMost(n), None),
        a if a.starts_with("or greater") => (Value0::AtLeast(n), None),
        _ => (Value0::Exactly(n), None),
    })
}

/// the search that starts with `for` in one sentence
fn search_of(after_for: &str, own_value: f32, subtypes: &BTreeSet<String>) -> Option<Search> {
    let words: Vec<&str> = after_for.split_whitespace().collect();
    let at = words.iter().position(|w| matches!(w.trim_end_matches([',', ':']), "card" | "cards"))?;
    let desc = words[..at].join(" ").replace(" and/or ", ",").replace(" or ", ",");
    let rest = words[at + 1..].join(" ");
    let mut any_of = vec![];
    for alt in desc.split(',') {
        let mut terms = vec![];
        for w in alt.split_whitespace().filter(|w| !COUNT_WORDS.contains(w) && *w != "or") {
            terms.push(term(w, subtypes)?);
        }
        any_of.push(terms);
    }
    // `a basic Forest or Island card`: basic covers every land type listed
    let basic = Term::Super("basic".into());
    if any_of.first().is_some_and(|a| a.contains(&basic)) {
        for alt in any_of.iter_mut().skip(1) {
            if matches!(alt.as_slice(), [Term::Subtype(_)]) {
                alt.push(basic.clone());
            }
        }
    }
    // `three cards`, `a card`: the empty conjunction matches every card
    if any_of.len() > 1 {
        any_of.retain(|a| !a.is_empty());
    }
    let (value, named) = limits(&rest, own_value)?;
    Some(Search { any_of, value, named })
}

/// every library search of a card's text (reminder text included, so transmute is read); `None` for one whose limit
/// cannot be read
fn searches(c: &Card, subtypes: &BTreeSet<String>) -> Vec<Option<Search>> {
    let text = c.text.to_lowercase();
    let mut out = vec![];
    for sentence in text.split(['.', '\n']) {
        let Some(start) = sentence.find("search") else { continue };
        let Some((zone, after)) = sentence[start..].split_once(" for ") else { continue };
        if !["your library", "their library", "and library", "and/or library"].iter().any(|z| zone.contains(z)) {
            continue;
        }
        out.push(search_of(after, mana_value(c), subtypes));
    }
    out
}

fn term_matches(t: &Term, c: &Card) -> bool {
    let (head, subs) = type_words(front_type(c));
    let has = |w: &str| head.iter().any(|x| x == w);
    match t {
        Term::Type(w) | Term::Super(w) => has(w),
        Term::Permanent => !has("instant") && !has("sorcery"),
        Term::Not(w) => !has(w),
        Term::Colour(col) => colours(c).contains(col),
        Term::Colourless => colours(c).is_empty(),
        Term::Multicoloured => colours(c).len() > 1,
        Term::Subtype(w) => subs.iter().any(|x| x == w),
    }
}

impl Search {
    fn finds(&self, c: &Card) -> bool {
        let v = mana_value(c);
        let value = match self.value {
            Value0::Any => true,
            Value0::AtMost(n) => v <= n,
            Value0::AtLeast(n) => v >= n,
            Value0::Exactly(n) => v == n,
        };
        let front = fold(c.raw.name.split(" // ").next().unwrap_or(""));
        value
            && self.named.as_ref().is_none_or(|n| *n == front)
            && self.any_of.iter().any(|alt| alt.iter().all(|t| term_matches(t, c)))
    }

    /// every alternative asks for a land or a basic land type
    fn for_lands_only(&self) -> bool {
        self.any_of.iter().all(|alt| {
            alt.iter().any(|t| match t {
                Term::Type(w) => w == "land",
                Term::Subtype(w) => BASIC_TYPES.contains(&w.as_str()),
                _ => false,
            })
        })
    }
}

fn subtype_words(index: &Index) -> BTreeSet<String> {
    index.subtype_vocab().into_iter().map(|(w, _)| w.to_lowercase()).collect()
}

/// the colours a fetchland of this library gives: those of the lands it can find
fn fetched(index: &Index, library: &[u32], c: &Card, subtypes: &BTreeSet<String>) -> BTreeSet<char> {
    let mut out = BTreeSet::new();
    if !is_land(c) || c.raw.produced_mana.as_ref().is_some_and(|m| !m.is_empty()) {
        return out;
    }
    for s in searches(c, subtypes).into_iter().flatten().filter(Search::for_lands_only) {
        for &i in library {
            let land = &index.cards[i as usize];
            if is_land(land) && s.finds(land) {
                out.extend(produced(land));
            }
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------ one list

/// one role or role family
#[derive(Serialize)]
struct Row {
    role: String,
    count: usize,
    odds_percent: u32,
    cards: Vec<String>,
    /// `None` for the rows that are the tutors themselves
    tutors: Option<usize>,
    tutor_cards: Vec<String>,
    tutors_not_read: Option<usize>,
    tutor_cards_not_read: Vec<String>,
    /// commanders with the role (never in the count or the odds)
    commanders: Vec<String>,
    /// commanders that can search for one of the cards
    commander_tutors: Vec<String>,
}

#[derive(Serialize, Default)]
struct Source {
    lands: usize,
    nonlands: usize,
    land_faces: usize,
    land_cards: Vec<String>,
    nonland_cards: Vec<String>,
    land_face_cards: Vec<String>,
}

#[derive(Serialize)]
struct Counted {
    count: usize,
    cards: Vec<String>,
}

fn counted(cards: Vec<String>) -> Counted {
    Counted { count: cards.len(), cards }
}

/// everything counted about one list
#[derive(Serialize)]
struct Side {
    deck_size: usize,
    library: usize,
    families: Vec<Row>,
    roles: Vec<Row>,
    nonland_no_role: Counted,
    unreviewed: Vec<String>,
    mana_value: BTreeMap<String, usize>,
    nonlands: usize,
    average_mana_value: f64,
    types: BTreeMap<String, usize>,
    lands: usize,
    basic_lands: usize,
    nonland_ramp: usize,
    sources: BTreeMap<String, Source>,
    pips: BTreeMap<String, usize>,
    not_legal: Vec<String>,
    outside_identity: Vec<String>,
    game_changers: Counted,
}

/// the chance, in whole percent, of at least one of `copies` cards among `seen` cards of a `library`
pub fn odds(library: usize, copies: usize, seen: usize) -> u32 {
    if copies == 0 {
        return 0;
    }
    let mut none = 1.0f64;
    for i in 0..seen.min(library) {
        none *= (library.saturating_sub(copies).saturating_sub(i)) as f64 / (library - i) as f64;
    }
    ((1.0 - none) * 100.0).round() as u32
}

/// what every list of a run is counted against
struct Deck<'a> {
    index: &'a Index,
    table: &'a Table,
    subtypes: BTreeSet<String>,
    commanders: Vec<u32>,
    ident: u8,
    seen: usize,
    /// card index -> a note for a banned card the deck is allowed to play
    waived: BTreeSet<u32>,
}

impl Deck<'_> {
    fn row(&self, label: String, roles: &[&str], land: Option<bool>, library: &[u32]) -> Row {
        let index = self.index;
        let has = |i: u32| roles.iter().any(|r| has_role(index, i, r));
        let members: Vec<u32> = library
            .iter()
            .copied()
            .filter(|&i| has(i) && land.is_none_or(|l| is_land(&index.cards[i as usize]) == l))
            .collect();
        let finding = !roles.contains(&"tutor");
        let (mut found, mut not_read, mut commander_tutors) = (vec![], vec![], vec![]);
        // Some(true): finds a member; Some(false): has a limit that cannot be read; None: cannot find one
        let can_find = |t: u32| -> Option<bool> {
            let s = searches(&index.cards[t as usize], &self.subtypes);
            let finds =
                s.iter().flatten().any(|s| members.iter().any(|&m| m != t && s.finds(&index.cards[m as usize])));
            match () {
                _ if finds => Some(true),
                _ if s.is_empty() || s.iter().any(Option::is_none) => Some(false),
                _ => None,
            }
        };
        if finding && !members.is_empty() {
            for &t in library.iter().filter(|&&t| has_role(index, t, "tutor") && !members.contains(&t)) {
                match can_find(t) {
                    Some(true) => found.push(t),
                    Some(false) => not_read.push(t),
                    None => {}
                }
            }
            commander_tutors = self
                .commanders
                .iter()
                .copied()
                .filter(|&t| has_role(index, t, "tutor") && can_find(t) == Some(true))
                .collect();
        }
        Row {
            role: label,
            count: members.len(),
            odds_percent: odds(library.len(), members.len(), self.seen),
            cards: names(index, &members),
            tutors: finding.then_some(found.len()),
            tutor_cards: names(index, &found),
            tutors_not_read: finding.then_some(not_read.len()),
            tutor_cards_not_read: names(index, &not_read),
            commanders: names(index, &self.commanders.iter().copied().filter(|&i| has(i)).collect::<Vec<_>>()),
            commander_tutors: names(index, &commander_tutors),
        }
    }

    fn rows(&self, groups: &[(&str, Vec<&str>)], library: &[u32]) -> Vec<Row> {
        let mut out = vec![];
        for (label, roles) in groups {
            if roles.iter().all(|r| SPLIT.contains(r)) {
                out.push(self.row(format!("{label} (nonlands)"), roles, Some(false), library));
                out.push(self.row(format!("{label} (lands)"), roles, Some(true), library));
            } else {
                out.push(self.row(label.to_string(), roles, None, library));
            }
        }
        out
    }

    /// `library` must be sorted by name
    fn side(&self, library: &[u32]) -> Side {
        let index = self.index;
        let card = |i: u32| &index.cards[i as usize];
        let nonland: Vec<u32> = library.iter().copied().filter(|&i| !is_land(card(i))).collect();

        let families = self.rows(&FAMILIES.map(|(n, r)| (n, r.to_vec())), library);
        let roles: Vec<(&str, Vec<&str>)> = roles::IDS.iter().map(|r| (*r, vec![*r])).collect();
        let roles = self.rows(&roles, library);

        let mut curve: BTreeMap<String, usize> =
            ["0", "1", "2", "3", "4", "5", "6", "7+"].iter().map(|k| (k.to_string(), 0)).collect();
        let mut total = 0.0f64;
        for &i in &nonland {
            let v = mana_value(card(i));
            total += v as f64;
            let key = if v >= 7.0 { "7+".to_string() } else { (v.floor() as u32).to_string() };
            *curve.entry(key).or_default() += 1;
        }
        let average = if nonland.is_empty() { 0.0 } else { (total / nonland.len() as f64 * 100.0).round() / 100.0 };

        let types = CARD_TYPES
            .iter()
            .map(|t| (t.to_string(), library.iter().filter(|&&i| has_type(card(i), t)).count()))
            .collect();

        let mut sources: BTreeMap<String, Source> =
            COLOURS.iter().map(|c| (c.to_string(), Source::default())).collect();
        for &i in library {
            let c = card(i);
            let mut gives = produced(c);
            gives.extend(fetched(index, library, c, &self.subtypes));
            for col in gives {
                let s = sources.get_mut(&col.to_string()).expect("every colour has an entry");
                let (n, list) = if is_land(c) {
                    (&mut s.lands, &mut s.land_cards)
                } else if has_land_face(c) {
                    (&mut s.land_faces, &mut s.land_face_cards)
                } else {
                    (&mut s.nonlands, &mut s.nonland_cards)
                };
                *n += 1;
                list.push(c.raw.name.clone());
            }
        }

        let mut pips: BTreeMap<String, usize> = "WUBRG".chars().map(|c| (c.to_string(), 0)).collect();
        for &i in &nonland {
            for s in symbols(front_cost(card(i))) {
                for part in s.split('/') {
                    if let Some(n) = pips.get_mut(part) {
                        *n += 1;
                    }
                }
            }
        }

        let mut all: Vec<u32> = self.commanders.iter().chain(library).copied().collect();
        let mut seen = BTreeSet::new();
        all.retain(|i| seen.insert(*i));
        let mut not_legal = vec![];
        let mut outside = vec![];
        let mut game_changers = vec![];
        for &i in &all {
            let c = card(i);
            if c.legal != Legal::Legal {
                let waived = if self.waived.contains(&i) { ", allowed by data/my_decks.toml" } else { "" };
                not_legal.push(format!("{} ({}{waived})", c.raw.name, c.legal.as_str()));
            }
            if c.ident & !self.ident != 0 {
                outside.push(format!("{} ({})", c.raw.name, c.identity()));
            }
            if c.raw.game_changer {
                game_changers.push(c.raw.name.clone());
            }
        }

        let mut open: Vec<String> =
            all.iter().filter(|&&i| unreviewed(index, self.table, i)).map(|&i| name(index, i)).collect();
        open.sort();

        Side {
            deck_size: library.len() + self.commanders.len(),
            library: library.len(),
            families,
            roles,
            nonland_no_role: counted(names(
                index,
                &nonland.iter().copied().filter(|&i| card_roles(index, i).is_empty()).collect::<Vec<_>>(),
            )),
            unreviewed: open,
            mana_value: curve,
            nonlands: nonland.len(),
            average_mana_value: average,
            types,
            lands: library.len() - nonland.len(),
            basic_lands: library.iter().filter(|&&i| is_basic_land(card(i))).count(),
            nonland_ramp: nonland.iter().filter(|&&i| has_role(index, i, "ramp")).count(),
            sources,
            pips,
            not_legal,
            outside_identity: outside,
            game_changers: counted(game_changers),
        }
    }
}

// ------------------------------------------------------------------------------------------------ swaps

#[derive(Serialize)]
struct Swap {
    out: String,
    r#in: String,
    /// `slot swap` or `package`
    result: &'static str,
    failed: Vec<String>,
    note: Option<String>,
    out_type: String,
    in_type: String,
    out_mana_value: f32,
    in_mana_value: f32,
    out_families: Vec<String>,
    in_families: Vec<String>,
    /// the cards of the pair whose role tags are not reviewed
    unreviewed: Vec<String>,
}

fn families_of(index: &Index, i: u32) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for r in card_roles(index, i) {
        let f = family(r).to_string();
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

fn judge(index: &Index, table: &Table, out: u32, inc: u32) -> Swap {
    let (o, n) = (&index.cards[out as usize], &index.cards[inc as usize]);
    let (of, nf) = (families_of(index, out), families_of(index, inc));
    let (ov, nv) = (mana_value(o), mana_value(n));
    let mut failed = vec![];
    let mut note = None;
    match (is_land(o), is_land(n)) {
        (true, true) => note = Some("land for land: judged by colour sources, see Mana".to_string()),
        (true, false) | (false, true) => {
            failed.push("land for land (one is a land and the other is not)".to_string());
            if has_land_face(o) || has_land_face(n) {
                note = Some("one of them has a land on another face".to_string());
            }
        }
        (false, false) => {
            if !of.iter().any(|f| nf.contains(f)) {
                let show = |f: &[String]| if f.is_empty() { "no role".to_string() } else { f.join(", ") };
                failed.push(format!("role-family overlap (out: {}; in: {})", show(&of), show(&nf)));
            }
            if nv > ov + 1.0 {
                failed.push(format!("mana value (in {nv} is more than out {ov} plus one)"));
            }
        }
    }
    Swap {
        out: o.raw.name.clone(),
        r#in: n.raw.name.clone(),
        result: if failed.is_empty() { "slot swap" } else { "package" },
        failed,
        note,
        out_type: front_type(o).to_string(),
        in_type: front_type(n).to_string(),
        out_mana_value: ov,
        in_mana_value: nv,
        out_families: of,
        in_families: nf,
        unreviewed: [out, inc].iter().filter(|&&i| unreviewed(index, table, i)).map(|&i| name(index, i)).collect(),
    }
}

/// the one card a name stands for
fn resolve_one(index: &Index, given: &str) -> Result<u32, String> {
    let found = digest::resolve(index, given);
    let i = match found.as_slice() {
        [] => return Err(format!("unknown card '{given}' (try `cardgen find --name-contains`)")),
        [i] => *i,
        many => {
            let all = names(index, many).join(", ");
            return Err(format!("'{given}' is ambiguous: {} cards ({all}); use a full name", many.len()));
        }
    };
    let c = &index.cards[i as usize];
    if c.is_meld() {
        return Err(format!("'{}' is a meld result, not a card of a deck", c.raw.name));
    }
    if !roles::is_deck_card(c) {
        return Err(format!("'{}' is not a deck card", c.raw.name));
    }
    Ok(i)
}

/// the pairs of `--swap`, and the library after them (all applied together)
fn apply(
    index: &Index,
    key: &str,
    library: &[u32],
    commanders: &[u32],
    pairs: &[(String, String)],
) -> Result<(Vec<(u32, u32)>, Vec<u32>), String> {
    let mut ids = vec![];
    for (out, inc) in pairs {
        ids.push((resolve_one(index, out)?, resolve_one(index, inc)?));
    }
    let basic = |i: u32| is_basic_land(&index.cards[i as usize]);
    let mut used = BTreeSet::new();
    for &i in ids.iter().flat_map(|(o, n)| [o, n]) {
        if !basic(i) && !used.insert(i) {
            return Err(format!("{} is used twice", name(index, i)));
        }
    }
    let mut after = library.to_vec();
    for &(out, inc) in &ids {
        match after.iter().position(|&i| i == out) {
            Some(at) => {
                after.remove(at);
            }
            None if commanders.contains(&out) => {
                return Err(format!("{} is a commander of {key}, not a card of its library", name(index, out)));
            }
            None => return Err(format!("{} is not in deck {key} (or has no copy left)", name(index, out))),
        }
        if !basic(inc) && (library.contains(&inc) || commanders.contains(&inc)) {
            return Err(format!("{} is already in deck {key}", name(index, inc)));
        }
    }
    after.extend(ids.iter().map(|p| p.1));
    Ok((ids, after))
}

// ------------------------------------------------------------------------------------------------ ownership and engine

#[derive(Serialize)]
struct Held {
    deck: String,
    status: String,
    confirmed: bool,
}

#[derive(Serialize)]
struct Incoming {
    card: String,
    /// basic lands are never listed, so no deck is asked about them
    basic: bool,
    held_by: Vec<Held>,
}

#[derive(Serialize)]
struct Outgoing {
    card: String,
    status: String,
}

#[derive(Serialize)]
struct Ownership {
    /// why there is no status for this deck (not one of JD's, or no file)
    note: Option<String>,
    confirmed: Option<String>,
    out: Vec<Outgoing>,
    r#in: Vec<Incoming>,
}

fn status_in(index: &Index, record: Option<&DeckRecord>, i: u32) -> String {
    if is_basic_land(&index.cards[i as usize]) {
        return "basic land, never listed".into();
    }
    record
        .and_then(|r| r.cards.iter().find(|(n, _)| digest::resolve(index, n).contains(&i)))
        .map_or_else(|| "not recorded".into(), |(_, s)| s.to_string())
}

fn ownership_of(
    project: &Project,
    index: &Index,
    key: &str,
    mine: &[map::MineDeck],
    swaps: &[(u32, u32)],
) -> Result<Ownership, String> {
    let path = project.data("ownership.toml");
    let mut own = Ownership { note: None, confirmed: None, out: vec![], r#in: vec![] };
    let records = if path.is_file() {
        ownership::records(&path)?
    } else {
        own.note = Some("no data/ownership.toml".into());
        BTreeMap::new()
    };
    if !mine.iter().any(|d| d.deck.key == key) {
        own.note = Some(format!("{key} is not one of your decks: it has no ownership record"));
    } else {
        own.confirmed = records.get(key).and_then(|r| r.confirmed.clone());
    }
    for &(out, inc) in swaps {
        own.out.push(Outgoing { card: name(index, out), status: status_in(index, records.get(key), out) });
        let basic = is_basic_land(&index.cards[inc as usize]);
        let held_by = mine
            .iter()
            .filter(|d| d.deck.key != key && !basic)
            .filter(|d| {
                let all = d.deck.cards.iter().chain(std::iter::once(&d.deck.commander));
                all.chain(d.deck.commander2.iter()).any(|n| digest::resolve(index, n).contains(&inc))
            })
            .map(|d| {
                let record = records.get(&d.deck.key);
                Held {
                    deck: d.deck.key.clone(),
                    status: status_in(index, record, inc),
                    confirmed: record.is_some_and(|r| r.confirmed.is_some()),
                }
            })
            .collect();
        own.r#in.push(Incoming { card: name(index, inc), basic, held_by });
    }
    Ok(own)
}

#[derive(Serialize)]
struct EngineCard {
    card: String,
    status: String,
}

fn engine_of(project: &Project, index: &Index, swaps: &[(u32, u32)]) -> Result<Vec<EngineCard>, String> {
    let engine = facts::engine_facts(project, index)?;
    Ok(swaps
        .iter()
        .map(|&(_, i)| {
            let status = match (&engine.unavailable, engine.status.get(&i)) {
                _ if !engine.present => "no engine data in this project".to_string(),
                (Some(why), _) => format!("unavailable: {why}; run `cardgen export`"),
                (None, Some((s, note))) if note.is_empty() => facts::status_label(s),
                (None, Some((s, note))) => format!("{} ({note})", facts::status_label(s)),
                (None, None) => "no engine record (status unknown)".to_string(),
            };
            EngineCard { card: name(index, i), status }
        })
        .collect())
}

// ------------------------------------------------------------------------------------------------ the report

#[derive(Serialize)]
struct Commander {
    name: String,
    mana_cost: String,
    mana_value: f32,
    roles: Vec<String>,
}

#[derive(Serialize)]
struct Header {
    deck: String,
    commanders: Vec<Commander>,
    identity: String,
    tiers: Vec<String>,
    catalog_date: String,
    role_table: String,
    cards_seen: usize,
    game_changer_rule: String,
    guide: Option<String>,
}

struct Report {
    header: Header,
    before: Side,
    after: Option<Side>,
    swaps: Vec<Swap>,
    ownership: Option<Ownership>,
    engine: Vec<EngineCard>,
}

struct Options {
    deck: String,
    pairs: Vec<(String, String)>,
    seen: usize,
    json: bool,
    data_dir: Option<PathBuf>,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options { deck: String::new(), pairs: vec![], seen: DEFAULT_SEEN, json: false, data_dir: None };
    let mut once = BTreeSet::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a != "--swap" && !once.insert(a.as_str()) {
            return Err(format!("{a} given twice\n{USAGE}"));
        }
        let mut value =
            || it.next().filter(|v| !v.starts_with("--")).cloned().ok_or_else(|| format!("{a} needs a value\n{USAGE}"));
        match a.as_str() {
            "--deck" => o.deck = value()?,
            "--swap" => {
                let v = value()?;
                let pair = v
                    .split_once("=>")
                    .map(|(x, y)| (x.trim().to_string(), y.trim().to_string()))
                    .filter(|(x, y)| !x.is_empty() && !y.is_empty() && !y.contains("=>"));
                o.pairs.push(pair.ok_or_else(|| format!("malformed swap '{v}': write \"Out=>In\"\n{USAGE}"))?);
            }
            "--seen" => {
                let v = value()?;
                o.seen = v
                    .parse()
                    .ok()
                    .filter(|n| *n >= 1)
                    .ok_or_else(|| format!("--seen needs a whole number of 1 or more, got '{v}'"))?;
            }
            "--json" => o.json = true,
            "--data-dir" => o.data_dir = Some(PathBuf::from(value()?)),
            other => return Err(format!("unknown argument '{other}'\n{USAGE}")),
        }
    }
    if o.deck.is_empty() {
        return Err(USAGE.into());
    }
    Ok(o)
}

/// the tier of a pool deck of `data/decks.json`
fn pool_tier(project: &Project, key: &str) -> Result<Option<String>, String> {
    let v: Value = serde_json::from_str(&data::read(&project.data("decks.json"))?).map_err(|e| e.to_string())?;
    let found = v["pool"].as_array().into_iter().flatten().find(|d| d["key"].as_str() == Some(key));
    Ok(found.and_then(|d| d["tier"].as_str()).map(String::from))
}

fn build(project: &Project, o: &Options) -> Result<Report, String> {
    let deck = knowledge::load_deck(project, &o.deck).map_err(|e| e.to_string())?;
    let (index, table) = digest::open(project, o.data_dir.as_deref())?;
    let key = deck.key.clone();
    let ident = knowledge::deck_ident(&deck)?;

    let in_deck = |n: &str| -> Result<u32, String> {
        digest::resolve(&index, n).first().copied().ok_or_else(|| {
            format!("deck {key}: '{n}' is not in the catalog: it is older than the list; run `cardgen bulk-sync`")
        })
    };
    let mut library =
        deck.cards.iter().filter(|n| !n.trim().is_empty()).map(|n| in_deck(n)).collect::<Result<Vec<_>, _>>()?;
    let mut commanders = vec![];
    for n in std::iter::once(&deck.commander).chain(deck.commander2.iter()).filter(|n| !n.trim().is_empty()) {
        let i = in_deck(n)?;
        if let Some(at) = library.iter().position(|&c| c == i) {
            library.remove(at);
        }
        commanders.push(i);
    }
    if o.seen > library.len() {
        return Err(format!("--seen {} is more than the {} cards of the library", o.seen, library.len()));
    }
    let by_name = |v: &mut Vec<u32>| index.sort(v, knowledge::Sort::Name);
    let (swaps, mut after) = apply(&index, &key, &library, &commanders, &o.pairs)?;
    by_name(&mut library);
    by_name(&mut after);

    let decks_file = project.data("decks.json");
    let mine = map::load_mine(&decks_file)?;
    let own = mine.iter().find(|d| d.deck.key == key);
    let (tiers, gc_rule) = match own {
        Some(d) => (d.tiers.clone(), "no Game Changer rule is recorded for your decks".to_string()),
        None => {
            let tier = pool_tier(project, &key)?;
            let rule = match tier.as_deref().and_then(gc_rules) {
                Some((lo, hi)) => format!("pool tier {} allows {lo} to {hi}", tier.as_deref().unwrap_or("")),
                None => "no Game Changer limit is recorded for this deck".to_string(),
            };
            (tier.into_iter().collect(), rule)
        }
    };

    // the deck's own ban waivers and guide, from data/my_decks.toml
    let (mut waived, mut guide) = (BTreeSet::new(), None);
    if own.is_some() && project.data("my_decks.toml").is_file() {
        if let Some(d) = data::load_my_decks(project)?.into_iter().find(|d| d.key == key) {
            guide = Some(format!("decklists/{}", d.file));
            let allowed = |c: &Card| {
                c.legal == Legal::Banned
                    && (d.ignore_bans || d.allow_banned.iter().any(|a| front_face(a) == front_face(&c.raw.name)))
            };
            waived = library
                .iter()
                .chain(&after)
                .chain(&commanders)
                .copied()
                .filter(|&i| allowed(&index.cards[i as usize]))
                .collect();
        }
    }

    let header = Header {
        deck: key.clone(),
        commanders: commanders
            .iter()
            .map(|&i| {
                let c = &index.cards[i as usize];
                Commander {
                    name: c.raw.name.clone(),
                    mana_cost: front_cost(c).to_string(),
                    mana_value: mana_value(c),
                    roles: card_roles(&index, i).to_vec(),
                }
            })
            .collect(),
        identity: if ident == 0 { "C".into() } else { knowledge::ident_string(ident) },
        tiers,
        catalog_date: index.bulk_updated_at.clone(),
        role_table: table.kind(),
        cards_seen: o.seen,
        game_changer_rule: gc_rule,
        guide,
    };
    let ctx =
        Deck { index: &index, table: &table, subtypes: subtype_words(&index), commanders, ident, seen: o.seen, waived };
    let before = ctx.side(&library);
    let (after, verdicts, ownership, engine) = if swaps.is_empty() {
        (None, vec![], None, vec![])
    } else {
        (
            Some(ctx.side(&after)),
            swaps.iter().map(|&(out, inc)| judge(&index, &table, out, inc)).collect(),
            Some(ownership_of(project, &index, &key, &mine, &swaps)?),
            engine_of(project, &index, &swaps)?,
        )
    };
    Ok(Report { header, before, after, swaps: verdicts, ownership, engine })
}

// ------------------------------------------------------------------------------------------------ JSON

/// the items of `b` that `a` does not have (counting copies)
fn extra(a: &[Value], b: &[Value]) -> Vec<Value> {
    let mut left: HashMap<String, usize> = HashMap::new();
    for v in a {
        *left.entry(v.to_string()).or_default() += 1;
    }
    b.iter()
        .filter(|v| match left.get_mut(&v.to_string()) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
        .cloned()
        .collect()
}

/// `after` minus `before`, number by number; a list of names becomes what was added and removed
fn change(before: &Value, after: &Value) -> Value {
    match (before, after) {
        (Value::Number(a), Value::Number(b)) => match (a.as_i64(), b.as_i64()) {
            (Some(a), Some(b)) => json!(b - a),
            _ => json!(((b.as_f64().unwrap_or(0.0) - a.as_f64().unwrap_or(0.0)) * 100.0).round() / 100.0),
        },
        (Value::Object(a), Value::Object(b)) => {
            Value::Object(a.iter().map(|(k, v)| (k.clone(), change(v, b.get(k).unwrap_or(&Value::Null)))).collect())
        }
        (Value::Array(a), Value::Array(b)) if a.iter().chain(b).all(Value::is_string) => {
            json!({"added": extra(a, b), "removed": extra(b, a)})
        }
        (Value::Array(a), Value::Array(b)) => Value::Array(a.iter().zip(b).map(|(a, b)| change(a, b)).collect()),
        (Value::String(a), Value::String(b)) if a == b => json!(a),
        _ => Value::Null,
    }
}

fn value<T: Serialize>(v: &T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

fn to_json(r: &Report) -> Result<String, String> {
    let mut out = value(&r.header)?;
    out["rules"] = json!({"odds": ODDS_RULE, "tutors": TUTOR_RULE, "sources": SOURCE_RULE, "pips": PIP_RULE});
    match &r.after {
        None => out["census"] = value(&r.before)?,
        Some(after) => {
            let (b, a) = (value(&r.before)?, value(after)?);
            out["change"] = change(&b, &a);
            out["before"] = b;
            out["after"] = a;
            out["slot_rule"] = json!(SLOT_RULE);
            out["swaps"] = value(&r.swaps)?;
            out["invariants"] = json!(INVARIANTS_NOTE);
            out["ownership"] = value(&r.ownership)?;
            out["engine_status"] = json!({"note": ENGINE_NOTE, "incoming": value(&r.engine)?});
        }
    }
    serde_json::to_string_pretty(&out).map(|s| s + "\n").map_err(|e| e.to_string())
}

// ------------------------------------------------------------------------------------------------ text

/// `8`, or `8 -> 9 (+1)` with a package
fn num(before: usize, after: Option<usize>, unit: &str) -> String {
    match after {
        None => format!("{before}{unit}"),
        Some(a) => format!("{before}{unit} -> {a}{unit} ({:+})", a as i64 - before as i64),
    }
}

/// names in list order, copies as `Island x8`, unreviewed ones with `?`
fn list(cards: &[String], open: &BTreeSet<&String>) -> String {
    let mut out: Vec<(&String, usize)> = vec![];
    for c in cards {
        match out.iter_mut().find(|(n, _)| *n == c) {
            Some((_, k)) => *k += 1,
            None => out.push((c, 1)),
        }
    }
    let shown: Vec<String> = out
        .iter()
        .map(|(n, k)| {
            let mark = if open.contains(n) { "?" } else { "" };
            if *k > 1 { format!("{n}{mark} x{k}") } else { format!("{n}{mark}") }
        })
        .collect();
    shown.join("; ")
}

struct Text<'a> {
    out: String,
    open: BTreeSet<&'a String>,
}

impl Text<'_> {
    fn line(&mut self, s: impl AsRef<str>) {
        self.out.push_str(s.as_ref());
        self.out.push('\n');
    }

    /// the names behind a count; with a package, also what left and what came
    fn names(&mut self, label: &str, before: &[String], after: Option<&[String]>) {
        let empty = after.is_none_or(<[String]>::is_empty);
        if before.is_empty() && empty {
            return;
        }
        let shown = if before.is_empty() { "-".to_string() } else { list(before, &self.open) };
        self.line(format!("      {label}: {shown}"));
        let Some(after) = after else { return };
        let strings = |v: &[String]| v.iter().map(|s| json!(s)).collect::<Vec<_>>();
        let (b, a) = (strings(before), strings(after));
        for (what, v) in [("leaves", extra(&a, &b)), ("comes", extra(&b, &a))] {
            let v: Vec<String> = v.iter().filter_map(|s| s.as_str().map(String::from)).collect();
            if !v.is_empty() {
                self.line(format!("        {what}: {}", list(&v, &self.open)));
            }
        }
    }

    fn rows(&mut self, before: &[Row], after: Option<&[Row]>) {
        let mut none = vec![];
        for (n, b) in before.iter().enumerate() {
            let a = after.map(|a| &a[n]);
            if b.count == 0 && a.is_none_or(|a| a.count == 0) && b.commanders.is_empty() {
                none.push(b.role.clone());
                continue;
            }
            let mut s = format!(
                "  {}: {}; odds {}",
                b.role,
                num(b.count, a.map(|a| a.count), ""),
                num(b.odds_percent as usize, a.map(|a| a.odds_percent as usize), "%")
            );
            if let Some(t) = b.tutors {
                let _ = write!(s, "; tutors that could find one {}", num(t, a.and_then(|a| a.tutors), ""));
            }
            self.line(s);
            self.names("cards", &b.cards, a.map(|a| a.cards.as_slice()));
            self.names("tutors", &b.tutor_cards, a.map(|a| a.tutor_cards.as_slice()));
            self.names(
                "tutors whose limit was not read (not counted)",
                &b.tutor_cards_not_read,
                a.map(|a| a.tutor_cards_not_read.as_slice()),
            );
            self.names("commander (not in the odds)", &b.commanders, None);
            self.names(
                "commander that can search for one",
                &b.commander_tutors,
                a.map(|a| a.commander_tutors.as_slice()),
            );
        }
        if !none.is_empty() {
            self.line(format!("  none: {}", none.join(", ")));
        }
    }
}

fn to_text(r: &Report) -> String {
    let (h, b, a) = (&r.header, &r.before, r.after.as_ref());
    let open = b.unreviewed.iter().chain(a.iter().flat_map(|a| a.unreviewed.iter())).collect();
    let mut t = Text { out: String::new(), open };

    t.line(format!("CENSUS {}", h.deck));
    for c in &h.commanders {
        let roles = if c.roles.is_empty() { "none".to_string() } else { c.roles.join(", ") };
        let mark = if t.open.contains(&c.name) { "?" } else { "" };
        t.line(format!(
            "commander: {}{mark} {} (mana value {}; roles: {roles}); not in the library, never in the odds",
            c.name, c.mana_cost, c.mana_value
        ));
    }
    t.line(format!(
        "identity: {}; tiers: {}",
        h.identity,
        if h.tiers.is_empty() { "-".into() } else { h.tiers.join(", ") }
    ));
    t.line(format!("catalog data: {}; role table: {}", h.catalog_date, h.role_table));
    if !r.swaps.is_empty() {
        t.line(format!(
            "package: {} pair(s), applied together; every number is before -> after (change)",
            r.swaps.len()
        ));
    }

    t.line("");
    t.line(format!(
        "ROLES (library {} cards; {} cards seen; ? = role tags not reviewed)",
        num(b.library, a.map(|a| a.library), ""),
        h.cards_seen
    ));
    t.line(format!("  {ODDS_RULE}"));
    t.line(format!("  {TUTOR_RULE}"));
    t.line("Families (a card counts once per family; a role in no family is its own family)");
    t.rows(&b.families, a.map(|a| a.families.as_slice()));
    t.line("Roles");
    t.rows(&b.roles, a.map(|a| a.roles.as_slice()));
    t.line(format!(
        "  nonland cards with no role: {}",
        num(b.nonland_no_role.count, a.map(|a| a.nonland_no_role.count), "")
    ));
    t.names("cards", &b.nonland_no_role.cards, a.map(|a| a.nonland_no_role.cards.as_slice()));

    t.line("");
    t.line("CURVE AND TYPES (library; front face; X counts as 0)");
    for (k, n) in &b.mana_value {
        t.line(format!("  mana value {k}: {}", num(*n, a.map(|a| a.mana_value[k]), "")));
    }
    t.line(format!("  nonland cards: {}", num(b.nonlands, a.map(|a| a.nonlands), "")));
    let average = match a {
        None => format!("{:.2}", b.average_mana_value),
        Some(a) => format!(
            "{:.2} -> {:.2} ({:+.2})",
            b.average_mana_value,
            a.average_mana_value,
            a.average_mana_value - b.average_mana_value
        ),
    };
    t.line(format!("  average mana value of the nonland cards: {average}"));
    t.line("  cards by type (a card with two types counts in both):");
    for k in CARD_TYPES {
        t.line(format!("    {k}: {}", num(b.types[k], a.map(|a| a.types[k]), "")));
    }

    t.line("");
    t.line("MANA");
    t.line(format!("  lands: {}", num(b.lands, a.map(|a| a.lands), "")));
    t.line(format!("  basic lands: {}", num(b.basic_lands, a.map(|a| a.basic_lands), "")));
    t.line(format!("  nonland ramp: {}", num(b.nonland_ramp, a.map(|a| a.nonland_ramp), "")));
    t.line(format!("  How a source is decided: {SOURCE_RULE}."));
    let shown: Vec<char> = COLOURS
        .into_iter()
        .filter(|c| {
            let k = c.to_string();
            let in_identity = h.identity.contains(*c);
            let needed = |s: &Side| s.pips.get(&k).is_some_and(|n| *n > 0);
            in_identity || needed(b) || a.is_some_and(needed)
        })
        .collect();
    for c in &shown {
        let k = c.to_string();
        let (s, x) = (&b.sources[&k], a.map(|a| &a.sources[&k]));
        t.line(format!(
            "  {{{c}}} sources: lands {}; nonlands {}; land on another face only {}",
            num(s.lands, x.map(|x| x.lands), ""),
            num(s.nonlands, x.map(|x| x.nonlands), ""),
            num(s.land_faces, x.map(|x| x.land_faces), "")
        ));
        t.names("lands", &s.land_cards, x.map(|x| x.land_cards.as_slice()));
        t.names("nonlands", &s.nonland_cards, x.map(|x| x.nonland_cards.as_slice()));
        t.names("land faces", &s.land_face_cards, x.map(|x| x.land_face_cards.as_slice()));
    }
    let pips: Vec<String> = shown
        .iter()
        .map(|c| c.to_string())
        .filter(|k| b.pips.contains_key(k))
        .map(|k| format!("{{{k}}} {}", num(b.pips[&k], a.map(|a| a.pips[&k]), "")))
        .collect();
    t.line(format!("  pips ({PIP_RULE}):"));
    t.line(format!("    {}", if pips.is_empty() { "none".into() } else { pips.join(", ") }));

    t.line("");
    t.line("LIMITS");
    t.line(format!("  deck size: {} (100 expected)", num(b.deck_size, a.map(|a| a.deck_size), "")));
    for (label, before, after) in [
        ("not Commander-legal", &b.not_legal, a.map(|a| &a.not_legal)),
        ("outside the identity", &b.outside_identity, a.map(|a| &a.outside_identity)),
    ] {
        let now = after.unwrap_or(before);
        let flag = if now.is_empty() { "  " } else { "!!" };
        let count = num(before.len(), after.map(Vec::len), "");
        t.line(format!("{flag}{label}: {count}"));
        t.names("cards", before, after.map(Vec::as_slice));
    }
    t.line(format!(
        "  Game Changers: {} ({})",
        num(b.game_changers.count, a.map(|a| a.game_changers.count), ""),
        h.game_changer_rule
    ));
    t.names("cards", &b.game_changers.cards, a.map(|a| a.game_changers.cards.as_slice()));

    if !r.swaps.is_empty() {
        t.line("");
        t.line(format!("SWAPS ({SLOT_RULE})"));
        for s in &r.swaps {
            let mark = |n: &String| if s.unreviewed.contains(n) { format!("{n}?") } else { n.clone() };
            t.line(format!("  {} => {}: {} by the heuristic", mark(&s.out), mark(&s.r#in), s.result));
            for f in &s.failed {
                t.line(format!("      fails: {f}"));
            }
            if let Some(n) = &s.note {
                t.line(format!("      {n}"));
            }
            let fam = |f: &[String]| if f.is_empty() { "no role".to_string() } else { f.join(", ") };
            t.line(format!("      type: {} => {}", s.out_type, s.in_type));
            t.line(format!("      mana value: {} => {}", s.out_mana_value, s.in_mana_value));
            t.line(format!("      role families: {} => {}", fam(&s.out_families), fam(&s.in_families)));
        }
        let guide = h.guide.as_ref().map(|g| format!(" ({g})")).unwrap_or_default();
        t.line(format!("  {INVARIANTS_NOTE}{guide}."));
    }

    if let Some(o) = &r.ownership {
        t.line("");
        t.line("OWNERSHIP (data/ownership.toml)");
        match (&o.note, &o.confirmed) {
            (Some(n), _) => t.line(format!("  {n}")),
            (None, Some(d)) => t.line(format!("  {}: confirmed {d}", h.deck)),
            (None, None) => t.line(format!("  {}: unconfirmed (treat its statuses as unknown)", h.deck)),
        }
        for c in &o.out {
            t.line(format!("  out {}: {}", c.card, c.status));
        }
        for c in &o.r#in {
            let held: Vec<String> = c
                .held_by
                .iter()
                .map(|x| {
                    let open = if x.confirmed { "" } else { ", deck unconfirmed" };
                    format!("{} ({}{open})", x.deck, x.status)
                })
                .collect();
            let place = if c.basic {
                "basic land, never listed".to_string()
            } else if held.is_empty() {
                "in none of your decks".to_string()
            } else {
                format!("in {}", held.join(", "))
            };
            t.line(format!("  in {}: {place}", c.card));
        }
    }

    if !r.engine.is_empty() {
        t.line("");
        t.line("ENGINE STATUS OF THE INCOMING CARDS");
        t.line(format!("  {ENGINE_NOTE}"));
        for c in &r.engine {
            t.line(format!("  {}: {}", c.card, c.status));
        }
    }
    t.out
}

/// `cardgen census ...`: the report to print. Every error comes before any output.
pub fn command(project: &Project, args: &[String]) -> Result<String, String> {
    let o = options(args)?;
    let report = build(project, &o)?;
    if o.json { to_json(&report) } else { Ok(to_text(&report)) }
}
