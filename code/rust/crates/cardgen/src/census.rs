//! `cardgen census --deck KEY [--swap "Out=>In" ...]`: what a deck is made of, and what a package of swaps changes.
//! Read-only. It counts and flags; it gives no verdict on a card. See README.md ("Census").
//!
//! The deck is `data/decks.json`, the cards are the catalog (`oracle.json`) with its role table (`roles.json`), the
//! ownership is `data/ownership.toml` and the deck's invariants are `data/knowledge/deck_invariants.toml` (see
//! `invariants.rs`). Cards are read by their front face (a tutor's search sees both halves of a split card).
//! Commanders are not in the library: they are named apart and are in no count of odds, curve, types, mana or pips
//! (the Limits and Invariants sections do read them).

use crate::data::{self, Project, front_face};
use crate::decks::gc_rules;
use crate::digest::{self, Review, Table};
use crate::facts;
use crate::invariants;
use crate::knowledge::{self, Card, Index, Legal, fold};
use crate::ownership::{self, DeckRecord};
use crate::{map, roles};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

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
     search (read from Oracle text: card type, subtype, supertype, colour, mana value, mana cost, name) can find one of \
     the cards; a variable mana value limit (X or less, equal to ..., less than ...) is taken as one that can be met; \
     a tutor whose search puts the card into the graveyard is counted and marked; a search limit that cannot be read is \
     listed apart, not counted";
const SOURCE_RULE: &str = "a card is a source of a colour when the catalog's produced_mana has it (so an 'any color' \
     card is a source of every colour, and so are Treasure makers, filters, restricted mana and a card that gives the \
     mana to an opponent); a land with no produced_mana that searches for a land (a fetchland) is a source of the \
     colours of the lands of this library it can find; a nonland whose only land is another face is listed apart; \
     effects that change other lands (Urborg, Chromatic Lantern) and nonland land searches are not counted";
const PIP_RULE: &str = "coloured and {C} symbols in the front-face mana costs of the nonland cards; a hybrid symbol \
     counts for each of its colours, a {2/W} for W and a Phyrexian symbol for its colour (both for a hybrid Phyrexian one)";
/// completed by what this deck's invariants allow it to say (`invariants::slot_clause`)
const SLOT_RULE: &str = "Slot rule v2, a heuristic over role tags: land for land; nonlands share a role family; mana \
     value in at most mana value out plus one; type is shown, not gating";
const ENGINE_NOTE: &str = "Engine status is not a reason for or against a card.";

// ------------------------------------------------------------------------------------------------ one card

/// the type line of the front face
pub(crate) fn front_type(c: &Card) -> &str {
    c.raw.type_line.split(" // ").next().unwrap_or("")
}

/// the lower-case words before and after the dash of a type line
fn type_words(line: &str) -> (Vec<String>, Vec<String>) {
    let (head, subs) = line.split_once('—').unwrap_or((line, ""));
    let words = |s: &str| s.split_whitespace().map(str::to_lowercase).collect();
    (words(head), words(subs))
}

pub(crate) fn has_type(c: &Card, word: &str) -> bool {
    type_words(front_type(c)).0.iter().any(|w| w == word)
}

pub(crate) fn is_land(c: &Card) -> bool {
    has_type(c, "land")
}

