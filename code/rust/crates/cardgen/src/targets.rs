//! The targets an instant or sorcery has to have, read from its Oracle text (CR 601.2c: a spell that needs a target
//! can't be cast without a legal one). Exported as the card's `targets` field; the engine asks it before the AI or a
//! person casts the spell, whatever the card's compiled text, tags or own code say about it.
//!
//! Only what can be read for certain is asked: an optional target ("up to one"), a player, an unknown noun or a
//! conditional sentence asks for nothing, so a legal cast is never refused.

use crate::json::J;
use crate::obj;

/// one required target
#[derive(Default)]
struct Req {
    n: u32,
    graveyard: bool,
    /// "you", "opp" or "" (anyone's)
    who: &'static str,
    /// alternatives ("artifact or enchantment"), each the words one thing needs together ("artifact creature");
    /// empty: any card
    of: Vec<Vec<String>>,
    combat: bool,
    tapped: bool,
    /// a spell on the stack, and with `abilities` an ability on it too
    stack: bool,
    abilities: bool,
    /// ("mv" | "pow" | "tgh", bound, at least it)
    bound: Option<(&'static str, u32, bool)>,
}

impl Req {
    fn json(&self) -> J {
        let of: Vec<J> = self.of.iter().map(|a| J::Arr(a.iter().map(|w| J::from(w.as_str())).collect())).collect();
        let mut out = obj! {"n" => i64::from(self.n), "of" => J::Arr(of)};
        if self.graveyard {
            out.set("graveyard", true);
        }
        if !self.who.is_empty() {
            out.set("who", self.who);
        }
        if self.combat {
            out.set("combat", true);
        }
        if self.tapped {
            out.set("tapped", true);
        }
        if self.stack {
            out.set("stack", true);
        }
        if self.abilities {
            out.set("abilities", true);
        }
        if let Some((what, n, least)) = self.bound {
            out.set("bound", what);
            out.set(if least { "min" } else { "max" }, i64::from(n));
        }
        J::Obj(out)
    }
}

const TYPES: [&str; 9] =
    ["creature", "artifact", "enchantment", "land", "planeswalker", "permanent", "instant", "sorcery", "card"];
const IGNORED: [&str; 17] = [
    "nontoken",
    "nonblack",
    "nonwhite",
    "nonblue",
    "nonred",
    "nongreen",
    "legendary",
    "nonlegendary",
    "noncreature",
    "nonartifact",
    "nonenchantment",
    "white",
    "blue",
    "black",
    "red",
    "green",
    "another",
];

fn number(w: &str) -> Option<u32> {
    Some(match w {
        "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        _ => return w.parse().ok(),
    })
}

/// Oracle text without reminder text and quoted abilities
fn bare(text: &str) -> String {
    let mut out = String::new();
    let (mut depth, mut quoted) = (0u32, false);
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '"' => quoted = !quoted,
            _ if depth == 0 && !quoted => out.push(c),
            _ => {}
        }
    }
    out.replace('\u{2019}', "'")
}

