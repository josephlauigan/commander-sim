//! Oracle coverage diagnostics. A compiler residual is a review candidate, never proof that handwritten code
//! misses the clause. Read committed deck/card exports; no network, exports or status changes.

use crate::audit::{Audit, engine_db_from};
use crate::cd::Cd;
use crate::dsl_parse;
use crate::export::Inputs;
use crate::json::J;
use crate::re::is;
use serde::Serialize;
use sim_core::cards::{CardDef, Colors};
use sim_core::tag::Tag;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct CardText {
    pub name: String,
    /// Owned-deck status when applicable, otherwise pool status; `deck_status` disambiguates shared cards.
    pub status: String,
    pub deck_status: BTreeMap<String, String>,
    pub note: String,
    pub decks: Vec<String>,
    pub origins: Vec<String>,
    pub oracle: String,
    /// Compiler candidates, including clauses delegated to tags and the mana system. Code-bearing cards must
    /// be checked by a person; a rule slot is not evidence that all the words in an ability are implemented.
    pub unread: Vec<String>,
    pub data_faults: Vec<String>,
    pub code_review_required: bool,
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
        }
        _ => false,
    }
}

/// Report every distinct card named in the committed exports, including commanders. Owned deck membership is
/// taken from decks.json; --mine is a filter, never a different definition of which clauses matter.
pub fn collect(
    inp: &Inputs,
    built: &BTreeMap<String, Cd>,
    mine: bool,
    deck: Option<&str>,
) -> Result<Vec<CardText>, String> {
    let text = crate::data::read(&inp.project.data("decks.json"))?;
    let decks: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let raw = crate::data::read(&inp.project.data("cards.json"))?;
    let (db, reg) = engine_db_from(&raw)?;
    let audit = Audit::new(inp, built)?;
    let mut membership: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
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
            let cards = dk["cards"].as_array().ok_or("deck without cards")?;
            for n in
                cards.iter().filter_map(|v| v.as_str()).chain(dk["commander"].as_str()).chain(dk["commander2"].as_str())
            {
                membership.entry(n.into()).or_default().insert(key.into());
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
        let mut oracle = front_text.to_string();
        let (_, residual) = dsl_parse::compile_card_unread(&name, front_text, &cd.types, cd.start_loyalty.as_deref());
        let imp = reg.get(d.id);
        let mut cp = crate::paths::card_paths(d, imp, "", false, None);
        if imp.is_some_and(sim_core::impls::t6_lands::is_default_land_etb) {
            cp.rule.retain(|s| *s != "land_etb");
        }
        let code = !cp.rule.is_empty() || !cp.ai.is_empty() || d.named.is_some() || d.repl.is_some();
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
        let mut unread: Vec<String> = residual
            .into_iter()
            .filter(|u| !delegated_covered(u.reader, &u.text, cd, d))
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
        // Hand tags and DSL overrides can discard even a perfectly parsed clause. Do not certify them by
        // recompiling Oracle text: keep the whole rules text available for explicit coverage review.
        if (cd.source == "manual" || cd.pool_override) && !oracle.trim().is_empty() {
            unread.push(format!(
                "coverage review: hand tags / override replace compiler output: {}",
                crate::dsl_parse::strip_name(&oracle, &name).split_whitespace().collect::<Vec<_>>().join(" ")
            ));
        }
        unread.sort();
        unread.dedup();
        let deck_status = decks.iter().map(|k| (k.clone(), audit.card_status(&name, owned.contains(k)).0)).collect();
        let (status, note) = audit.card_status(&name, decks.iter().any(|k| owned.contains(k)));
        let mut faults = data_faults(cd, d, rec);
        if matches!(status.as_str(), "Full" | "Full-auto")
            && is(
                r"(?i)\b(?:not modeled|not modelled|unmodeled|unmodelled|not implemented|ignored|omitted|missing|approximation|approximate|simplified|known gap|limits?)\b",
                &note,
            )
        {
            faults.push(format!("status/note review: {status}: {note}"));
        }
        out.push(CardText {
            name,
            status,
            deck_status,
            note,
            decks: decks.into_iter().collect(),
            origins,
            oracle,
            unread,
            data_faults: faults,
            code_review_required: code,
        });
    }
    Ok(out)
}

pub fn report(cards: &[CardText]) -> String {
    let mut out = format!(
        "Oracle coverage: {} distinct cards; {} with compiler/coverage candidates; {} need code review.\nCompiler candidates are not confirmed defects in handwritten implementations.\n",
        cards.len(),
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
        if c.code_review_required {
            out.push_str("  REVIEW: compare every clause with handwritten code\n");
        }
        for u in &c.unread {
            out.push_str(&format!("  unread candidate: {u}\n"));
        }
        for f in &c.data_faults {
            out.push_str(&format!("  data/note candidate: {f}\n"));
        }
    }
    out
}

/// Clause-level ratchet: a new residual on a known card is new too. Only the test calls this; exports and builds
/// remain permitted while the findings are repaired. The checked-in baseline records candidates, not accepted limits.
pub fn new_findings(cards: &[CardText], known: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    cards
        .iter()
        .flat_map(|c| {
            c.unread.iter().chain(c.data_faults.iter()).filter_map(|u| {
                if known.get(&c.name).is_some_and(|v| v.contains(u)) { None } else { Some(format!("{} | {u}", c.name)) }
            })
        })
        .collect()
}