pub(crate) fn is_basic_land(c: &Card) -> bool {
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

/// the colours of every card as the catalog gives them, by oracle id: the card's own (both halves of a split card),
/// else its front face's. `knowledge::Raw` does not keep them.
fn catalog_colours(path: &Path) -> Result<HashMap<String, BTreeSet<char>>, String> {
    #[derive(Deserialize)]
    struct Oracle {
        cards: Vec<Record>,
    }
    #[derive(Deserialize)]
    struct Record {
        #[serde(default)]
        oracle_id: String,
        colors: Option<Vec<String>>,
        card_faces: Option<Vec<Front>>,
    }
    #[derive(Deserialize)]
    struct Front {
        colors: Option<Vec<String>>,
    }
    let oracle: Oracle =
        serde_json::from_str(&data::read(path)?).map_err(|e| format!("{}: cannot read it ({e})", path.display()))?;
    Ok(oracle
        .cards
        .into_iter()
        .map(|c| {
            let front = || c.card_faces.and_then(|f| f.into_iter().next()).and_then(|f| f.colors);
            let colours = c.colors.or_else(front).unwrap_or_default();
            (c.oracle_id, colours.iter().filter_map(|s| s.chars().next()).collect())
        })
        .collect())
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

pub(crate) fn family(role: &str) -> &str {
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
    Either(f32, f32),
    /// `mana cost {0} or {1}`: the printed cost, not the mana value
    ZeroOrOneCost,
}

/// one card a `search your library for ...` of a card asks for (`a blue card, a red card` asks for two)
#[derive(Debug, Clone)]
struct Search {
    /// any one of these (each a conjunction; an empty one is "a card")
    any_of: Vec<Vec<Term>>,
    value: Value0,
    named: Option<String>,
    /// what is found goes into the graveyard
    to_graveyard: bool,
}

/// what a search reads a card with
struct Reader<'a> {
    index: &'a Index,
    subtypes: BTreeSet<String>,
    /// the subtypes a changeling has
    creature_types: BTreeSet<String>,
    colours: HashMap<String, BTreeSet<char>>,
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

/// words that can join two things a search asks for, or a search to what is done with the cards
const JOINERS: [&str; 8] = [", and/or ", ", and ", ", or ", ", ", " and/or ", " and ", " or ", " "];
/// the first words of what is done with the cards: nothing from here on limits the search
const ACTIONS: [&str; 13] = [
    "put", "puts", "reveal", "reveals", "[reveal", "exile", "exiles", "then", "shuffle", "shuffles", "cast", "where",
    "instead",
];

/// the joiner a text starts with, and the text after it
fn joined(text: &str) -> Option<(&str, &str)> {
    JOINERS.iter().find_map(|j| text.strip_prefix(j).map(|rest| (*j, rest)))
}

/// the longest card name of the catalog that a text starts with, and the text after it
fn card_name<'a>(text: &'a str, index: &Index) -> Option<(String, &'a str)> {
    let ends =
        std::iter::once(text.len()).chain(text.char_indices().rev().filter(|x| " ,)".contains(x.1)).map(|x| x.0));
    ends.map(|end| text.split_at(end)).find(|(n, _)| !index.lookup(n).is_empty()).map(|(n, rest)| (fold(n), rest))
}

/// the limit after `with`, and the text after it; `None`: a limit that cannot be read
fn limit(with: &str, own_value: f32) -> Option<(Value0, &str)> {
    if let Some(rest) = with.strip_prefix("different names") {
        // `... that each have mana value X or less`
        return match rest.strip_prefix(" that each have ") {
            Some(more) => limit(more, own_value),
            None => Some((Value0::Any, rest)),
        };
    }
    if let Some(rest) = with.strip_prefix("the same mana value as this card") {
        return Some((Value0::Exactly(own_value), rest));
    }
    if let Some(rest) = with.strip_prefix("mana cost {0} or {1}") {
        return Some((Value0::ZeroOrOneCost, rest));
    }
    let v = with.strip_prefix("mana value ")?;
    if let Some(rest) = v.strip_prefix("x or less").or_else(|| v.strip_prefix('x')) {
        return Some((Value0::Any, rest));
    }
    if v.starts_with("equal to ") || v.starts_with("less than ") {
        let end = [",", " and put", " and reveal", " and exile"].iter().filter_map(|p| v.find(p)).min();
        let (variable, rest) = v.split_at(end.unwrap_or(v.len()));
        // `... that Aura and with a different name`: a second limit, or a second card
        let more = [" and ", " with ", " or a ", " or an "].iter().any(|p| variable.contains(p));
        return (!more).then_some((Value0::Any, rest));
    }
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, rest) = v.split_at(digits(v));
    let n: f32 = number.parse().ok()?;
    if let Some(rest) = rest.strip_prefix(" or less") {
        return Some((Value0::AtMost(n), rest));
    }
    if let Some(rest) = rest.strip_prefix(" or greater") {
        return Some((Value0::AtLeast(n), rest));
    }
    if let Some((second, more)) = rest.strip_prefix(" or ").map(|m| m.split_at(digits(m)))
        && let Ok(second) = second.parse()
    {
        return Some((Value0::Either(n, second), more));
    }
    Some((Value0::Exactly(n), rest))
}

