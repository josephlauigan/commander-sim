//! What the engine reads from a card's Scryfall record besides its tags: Phyrexian mana colours, the condition a
//! land enters untapped under, its basic land types (Python's `engine.phyrexian`, `ais.enters_rule`,
//! `ais.land_types`). A land's enters effects are its compiled abilities (Phase 3).

use crate::cd::Cd;
use crate::json::J;
use crate::re::{findall, rmatch, search};
use crate::scryfall::Cache;

pub const BASIC_TYPES: [&str; 5] = ["plains", "island", "swamp", "mountain", "forest"];

fn rec<'a>(cache: &'a Cache, name: &str) -> Option<&'a J> {
    cache.get(name)
}

/// the colours of the Phyrexian mana symbols in the printed cost ('B' for {B/P})
pub fn phyrexian(cache: &Cache, cd: &Cd) -> String {
    let cost = rec(cache, &cd.name).and_then(|r| r.s("mana_cost")).unwrap_or("");
    let v: String = findall(r"\{([WUBRG])/P\}", cost).concat();
    if !v.is_empty() {
        v
    } else if cd.tags.contains("phyU") {
        "U".into()
    } else {
        String::new()
    }
}

/// the hybrid symbols of the printed cost, in cost order ("GW" for {G/W}, "W2" for {2/W}); Phyrexian symbols are not
/// listed. The card's `pips` hold the first colour of each (the only colour of a {2/W}), so the engine can try the other
/// one when it pays: a {2/W} is paid with {W} or with {2}. A card whose cost an override states (its `pips` are the
/// override's, not Scryfall's) lists no {2/W}: the override has already decided how that symbol is paid.
pub fn hybrid(cache: &Cache, cd: &Cd) -> Vec<String> {
    let Some(rec) = rec(cache, &cd.name) else { return vec![] };
    let (face, _) = crate::autotag::front(rec);
    let mc = face.s("mana_cost").filter(|s| !s.is_empty()).or_else(|| rec.s("mana_cost")).unwrap_or("");
    let mc = crate::py::first(mc, " // ");
    let mut v = hybrid_of_cost(mc);
    if cd.cost_override {
        v.retain(|h| !h.ends_with('2'));
    }
    v
}

/// `hybrid` for a printed mana cost ("{2/W}{G/U}" -> ["W2", "GU"])
pub fn hybrid_of_cost(mc: &str) -> Vec<String> {
    findall(r"\{([^}]+)\}", mc)
        .into_iter()
        .filter_map(|sym| {
            let (a, b) = sym.split_once('/')?;
            let col = |x: &str| x.len() == 1 && "WUBRG".contains(x);
            if col(a) && col(b) {
                Some(format!("{a}{b}"))
            } else if a == "2" && col(b) {
                Some(format!("{b}2"))
            } else {
                None
            }
        })
        .collect()
}

/// a card's mana value: its generic mana and one for each symbol in `pips`, and 2 for a {2/W} (`hybrid` lists it as "W2";
/// its `pips` hold the W, which counts for 1, so one more)
pub fn mana_value(cd: &Cd, hybrid: &[String]) -> i64 {
    cd.cmc + hybrid.iter().filter(|h| h.ends_with('2')).count() as i64
}

/// a split card's mana value in every zone but the stack: both halves together (CR 709.4b), Scryfall's `cmc`; None for
/// any other card (`mana_value`, which is then also a split card's first half: what it is as that half on the stack)
pub fn split_mana_value(cache: &Cache, cd: &Cd) -> Option<i64> {
    let r = rec(cache, &cd.name).filter(|r| r.s("layout") == Some("split"))?;
    match r.field("cmc")? {
        J::Float(f) => Some(*f as i64),
        v => v.as_i64(),
    }
}

/// how many {X} symbols the printed cost has (Torment of Hailfire 1, Hangarback Walker 2): practice mode asks for X
pub fn xcount(cache: &Cache, cd: &Cd) -> usize {
    let cost = rec(cache, &cd.name).and_then(|r| r.s("mana_cost")).unwrap_or("");
    cost.matches("{X}").count()
}