/// the requirement the words after "target" state; None: nothing that can be asked for
fn noun(after: &str, n: u32) -> Option<Req> {
    let mut req = Req { n, ..Req::default() };
    let spaced = after.replace(',', " , ");
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let mut i = 0;
    let mut group: Vec<String> = vec![];
    let mut nonland = false;
    let mut card = false;
    // "creature or legendary spell": an alternative that names no type of its own, which this cannot say
    let mut bare_alternative = false;
    while i < words.len() {
        let w = words[i].trim_end_matches(['.', ';']);
        let low = w.to_lowercase();
        let low = low.strip_suffix("'s").unwrap_or(&low).to_string();
        let single = low.strip_suffix('s').filter(|s| TYPES.contains(s)).unwrap_or(&low).to_string();
        if matches!(low.as_str(), "player" | "opponent" | "players" | "opponents") {
            return None; // a player is another part of the engine's business
        } else if matches!(low.as_str(), "spell" | "spells" | "ability") {
            // "spell or ability" takes either; "spell or nonland permanent" is more than this can say
            let next = |k: usize| words.get(i + k).map(|w| w.trim_end_matches(['.', ';']).to_lowercase());
            let or = next(1).as_deref() == Some("or") && low != "ability";
            // "instant spell, sorcery spell, activated ability": a list this cannot say either
            let listed = next(1).as_deref() == Some(",")
                && next(2)
                    .is_some_and(|w| TYPES.contains(&w.as_str()) || matches!(w.as_str(), "activated" | "triggered"));
            if listed || or && next(2).as_deref() != Some("ability") {
                return None;
            }
            if bare_alternative {
                req.of.clear(); // any spell is asked for, so a legal cast is never refused
                group.clear();
            }
            if !group.is_empty() {
                req.of.push(group);
            }
            req.stack = true;
            req.abilities = or || low == "ability";
            return Some(req);
        } else if single == "card" {
            card = true;
        } else if TYPES.contains(&single.as_str()) {
            bare_alternative = false;
            group.push(single);
        } else if matches!(low.as_str(), "or" | "and/or" | ",") {
            if !group.is_empty() {
                req.of.push(std::mem::take(&mut group));
            }
        } else if matches!(low.as_str(), "attacking" | "blocking" | "unblocked" | "blocked") {
            req.combat = true;
        } else if low == "tapped" {
            req.tapped = true;
        } else if low == "nonland" {
            nonland = true;
        } else if IGNORED.contains(&low.as_str()) || low.starts_with("non-") {
            bare_alternative |= group.is_empty() && !req.of.is_empty();
        } else if w.chars().next().is_some_and(char::is_uppercase) && i < 2 {
            group.push(format!("sub:{}", low.trim_end_matches('s'))); // "target Cleric"
        } else {
            break;
        }
        i += 1;
        if words[i - 1].ends_with(['.', ';']) {
            break;
        }
    }
    if bare_alternative {
        return None;
    }
    if !group.is_empty() {
        req.of.push(group);
    }
    if req.of.is_empty() && !card {
        return None;
    }
    if nonland {
        for a in &mut req.of {
            for w in a.iter_mut().filter(|w| *w == "permanent") {
                *w = "nonland".into();
            }
        }
    }
    let mut rest = words[i..].join(" ").to_lowercase();
    for (lead, what) in [("with mana value ", "mv"), ("with power ", "pow"), ("with toughness ", "tgh")] {
        if let Some(tail) = rest.strip_prefix(lead) {
            let mut w = tail.split_whitespace();
            let bound = w.next().and_then(number);
            let (or, side) = (w.next(), w.next().map(|s| s.trim_end_matches(['.', ','])));
            if let (Some(v), Some("or"), Some(side @ ("less" | "greater"))) = (bound, or, side) {
                req.bound = Some((what, v, side == "greater"));
                rest = w.collect::<Vec<_>>().join(" ");
            }
        }
    }
    if card {
        // only cards in a graveyard are asked for
        let at = rest.find("graveyard")?;
        let zone = &rest[..at];
        req.graveyard = true;
        req.who = if zone.contains("your ") {
            "you"
        } else if zone.contains("opponent") {
            "opp"
        } else {
            ""
        };
    } else if rest.starts_with("you control") || rest.starts_with("you own") {
        req.who = "you";
    } else if ["you don't control", "an opponent controls", "your opponents control"]
        .iter()
        .any(|p| rest.starts_with(p))
    {
        req.who = "opp";
    }
    Some(req)
}