/// the alternatives named by the words before `card`; `None`: a word that cannot be read
fn alternatives(desc: &str, subtypes: &BTreeSet<String>) -> Option<Vec<Vec<Term>>> {
    let desc = desc.replace(" and/or ", ",").replace(" or ", ",");
    let mut any_of = vec![];
    for alt in desc.split(',') {
        let mut terms = vec![];
        for w in alt.split_whitespace().filter(|w| !COUNT_WORDS.contains(w) && *w != "or") {
            terms.push(term(w, subtypes)?);
        }
        any_of.push(terms);
    }
    // `three cards`, `a card`: the empty conjunction matches every card
    if any_of.len() > 1 {
        any_of.retain(|a| !a.is_empty());
    }
    let noun = |t: &Term| matches!(t, Term::Type(_) | Term::Permanent | Term::Subtype(_));
    let colour = |t: &Term| matches!(t, Term::Colour(_) | Term::Colourless | Term::Multicoloured);
    // taken before the sharing below: `basic` alone (`a basic, sphere, or locus land card`) covers its own noun only
    let first = any_of.first().filter(|a| a.iter().any(noun)).cloned().unwrap_or_default();
    // `a red or white instant card`, `a basic, sphere, or locus land card`: adjectives alone share the last noun
    let last = any_of.last().cloned().unwrap_or_default();
    if let Some(head) = last.iter().rfind(|t| noun(t)) {
        for alt in any_of.iter_mut().filter(|a| !a.is_empty() && !a.iter().any(noun)) {
            // `white or blue legendary creature` could mean two things
            if last.iter().any(|t| !noun(t) && !(colour(t) && alt.iter().any(colour))) {
                return None;
            }
            alt.push(head.clone());
        }
    }
    // `a basic Forest or Island card`, `red instant and/or sorcery cards`: the first adjectives cover the nouns after
    let adjectives: Vec<Term> = first.into_iter().filter(|t| !noun(t)).collect();
    for alt in any_of.iter_mut().skip(1) {
        if alt.iter().all(noun) {
            alt.extend(adjectives.iter().cloned());
        }
    }
    Some(any_of)
}

/// the words before the first `card` of a text, what they ask for and the text after that word; `None`: there is no
/// `card`, or a word before it cannot be read
fn described<'a>(text: &'a str, subtypes: &BTreeSet<String>) -> Option<(&'a str, Vec<Vec<Term>>, &'a str)> {
    let mut at = 0;
    loop {
        let word = text[at..].split(' ').next().unwrap_or("");
        let bare = word.trim_end_matches([',', ':', ')']);
        if bare == "card" || bare == "cards" {
            let desc = &text[..at];
            return Some((desc, alternatives(desc, subtypes)?, &text[at + bare.len()..]));
        }
        at += word.len() + 1;
        if at >= text.len() {
            return None;
        }
    }
}

/// the first `... card` of a text with its limit, the text after them, and whether the words count the cards (`a number
/// of`); `None`: a part of it cannot be read
fn wanted<'a>(text: &'a str, own_value: f32, reader: &Reader) -> Option<(Search, &'a str, bool)> {
    let (desc, any_of, mut rest) = described(text, &reader.subtypes)?;
    let mut search = Search { any_of, value: Value0::Any, named: None, to_graveyard: false };
    if let Some(named) = rest.strip_prefix(" named ") {
        let (name, after) = card_name(named, reader.index)?;
        (search.named, rest) = (Some(name), after);
    } else if let Some(with) = rest.strip_prefix(" with ") {
        (search.value, rest) = limit(with, own_value)?;
    }
    Some((search, rest, desc.split_whitespace().any(|w| w == "number")))
}

/// whether the words say that cards go into the graveyard and name no other place
fn only_to_graveyard(text: &str) -> bool {
    (text.contains("into your graveyard") || text.contains("into their graveyard"))
        && !["hand", "battlefield", "top of"].iter().any(|w| text.contains(w))
}