/// (basic land types, is basic) from the type line ('Land — Island Swamp')
pub fn land_types(cache: &Cache, name: &str) -> (Vec<String>, bool) {
    let tl = rec(cache, name).and_then(|r| r.s("type_line")).unwrap_or("").to_lowercase();
    let sub = tl.split_once('—').map(|x| x.1).unwrap_or("");
    let mut ts: Vec<String> =
        sub.split_whitespace().filter(|w| BASIC_TYPES.contains(w)).map(|w| w.to_string()).collect();
    ts.sort();
    ts.dedup();
    (ts, tl.starts_with("basic"))
}

fn two(s: &str) -> i64 {
    if s == "two" { 2 } else { 3 }
}

/// the condition under which land cd enters untapped, read from its Oracle text, as JSON: `[kind, args...]`
/// ('control' types, 'fewer' n, 'more' n, 'basics' n, 'opponents' n, 'types_more' type n, 'reveal' types,
/// 'legendary', 'planeswalker', 'pay' life), or None
pub fn enters_rule(cache: &Cache, cd: &Cd) -> Option<J> {
    let txt = rec(cache, &cd.name).and_then(|r| r.s("oracle_text")).unwrap_or("").to_lowercase();
    let s = |x: &str| J::from(x);
    let sorted = |ts: Vec<String>| {
        let mut ts = ts;
        ts.sort();
        ts.dedup();
        J::Arr(ts.iter().map(|t| J::from(t.as_str())).collect())
    };
    if let Some(m) = search(r"enters tapped unless (.*?)\.", &txt) {
        let cond = m.gs(1);
        if let Some(k) = rmatch(r"you control (two|three) or fewer other lands", cond) {
            return Some(J::Arr(vec![s("fewer"), two(k.gs(1)).into()]));
        } else if let Some(k) = rmatch(r"you control (two|three) or more other lands", cond) {
            return Some(J::Arr(vec![s("more"), two(k.gs(1)).into()]));
        } else if let Some(k) = rmatch(r"you control (two|three) or more basic lands", cond) {
            return Some(J::Arr(vec![s("basics"), two(k.gs(1)).into()]));
        } else if let Some(k) = rmatch(r"you have (two|three) or more opponents", cond) {
            return Some(J::Arr(vec![s("opponents"), two(k.gs(1)).into()]));
        } else if let Some(k) =
            rmatch(r"you control (two|three) or more other (\w+?)s\b", cond).filter(|k| BASIC_TYPES.contains(&k.gs(2)))
        {
            return Some(J::Arr(vec![s("types_more"), s(k.gs(2)), two(k.gs(1)).into()]));
        } else if cond.contains("legendary creature") {
            return Some(J::Arr(vec![s("legendary")]));
        } else if cond.contains("planeswalker") {
            return Some(J::Arr(vec![s("planeswalker")]));
        } else {
            let ts: Vec<String> =
                findall(r"an? (\w+)", cond).into_iter().filter(|w| BASIC_TYPES.contains(&w.as_str())).collect();
            if cond.starts_with("you control") && !ts.is_empty() {
                return Some(J::Arr(vec![s("control"), sorted(ts)]));
            }
        }
        None
    } else if let Some(m) = search(r"you may pay (\d+) life\. if you don.t, it enters tapped", &txt) {
        Some(J::Arr(vec![s("pay"), m.gs(1).parse::<i64>().unwrap().into()]))
    } else if let Some(m) =
        search(r"you may reveal an? (\w+) or (\w+) card from your hand\. if you don.t, [^.]*enters tapped", &txt)
    {
        let ts: Vec<String> =
            m.groups().into_iter().flatten().filter(|w| BASIC_TYPES.contains(w)).map(|w| w.to_string()).collect();
        Some(J::Arr(vec![s("reveal"), sorted(ts)]))
    } else {
        None
    }
}