/// the targets one line of rules text has to have
fn line_reqs(line: &str) -> Vec<Req> {
    let line = line.trim_start_matches('•').trim();
    let low = line.to_lowercase();
    // a triggered or activated ability asks when it is put on the stack, not as the spell is cast
    if ["when ", "whenever ", "at the beginning"].iter().any(|p| low.starts_with(p))
        || low.find(':').is_some_and(|c| low.find("target").is_none_or(|t| c < t))
    {
        return vec![];
    }
    let mut out = vec![];
    for sentence in line.split(". ") {
        let s = sentence.trim();
        let sl = s.to_lowercase();
        if sl.starts_with("if ") || sl.starts_with("then if ") || sl.starts_with("when ") {
            continue; // conditional
        }
        let words: Vec<&str> = s.split_whitespace().collect();
        for (i, w) in words.iter().enumerate() {
            if !w.eq_ignore_ascii_case("target") {
                continue;
            }
            let before: Vec<String> = words[i.saturating_sub(4)..i].iter().map(|w| w.to_lowercase()).collect();
            let joined = format!(" {} ", before.join(" "));
            let optional = joined.contains(" up to ") || joined.contains(" any number of ");
            let last = before.last().map(String::as_str).unwrap_or("");
            // "choose new targets", "with a single target", "each of one or two targets", "X target creatures"
            if optional || matches!(last, "new" | "the" | "a" | "its" | "single" | "each" | "x" | "that") {
                continue;
            }
            let n = if joined.ends_with(" one or two ") { 1 } else { number(last).unwrap_or(1) };
            out.extend(noun(&words[i + 1..].join(" "), n));
        }
    }
    out
}

/// a split card casts either half, each with its own targets (709.3): the card needs what one of its halves needs, so
/// it is asked only when every half needs something
pub fn either_half(halves: &[&str]) -> Option<J> {
    let mut modes = vec![];
    for half in halves {
        let J::Obj(of_half) = required(half, false)? else { return None };
        if of_half.get("choose").and_then(J::as_i64) != Some(1) {
            return None; // a half that itself takes several modes is more than one `choose` can say
        }
        let Some(J::Arr(of_modes)) = of_half.get("modes") else { return None };
        modes.extend(of_modes.iter().cloned());
    }
    (!modes.is_empty()).then(|| J::Obj(obj! {"choose" => 1_i64, "modes" => J::Arr(modes)}))
}

/// the card's `targets` field: None when the spell can always be cast. `split`: `oracle` is one half of a split card,
/// which says nothing of the other (`either_half`)
pub fn required(oracle: &str, split: bool) -> Option<J> {
    if split {
        return None;
    }
    let text = bare(oracle);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.iter().any(|l| l.starts_with("Overload")) {
        return None; // overloaded, it has no target
    }
    // "If this spell was kicked, instead destroy target ...": the other wording may be the one a target allows
    let instead = |s: &str| s.starts_with("if ") && s.contains("instead") && s.contains("target ");
    if lines.iter().flat_map(|l| l.split(". ")).any(|s| instead(&s.to_lowercase())) {
        return None;
    }
    let mut choose = None;
    let mut common = vec![];
    let mut modes = vec![];
    for line in lines {
        let low = line.to_lowercase();
        if low.starts_with("choose ") && (low.contains('—') || low.contains("choose both instead")) {
            let how = low.trim_start_matches("choose ");
            choose = Some(if how.starts_with("two") && !low.contains("same mode") {
                2
            } else if how.starts_with("three") && !low.contains("same mode") {
                3
            } else {
                1
            });
        } else if low == "spree" || low.starts_with("tiered") {
            choose = Some(1);
        } else if line.starts_with('•') || (line.starts_with('+') && choose.is_some()) {
            let body = line.split_once('—').map_or(line, |x| x.1);
            modes.push(body.trim());
        } else {
            common.push(line);
        }
    }
    let base = || common.iter().flat_map(|l| line_reqs(l)).collect::<Vec<_>>();
    let all: Vec<Vec<Req>> = if modes.is_empty() {
        choose = None;
        vec![base()]
    } else {
        modes.iter().map(|m| base().into_iter().chain(line_reqs(m)).collect()).collect()
    };
    let choose: u32 = choose.unwrap_or(1);
    if all.iter().filter(|m| m.is_empty()).count() >= choose as usize {
        return None;
    }
    let modes: Vec<J> = all.iter().map(|m| J::Arr(m.iter().map(Req::json).collect())).collect();
    Some(J::Obj(obj! {"choose" => i64::from(choose), "modes" => J::Arr(modes)}))
}