/// every card one search asks for, added to `out` (`None` at the first part that cannot be read); returns the text
/// left, which may hold another search
fn search_of<'a>(after_for: &'a str, own_value: f32, reader: &Reader, out: &mut Vec<Option<Search>>) -> &'a str {
    let from = out.len();
    let mut text = after_for;
    let left = loop {
        let Some((search, mut rest, number)) = wanted(text, own_value, reader) else {
            out.push(None);
            return after_for;
        };
        // `named Heart-Piercer Bow or Vial of Dragonfire`
        let mut names = vec![];
        while search.named.is_some() {
            let more = joined(rest).filter(|(j, _)| j.ends_with("or "));
            let Some((name, after)) = more.and_then(|(_, t)| card_name(t, reader.index)) else { break };
            names.push(name);
            rest = after;
        }
        let next = match joined(rest) {
            _ if rest.is_empty() || rest == ")" => None,
            Some((_, t)) if ACTIONS.contains(&t.split([' ', ',']).next().unwrap_or("")) => None,
            // `a number of basic land cards equal to ...` counts the cards
            Some((_, t)) if number && (t.starts_with("equal to ") || t.starts_with("less than or equal to ")) => None,
            // another card; anything else (`and a different name`) limits this one
            Some((j, t)) if j != " " && described(t, &reader.subtypes).is_some() => Some(t),
            _ => {
                out.push(None);
                return after_for;
            }
        };
        for name in names {
            out.push(Some(Search { named: Some(name), ..search.clone() }));
        }
        out.push(Some(search));
        match next {
            Some(t) => text = t,
            None => break rest,
        }
    };
    let graveyard = only_to_graveyard(left);
    for s in out[from..].iter_mut().flatten() {
        s.to_graveyard = graveyard;
    }
    left
}

/// every library search of a card's text (reminder text included, so transmute is read), one entry per card asked for;
/// `None` for a part that cannot be read
fn searches(c: &Card, reader: &Reader) -> Vec<Option<Search>> {
    let text = c.text.to_lowercase();
    let mut out: Vec<Option<Search>> = vec![];
    // where the searches of the sentence before start in `out`
    let mut before = 0;
    for sentence in text.split(['.', '\n']) {
        let mut left = sentence;
        if out.len() > before {
            // `Then repeat this process for instant cards with mana values 2 and 1`
            if left.contains("repeat this process for ") {
                out.push(None);
            }
            // `Put those cards into your graveyard, then shuffle`
            if left.trim_start().starts_with("put ") && only_to_graveyard(left) {
                for s in out[before..].iter_mut().flatten() {
                    s.to_graveyard = true;
                }
            }
        }
        before = out.len();
        while let Some(start) = left.find("search") {
            let Some((zone, after)) = left[start..].split_once(" for ") else { break };
            left = if ["your library", "their library", "and library", "and/or library"]
                .iter()
                .any(|z| zone.contains(z))
            {
                search_of(after, c.cmc, reader, &mut out)
            } else {
                after
            };
        }
    }
    out
}

/// the type words a search sees: both halves of a split card (rule 709.4), else the front face
fn search_types(c: &Card) -> (Vec<String>, Vec<String>) {
    let (mut head, mut subs) = type_words(front_type(c));
    if c.raw.layout == "split" {
        for half in c.raw.type_line.split(" // ").skip(1) {
            let (h, s) = type_words(half);
            head.extend(h);
            subs.extend(s);
        }
    }
    (head, subs)
}

impl Reader<'_> {
    fn term_matches(&self, t: &Term, c: &Card) -> bool {
        let (head, subs) = search_types(c);
        let has = |w: &str| head.iter().any(|x| x == w);
        let colours = self.colours.get(&c.raw.oracle_id);
        let count = colours.map_or(0, BTreeSet::len);
        match t {
            Term::Type(w) | Term::Super(w) => has(w),
            Term::Permanent => !has("instant") && !has("sorcery"),
            Term::Not(w) => !has(w),
            Term::Colour(col) => colours.is_some_and(|x| x.contains(col)),
            Term::Colourless => count == 0,
            Term::Multicoloured => count > 1,
            Term::Subtype(w) => {
                subs.iter().any(|x| x == w) || (is_every_creature_type(c) && self.creature_types.contains(w))
            }
        }
    }

    /// whether the search can find the card in a library (a split card there has its combined mana value)
    fn finds(&self, s: &Search, c: &Card) -> bool {
        let v = c.cmc;
        let split = c.raw.layout == "split";
        let value = match s.value {
            Value0::Any => true,
            Value0::AtMost(n) => v <= n,
            Value0::AtLeast(n) => v >= n,
            Value0::Exactly(n) => v == n,
            Value0::Either(a, b) => v == a || v == b,
            Value0::ZeroOrOneCost => !split && matches!(front_cost(c), "{0}" | "{1}"),
        };
        // a split card in a library has both its names
        let halves = if split { usize::MAX } else { 1 };
        let named = |n: &String| c.key == *n || c.raw.name.split(" // ").take(halves).any(|f| fold(f) == *n);
        value
            && s.named.as_ref().is_none_or(named)
            && s.any_of.iter().any(|alt| alt.iter().all(|t| self.term_matches(t, c)))
    }
}

impl Search {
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

/// the words before the dash of every type line of the catalog: card types and supertypes
fn head_words(index: &Index) -> BTreeSet<String> {
    index.cards.iter().flat_map(|c| c.raw.type_line.split(" // ")).flat_map(|line| type_words(line).0).collect()
}

/// the subtypes that are creature types: those on more creature (or kindred) cards than others, because a few creatures
/// are also an Equipment, a Saga or a Forest and a few creature types are also on a noncreature card
fn creature_types(index: &Index) -> BTreeSet<String> {
    let mut balance: BTreeMap<String, i32> = BTreeMap::new();
    for line in index.cards.iter().flat_map(|c| c.raw.type_line.split(" // ")) {
        let (head, subs) = type_words(line);
        let creature = head.iter().any(|w| matches!(w.as_str(), "creature" | "kindred" | "tribal"));
        for w in subs {
            *balance.entry(w).or_default() += if creature { 1 } else { -1 };
        }
    }
    balance.into_iter().filter(|(_, n)| *n > 0).map(|(w, _)| w).collect()
}

/// changeling, or the same in words (Mistform Ultimus): every creature type, in a library too (rule 702.73a)
pub(crate) fn is_every_creature_type(c: &Card) -> bool {
    c.raw.keywords.iter().any(|k| k == "Changeling") || c.text.contains("is every creature type (even if this card")
}

/// the colours a fetchland of this library gives: those of the lands it can find
fn fetched(reader: &Reader, library: &[u32], c: &Card) -> BTreeSet<char> {
    let mut out = BTreeSet::new();
    if !is_land(c) || c.raw.produced_mana.as_ref().is_some_and(|m| !m.is_empty()) {
        return out;
    }
    for s in searches(c, reader).into_iter().flatten().filter(Search::for_lands_only) {
        for &i in library {
            let land = &reader.index.cards[i as usize];
            if is_land(land) && reader.finds(&s, land) {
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
    /// the tutors (commanders included) whose searches put what they find into the graveyard
    tutor_cards_to_graveyard: Vec<String>,
    tutors_not_read: Option<usize>,
    tutor_cards_not_read: Vec<String>,
    /// commanders with the role (never in the count or the odds)
    commanders: Vec<String>,
    /// commanders that can search for one of the cards
    commander_tutors: Vec<String>,
    /// commanders whose search limit cannot be read
    commander_tutors_not_read: Vec<String>,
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

/// what a tutor's searches can do for a list of cards
enum Reach {
    Finds { graveyard_only: bool },
    NotRead,
    CannotFind,
}

/// what every list of a run is counted against
struct Deck<'a> {
    index: &'a Index,
    table: &'a Table,
    reader: Reader<'a>,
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
        let (mut found, mut not_read, mut graveyard) = (vec![], vec![], vec![]);
        let (mut commander_tutors, mut commanders_not_read) = (vec![], vec![]);
        let can_find = |t: u32| -> Reach {
            let s = searches(&index.cards[t as usize], &self.reader);
            let finding: Vec<&Search> = s
                .iter()
                .flatten()
                .filter(|s| members.iter().any(|&m| m != t && self.reader.finds(s, &index.cards[m as usize])))
                .collect();
            match () {
                _ if !finding.is_empty() => Reach::Finds { graveyard_only: finding.iter().all(|s| s.to_graveyard) },
                _ if s.is_empty() || s.iter().any(Option::is_none) => Reach::NotRead,
                _ => Reach::CannotFind,
            }
        };
        if finding && !members.is_empty() {
            for &t in library.iter().filter(|&&t| has_role(index, t, "tutor") && !members.contains(&t)) {
                match can_find(t) {
                    Reach::Finds { graveyard_only } => {
                        found.push(t);
                        graveyard.extend(graveyard_only.then_some(t));
                    }
                    Reach::NotRead => not_read.push(t),
                    Reach::CannotFind => {}
                }
            }
            for &t in self.commanders.iter().filter(|&&t| has_role(index, t, "tutor")) {
                match can_find(t) {
                    Reach::Finds { graveyard_only } => {
                        commander_tutors.push(t);
                        graveyard.extend(graveyard_only.then_some(t));
                    }
                    Reach::NotRead => commanders_not_read.push(t),
                    Reach::CannotFind => {}
                }
            }
        }
        Row {
            role: label,
            count: members.len(),
            odds_percent: odds(library.len(), members.len(), self.seen),
            cards: names(index, &members),
            tutors: finding.then_some(found.len()),
            tutor_cards: names(index, &found),
            tutor_cards_to_graveyard: names(index, &graveyard),
            tutors_not_read: finding.then_some(not_read.len()),
            tutor_cards_not_read: names(index, &not_read),
            commanders: names(index, &self.commanders.iter().copied().filter(|&i| has(i)).collect::<Vec<_>>()),
            commander_tutors: names(index, &commander_tutors),
            commander_tutors_not_read: names(index, &commanders_not_read),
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
            gives.extend(fetched(&self.reader, library, c));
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
                    // {C} has an entry only when a card needs it
                    if part == "C" {
                        *pips.entry("C".into()).or_default() += 1;
                    } else if let Some(n) = pips.get_mut(part) {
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
    /// the deck's invariants whose count this pair changes on its own
    #[serde(skip_serializing_if = "Vec::is_empty")]
    invariants: Vec<invariants::Moved>,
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

fn judge(table: &Table, list: Option<&invariants::List>, cards: &invariants::Cards, out: u32, inc: u32) -> Swap {
    let index = cards.index;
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
    let invariants = invariants::moved(list, cards, out, inc);
    for m in invariants.iter().filter(|m| !m.draft) {
        failed.push(format!("invariant moves: {} ({:+})", m.name, m.change));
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
        invariants,
    }
}

/// the one card a name stands for
pub(crate) fn resolve_one(index: &Index, given: &str) -> Result<u32, String> {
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
    slot_rule: String,
    invariants: invariants::Section,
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
    let catalog = knowledge::knowledge_dir(project, o.data_dir.as_deref())?.join("oracle.json");
    let reader = Reader {
        index: &index,
        subtypes: subtype_words(&index),
        creature_types: creature_types(&index),
        colours: catalog_colours(&catalog)?,
    };
    let head_words = head_words(&index);
    let cards = invariants::Cards {
        index: &index,
        subtypes: &reader.subtypes,
        creature_types: &reader.creature_types,
        type_words: &head_words,
    };
    let list = invariants::load(project, &cards, &key)?;
    let whole = |library: &[u32]| {
        let mut all: Vec<u32> = commanders.iter().chain(library).copied().collect();
        by_name(&mut all);
        all
    };
    let section = invariants::section_of(
        list.as_ref(),
        &cards,
        &whole(&library),
        (!swaps.is_empty()).then(|| whole(&after)).as_deref(),
        header.guide.as_deref(),
    );
    let verdicts: Vec<Swap> = swaps.iter().map(|&(out, inc)| judge(&table, list.as_ref(), &cards, out, inc)).collect();
    let slot_rule = format!("{SLOT_RULE}; {}", invariants::slot_clause(list.as_ref()));
    let ctx = Deck { index: &index, table: &table, reader, commanders, ident, seen: o.seen, waived };
    let mut before = ctx.side(&library);
    let (after, ownership, engine) = if swaps.is_empty() {
        (None, None, vec![])
    } else {
        let mut after = ctx.side(&after);
        // both sides have the {C} entry when one of them does, so it has a change
        if before.pips.contains_key("C") || after.pips.contains_key("C") {
            before.pips.entry("C".into()).or_default();
            after.pips.entry("C".into()).or_default();
        }
        (Some(after), Some(ownership_of(project, &index, &key, &mine, &swaps)?), engine_of(project, &index, &swaps)?)
    };
    Ok(Report { header, before, after, swaps: verdicts, slot_rule, invariants: section, ownership, engine })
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
            out["slot_rule"] = json!(r.slot_rule);
            out["swaps"] = value(&r.swaps)?;
            out["ownership"] = value(&r.ownership)?;
            out["engine_status"] = json!({"note": ENGINE_NOTE, "incoming": value(&r.engine)?});
        }
    }
    out["invariants"] = r.invariants.json()?;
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
                "tutors that put it into the graveyard",
                &b.tutor_cards_to_graveyard,
                a.map(|a| a.tutor_cards_to_graveyard.as_slice()),
            );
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
            self.names(
                "commander whose limit was not read",
                &b.commander_tutors_not_read,
                a.map(|a| a.commander_tutors_not_read.as_slice()),
            );
        }
        if !none.is_empty() {
            self.line(format!("  none: {}", none.join(", ")));
        }
    }

    fn invariants(&mut self, section: &invariants::Section) {
        let (confirmed, rows) = match section {
            invariants::Section::NotRecorded(note) => {
                self.line("INVARIANTS");
                self.line(format!("  {note}"));
                return;
            }
            invariants::Section::Listed { confirmed, rows } => (confirmed, rows),
        };
        self.line(format!("INVARIANTS ({}; commanders included, every copy counted)", invariants::FILE));
        self.line(format!("  {}", invariants::Section::status(confirmed)));
        for r in rows {
            let (b, a) = (&r.before, r.after.as_ref());
            let now = a.unwrap_or(b);
            let flag = if now.outside.is_some() { "!!" } else { "  " };
            let moves = if r.change().is_some_and(|c| c != 0) { ", moves" } else { "" };
            let outside = now.outside.map(|o| format!("; {}", o.to_uppercase())).unwrap_or_default();
            let count = num(b.count, a.map(|a| a.count), "");
            self.line(format!("{flag}{}: {count}{moves}; {}{outside}", r.name, r.limits()));
            if let (Some(crossed), Some(a)) = (r.crossed, a) {
                let limit = if crossed.ends_with("min") { r.min } else { r.max };
                self.line(format!(
                    "!!!! LIMIT CROSSED: {} is {crossed} {} ({} -> {})",
                    r.name,
                    limit.unwrap_or_default(),
                    b.count,
                    a.count
                ));
            }
            self.line(format!("      counted: {}", r.counted));
            self.line(format!("      why: {}", r.why));
            self.line(format!("      source: {}", r.source));
            self.names("cards", &b.cards, a.map(|a| a.cards.as_slice()));
            if !b.not_in_deck.is_empty() {
                self.line(format!("      not in the deck: {}", list(&b.not_in_deck, &self.open)));
            }
            if let Some(a) = a.filter(|a| a.not_in_deck != b.not_in_deck) {
                let gone = if a.not_in_deck.is_empty() { "-".into() } else { list(&a.not_in_deck, &self.open) };
                self.line(format!("      not in the deck after the package: {gone}"));
            }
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

    t.line("");
    t.invariants(&r.invariants);

    if !r.swaps.is_empty() {
        t.line("");
        t.line(format!("SWAPS ({})", r.slot_rule));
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
            for m in &s.invariants {
                if m.draft {
                    t.line(format!("      draft invariant, does not decide: {} ({:+})", m.name, m.change));
                }
                if m.names_may_need_update {
                    t.line(format!(
                        "      the list of names of {} may need an update: {} is not among them and may do the same \
                         job (not judged)",
                        m.name, s.r#in
                    ));
                }
            }
        }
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
