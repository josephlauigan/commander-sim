//! Deterministic deck-building roles, deliberately separate from executable engine tags.
//! Rules read normalized Oracle lines and printed stats, never card names or deck membership.
use crate::data::Project;
use crate::knowledge::{self, Card, Index, Legal};
use fancy_regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub const IDS: [&str; 32] = [
    "ramp",
    "fixing",
    "draw",
    "wheel",
    "selection",
    "tutor",
    "removal",
    "theft",
    "wipe",
    "counter",
    "protection",
    "stax",
    "goad",
    "discard",
    "gy-hate",
    "recursion",
    "reanimate",
    "cheat",
    "mill",
    "graveyard-fill",
    "tokens",
    "anthem",
    "sac-outlet",
    "drain",
    "lifegain",
    "counters",
    "blink",
    "copy",
    "untap",
    "extra-phase",
    "finisher",
    "evasion",
];

pub fn check_role(id: &str) -> Result<(), String> {
    if IDS.contains(&id) { Ok(()) } else { Err(format!("unknown role '{id}'; valid roles: {}", IDS.join(", "))) }
}
/// A `ROLE` or `ROLE:SUB` filter as its role and sub-tag.
pub fn split_filter(filter: &str) -> (&str, Option<&str>) {
    filter.split_once(':').map_or((filter, None), |(role, sub)| (role, Some(sub)))
}

#[derive(Debug)]
pub struct Taxonomy {
    pub version: u32,
    /// the rules that apply to every role, stated once in the prompt
    pub shared: String,
    /// conventions that span several roles, stated once in the prompt
    pub clause: Vec<Clause>,
    pub role: Vec<Role>,
    guards: Vec<Regex>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clause {
    pub id: String,
    pub roles: Vec<String>,
    pub text: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    pub id: String,
    /// one line, no card names: the model has no internet
    pub definition: String,
    /// role-specific clauses (the cross-role ones are in `Taxonomy::clause`)
    #[serde(default)]
    pub clauses: Vec<String>,
    /// what does NOT earn the role (the incidental effects a model mistakes for it); printed as the role's NO line
    #[serde(default)]
    pub no: String,
    pub src: String,
    pub guard: String,
    /// the role's searchable sub-tags (`--role ROLE:SUB`); not part of the prompt
    #[serde(default)]
    pub sub_tags: Vec<String>,
    /// keep this role's rule-found, non-certain hits on a routed card the LLM omitted them from (default false)
    #[serde(default)]
    pub keep_rule: bool,
    /// may the LLM add this role to a card (default true; false = the LLM is off for this role). Merge-time only: it
    /// is not part of the prompt or the cache key.
    #[serde(default = "yes")]
    pub llm_add: bool,
}
fn yes() -> bool {
    true
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaxonomyFile {
    version: u32,
    shared: String,
    #[serde(default)]
    clause: Vec<Clause>,
    role: Vec<Role>,
}
impl Taxonomy {
    pub fn parse(s: &str) -> Result<Self, String> {
        let t: TaxonomyFile = toml::from_str(s).map_err(|e| format!("roles.toml: {e}"))?;
        if t.version != 1 || t.role.len() != IDS.len() {
            return Err(format!("roles.toml: expected version 1 and exactly {} roles", IDS.len()));
        }
        if t.shared.trim().is_empty() {
            return Err("roles.toml: the shared rules block is empty".into());
        }
        let mut seen = BTreeSet::new();
        let mut guards = Vec::with_capacity(t.role.len());
        for r in &t.role {
            check_role(&r.id)?;
            if !seen.insert(&r.id)
                || r.definition.trim().is_empty()
                || r.definition.contains('\n')
                || r.src != role_src(&r.id)
            {
                return Err(format!(
                    "roles.toml: invalid definition (one line needed), source or repeated role {}",
                    r.id
                ));
            }
            guards.push(Regex::new(&r.guard).map_err(|e| format!("guard {}: {e}", r.id))?);
            let word = |s: &String| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c == '-');
            if !r.sub_tags.iter().all(word) || r.sub_tags.iter().collect::<BTreeSet<_>>().len() != r.sub_tags.len() {
                return Err(format!("roles.toml: invalid or repeated sub-tag of {}", r.id));
            }
        }
        let mut clause_ids = BTreeSet::new();
        for c in &t.clause {
            if !clause_ids.insert(&c.id) || c.text.trim().is_empty() || c.roles.is_empty() {
                return Err(format!("roles.toml: invalid or repeated clause {}", c.id));
            }
            for r in &c.roles {
                check_role(r)?;
            }
        }
        Ok(Self { version: t.version, shared: t.shared, clause: t.clause, role: t.role, guards })
    }
    /// The compiled guard of a role: the textual check an LLM-proposed role must pass on its cited line. A role the
    /// taxonomy does not have has no guard (`None`), which callers treat as a failed guard.
    pub fn guard(&self, role: &str) -> Option<&Regex> {
        self.role.iter().position(|r| r.id == role).map(|i| &self.guards[i])
    }
    /// The sub-tags a role may carry.
    pub fn sub_tags(&self, role: &str) -> &[String] {
        self.role.iter().find(|r| r.id == role).map_or(&[], |r| &r.sub_tags)
    }
    /// Checks that `sub` is a sub-tag of `role`; the error lists the valid ones.
    pub fn check_sub(&self, role: &str, sub: &str) -> Result<(), String> {
        check_role(role)?;
        let own = self.sub_tags(role);
        if own.iter().any(|s| s == sub) {
            return Ok(());
        }
        let label = |r: &str, subs: &[String]| subs.iter().map(|s| format!("{r}:{s}")).collect::<Vec<_>>();
        Err(if own.is_empty() {
            let all: Vec<String> = self.role.iter().flat_map(|r| label(&r.id, &r.sub_tags)).collect();
            format!("unknown sub-tag '{role}:{sub}': {role} has no sub-tags; valid sub-tags: {}", all.join(", "))
        } else {
            format!("unknown sub-tag '{role}:{sub}'; valid sub-tags of {role}: {}", label(role, own).join(", "))
        })
    }
    pub fn keep_rule(&self, role: &str) -> bool {
        self.role.iter().any(|r| r.id == role && r.keep_rule)
    }
    /// false when the LLM is switched off for this role (`llm_add = false`)
    pub fn llm_add(&self, role: &str) -> bool {
        self.role.iter().any(|r| r.id == role && r.llm_add)
    }
    /// the LLM can change no role set: no role has `llm_add` and every role has `keep_rule`
    pub fn llm_inert(&self) -> bool {
        self.role.iter().all(|r| !r.llm_add && r.keep_rule)
    }
    /// The taxonomy as prompt text: the shared rules once, each role's one-line definition and its own clauses, then
    /// each cross-role clause once with the roles it concerns. Meaning-bearing text only: guards, sources and
    /// `keep_rule` are not shown to the model.
    pub fn prompt_text(&self) -> String {
        let mut out = format!("GENERAL RULES\n{}\n\nROLES (use these ids exactly)\n", self.shared.trim());
        for r in &self.role {
            let _ = write!(out, "- {}: YES: {}", r.id, r.definition.trim());
            for c in &r.clauses {
                let _ = write!(out, " {}", c.trim());
            }
            if !r.no.trim().is_empty() {
                let _ = write!(out, "\n  NO: {}", r.no.trim());
            }
            out.push('\n');
        }
        out.push_str("\nCONVENTIONS THAT SPAN SEVERAL ROLES\n");
        for c in &self.clause {
            let _ = writeln!(out, "- ({}) {}", c.roles.join(", "), c.text.trim());
        }
        out
    }
    /// The fingerprint of the prompt-visible taxonomy.
    pub fn hash(&self) -> String {
        fingerprint(self.prompt_text().as_bytes())
    }
}
/// Source category and unconditional routing share one policy. Removal additionally routes when it is
/// the only domain present or its evidence joins clauses; the rules-only hints below still need review.
pub const ROLE_POLICY: &[(&str, &str, bool)] = &[
    ("selection", "rules", true),
    ("recursion", "rules", true),
    ("gy-hate", "rules", true),
    ("finisher", "llm", true),
    ("stax", "llm", true),
    ("drain", "rules+llm", true),
    ("copy", "rules+llm", true),
    ("evasion", "rules+llm", true),
    ("protection", "rules+llm", true),
    ("removal", "rules+llm", false),
];
pub fn role_src(id: &str) -> &'static str {
    ROLE_POLICY.iter().find(|(role, _, _)| *role == id).map_or("rules", |(_, source, _)| *source)
}

/// Where a role came from: the deterministic rules, a hand override or the local LLM (guarded).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Rule,
    Override,
    Llm,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub source: Source,
    pub certain: bool,
    pub rule: String,
    /// Zero-based index into Card::lines(); face is redundant, checked on attach. Overrides may lack evidence.
    pub face: Option<usize>,
    pub line: Option<usize>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub roles: Vec<String>,
    pub primary: String,
    pub evidence: BTreeMap<String, Evidence>,
    pub needs_llm: bool,
    #[serde(default)]
    pub route: Vec<RouteReason>,
    /// the merge used no LLM answer for this routed card (none valid, or the LLM can change no role), so the rule roles
    /// stand (`needs_llm` stays true)
    #[serde(default, skip_serializing_if = "is_false")]
    pub llm_failed: bool,
    /// role -> its sorted sub-tags; only roles of `roles`, omitted when there are none
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sub_tags: BTreeMap<String, Vec<String>>,
}
impl Assignment {
    /// Whether the card has the role of a `ROLE` or `ROLE:SUB` filter.
    pub fn has_role(&self, filter: &str) -> bool {
        let (role, sub) = split_filter(filter);
        self.roles.iter().any(|r| r == role)
            && sub.is_none_or(|sub| self.sub_tags.get(role).is_some_and(|subs| subs.iter().any(|s| s == sub)))
    }
    /// A role as shown: `role`, or `role:sub` (`role:a+b` for two).
    pub fn label(&self, role: &str) -> String {
        match self.sub_tags.get(role) {
            Some(subs) => format!("{role}:{}", subs.join("+")),
            None => role.to_string(),
        }
    }
    /// The roles as shown, most prominent first.
    pub fn labels(&self) -> Vec<String> {
        self.roles.iter().map(|r| self.label(r)).collect()
    }
    /// Every `role:sub` of the card, in role order.
    pub fn sub_labels(&self) -> Vec<String> {
        let mut out = vec![];
        for r in &self.roles {
            out.extend(self.sub_tags.get(r).into_iter().flatten().map(|s| format!("{r}:{s}")));
        }
        out
    }
}
fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum RouteReason {
    UnknownLine,
    NoRole,
    RejectedHit,
    SameLine,
    RiskyRole,
    Overflow,
    RegexError,
}
impl RouteReason {
    pub const ALL: [RouteReason; 7] = [
        RouteReason::UnknownLine,
        RouteReason::NoRole,
        RouteReason::RejectedHit,
        RouteReason::SameLine,
        RouteReason::RiskyRole,
        RouteReason::Overflow,
        RouteReason::RegexError,
    ];
    /// The reason a name (as `Debug` prints it) stands for.
    pub fn parse(name: &str) -> Result<RouteReason, String> {
        Self::ALL.into_iter().find(|r| format!("{r:?}") == name).ok_or_else(|| {
            let valid: Vec<String> = Self::ALL.iter().map(|r| format!("{r:?}")).collect();
            format!("unknown route reason '{name}'; valid: {}", valid.join(", "))
        })
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RoleMeta {
    pub taxonomy: String,
    pub rules_fnv: String,
    pub oracle_fnv: String,
    pub count: usize,
    /// fingerprint of the LLM prompt the merged table was built with; empty for a rules-only table
    #[serde(default)]
    pub prompt_fnv: String,
    /// the model whose cached answers were merged (empty when none, or for a rules-only table)
    #[serde(default)]
    pub model: String,
    /// FNV of every byte after the metadata object; lets a metadata-only reader detect a damaged table.
    pub table_fnv: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RoleMap {
    pub meta: RoleMeta,
    pub cards: BTreeMap<String, Assignment>,
}
impl std::ops::Deref for RoleMap {
    type Target = BTreeMap<String, Assignment>;
    fn deref(&self) -> &Self::Target {
        &self.cards
    }
}
impl std::ops::DerefMut for RoleMap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.cards
    }
}

/// The hash `meta.table_fnv` holds: the card table bytes together with the prompt fingerprint and the model id of the
/// metadata, so editing either of those two by hand is noticed too.
pub fn table_digest(meta: &RoleMeta, table: &[u8]) -> String {
    let mut bytes = format!("{}\0{}\0", meta.prompt_fnv, meta.model).into_bytes();
    bytes.extend_from_slice(table);
    fingerprint(&bytes)
}
pub fn fingerprint(bytes: &[u8]) -> String {
    format!("{:016x}", crate::bulk::fnv1a64(bytes))
}
pub fn rules_hash(overrides: &[u8]) -> String {
    // Include line extraction/normalization ownership as well as runtime override content. Comments and blank
    // lines in the overrides file carry no content, so they do not change the hash.
    let mut bytes = include_bytes!("roles.rs").to_vec();
    bytes.extend_from_slice(include_bytes!("knowledge.rs"));
    for line in
        String::from_utf8_lossy(overrides).lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
    }
    fingerprint(&bytes)
}

/// Canonical bulk rendering gives the same FNV as sync.lock, independent of input order/JSON whitespace.
/// Rebuild key order too, since JSON consumers may serialize objects in a different order.
pub fn oracle_fingerprint(path: &Path) -> Result<String, String> {
    use crate::json::{self, J, Obj};
    let doc = json::parse(&read(path)?)?;
    let cards = doc.get("cards").and_then(J::as_arr).ok_or("oracle.json: missing cards")?;
    let records = cards
        .iter()
        .map(|card| {
            let slim = crate::bulk::slim_bulk(card);
            let mut ordered = Obj::new();
            for key in [
                "name",
                "mana_cost",
                "cmc",
                "type_line",
                "oracle_text",
                "power",
                "toughness",
                "loyalty",
                "colors",
                "color_identity",
                "keywords",
                "produced_mana",
                "layout",
                "game_changer",
                "legalities",
                "card_faces",
                "oracle_id",
                "edhrec_rank",
                "usd",
                "released_at",
                "set",
                "rarity",
                "reserved",
                "all_parts_meld",
                "meld_parts",
            ] {
                if let Some(value) = slim.get(key).or_else(|| card.get(key)) {
                    ordered.set(key, value.clone());
                }
            }
            (card.s_or("name").to_lowercase(), J::Obj(ordered))
        })
        .collect();
    let meta = crate::bulk::Meta {
        bulk_updated_at: String::new(),
        download_uri: String::new(),
        synced: String::new(),
        count: cards.len(),
    };
    Ok(format!("{:016x}", crate::bulk::render(&meta, records).1))
}

impl RoleMeta {
    pub fn check(&self, index: &Index) -> Result<(), String> {
        if self.taxonomy != index.taxonomy_fnv
            || self.rules_fnv != index.rules_fnv
            || self.oracle_fnv != index.oracle_fnv
            || self.count != index.cards.iter().filter(|c| is_deck_card(c)).count()
        {
            return Err(
                "roles.json: stale taxonomy, rules, Oracle fingerprint or count; run `cardgen roles --rules`".into()
            );
        }
        Ok(())
    }
}
impl RoleMap {
    pub fn check_meta(&self, index: &Index) -> Result<(), String> {
        self.meta.check(index)?;
        if self.meta.count != self.len() {
            return Err("roles.json: stale count; run `cardgen roles --rules`".into());
        }
        Ok(())
    }
}

/// Parse the leading metadata object emitted by bytes(); returns it with the offset where the card table begins.
fn parse_meta(bytes: &[u8]) -> Result<(RoleMeta, usize), String> {
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for (at, &byte) in bytes.iter().enumerate() {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
            continue;
        }
        match byte {
            b'"' => quoted = true,
            b'{' => depth += 1,
            b'}' if depth == 2 => {
                let mut prefix = bytes[..=at].to_vec();
                prefix.push(b'}');
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Header {
                    meta: RoleMeta,
                }
                return serde_json::from_slice::<Header>(&prefix)
                    .map(|header| (header.meta, at + 1))
                    .map_err(|e| format!("roles.json metadata: {e}; run `cardgen roles --rules`"));
            }
            b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Err("roles.json: missing leading metadata; run `cardgen roles --rules`".into())
}

/// Read only the leading metadata object, bounded independently of the card table.
pub fn load_meta(path: &Path) -> Result<RoleMeta, String> {
    use std::io::Read;
    let file =
        std::fs::File::open(path).map_err(|e| format!("{}: {e}; run `cardgen roles --rules`", path.display()))?;
    let mut prefix = Vec::new();
    std::io::BufReader::new(file)
        .take(65536)
        .read_to_end(&mut prefix)
        .map_err(|e| format!("roles.json: {e}; run `cardgen roles --rules`"))?;
    parse_meta(&prefix).map(|(meta, _)| meta)
}

/// Staleness and damage check for optional consumers: the metadata is compared with the catalog and the card table
/// bytes with `meta.table_fnv`, so truncation or edits are noticed without parsing the table.
pub fn check_file(path: &Path, index: &Index) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}; run `cardgen roles --rules`", path.display()))?;
    let (meta, end) = parse_meta(&bytes)?;
    meta.check(index)?;
    if table_digest(&meta, &bytes[end..]) != meta.table_fnv {
        return Err("roles.json: damaged card table or metadata; run `cardgen roles --rules`".into());
    }
    Ok(())
}

// Shared grammatical vocabularies. Quantities are not an ad-hoc subset of number words.
const NUMBER: &str = concat!(
    r"(?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|",
    r"sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|",
    r"hundred|thousand|million|[0-9]+|x|that many|that much|cards? equal to[^.]*)",
);
const SUBJECT: &str = concat!(
    r"(?:each other player|each opponent|target opponent|an opponent|opponents?|target player|",
    r"defending player|that opponent|that player|its controller|their controller|each player|players|they|",
    r"(?:target|that) creature.s controller)",
);
const TEAM: &str = concat!(
    r"(?:(?:each (?:other )?[^.,:]+|[^.,:]+s|other [a-z]+) you control|other creatures|creatures with [a-z]+|",
    r"all [a-z]+s)",
);
// Compile each fixed semantic expression once, without a shared mutable cache.
macro_rules! grammar {
    ($pattern:expr, $text:expr $(,)?) => {{
        static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex($pattern).expect("fixed grammar")).is_match($text).unwrap_or(false)
    }};
}
fn vocabulary(pattern: &str) -> String {
    pattern.replace("SUBJECT", SUBJECT).replace("NUMBER", NUMBER).replace("TEAM", TEAM)
}

/// The list is ordered: ties in prominence use this order, then the first Oracle line.
/// Semantic conditions below implement the gold conventions; a regex hit alone is not an assignment.
pub struct Rule {
    pub role: &'static str,
    pub pattern: &'static str,
    pub negative: &'static str,
    pub id: &'static str,
}
const EXTRA_LAND: &str = concat!(
    r"\bplay (?:up to )?(?:an?|x|[a-z]+) additional lands?\b|",
    r"\bput (?:an?|up to [a-z]+|any number of|x) (?:basic )?land cards? [^.]*?from (?:your|their) hand[^.]*? onto the battlefield"
);
const MANA_DOUBLE: &str = r"\badds? (?:an|one) additional|\badds? one mana of any type that [a-z]+ produced|produces (?:twice|three times) as much";
const X_LAND: &str = concat!(
    r"\badd (?:\{[wubrgc]\})+ for each (?!storage counters? removed)|\badd an amount of mana\b|",
    r"\badd x mana of any one colou?r"
);
const CHOSEN_COLOUR_LAND: &str =
    r"(?:^|: )(?:add one mana of the chosen colou?r|choose a colou?r(?: of a permanent you control)?\. add one mana of that colou?r)";
// A replacement effect on the tokens you would create (Doubling Season, Divine Visitation, Chatterfang). One that only adds a
// Food, Clue, Mutagen, Treasure or similar extra token (Peregrin Took, Flitwing) is not a token doubler.
const TOKEN_DOUBLE: &str = concat!(
    r"\btokens? would be created(?![^.]*\b(?:food|clue|mutagen|treasure|blood|map|junk|powerstone)\b)|",
    r"\b(?:you|an effect) would create (?:one or more |an? )?(?:(?!(?:food|clue|mutagen|treasure|blood|map|junk|powerstone)\b)[a-z]+ )?tokens?",
    r"(?![^.]*\b(?:food|clue|mutagen|treasure|blood|map|junk|powerstone)\b)"
);
// The counter half of Doubling Season and Primal Vigor (+1/+1 or unnamed counters, not a named kind such as charge counters).
const COUNTER_DOUBLE: &str = concat!(
    r"\bcounters? would be put on [^.]*?(?:twice|three times) that many|",
    r"\bwould put one or more (?:\+1/\+1 )?counters? on [^.]*?(?:twice|three times) that many"
);
// A bite: your creature (or "it") deals damage equal to its power to another creature, a planeswalker or any target. A bite
// onto a player (Gravitic Punch, Fiendlash) is not removal; the existing removal rule already reads "to target creature".
const BITE: &str = concat!(
    r"(?<!those creatures )\bdeals? damage equal to (?:twice |double )?(?:its|his|her|their|~.s|this creature.s) power",
    r"(?: plus [0-9x]+)? to ",
    r"(?:another target (?!player|opponent)|any other target|another creature|up to one (?:other )?target (?!player|opponent)|",
    r"that (?:creature|permanent)|the (?:creature|permanent) an opponent controls|each of up to [a-z]+ (?:other )?target(?! (?:players?|opponents?))|",
    r"target (?!player|opponent)(?:creature|planeswalker|permanent)|any target)"
);
// Damage to "up to one" target creature or planeswalker, or to each of up to N targets (Mjolnir, Crackle with Power). The
// existing removal rule reads "to target creature", "to any target" and "divided". Not a player or a creature you control.
const TARGETED_DAMAGE: &str = concat!(
    r"\bdeals? [^.]*?\bdamage to up to (?:one|two|three|four|five|x|[a-z]+) (?:other )?target ",
    r"(?:creature|planeswalker|permanent|battle)\b(?![^.]*\byou control\b)|",
    r"\bdeals? [^.]*?\bdamage to each of up to (?:one|two|three|four|five|x|[a-z]+) (?:other )?targets?\b"
);
// Destroy or exile "any number of" target permanents that are not yours (Descent of the Dragons, Consign to Dust), and the
// exile of creatures from the battlefield or a graveyard (Angel of Serenity). The existing removal rule reads "up to N",
// "two" and "X" targets. Your own permanents (a blink) and cards in a graveyard are not removal.
const MULTI_TARGET: &str = concat!(
    r"\b(?:destroy|exile) any number of (?:other )?target (?:[a-z-]+ )?(?:creatures?|artifacts?|enchantments?|planeswalkers?|",
    r"permanents?|lands?|battles?)\b(?![^.]*\b(?:you control|you own)\b)|",
    r"\bexile up to [a-z]+ other target creatures from the battlefield and/or creature cards from graveyards"
);
// Two or more -1/-1 counters (or X) on a target creature that is not yours kill it (Skinrender, Blight Rot): removal, not
// `counters`. Any number of -1/-1 counters on your own creature is a cost (Plague Belcher, Baleful Ammit), neither role.
// The existing removal rule reads one -1/-1 counter.
const MINUS_COUNTERS: &str = concat!(
    r"\bput (?:two|three|four|five|six|seven|eight|nine|ten|x|[2-9]|[1-9][0-9]+) -1/-1 counters? on (?:up to one |another )?",
    r"target (?:creature|permanent)\b(?![^.]*\byou control\b)"
);
const OWN_MINUS_COUNTERS: &str = r"\bput (?:an?|one|two|three|four|five|six|seven|eight|nine|ten|x|[0-9]+) -1/-1 counters? on (?:up to one |another )?target creature you control\b";
// An opponent reveals their hand and discards (all cards of a colour, with a name, one of your choice): Cabal Therapy, Amnesia.
const REVEAL_DISCARD: &str =
    r"\b(?:target (?:opponent|player)|that player|each opponent) reveals? their hand(?: and|,) (?:then )?discards?\b";
// An opponent exiles a card from their hand (Skullcap Snail), or reveals their hand and you choose a card from it and exile
// it (Thoughtseize style, Castigate, Kitesail Freebooter): JD 2026-12-19 delegation, the same role as a discard.
const HAND_EXILE: &str = concat!(
    r"\b(?:target (?:opponent|player)|each opponent|that player|an opponent) exiles? (?:a|an|one|two|three|four|five|x) ",
    r"cards? (?:at random )?from their hand(?! and may (?:play|cast))(?!\. the player may)|",
    r"\breveals? their hand\b[^.]*?(?:\.|,| and) (?:then )?you (?:may )?choose [^.]*?",
    r"\bfrom (?:it|that player.s (?:graveyard or )?hand)\b[^.]*?",
    r"(?:\.\s*(?:if you do, )?|\s+and\s+)(?:that player )?exiles? (?:that card|it|them|the chosen cards?|those cards)\b"
);
// Exiling cards from a graveyard that is not only yours: "exile target card from an opponent's graveyard", "up to N target
// cards from a single graveyard", "exile all opponents' graveyards", Surgical Extraction, and Leyline of the Void's replacement.
const GY_EXILE: &str = concat!(
    r"\bexiles? (?:up to (?:[a-z]+|x) |any number of |x |two |three |four |five )?(?:other )?target (?:[a-z-]+ (?:or [a-z-]+ )?)?cards?\b[^.]*?",
    r"\bfrom (?:a single graveyard|an opponent.s graveyard|that player.s graveyard|defending player.s graveyard|a graveyard|",
    r"target (?:player|opponent).s graveyard)|",
    r"\bexile (?:all )?(?:opponents.|target (?:player|opponent).s|each opponent.s|that player.s) graveyards?|",
    r"\bexile all (?:[a-z-]+ )*cards? [^.]*?from (?:target (?:player|opponent).s|an opponent.s|that player.s|each opponent.s|",
    r"all opponents.) graveyards?|",
    r"\bchoose target card in a graveyard other than a basic land card|",
    r"\bsearch (?:target (?:player|opponent)|that player|an opponent|each opponent).s graveyard, hand, and library for ",
    r"[^.]*?\bcards? with (?:that name|the same name)[^.]*? and exile them|",
    r"\bif (?:a|an|one or more|any) [a-z ]*?cards?(?: or tokens?)? would be put into (?:an opponent.s|a) graveyard from anywhere, ",
    r"exile it instead"
);
// Landwalk given to another creature (Nighthaze, Zombie Master, Dryad's Favor), and double strike given to a target or to
// another creature that attacks (Duelist's Heritage, Atarka, World Render). A printed landwalk or a self grant is not
// evasion (convention 1); the existing evasion rule reads the other double strike grants.
const LANDWALK_GRANT: &str = concat!(
    r"(?<!didn.t )(?<!that )\b(?:gains?|has|have)\b[^.]*?\b(?:(?:island|swamp|mountain|forest|plains)walk|",
    r"(?:nonbasic|snow|legendary|artifact|desert|snow-covered) landwalk|landwalk of)\b"
);
const DOUBLE_STRIKE_GRANT: &str = concat!(
    r"\btarget [^.]*?\b(?:gains?|have|has)\b[^.]*?\bdouble strike\b|",
    r"\bwhenever (?:a|an|another|one or more|each) [^.,]*?\battacks?\b[^.,]*?, (?:it|that creature|they|each of them) ",
    r"(?:gains?|have|has)\b[^.]*?\bdouble strike\b|",
    r"\beach (?:[a-z]+ )*attacking creature (?:gains?|has)\b[^.]*?\bdouble strike\b|",
    r"\byou(?:r team)? controls? (?:gains?|have|has)\b[^.]*?\bdouble strike\b|",
    r"\b(?:it|that creature) (?:gains?|has)\b[^.]*?\bdouble strike\b"
);
// The trigger of "whenever a creature you control attacks alone, it gains double strike", read from the whole line
// because the effect is judged without its trigger.
const DOUBLE_STRIKE_TRIGGER: &str = concat!(
    r"\bwhenever (?:a|an|another|one or more|each) [^.,]*?\battacks?\b[^.,]*?, (?:it|that creature|they|each of them) ",
    r"(?:gains?|have|has)\b[^.]*?\bdouble strike\b"
);
// Impulse draw (convention 3): exile the top N (N >= 2, or X) cards of your own library, then play or cast them. A single
// card on a spell or a one-shot trigger is not draw (a cantrip); cascade and cards taken from an opponent's library
// are net card advantage and stay draw (the card-advantage rule reads them).
const IMPULSE_DRAW: &str = concat!(
    r"exile the top (?:two|three|four|five|six|seven|eight|nine|ten|x|[2-9]|that many) cards? of your library[^.]*\.",
    r"[^.]*?\b(?:you|they) may (?:play|cast) (?:them|those cards|those exiled cards|cards exiled this way|any number of|up to|",
    r"spells from among|lands and cast|one of)"
);
fn impulse_one(s: &str) -> bool {
    grammar!(r"exile the top card of your library", s)
        && !grammar!(r"exile the top (?!card of your library)", s)
        // One card per target or per vote (Soulfire Eruption, Fateful Tempest) is several cards.
        && !grammar!(
            r"for each [^.]*?, exile the top card of your library|exile the top card of your library for each",
            s
        )
}
// Mass sacrifice (C14 analogy): every player, or an opponent, sacrifices all or half of their creatures or permanents.
// An edict ("sacrifices a creature") is removal; lands only (Keldon Firebombers) are not a wipe.
const MASS_SACRIFICE: &str = concat!(
    r"\b(?:each player|each opponent|each other player|target opponent|target player|that player|defending player|",
    r"then) sacrifices (?:all|half) (?:of )?(?:the |their )?(?:other |non[a-z-]+ |nonland |nontoken )*",
    r"(?:[a-z]+ )?(?:creatures|permanents)\b"
);
const NAME_TUTOR: &str = r"reveal cards from the top of your library until you reveal a card with (?:that|the chosen) name";
// The owner of a permanent puts it into its library: a tuck.
const TUCK: &str = concat!(
    r"\bowner (?:of [^.]*? )?(?:puts|shuffles) it (?:on (?:their choice of )?the (?:top|bottom)(?: or bottom)? of|into) their library|",
    r"\bshuffle (?:~|this [a-z]+) and target creature[^.]*into their owners.? libraries"
);
// The restriction (stax) pattern; its accept check reads it again after dropping the one-turn locks.
const RESTRICTION: &str = concat!(
    r"(?:SUBJECT|creatures|spells)[^.,]*?(?:can't|cost)[^.,]*?(?:cast|draw|attack|pay|",
    r"life|untap)|opponents[^.]*?cost .*more|unless (?:that player|they) pay|",
    r"creatures your opponents control enter tapped|enchanted creature[^.]*can't attack you|",
    r"if an opponent[^.]*would put a land[^.]*then sacrifices a land|controller can't cast spells|",
    r"players can't search libraries|(?:nonbasic lands|lands|creatures) ",
    r"(?:enter tapped|don't untap|can't untap|are mountains)|",
    r"shuffle their library, that player puts a card from their hand|",
    r"each noncreature artifact loses all abilities",
);
// An effect that stops opponents casting or acting, or attacking, for this turn only is `protection`, not `stax`.
// "Until your next turn" is standing enough to stay `stax`.
const CAST_LOCK: &str = concat!(
    r"\b(?:opponents|opponent|target player|defending player|that player|players|its controller|that creature.s controller)\b",
    r"[^.]*?\bcan.t (?:cast|activate)\b[^.]*?\b(?:this turn|until end of turn)\b|",
    r"\b(?:this turn|until end of turn), [^.]*?\b(?:opponents|opponent|target player|defending player|that player|players|",
    r"its controller)\b[^.]*?\bcan.t (?:cast|activate)\b"
);
const CAST_LOCK_NOT: &str = r"\bmost recently cast this turn\b";
const ATTACK_LOCK: &str = r"(?:^|, )(?:all )?creatures can.t attack this turn\b";
fn turn_lock(s: &str) -> bool {
    grammar!(CAST_LOCK, s) && !grammar!(CAST_LOCK_NOT, s) || grammar!(ATTACK_LOCK, s)
}

// Theft: gaining control of a permanent or spell. Giving control away ("target opponent gains control") is not matched.
const GAIN_CONTROL: &str = concat!(
    r"(?:^|[.:•|] |—\s?|[,;] (?:then )?|\byou (?:may )?|\band |\bthen )gain control of ",
    r"(?:target|up to|all|each|that|the|a|an|another|any|x|enchanted|equipped|it|them|those|one|two|three)\b|",
    r"\byou and [^.]*? each gain control of\b|",
    // Each player, you included, takes a permanent another player controls.
    r"\beach player gains control of (?:the|a|an|one|another|each|all)\b"
);
// Taking back what you own, or the card itself, is not theft.
const GAIN_CONTROL_NOT: &str = concat!(
    r"gain control of [^.]*?\byou (?:both )?own\b|gain control of (?:this|~)\b|",
    r"\bgains control of [^.]*?\bthey own\b"
);
const CONTROL_AURA: &str = concat!(
    r"(?:^|[.,;] |\band )you control enchanted (?:[a-z-]+ ){0,2}?",
    r"(?:creature|permanent|artifact|enchantment|land|planeswalker|equipment)\b"
);
const EXCHANGE: &str = r"\bexchange control of\b";
// Swaps where you receive nothing.
const EXCHANGE_NOT: &str = concat!(
    r"\bexchange control of two target [a-z, ]*?you don.t control\b|",
    r"\bexchange control of [^.]*?\byou control and [^.]*?\byou control\b"
);
// Control that ends with the turn, the next turn's end, or a sacrifice or return at the next end step.
const TEMPORARY: &str = concat!(
    r"gain control of [^.]*?\buntil (?:the )?end of (?:your next )?turn\b|",
    r"\buntil (?:the )?end of turn, [^.]*?gain control of\b|",
    r"gain control of .*?\bat the beginning of the next end step, sacrifice (?:it|that)\b|",
    r#"(?:gain control of|\bonto the battlefield\b[^.]*?\bunder your control\b)[^"]*?"#,
    r"\b(?:sacrifice (?:it|that (?:creature|card|permanent))|",
    r"return (?:it|that (?:creature|card|permanent)) to (?:its|their) owner.s hand) at the beginning of the next end step\b"
);
// A card from an opponent's library or hand put onto your battlefield (Bribery style): theft and cheat.
const FOREIGN_PUT: &str = concat!(
    r"\bsearch (?:target (?:opponent|player)|that player|defending player|an opponent|each opponent).s ",
    r"(?:graveyard, hand, and )?library\b.*?\bonto the battlefield(?: face down)?(?: tapped)? under your control\b|",
    r"\b(?:target (?:opponent|player)|that player|defending player|each opponent|each player) ",
    r"(?:reveals?|exiles?) [^.]*?\b(?:library|hand)\b.*?\bonto the battlefield(?: face down)?(?: tapped)? under your control\b|",
    r"\b(?:target (?:opponent|player)|that player|defending player|each opponent|each player).s (?:library|hand)\b",
    r".*?\bonto the battlefield(?: face down)?(?: tapped)? under your control\b"
);
const FOREIGN_PUT_NOT: &str = r"\bfrom (?:a|an opponent.s|their|that player.s|target [a-z]+.s) graveyard\b";
// A card put face down is manifest style: theft, but not cheat.
const CHEAT_LIBRARY_NOT: &str = concat!(
    r"\bfrom (?:a|an opponent.s|their|that player.s|target [a-z]+.s) graveyard\b|",
    r"\bonto the battlefield face down\b"
);

// Cheat: a nonland permanent card from your hand or library onto the battlefield without casting it.
const CHEAT_HAND: &str = concat!(
    r"\bputs? (?:[^ .]+ ){0,9}?cards?\b[^.]*?\bfrom (?:your|their) (?:graveyard (?:and/or|or) )?hand\b[^.]*?",
    r"\bonto the battlefield\b|",
    r"\bputs? (?:[^ .]+ ){0,9}?cards?\b[^.]*?\bonto the battlefield[^.]*?\bfrom (?:your|their) hand\b"
);
const CHEAT_HAND_NOT: &str =
    concat!(r"\b(?:that player|that opponent|target opponent|each opponent|defending player) (?:may )?puts? ");
const CHEAT_SEARCH: &str = concat!(
    r"\bsearch(?:es)? (?:your|their) [^.]*?\blibrary\b[^.]*? for [^.]*?\bcards?\b.*?",
    r"\bputs? (?:it|that (?:[a-z]+ )?card|them|those cards|the cards?|that creature|one of (?:them|those cards)|",
    r"the rest|the chosen cards|one of the chosen cards)\b[^.]*?\bonto the battlefield\b"
);
const CHEAT_SEARCH_NOT: &str =
    concat!(r"\beach opponent may search\b|", r"\bonto the battlefield (?:tapped )?if it.s a (?:basic )?land card\b");
const CHEAT_UNTIL: &str = concat!(
    r"\b(?:reveals?|exiles?) (?:cards )?from the top of (?:your|their) library until ",
    r".*?\bonto the battlefield\b"
);
const CHEAT_UNTIL_NOT: &str = concat!(
    r"\buntil (?:you|they) (?:reveal|exile)s? (?:a |an |x |one |two |three )?(?:basic )?",
    r"(?:land|plains|island|swamp|mountain|forest|gate|desert|cave) cards?\b|",
    r"\bonto the battlefield (?:tapped )?under your control\b|\btarget opponent reveals\b"
);
const CHEAT_TOP: &str = concat!(
    r"(?:\btop (?:[a-z0-9]+ ){0,3}?cards? of (?:your|their|each player.s) library\b|",
    r"\bcards? from the top of (?:your|their) library\b)",
    r".*?(?:\bputs? [^.]*?\b(?:creature|artifact|enchantment|planeswalker|permanent|equipment|aura|vehicle|battle|shrine|saga)\b",
    r"[^.]*?\bcards?\b[^.]*?\bonto the battlefield\b|",
    r"\b(?:creature|artifact|enchantment|planeswalker|permanent|equipment|aura|vehicle|battle|shrine|saga)\b[^.]*?\bcards?\b",
    r"[^.]*?(?:[,.]| and) (?:if [^.]*?, )?(?:then )?(?:you may |the player may |they )?",
    r"puts? (?:it|that card|them|those cards|the revealed cards)\b[^.]*?\bonto the battlefield\b|",
    r"\bputs? (?:it|that card) onto the battlefield if it.s an? [^.]*?",
    r"\b(?:creature|artifact|enchantment|planeswalker|permanent|equipment|aura|vehicle|battle|shrine|saga)\b|",
    // The type was named in an earlier sentence, or not at all: the rest, or one of the chosen cards.
    r"\b(?:creature|artifact|enchantment|planeswalker|permanent)\b[^.]*?\bcards?\b.*?",
    r"\bputs? (?:the rest|the chosen cards)\b[^.]*?\bonto the battlefield\b|",
    r"\bputs? one of (?:those|the chosen|the revealed|the exiled) cards onto the battlefield\b|",
    r"\bif it (?:isn.t|is not) an? (?:creature|artifact|enchantment|planeswalker|permanent) card\b.*?",
    r"\botherwise, (?:you may )?put (?:it|that card) onto the battlefield\b|",
    // Any other type word (a creature type), but not a land.
    r"\bif it.s an? (?!(?:[a-z]+ )?(?:land|plains|island|swamp|mountain|forest|gate|desert|cave)\b)(?:[a-z-]+ )?card, ",
    r"(?:you may )?put (?:it|that card) onto the battlefield\b)"
);
const CHEAT_TOP_NOT: &str = concat!(
    r"\buntil (?:you|they|that player) (?:reveal|exile)|",
    r"\btarget opponent (?:reveals|exiles)\b.*?\bunder your control\b|",
    r"\bif it.s a (?:basic )?land card, (?:you may )?put (?:it|that card) onto the battlefield\b"
);
// A card chosen or revealed in a hand and then put onto the battlefield.
const CHEAT_CHOSEN: &str = concat!(
    r"\b(?:reveals?|chooses?) an? ",
    r"(?!(?:basic )?(?:land|plains|island|swamp|mountain|forest|gate|desert|cave)\b)(?:[a-z-]+ )?card ",
    r"(?:in|from) (?:your|their) hand\b.*?\bputs? (?:it|that card) onto the battlefield\b"
);
const CHEAT_CHOSEN_NOT: &str = r"\b(?:target opponent|each opponent|defending player) (?:reveals?|chooses?)\b";
// Permanent cards set aside earlier; `accept` requires the card to take them from the top of a library.
const CHEAT_STORED: &str = concat!(
    r"\bputs? (?:all|each) (?:permanent|creature|artifact|enchantment) cards? (?:among them|exiled with [^.]*?) ",
    r"onto the battlefield\b"
);
// A permanent card, or a creature-or-land choice, put into play can be a land: ramp beside cheat. A nonland
// permanent card cannot.
const CHEAT_RAMP: &str = concat!(
    r"\bputs? [^.]*?\b(?:(?<!nonland )(?<!nonland, )permanent|(?:creature|artifact|enchantment),? (?:or|and/or) land|",
    r"land (?:card )?(?:or|and/or) (?:an? )?(?:creature|artifact)|",
    r"(?:artifact|creature|enchantment), (?:[a-z]+, )*(?:or |and/or )?land) cards?\b[^.]*?\bonto the battlefield\b|",
    r"\bchoose an? (?:creature|permanent) card and/or an? land card\b.*?",
    r"\bputs? the chosen cards\b[^.]*?\bonto the battlefield\b"
);
const CHEAT_RAMP_NOT: &str = concat!(
    r"\bfrom (?:a|your|their|an opponent.s) graveyard\b|",
    r"\b(?:that opponent|target opponent|each opponent|defending player) (?:may )?puts? "
);
// The controller of the permanent just removed puts a card in: not a rider on a spell of yours (clarification 14).
const CONTROLLER_PUT: &str = r"\b(?:destroy|exile) target [^.]*?\. (?:that player|its controller) may put\b";
const DISCOVER: &str = r"\bdiscover (?:[0-9]+|x|again)\b";

// Mill: cards from the top of any library into the graveyard.
const MILL: &str = concat!(
    r"\bmills? (?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|",
    r"twenty|x|[0-9]+|half|that many|cards?|twice|the top|that much)\b"
);
const MILL_NOT: &str = concat!(
    r"(?:^|— )(?:whenever|if) (?:a player|an opponent|you|one or more [^,.]*?)(?: would)? mills?\b|",
    r"\bwould mill\b|\bwhenever (?:a player|an opponent|you) mills?\b"
);
// Mill subjects that can be either side.
const MILL_BOTH: &str = concat!(
    r"\b(?:target players?|each player|any player|each of those players|chosen player|enchanted player)",
    r"(?: each)?(?: may)? mills?\b|\bplayers(?: each)? mills?\b|",
    r"\b(?:target player|each player)\b[^.]*?(?:, then|,| and| then) mills\b|",
    r#"\b(?:each player.s [a-z ]*?(?:upkeep|step|turn)|whenever a player|each player\b)[^"]*?\bthat player (?:may )?mills?\b|"#,
    r#"\b(?:target player|chosen player|enchanted player)\b[^"]*?\b(?:that player|they) (?:may )?mills?\b|"#,
    // any permanent's controller (Mesmeric Orb)
    // A creature attacking you is an opponent's, so its controller is not you.
    r"\bwhenever an? (?:permanent|creature|artifact|land) (?:becomes [a-z]+|enters|dies|is tapped for mana|",
    r"attacks(?! (?:you|a planeswalker you control)\b))\b",
    r"[^.]*?\bcontroller (?:may )?mills?\b"
);
const MILL_OPPONENT: &str = concat!(
    r"\b(?:each opponent|target opponent|an opponent|opponents|defending player|controller|that player|that opponent|",
    r"the player|those players|each other player|they)(?: also| each| may| then)* mills?\b|",
    r"\b(?:each opponent|target opponent|defending player|that player|its controller)\b[^.]*?",
    r"(?:, then|,| and| then) mills\b"
);
const MILL_SELF: &str = concat!(
    r#"(?:^|[:,.—•"] |\bthen |\band |\byou |\byou may |\bto )mill (?:a|an|one|two|three|four|five|six|seven|eight|"#,
    r"nine|ten|eleven|twelve|thirteen|fourteen|fifteen|twenty|x|[0-9]+|half|that many|cards?|twice|the top|that much)\b"
);
// A doubler of another player's mills (Bruvac style).
const MILL_DOUBLE: &str = r"\bif (?:an opponent|a player|one or more opponents) would mill\b[^.]*?\binstead\b";
// Printed dredge, or dredge granted to cards.
const DREDGE: &str = r"(?:^|\b(?:has|have|gains?) )dredge (?:[0-9]+|x)\b";
const RAD: &str = concat!(
    r"\b(?:opponents?(?: each)? gets?|(?:each|target|defending) player gets?|players each get|that player gets?|they get)\b",
    r"[^.]*?\brad counters?\b|\bgive each player\b[^.]*?\brad counters?\b|",
    r"\byou (?:may )?get (?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|x|half x|[0-9]+|that many) rad counters?\b"
);
const RAD_SELF: &str = r"\b(?:each player|target player|players each|you(?: may)? get)\b[^.]*?\brad counters?\b";
const RAD_OPPONENT: &str = r"\b(?:opponents?|player|players|they get)\b[^.]*?\brad counters?\b";
const MILL_REVEAL: &str = concat!(
    r"\b(?:top|bottom)\b[^.]* of (?:target (?:player|opponent)|that player|defending player|each opponent|each player|",
    r"each other player|an opponent|its controller)(?:.s)? library\b.*\binto (?:their|that player.s|its owner.s) graveyard|",
    r"\b(?:target (?:player|opponent)|that player|defending player|each opponent|each player|each other player|an opponent|",
    r"its controller)\b[^.]*?\b(?:top|bottom)\b[^.]*\btheir library\b.*\binto (?:their|that player.s) graveyard|",
    r"\b(?:target (?:player|opponent)|that player|defending player|each opponent|each player|each other player|an opponent|",
    r"its controller)\b.*?\breveals? cards from the top of their library until\b.*\binto (?:their|that player.s) graveyard|",
    r"\bputs? the (?:top|bottom) [^.]*?cards? of their library into their graveyard"
);
const MILL_REVEAL_NOT: &str = r"\bsearch(?:es)? [^.]*librar|would be put|\bcounter target\b";
const MR_OPPONENT: &str = r"\b(?:opponent|its controller|target player|each player|that player|enchanted player|defending player|each other player)\b";
const MR_SELF: &str = r"\b(?:target player|each player|enchanted player)\b";

// Graveyard-fill: your own cards into your graveyard without milling.
const FILL_SEARCH: &str = concat!(
    r"\bsearch(?:es)? (?:your|their) library\b.*(?:\binto (?:your|their) graveyard\b|",
    r"\b(?:hand|battlefield) (?:or|and) (?:into )?(?:your )?graveyard\b)|",
    r"\bsearch target player.s library\b.*\binto that player.s graveyard\b"
);
const FILL_LOOK: &str = concat!(
    r"\b(?:top|bottom)\b[^.]*\bof your library\b.*(?:\binto your graveyard\b|",
    r"\b(?:hand|battlefield) (?:or|and) (?:into )?your graveyard\b)"
);
const FILL_NOT: &str = concat!(
    r"would be put into your graveyard|from anywhere|graveyard from your library|instead of (?:into )?your graveyard|",
    r"\bseparates?\b|\b(?:of those|of the) piles\b"
);
const FILL_OUTLET: &str = concat!(
    r#"(?:^|— |")discard (?:a|an|one|two|three)(?: (?:creature|land|artifact|enchantment|instant|sorcery|"#,
    r"historic|nonland|dragon|zombie))? cards?(?: with mana value x)?:"
);
const FILL_OUTLET_NOT: &str = r"\bis on the stack\b|\bonly your opponents may activate\b";
const FILL_MANIFEST: &str = r"\bmanifest dread\b";
const FILL_MANIFEST_NOT: &str = r"\bwhenever you manifest dread\b";

// Wheel: a whole hand discarded, shuffled away or exiled, and a new one drawn.
const WHEEL_DISCARD: &str =
    concat!(r"\bdiscards? (?:(?:your|their) hands?|all (?:the )?cards (?:in|from) (?:your|their) hand)\b.*\bdraws?\b");
const WHEEL_SHUFFLE: &str = concat!(
    r"\bshuffles? (?:(?:(?:your|their) hands?|all (?:the )?cards (?:in|from) (?:your|their) hand)|",
    r"(?:your|their) graveyard and hand)\b[^.]*?\binto (?:your|their) (?:library|libraries)\b.*\bdraws?\b|",
    r"\b(?:puts?|shuffles?) (?:all )?the cards (?:from|in) (?:your|their) hand (?:into|on the bottom of) ",
    r"(?:your|their) library\b.*\bdraws?\b"
);
const WHEEL_EXILE: &str = concat!(
    r"\bexiles? (?:all (?:the )?cards (?:from|in) )?(?:your|their) hands?\b",
    r"(?:[^.]*?\bdraws?\b|\. if you do, (?:you )?draws?\b)"
);
const WHEEL_NOT: &str = r"\bwould draw\b|\bwhenever you discard your hand\b|\bdiscard your hand:[^.]*\bwhenever\b";
fn wheel_line(s: &str) -> bool {
    s.contains("hand")
        && (grammar!(WHEEL_DISCARD, s) || grammar!(WHEEL_SHUFFLE, s) || grammar!(WHEEL_EXILE, s))
        && !grammar!(WHEEL_NOT, s)
}
/// A wheel only opponents get: the drawn cards are not yours.
fn opponent_wheel(s: &str) -> bool {
    !grammar!(r"\b(?:each player|target player|you|your)\b", s)
        && grammar!(
            r"\bopponents?\b|\bdefending player\b|deals (?:combat )?damage to a player[^.]*?, (?:that player|they)\b",
            s
        )
}

// Untap permanents other than only the card itself.
const UNTAP_TARGET: &str = concat!(
    r"\b(?:un)tap(?:s)? (?:(?:up to (?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|x|[0-9]+)|one or two|",
    r"any number of|x|two|three|four|five) )?(?:(?:other|another) )?target\b"
);
const UNTAP_ALL: &str =
    r"\b(?:un)tap(?:s)? (?:all|each)\b|\buntaps? (?:those|the chosen) (?:creatures|permanents|lands|artifacts)\b";
const UNTAP_COUNT: &str = concat!(
    r"\b(?:un)tap(?:s)? (?:up to (?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|x|[0-9]+)|",
    r"(?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|x|[0-9]+)) (?:[a-z]+ )?",
    r"(?:lands|forests|islands|swamps|mountains|plains|permanents|artifacts|creatures)\b"
);
const UNTAP_ATTACHED: &str = concat!(
    r"\b(?:un)tap(?:s)? (?:enchanted (?:creature|land|permanent|artifact)|equipped creature|",
    r"(?:a|an) (?:tapped )?(?:creature|land|permanent|artifact) you control)\b"
);
const UNTAP_PRONOUN: &str = concat!(
    r#"\btarget [^"]*?\b(?:creature|land|permanent|artifact)s?\b[^"]*?"#,
    r"\buntap (?:it|that creature|that land|that permanent|them|those creatures)\b"
);
// "Creatures you control get +1/+1 until end of turn. Untap them."
const UNTAP_TEAM: &str = r#"\byou control\b[^"]*?\. untap (?:them|those (?:creatures|permanents))\b"#;
const UNTAP_TRIGGER: &str = concat!(
    r"\bwhenever (?:a|an|another|one or more) (?:[a-z-]+ )?(?:creature|permanent|land|artifact)s? (?:you control )?[^,.]*,",
    r"[^.]*?\buntap (?:it|that creature|that permanent|that land)\b"
);
// A mode of a repeating trigger that untaps what the trigger names.
const UNTAP_MODE: &str = r"^• untap that (?:creature|land|permanent|artifact)\b";
// An instant or sorcery whose untap leads its line: after a bullet, cost or ability word, a choice, or a tap.
const UNTAP_LEAD: &str = concat!(
    r"^(?:• |\+ (?:\{[^}]*\})+ — |[^:]*: |[a-z]+ — )?",
    r"(?:choose (?:an? (?:opponent|player)|(?:artifact|creature|enchantment|land)(?:, [a-z]+)*,? or [a-z]+)\. )?",
    r"(?:simultaneously )?(?:tap all\b[^.]*?(?:,? or|,? and) )?",
    r"(?:target player |you )?(?:may )?(?:tap or )?untaps?\b"
);
const UNTAP_NOT: &str = concat!(
    r"\b(?:additional|extra) combat\b|\bgains? control of\b|\buntap (?:all|each) [^.]*\bthat attacked\b|",
    r"\b(?:can.t|don.t|doesn.t) untap (?:all|each|enchanted|equipped|target)\b|\bchoose any number of tapped\b|",
    r"\buntap all creatures defending player controls\b"
);

// Goad, or forcing creatures you do not control to attack.
const GOAD: &str = concat!(
    r"\bgoads? (?:target|up to|each|all|it\b|them\b|that|those|the\b|any number|another|x target)|",
    r"\band goad\b|\b(?:is|are|it.s|they.re)(?: also)? goaded\b|\band (?:is )?goaded\b"
);
const GOAD_NOT: &str = r"\bif it.s goaded\b|\bif that creature is goaded\b";
const FORCE_GROUP: &str = concat!(
    r"\bcreatures? (?:your opponents control|an opponent controls|target (?:player|opponent) controls|",
    r"that player controls|that opponent controls|the active player controls|enchanted player controls|you don.t control)\b",
    r#"[^"]*?\battacks?\b[^.]*?\bif able\b|"#,
    r"\bcreatures target (?:player|opponent) controls attacks?\b[^.]*?\bif able\b|\beach opponent must attack\b|",
    r"\b(?:during|on) (?:target|that) (?:player|opponent).s (?:next )?turn\b[^.]*?\b(?:creatures?|they)\b[^.]*?\battacks?\b",
    r"[^.]*?\bif able\b|",
    r#"\btarget (?:players?|opponents?)\b[^"]*?\bcreatures? (?:they|those players) controls? attacks?\b[^.]*?\bif able\b"#
);
const FORCE_ALL: &str = concat!(
    r"\b(?:all|each) (?:non-[a-z]+ |nonblack |non-wall )?creatures?\b(?: have [^.]*? and)? attacks?\b[^.]*?\bif able\b|",
    r"\bcreatures of (?:the |a )?(?:creature type|colou?r) of your choice attacks?\b[^.]*?\bif able\b"
);
// Forced to attack someone else: they are not your creatures.
const FORCE_AWAY: &str = r#"\battacks?\b[^.]*?\bif able\b[^"]*?\bcan.t attack you\b"#;
const FORCE_ONE: &str = concat!(
    r"\b(?:target (?:non-wall |nonland |tapped |untapped )?creature|enchanted creature|chosen creatures)\b",
    r#"[^"]*?\battacks?\b[^.]*?\bif able\b|"#,
    r#"\btarget (?:[a-z-]+ )?creature\b[^"]*?\b(?:that creature|it) attacks?\b[^.]*?\bif able\b"#
);
const FORCE_GIVEN: &str = r"\b(?:each opponent|that player|target opponent|target player) creates?\b.*\battacks? each (?:combat|turn) if able\b";
const FORCE_NOT: &str = concat!(
    r"\b(?:target|enchanted) creature you control\b|",
    r"\bif (?:a|this) creature (?:you control )?attacks, (?:this creature also|all creatures you control)\b|",
    r"\benchanted creature gets \+[0-9x]+/\+[0-9x]+[^.]*?\battacks\b"
);

// Removal by lowering toughness: +N/-M on a target creature, and -1/-1 counters an opponent's creature can get.
const PUMP_SHRINK: &str = r"\btarget [^.]*?\bgets? (?:an additional )?\+[0-9x]+/-(?:x|[1-9][0-9]*)";
const PUMP_SHRINK_NOT: &str = r"\btarget (?:[a-z-]+ )?creature you control\b";
const MINUS_SHRINK: &str = concat!(
    r"\bput (?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|x|[0-9]+|that many|twice that many) -1/-1 counters? on ",
    r"(?:(?:up to one )?another target creature|each of (?:up to )?(?:one|two|three|four|five|x|[0-9]+) (?:other )?target creatures|",
    r"that creature|the other|enchanted creature|(?:up to one )?target creature (?:an opponent controls|that player controls|they control)|",
    r"up to one target creature they control)\b|",
    r"\bdistribute (?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|x|[0-9]+) -1/-1 counters? among [^.]*?\btarget creatures\b|",
    r"\bcounter on this creature and a -1/-1 counter on target creature\b|",
    r"\b(?:each opponent|target opponent|target player) blights? [0-9x]+"
);
const MINUS_SHRINK_NOT: &str = r"\bcreatures? you control\b";
// -1/-1 counters put on creatures an opponent can have (not only a cost or drawback on your own).
const MINUS_PUT: &str = concat!(
    r"\b(?:puts?|distributes?) (?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|x|[0-9]+|that many|twice that many)",
    r"(?: or (?:more|two))? -1/-1 counters? (?:on|among) ",
    r"(?:(?:up to (?:one|two|three|four|five|x|[0-9]+) |any number of )?(?:other |another )?target|each|all|another|",
    r"that creature|those creatures|the other|enchanted creature|a creature|one, two, or three|one or two|up to|any number)|",
    r"\b(?:put|puts) that many -1/-1 counters? on (?:that creature|target|each)\b|",
    r"\band (?:a|an|one|two|x|[0-9]+) -1/-1 counters? on (?:another )?target creature\b|",
    r"\b(?:each opponent|target opponent|target player|each player|that player) blights? [0-9x]+"
);
const MINUS_PUT_NOT: &str = concat!(
    r"\b(?:whenever|if) (?:you |a player )?(?:would )?puts?\b[^,]*-1/-1 counters?|",
    r"-1/-1 counters? (?:on|among) (?:(?:up to one )?(?:another )?target creature you control|a creature you control|",
    r"each (?:other )?creature you control)|can.t have"
);
// A creature chosen in one sentence and shrunk in a later one.
const CHOSEN_SHRINK: &str = concat!(
    r#"\bchoose (?:up to one )?target creature\b(?! you control)[^"]*?\b(?:the|that) creature gets "#,
    r"-[0-9x]+/-[1-9x]"
);
// Only the card's own toughness goes down: no removal of an opposing creature, so no `shrink`.
const SELF_SHRINK: &str = concat!(
    r"\b(?:when|whenever) (?:~|this creature) [^.,]*, it gets -|",
    r"\bas long as [^.,]*(?:~|this creature)\b[^.,]*, it gets -"
);
// Mass -1/-1 counters and mass +N/-M or -0/-N sweep, as mass -N/-N does.
const MASS_MINUS: &str = concat!(
    r"\bputs? (?:a|an|one|two|three|x|[0-9]+|that many) -1/-1 counters? on each (?!of\b)(?:other )?(?:[a-z-]+ )?creatures?\b",
    r"(?! you control)"
);
const MASS_PUMP_SHRINK: &str = concat!(
    r"\b(?:all|each) (?:other )?(?:[a-z-]+ )?creatures?\b(?! you control)[^.]*?\bgets? (?:\+[0-9x]+|-0)/-(?:x|[1-9])|",
    r"(?:^|, |— |• )(?:other )?(?:[a-z-]+ )?creatures (?:get|your opponents control get) (?:\+[0-9x]+|-0)/-(?:x|[1-9])"
);

// A creature you control dealing X damage "where X is its power" is a bite in other words (Self-Destruct).
const BITE_X: &str = concat!(
    r"\btarget creature you control deals x damage to (?:any other target|another target (?:creature|planeswalker|permanent))",
    r"[^.]*?, where x is its power"
);
// Airbend a target that can be an opponent's: it leaves the battlefield like a bounce. Your own permanent is not removal.
const AIRBEND: &str = concat!(
    r"\bairbends? (?:up to (?:one|two|three|four|x|[0-9]+) |any number of )?(?:other |another )?target ",
    r"(?:nonland )?(?:creature|permanent)s?\b(?![^.]*\byou control\b)"
);
// Every opponent or each player sacrificing (ruling 8): one permanent each is an edict (`removal`); two or more, a
// variable number, "all" or "the rest" sweep (`wipe`). `mass_edict` reads the count.
const EDICT_MASS: &str =
    r"\b(?:each player|each opponent|each other player|each of your opponents)\b[^.]*?\bsacrifices?\b";
// The edict itself, as the effect: "an opponent sacrifices a creature" (not the trigger "whenever an opponent sacrifices").
const EDICT: &str = concat!(
    r"\b(?:each opponent|target opponent|an opponent|defending player|that player|each other player|each player|",
    r"target player) (?:also |then )?sacrifices (?:a|an|one|two|three|x) (?:[a-z-]+ )*?",
    r"(?:creature|land|permanent|planeswalker|artifact|enchantment)s?\b"
);
const EDICT_TRIGGER: &str = r"\b(?:whenever|when|if) [^.,]*\bsacrifices\b";
// Ruling 8 for one permanent each, when words stand between the players and the sacrifice.
const EDICT_CLAUSE: &str = concat!(
    r"\b(?:each player|each opponent|each other player|each of your opponents) (?:who|whose|that) [^.]*?",
    r"\bsacrifices (?:a|an|one) (?:[a-z-]+ )*?(?:creature|land|permanent|planeswalker|artifact|enchantment)\b|",
    r"\b(?:each player|each opponent|each other player|each of your opponents) [a-z]+s [^.]*?(?:\band|\bthen|,) ",
    r"sacrifices (?:a|an|one) (?:[a-z-]+ )*?(?:creature|land|permanent|planeswalker|artifact|enchantment)\b|",
    r"\b(?:each player|each opponent|each other player|target opponent|target player) chooses (?:a|an|one) [^.]*?",
    r"(?:\band|, then) sacrifices it\b|",
    r"\bfor each (?:player|opponent), choose [^.]*?(?:permanent|creature|land|artifact|enchantment)[^.]*\. ",
    r"those players sacrifice those\b|",
    // An Aura that taxes what it enchants (Strangling Grasp), or ends it (Parasitic Implant, Lingering Death).
    r"\benchanted (?:creature|permanent).s controller sacrifices (?:(?:a|an|one) |it\b)|",
    r"\benchanted creature.s controller, that player sacrifices that creature\b|",
    r"\bchoose a creature that player controls\b[^\x22]*?\bthat player sacrifices those creatures\b"
);
// Damage a source would deal to any target or a target creature is prevented or moved: a shield, never removal.
const TARGET_SHIELD: &str = concat!(
    r"\b(?:the next time|if) [^.]*?\bwould deal (?:combat |noncombat )?damage to ",
    r"(?:any target|(?:up to one )?(?:another )?target [^,.]*?)(?: this turn)?, (?:instead )?",
    r"(?:prevent|that source deals that damage to|that damage is dealt to)"
);
// Standing prevention for you or your permanents.
const PREVENT_YOURS: &str = concat!(
    r"\bprevent all (?:combat |noncombat )?damage (?:that would be )?dealt to ",
    r"(?:you\b|(?:[a-z-]+ )*?[a-z-]+ you control\b)"
);
// "Creatures you control ... They gain hexproof".
const TEAM_THEN_SHIELDED: &str = concat!(
    r"\b(?:creatures|permanents) you control\b[^.\x22]*\. (?:until end of turn, )?(?:they|those creatures) ",
    r"(?:also )?gain\b"
);
// "It gains hexproof" about a creature the line targeted earlier.
const TARGET_THEN_SHIELDED: &str = concat!(
    r"\btarget (?:[a-z-]+ )*?creature\b(?! (?:you don.t control|an opponent controls))[^\x22]*?\. ",
    r"(?:[^\x22]*?(?:, |\. ))?(?:it|that creature)\b[^.]*?\bgains?\b[^.]*?",
    r"\b(?:hexproof|shroud|indestructible|protection from)\b"
);
const PRONOUN_SHIELDED: &str = concat!(
    r"(?:^|, )(?:it|that creature)\b[^.]*?\bgains?\b[^.]*?\b(?:hexproof|shroud|indestructible|protection from)\b"
);
// A shield for whatever carries the counter.
const COUNTERED_SHIELD: &str = concat!(
    r"\b(?:creature|permanent)s?(?: you control)? with (?:a|an) [^.]*?\bcounters? on (?:it|them) (?:has|have) ",
    r"[^.]*?\b(?:hexproof|shroud|indestructible)\b"
);
// A standing skipped step is a lock; "their next ... step" is one time.
const STEP_SKIP: &str = concat!(
    r"\b(?:players|each player|each opponent|your opponents) skips? (?:their|his or her) ",
    r"(?:untap|upkeep|draw) steps?\b"
);
// A lock an Aura puts on one player.
const AURA_LOCK: &str = concat!(
    r"\benchanted (?:player|creature.s controller|permanent.s controller) can.t ",
    r"(?:cast|attack|activate|search|draw)\b"
);
// "If it would die this turn, exile it instead" only changes where the dying creature goes: the damage or the shrink
// before it is what removes (Flaying Tendrils is `wipe` only). Damage to a target keeps it (RIDER_DAMAGE): the rider is
// then the only line read for wordings such as "deals damage equal to ... to target creature" (Combustion Technique).
const RIDER_DAMAGE: &str =
    r"\bdeals? [^.]*?\bdamage\b[^.]*?\btarget (?:[a-z]+ )?(?:creature|planeswalker|battle)\b(?![^.]*\byou control\b)";
const EXILE_RIDER: &str = concat!(
    r"^if (?:a|an|that|one or more|any) [^,]*?(?:\bthis turn would (?:die|be destroyed|be put into a graveyard)|",
    r"\bwould (?:die|be destroyed|be put into a graveyard) this turn), (?:instead )?",
    r"exile (?:it|that card|that creature|them)\b"
);
// Repeatable prevention of the damage a source would deal to you or to your permanents (Circle of Protection, Sphere).
const PREVENTION_SHIELD: &str = concat!(
    r"\b(?:the next time|if) [^.]*?\bwould deal (?:combat |noncombat )?damage to ",
    r"(?:you\b[^.,]*?|[^.,]*?\byou control[^.,]*?), (?:instead )?prevent ",
    r"(?:that damage|(?:all but )?(?:[0-9]+|x) of that damage|half that damage)|",
    r"\bif (?:combat |noncombat )?damage would be dealt to (?:you\b[^.,]*?|[^.,]*?\byou control[^.,]*?), ",
    r"(?:instead )?prevent (?:that damage|(?:all but )?(?:[0-9]+|x) of that damage|half that damage)"
);
const OWN_DAMAGE_SOURCE: &str = r"\b(?:this creature|~) would deal\b";
// Damage the creature itself would deal is not prevented for your protection (Ignoble Soldier); "to and dealt by" is.
const OWN_DAMAGE_PREVENTION: &str = concat!(
    r"\bprevent all (?:combat )?damage (?:that would be dealt by (?:it|this creature|~)\b|",
    r"(?:that )?(?:this creature|~|it) would deal\b)"
);
// Shroud or hexproof for you, or for a class of permanents the plain grant list does not name.
const PLAYER_SHIELD: &str = r"\byou (?:and [^,.]*? )?(?:have|gain) (?:hexproof|shroud|protection from)\b";
const CLASS_SHIELD: &str = concat!(
    r"(?:\bplaneswalkers you control of the chosen type|\bspacecraft you control|(?:^|, )other elves|",
    r"\bcreatures of the chosen type|\bnoncreature artifacts) (?:have|gain) (?:shroud|hexproof)\b"
);
// A spell that puts a counter on a creature that can be yours and then grants "it" a protection keyword.
const COUNTER_ON_CREATURE: &str = concat!(
    r"\bput (?:a|an|one|two|three|x|[0-9]+) (?:\+1/\+1 |[a-z]+ )?counters? on (?:(?:up to one )?(?:other |another )?",
    r"target creature\b(?! (?:you don.t control|an opponent controls))|each of them\b|each attacking creature\b)|",
    r"\bwhenever a creature you control [^.]*?, put [^.]*?\bcounters? on it\b"
);
const THEN_SHIELDED: &str = concat!(
    r"^(?:until (?:end of turn|your next turn), )?(?:it|that creature|they)(?: becomes [^.]*? and)? (?:also )?gains? ",
    r"[^.]*?\b(?:hexproof|shroud|indestructible|protection from)\b"
);
// Standing restrictions the general restriction pattern misses.
const TAPPED_ENTRY: &str = concat!(
    r"\b(?:artifacts|creatures|lands|permanents)(?: (?:your opponents control|played by your opponents|",
    r"enchanted player controls))? enter(?: the battlefield)? tapped\b(?! (?:and attacking|this turn))"
);
const TAPPED_ENTRY_NOT: &str = r"\b(?:the|those|these) (?:artifacts|creatures|lands|permanents) enter\b";
const ATTACK_CAP: &str = r"\bno more than (?:one|two|three|four|five|x|[0-9]+) creatures? can attack\b(?! ~)";
const UNTAP_LOCK: &str = concat!(
    r"\b(?:artifacts|creatures|lands|permanents)\b[^.]*? don.t untap during their controllers. untap steps?\b|",
    // A creature type (Root Cage), or everything just tapped for as long as the source stays (Kill Switch).
    r"(?:^|\. )(?!they\b|those\b)[a-z-]+s don.t untap during their controllers. untap steps?\b|",
    r"\btap all [^.]*\. they don.t untap during their controllers. untap steps?\b|",
    // Every permanent of a kind, one by one (Tsabo's Web, Temporal Distortion).
    r"(?:^|\. )each [a-z]+ with [^.]*? doesn.t untap during its controller.s untap step\b|",
    // The same as a replacement (Freyalise's Winds).
    r"^if a permanent with [^.]*? would untap during its controller.s untap step, remove\b"
);
const ABILITY_LOCK: &str = concat!(
    r"\bactivated abilities of (?:artifacts|creatures|lands|planeswalkers)",
    r"(?:,? (?:and )?(?:artifacts|creatures|lands|planeswalkers))*(?: your opponents control)? can.t be activated\b",
    r"(?! this turn)|\bactivated abilities of sources with the chosen name can.t be activated\b"
);
const SORCERY_SPEED: &str = concat!(
    r"\b(?:each opponent|your opponents|opponents|players) can (?:cast|activate) [^.]*?",
    r"only any time they could cast a sorcery\b|",
    r"\b(?:each player|each opponent|your opponents|opponents|players) can (?:cast spells|activate abilities)",
    r"(?: and activate abilities)? only during their own turns\b"
);
const EXTRA_TURN_SKIP: &str = r"\bwould begin an extra turn, that player skips that turn\b";
// Ruling 16: a lasting "would die / would go to a graveyard: exile it instead" over opponents' or everyone's cards.
const DEATH_EXILE: &str = concat!(
    r"\bif (?:a|an|another|one or more) [^.\x22]*?\bwould (?:die|be put into (?:a|an opponent.s|their owner.s) graveyard)\b",
    r"[^.]*?, (?:instead )?exile (?:it|that card|that creature|that permanent|them)\b|",
    r"\byour opponents control [^.]*?\bgain \x22if this (?:creature|permanent) would die, exile it instead\b|",
    r"\bexile it (?:instead of putting it into a graveyard )?as it resolves\b|",
    // The same as a trigger (Planar Void).
    r"\bwhenever (?:a|another) card is put into (?:a|an opponent.s) graveyard from anywhere, exile that card\b"
);
const OWN_DEATH: &str = r"^if (?:~|this \w+) would\b";
// Ruling 17: a standing replacement on creatures that enter without being cast (Containment Priest).
const ENTRY_LOCK: &str =
    r"\bif (?:a|an) (?:nontoken )?(?:creature|permanent) would enter\b[^.]*?\bwasn.t cast, exile it instead\b";
// Ruling 18: a permanent kept from its controller's next untap step; ruling 21: or for as long as something holds.
const FREEZE_LOCK: &str = concat!(
    r"\b(?:doesn.t|don.t) untap during (?:its controller.s|their controller.s|their controllers.|that player.s|",
    r"the player.s|their) next (?:two )?untap steps?\b|\bskips? their next untap step\b|",
    r"\b(?:doesn.t|don.t) untap during (?:its|their) controller(?:.s|s.) untap steps? for as long as\b|",
    // The duration first (Giant Oyster), or as an ability the frozen creature gains (Mindbender Spores).
    r"\bfor as long as [^,.]*, [^.]*?\btarget [^.]*?\bdoesn.t untap during its controller.s untap step\b|",
    r"\bcreature gains \x22(?:~|this creature) doesn.t untap during your untap step if it has\b"
);
// A freeze on what was just tapped, for as long as something holds (Shipbreaker Kraken; Spider-Woman, Secret Agent).
const LASTING_FREEZE: &str = concat!(
    r"\b(?:those [a-z]+ don.t untap during their controllers. untap steps?|that [a-z]+ can.t become untapped) ",
    r"for as long as\b"
);
// A freeze that can happen again: a trigger other than the card's own entry or death.
const FREEZE_TRIGGER: &str = r"\bwhenever\b|\bat the beginning of\b|\bat end of combat\b|\benters or attacks\b";
// A drawback on the card itself, its equipped creature or a permanent of your own.
const FREEZE_OWN: &str = concat!(
    r"\bwhenever (?:~|this creature|equipped creature)\b[^,.]*, it (?:doesn.t|don.t) untap\b|",
    r"\btarget (?:[a-z-]+ )*?(?:creature|permanent|land|artifact)s? you control\b[^.]*(?:\. [^.]*)?",
    r"\b(?:doesn.t|don.t) untap\b"
);
/// Rulings 18 and 21: a freeze on one permanent is a lock only when it can happen again: not a spell, not an ability that uses the card
/// up, not a trigger that happens once, and not a drawback on your own permanent.
fn repeatable_freeze(full: &str, typ: &str) -> bool {
    !has(typ, &["Instant", "Sorcery"])
        && !has(full, &["exhaust —", "activate only once."])
        && (activation_cost(full).is_some_and(|(cost, _)| {
            !has(cost, &["sacrifice ~", "sacrifice this", "exile ~", "exile this", "discard this", "discard ~"])
        }) || grammar!(FREEZE_TRIGGER, full))
        && !grammar!(FREEZE_OWN, full)
}
// One permanent kept tapped for one untap step is not a standing lock (ruling 10).
const ONE_UNTAP: &str = r"\bnext (?:two |three )?untap steps?\b";
// Casting or playing other cards from a graveyard (yours or one that can be yours).
const GRAVEYARD_CAST: &str = concat!(
    r"\bmay (?:play|cast)\b(?! this card| ~| this spell)[^.]*?\bfrom (?:among (?:[a-z-]+ )*?cards? in )?",
    r"(?:your |a |all )?(?:hand (?:and/or|or) )?graveyards?\b|",
    r"\bcards? in your graveyard (?:gain|gains|have|has) .[^\x22]*?\bcast this card\b|",
    r"\bmay cast target (?:[a-z-]+ )*?cards? in (?:a|your) graveyard\b"
);
const GRAVEYARD_EXILE_CAST: &str = concat!(
    r"\bexiles? [^.]*?\bfrom (?:your|a) graveyard\b.*?\bmay (?:play|cast) (?:it\b|that card|them\b|those cards|",
    r"that spell|the cop|any number of the cop|up to [a-z]+ of the cop)"
);
// Cards voted for or chosen in a graveyard, returned by a later sentence (Custodi Squire, Brought Back).
const GRAVEYARD_CHOSEN: &str = concat!(
    r"\bvotes for [^.]*?\bcards? in your graveyard\. return [^.]*?to your hand\b|",
    // Permanents that are not creatures only come back this way; any chosen card may come back to hand.
    r"\bchooses? [^.]*?\b(?:permanent|artifact|enchantment|land) cards? (?:with [^.]*? )?in (?:your )?graveyards?\b",
    r"[^.]*\. (?:[^.\x22]*?\. ){0,2}?(?:[^.\x22]*?\b)?return (?:it|them|that card|those cards|the chosen cards?) ",
    r"(?:from your graveyard )?to the battlefield\b|",
    r"\bchooses? [^.]*?\bcards? (?:with [^.]*? )?in your graveyard\b[^.]*\. (?:[^.\x22]*?\. ){0,2}?(?:[^.\x22]*?\b)?",
    r"return (?:it|them|that card|those cards|the chosen cards?) to your hand\b|",
    // A die roll's rows return what the line before chose (Song of Inspiration).
    r"^[0-9]+(?:[—–+-][0-9]*)? \| [^|]*?\breturn (?:that card|those cards) to your hand\b|",
    // One of two cards for the opponent, the other for you (Phyrexian Grimoire).
    r"\bcards? of your graveyard\b[^.]*\. [^.]*?\bput the (?:other|rest)(?: one)? into your hand\b|",
    r"\bwhenever [^,.]*?\b(?:permanent|artifact|enchantment|land)s? [^,.]*?(?:is|are) put into (?:a|your) graveyard ",
    r"from the battlefield, (?:you may )?return (?:that card|it) to (?:its owner.s|your) hand\b"
);
// Another creature that dies comes back: a standing trigger, or a delayed one on a creature named by the line.
macro_rules! dying {
    () => {
        concat!(
            r"\b(?:whenever (?:~ or )?(?:a|an|another|one or more) (?:(?!or\b)[a-z-]+,? )*?creatures?",
            r"(?: you (?:control|own)| an opponent controls)?(?: with [^,.]*?| dealt damage by [^,.]*? this turn)? ",
            r"(?:dies|die|is put into your graveyard from the battlefield|are put into your graveyard from the battlefield)",
            r"(?: or is put into exile)?|",
            r"when (?:target|that) creature(?: other than this creature)? ",
            r"(?:dies this turn|is put into your graveyard this turn))\b",
            // A search or a reveal on the way brings another card, not the one that died.
            r"(?:(?!\b(?:search|reveal))[^\x22])*?"
        )
    };
}
const DIES_TO_HAND: &str = concat!(
    dying!(),
    r"\b(?:return (?:it|that card|them|those cards) to (?:your|its owner.s|their owner.s|their owners.) hands?|",
    r"put (?:it|that card|them|those cards) on top of (?:your|its owner.s) library)\b"
);
const DIES_RETURN: &str = concat!(
    dying!(),
    r"\b(?:return (?:it|that card|them|those cards) (?:to the battlefield|under your control)|",
    r"put (?:it|that card|them|those cards) onto the battlefield)\b|",
    // A creature that already died by this one comes back (Krovikan Vampire).
    r"\bif a creature dealt damage by [^,.]*? this turn died, put that card onto the battlefield\b"
);
// The same return, granted to another creature as a quoted death trigger.
macro_rules! granted {
    () => {
        concat!(
            r"\b(?:target (?:[a-z-]+ )*?creature\b|each of those creatures\b)[^\x22]*?\b(?:gains?|has|have) ",
            r"\x22when (?:this creature|~) dies[^\x22]*?, (?:you may )?return (?:it|this card|that card) to "
        )
    };
}
const GRANTED_TO_HAND: &str = concat!(granted!(), r"(?:its owner.s|your) hand\b");
const GRANTED_RETURN: &str = concat!(granted!(), r"the battlefield\b");
// Cards chosen in a graveyard, then returned by a later sentence.
const CHOSEN_REANIMATE: &str = concat!(
    r"\b(?:chooses?|separate all) [^.]*?\b(?:creature|permanent)(?:(?: and/or| or| and) [a-z]+)? cards? ",
    r"[^.]*?graveyards?\b[^.]*\. (?:(?!sacrifice )[^.\x22]*?\. ){0,2}?(?:[^.\x22]*?\b)?(?:put|return) ",
    r"(?:it|them|that card|those cards|the other|the chosen cards?|each of them|each card chosen this way|",
    r"(?:one|two|three) of them(?: at random)?)(?: and [^.]*?)? (?:from your graveyard )?(?:to|onto) the battlefield\b|",
    r"\bcreature card is put into (?:a|an opponent.s) graveyard from anywhere, [^.]*\. if you do, put it onto the battlefield\b"
);
// A creature card returned from a graveyard, whatever its cost or its own return beside it says.
const TARGET_REANIMATE: &str = concat!(
    r"\b(?:return|put)s? (?:(?:~|this card) and )?(?:up to [a-z]+ )?(?:other |another )?target creature cards? ",
    r"(?:with [^.]*? )?from (?:a|your) graveyard (?:to|onto) the battlefield\b"
);
const RETURN_ALL_CARDS: &str =
    concat!(r"\breturn to the battlefield (?:tapped )?all [^.]*?\bcreature\b[^.]*?cards? in (?:your|all) graveyards?");
// Shuffling your whole graveyard into your library as a main effect (ruling 12).
const GRAVEYARD_SHUFFLE: &str = concat!(
    r"\bshuffles? (?:[^.]*? and )?(?:all cards from )?your graveyard\b[^.]*? into ",
    r"(?:your|their owner.s|their owners.|its owner.s) librar|",
    // Chosen cards of yours go back too (The Bath Song).
    r"\bshuffles? (?:any number of |up to [a-z]+ |[a-z]+ )(?:other )?(?:target )?(?:[a-z-]+ )*?cards? from your ",
    r"graveyard into your library\b|",
    // Your noncreature cards exiled and then put back (Scrap Mastery).
    r"\bexiles all (?:artifact|enchantment|land)(?: and (?:artifact|enchantment|land))? cards from their graveyard",
    r"[^\x22]*?\bputs all cards they exiled this way onto the battlefield\b"
);
const SHUFFLE_SAFETY: &str = r"^(?:when|whenever|if) (?:~|this [a-z]+)[^,]*?(?:dies|is put into|would be put into)";
const CANT_BLOCK_YOURS: &str = r"\bcreatures\b[^.]*?\bcan.t block creatures you control\b";
const EVERY_LAND_TYPE: &str = concat!(
    r"\b(?:lands you control (?:are|gain|have)|each land you control (?:is|has)|enchanted land is) ",
    r"(?:every|all) basic land types?\b"
);
const SPEND_ANY: &str =
    r"\b(?:you|players) may spend mana as though it were mana of any (?:colou?r|type)(?=\.|$| and )";
const TOP_LAND: &str = concat!(
    r"\btop card of your library\. if it.s a (?:basic )?land card, (?:you may )?put (?:it|that card) ",
    r"onto the battlefield\b"
);
// The top card put straight into your hand is a card, not a filter (Dark Confidant).
const TOP_TO_HAND: &str =
    r"\breveals? the top card of your library(?:,| and|\.) (?:then )?puts? (?:that card|it) into your hand\b";
// Every outcome of the look nets a card, again and again: a land to the battlefield or else to hand (Nadu, Risen Reef),
// or any top card to hand if you like (Sorin the Mirthless).
const TOP_CARD_NETTED: &str = concat!(
    r"\b(?:look at|reveal) the top card of your library\. ",
    r"(?:if it.s [^.]*?, |you may )[^.]*?(?:onto the battlefield|without paying its mana cost|if it has)[^.]*\. ",
    r"(?:if you do[^.]*\. )?(?:otherwise|if you don.t [^,.]*), (?:you )?put (?:it|that card) into your hand\b|",
    r"\b(?:look at|reveal) the top card of your library\. you may (?:reveal (?:it|that card) and )?",
    r"put (?:it|that card) into your hand\b|",
    // Everyone takes the top card, you included (Duskmantle Seer, Keen Duelist).
    r"\beach player reveals the top card of their library\b[^.]*?\bthen puts it into their hand\b|",
    r"\byou and [^.]*? each reveal the top card of your library\.[^\x22]*?\byou each put the card you revealed into ",
    r"your hand\b"
);
const COUNTER_ENTRY: &str = concat!(
    r"\b(?:each (?:other )?|other )(?:[a-z-]+ )*?creatures? you control (?:of the chosen type )?",
    r"enters? (?:the battlefield )?with [^.]*?counters? on (?:it|them)\b"
);
const COUNTER_SUBSET_GRANT: &str = concat!(
    r"\b(?:each (?:other )?creature|creatures) you control (?:with|that (?:has|have)) [^.]*?counters? on (?:it|them) ",
    r"(?:has|have|gains?) [^.]*?\b(?:flying|trample|menace|double strike|first strike|vigilance|fear|intimidate|",
    r"shadow|horsemanship|skulk|deathtouch)\b"
);
const LAND_ONE_LIFE: &str = r"^when (?:~|this land) enters\b.*?\byou gain 1 life(?:\.|$)";
const SELF_LIFELINK: &str = concat!(
    r"(?:^|, |— )(?:~|this creature)(?: gets [^.]*? and)? has (?:[a-z ]+(?:, | and ))*lifelink\b|",
    r"\b(?:~|this creature) (?:gets [^.]*? and )?has [a-z, ]*lifelink (?:as long as|if)\b|",
    r"^(?:[a-z ]+ — )?as long as [^,]*?\b(?:~|this creature)\b[^,]*, it (?:gets [^.]*? and )?has [^.]*?lifelink\b"
);
const FORCED_TOP_CARD: &str = concat!(
    r"\breveal the top card of your library\. if it.s a land card, put it onto the battlefield[^.]*\. ",
    r"otherwise, (?:put (?:it|that card) into your hand|draw a card)|",
    r"\byou each put the card you revealed into your hand\b"
);
const TEAM_INFECT: &str = r"\bcreatures you control\b[^.]*?\b(?:gain|have)\b[^.]*?\binfect\b";
const DAMAGE_EQUAL_PLAYER: &str = concat!(
    r"\bdeals? damage equal to [^.]*?\bto (?:that player|each opponent|each other opponent|target opponent|",
    r"target player|defending player|each of your opponents)\b|",
    r"\bdeals? that much damage to each other opponent\b"
);

pub const RULES: &[Rule] = &[
    Rule {
        role: "finisher",
        pattern: concat!(
            r"you win the game|loses the game|creatures you control[^.]*?get \+[3-9x]/\+[0-9x]|",
            r"double all damage that sources you control|\binfect\b",
        ),
        negative: r"can't win|can't lose",
        id: "alternate-win",
    },
    Rule {
        role: "ramp",
        pattern: concat!(
            r"\badd\b.*(?:mana|\{)|costs? (?:\{[^}]+\}|[0-9]+).*less|pay .*life rather than pay|",
            r"additional lands? on|untap (?:(?:two|three|all) (?:target )?lands|target land)|",
            r"return[^.]*land cards? from your graveyard to the battlefield|",
            r"create[^.]*\b(?:forest|plains|island|swamp|mountain)\b[^.]*land creature token|",
            r"(?:spell|spells)[^.]*(?:has|have) affinity|create[^.]*treasure token",
        ),
        negative: r"^this spell costs|^~ costs|^this ability costs",
        id: "mana",
    },
    Rule {
        role: "ramp",
        pattern: r"search your library.*(?:land|plains|island|swamp|mountain|forest).*battlefield",
        negative: r"",
        id: "land-ramp",
    },
    // An extra land drop, or a land put onto the battlefield from hand, is ramp (symmetric ones too).
    Rule { role: "ramp", pattern: EXTRA_LAND, negative: r"", id: "extra-land" },
    // A mana doubler adds more of the mana a permanent was tapped for (symmetric ones too).
    Rule { role: "ramp", pattern: MANA_DOUBLE, negative: r"", id: "mana-double" },
    // A land that taps for an amount of mana that grows with the board (Gaea's Cradle, Cabal Coffers, Nykthos) is ramp.
    Rule { role: "ramp", pattern: X_LAND, negative: r"", id: "x-land" },
    // The Aura that gives its land two mana of any colour is fixing too (the other doublers repeat the mana tapped).
    Rule {
        role: "fixing",
        pattern: r"\badds? an additional[^.]*\bany combination of colou?rs",
        negative: r"",
        id: "mana-double-fixing",
    },
    Rule {
        role: "fixing",
        pattern: r"\badd\b|search your library|basic landcycling|mana of any|enchanted land is",
        negative: r"",
        id: "fixing",
    },
    // Land fixing the line rules cannot see on one line (the front face is a Land, see `land_front_colours`): separate
    // one-colour taps across the faces (Verges, Pathways), a chosen colour (JD 2026-12-19: a chosen-colour LAND fixes,
    // other chosen-colour permanents stay ramp), and the two-colour bounce land (fixing, which the plain rule gives, and ramp).
    Rule { role: "fixing", pattern: r"(?:^|: )add \{[wubrg]\}\.", negative: r"", id: "dual-land" },
    Rule { role: "fixing", pattern: CHOSEN_COLOUR_LAND, negative: r"", id: "chosen-colour-land" },
    Rule {
        role: "ramp",
        pattern: r"(?:^|: )add \{([wubrg])\}\{(?!\1\})[wubrg]\}\.$",
        negative: r"",
        id: "bounce-land",
    },
    Rule { role: "tutor", pattern: r"search your library|\btransmute\b", negative: r"", id: "library-search" },
    // Naming a card and revealing your library down to it finds that card (Demonic Consultation, Spoils of the Vault).
    Rule { role: "tutor", pattern: NAME_TUTOR, negative: r"", id: "name-tutor" },
    Rule {
        role: "counter",
        pattern: concat!(
            r"\bcounter (?:up to (?:two|three) target|target|that|each|all) (?:[^.]*?)(?:spells?|ability|abilities)\b|",
            r"exile (?:any number of )?target spells?",
        ),
        negative: r"",
        id: "counter-spell",
    },
    Rule {
        role: "wipe",
        pattern: concat!(
            r"(?:destroy|exile|return|sacrifice) (?:all|each)|\b(?:all|each)\b[^.]*gets? -[1-9x][0-9]*/-[1-9x]|",
            r"\bcreatures\b[^.]*get -[1-9x][0-9]*/-[1-9x]|deals? [^.]*damage [^.]*\b(?:each|all) [^.]*creature|",
            r"overload|sacrifices all (?:other )?creatures|destroy the rest|",
            r"each creature[^.]*loses all abilities[^.]*1/1",
        ),
        negative: r"",
        id: "mass-removal",
    },
    Rule { role: "wipe", pattern: MASS_SACRIFICE, negative: r"", id: "mass-sacrifice" },
    Rule {
        role: "removal",
        pattern: concat!(
            r"(?:destroy|exile|return) (?:another |up to NUMBER (?:other )?|NUMBER (?:other )?)?target|",
            r"return (?:~|this creature) and another target|",
            r"(?:destroy|exile) (?:it|that (?:creature|permanent))|put (?:up to NUMBER )?target[^.]*owner.s library|",
            r"SUBJECT (?:sacrifices|exiles) NUMBER|target (?:creature|permanent).s controller sacrifices it|",
            r"put (?:a|one) -1/-1 counter on (?:up to one )?target|",
            r"target.*(?:gets? -[0-9x]+/-[1-9x][0-9]*|sacrifices? (?:a|an|one)|fights)|",
            concat!(
                r"deals? [^.]*damage (?:equal to [^.]*? )?(?:to (?:any target|a creature an opponent co",
                r"ntrols|target (?!player)[^.]*?(?:creature|artifact|planeswalker)|",
            ),
            r"each of up to [a-z]+ target creatures)|divided)|",
            r"deals? (?:[0-9]+|x) damage to another target (?:creature|planeswalker)|",
            r"owner of target .*shuffles|",
            r"enchanted .*?(?:can't attack|doesn't untap|loses all|sacrifice this creature)|",
            r"target permanent.*doesn't untap|tap[^.]*target[^.]*\. (?:it|that [a-z]+) doesn't untap|",
            r"\btap [^.]*?target[^.]*\. (?:those [a-z]+ don't untap during [^.]*?|that [a-z]+ can't become untapped) for as long as\b|",
            r"chosen creatures fight|\bannihilator (?:[1-9]|x\b)|",
            r"\btap (?:it|enchanted creature)|it gets -[0-9x]+/-[1-9x]",
        ),
        negative: r"",
        id: "single-removal",
    },
    // A fight is removal when the fighter takes on a creature that is not yours (the accept check reads the object).
    Rule {
        role: "removal",
        pattern: r"\bfights? (?:up to one )?(?:another |other )?target\b|\bthose creatures fight each other\b",
        negative: r"",
        id: "fight",
    },
    // A bite is removal when the damage lands on a creature or planeswalker the card targets (see `BITE`).
    Rule { role: "removal", pattern: BITE, negative: r"", id: "bite" },
    Rule { role: "removal", pattern: TARGETED_DAMAGE, negative: r"", id: "targeted-damage" },
    Rule { role: "removal", pattern: MULTI_TARGET, negative: r"", id: "multi-target" },
    Rule { role: "removal", pattern: MINUS_COUNTERS, negative: r"", id: "minus-counters" },
    // A tuck removes a target permanent from the battlefield (JD, 2026-12-19: tucks are removal). Self tucks, cards in
    // a zone and spells are not: a tucked spell is `counter` (tuck-spell), a tucked attacking group is a `wipe`.
    Rule { role: "removal", pattern: TUCK, negative: r"", id: "tuck" },
    Rule { role: "counter", pattern: TUCK, negative: r"", id: "tuck-spell" },
    Rule {
        role: "wipe",
        pattern: r"\bfor each (?:[a-z]+ )?creature, its owner puts it on (?:their choice of )?the (?:top|bottom)(?: or bottom)? of their library",
        negative: r"",
        id: "tuck-all",
    },
    // A shrink aura on a creature that can die from it: toughness -2 or lower, or -N/-1 (JD, 2026-12-21: Boon of
    // Emrakul, Immolation and -N/-1 auras are removal; +N/-1 is a pump with a drawback). The accept check reads the Aura.
    Rule {
        role: "removal",
        pattern: concat!(
            r"\benchanted creature gets? (?:[+-]?[0-9x]+/-(?:[2-9x]|[1-9][0-9]+)|-[1-9x][0-9]*/-1)\b"
        ),
        negative: r"",
        id: "aura-shrink",
    },
    Rule {
        role: "blink",
        pattern: concat!(
            r"exile .*?(?:you control|~|this creature|this permanent).*?return|",
            r"exile .*?return (?:it|that card|those cards|them|all other permanent cards).*?battlefield|",
            r"exile[^.]*creature you own.*?put both cards onto the battlefield",
        ),
        negative: r"graveyard",
        id: "exile-return",
    },
    Rule {
        role: "protection",
        pattern: concat!(
            r"(?:gain|gains|have|has).*?(?:hexproof|shroud|indestructible|protection from|ward)|",
            r"put an indestructible counter on each|",
            r"phases? out|prevent (?:all|the next [0-9x]+) (?:combat |noncombat )?damage|you have protection|",
            r"regenerate (?:target|another|each)|umbra armor",
        ),
        negative: r"",
        id: "protect",
    },
    Rule {
        role: "draw",
        pattern: concat!(
            r"\bdraws?\b|you become the monarch|(?:play|cast|plot) .*?(?:top of your library|exiled)|(?:put|",
            r"return).*?(?:into|to) your hand|graveyard.*?(?:into your hand|has escape)|\bcascade\b|",
            r"may (?:play|cast) (?:it|that card|those cards|one of those cards)|",
            r"\binvestigate\b|create[^.]*\b(?:clue|junk) tokens?",
        ),
        negative: r"",
        id: "card-advantage",
    },
    Rule { role: "draw", pattern: IMPULSE_DRAW, negative: r"", id: "impulse" },
    Rule {
        role: "selection",
        pattern: concat!(
            r"\b(?:scry|surveil) (?:[2-9]|[1-9][0-9]+|x)\b|draws? .*?discards?|discards? .*?draws?|",
            r"look at the top|from among them into your hand|reveal the top|",
            r"discards any number of cards, then draws|\b(?:connives?|recruit|learn)\b|create[^.]*blood token|",
            r"exile any number of cards from your hand[^.]*[.,] (?:then )?(?:draw|put) that many",
        ),
        negative: r"",
        id: "filter",
    },
    Rule {
        role: "discard",
        pattern: r"SUBJECT(?: or [^.]*?controller)? discards?\b",
        negative: r"",
        id: "opponent-discard",
    },
    Rule { role: "discard", pattern: REVEAL_DISCARD, negative: r"", id: "reveal-discard" },
    Rule { role: "discard", pattern: HAND_EXILE, negative: r"", id: "hand-exile" },
    Rule {
        role: "gy-hate",
        pattern: concat!(
            r"\bexiles? [^.]*?\b(?:from|in|all|each) ",
            r"(?:a |an |your |their |target |opponent.s )?graveyards?|",
            r"\bexile target player.s graveyard|graveyard[^.]*?(?:can't|instead exile)|can't [^.]*?graveyard",
        ),
        negative: r"",
        id: "graveyard-hate",
    },
    Rule { role: "gy-hate", pattern: GY_EXILE, negative: r"", id: "graveyard-exile" },
    Rule {
        role: "recursion",
        pattern: concat!(
            r"(?:return|put)[^.]*?(?:from|in) (?:your|their|a) graveyard[^.]*?(?:hand|library)|",
            r"shuffle your graveyard into your library|",
            r"\b(?:cast|play)\b[^.,]*?from your graveyard|",
            r"your graveyard[^.]*?(?:\bcast\b|\bplay\b|gains flashback|has escape|into your hand)|\bsoulshift\b|",
            r"in your graveyard.*?otherwise, put it into your hand|",
            r"(?:this card|~) is in your graveyard.*?return (?:this card|~) to your hand|",
            r"choose target [^.]*card in your graveyard.*?return it to your hand|",
            r"(?:return|put)[^.]*graveyard[^.]*battlefield|graveyard[^.]*shuffle [^.]*into your library|",
            r"graveyard[^.]*put it into your library|permanent card in your graveyard.*?battlefield|",
            r"return all [^.]*cards in graveyards[^.]*hands|",
            r"exile[^.]*card from your graveyard.*?you may cast that card",
        ),
        negative: r"",
        id: "graveyard-reuse",
    },
    Rule {
        role: "reanimate",
        pattern: concat!(
            r"(?:return|put).*?(?:graveyard|creature card).*?battlefield|",
            r"(?:creature|permanent) card in your graveyard.*?put it onto the battlefield|",
            r"return from your graveyard to the battlefield|",
            r"graveyard.*?creature.*?put.*?battlefield|",
            r"creature[^.]*dies, return it to the battlefield|",
            r"puts all cards they exiled this way onto the battlefield|",
            r"opponent sacrifices a nontoken permanent[^.]*put that card onto the battlefield",
        ),
        negative: r"",
        id: "graveyard-battlefield",
    },
    // Milling is `mill`; the other ways of filling your own graveyard are `graveyard-fill`.
    Rule { role: "mill", pattern: MILL, negative: MILL_NOT, id: "mill" },
    Rule { role: "mill", pattern: MILL_DOUBLE, negative: r"", id: "mill-double" },
    Rule { role: "mill", pattern: DREDGE, negative: r"", id: "mill-dredge" },
    Rule { role: "mill", pattern: RAD, negative: r"", id: "mill-rad" },
    Rule { role: "mill", pattern: MILL_REVEAL, negative: MILL_REVEAL_NOT, id: "mill-reveal" },
    Rule { role: "graveyard-fill", pattern: FILL_SEARCH, negative: FILL_NOT, id: "fill-search" },
    Rule { role: "graveyard-fill", pattern: FILL_LOOK, negative: FILL_NOT, id: "fill-look" },
    Rule { role: "graveyard-fill", pattern: FILL_OUTLET, negative: FILL_OUTLET_NOT, id: "fill-outlet" },
    Rule { role: "graveyard-fill", pattern: FILL_MANIFEST, negative: FILL_MANIFEST_NOT, id: "fill-manifest" },
    Rule {
        role: "copy",
        pattern: concat!(
            r"\bcopy (?:target|that|it|the|up to)|(?:as|becomes?|that's|that is|are) (?:a )?cop(?:y|ies) of|",
            r"\bcopies (?:it|that spell)\b|",
            r"^\b(?:casualty|conspire|replicate|storm)\b|",
            r"\bpopulate\b"
        ),
        negative: r"cast a copy of its spell",
        id: "copy",
    },
    Rule {
        role: "tokens",
        pattern: r"\bcreates?\b.*?tokens?|\b(?:investigate|amass|populate|incubate|mobilize|afterlife|recruit)\b|\bfabricate [0-9x]+",
        negative: r"",
        id: "create-token",
    },
    Rule { role: "tokens", pattern: TOKEN_DOUBLE, negative: r"", id: "token-double" },
    Rule {
        role: "anthem",
        pattern: concat!(
            r"TEAM (?:gets?|have|has|gains?)|",
            r"\bother .*?(?:get|have)|creatures? .*?you control.*?(?:gets?|have|gain)|",
            r"(?:all [a-z]+s|creatures with [a-z]+) (?:get|have)|each other [^.]*you control.*gets|",
            r"put [^.]*\+1/\+1 counters? on each creature (?:you control|target player controls)",
        ),
        negative: r"",
        id: "team-pump",
    },
    Rule {
        role: "sac-outlet",
        pattern: r"sacrifice (?:a|an|another|two|three|any number|x|[a-z]+ or another) .*?:",
        negative: r"",
        id: "sacrifice-cost",
    },
    Rule {
        role: "drain",
        pattern: concat!(
            r"SUBJECT[^.]*?loses? (?!the game)[^.]*?life|",
            r"deals? [^.]*?damage to (?:SUBJECT|you|the chosen player)|",
            r"deals damage equal [^.]*to the chosen player",
        ),
        negative: r"",
        id: "life-loss",
    },
    Rule {
        role: "lifegain",
        pattern: r"\b(?:gain|gains|gained) .*?life|\blifelink\b|create[^.]*food token|double[^.]*life total",
        negative: r"can't gain|can't.*?lose life",
        id: "gain-life",
    },
    Rule {
        role: "counters",
        pattern: concat!(
            r"\b(?:put|double|move|distribute)\b.*?counters?|\bproliferate\b|\bbackup [1-9]|\bbolster [1-9]|",
            r"\bsupport [1-9]|\badapt [1-9]|\bawaken [1-9]|\b(?:connives?|dethrone|mentor|evolve|training)\b|",
            r"\bamass\b|create[^.]*map token",
        ),
        negative: r"",
        id: "counters",
    },
    Rule { role: "counters", pattern: COUNTER_DOUBLE, negative: r"", id: "counter-double" },
    Rule { role: "counters", pattern: r"\bexplores\b", negative: r"", id: "explore" },
    Rule {
        role: "extra-phase",
        pattern: r"(?:extra|additional) (?:turn|combat|beginning phase)",
        negative: r"(?:can't|during|skip).*?extra|end the turn|\bskips that turn\b",
        id: "extra-phase",
    },
    Rule {
        role: "evasion",
        pattern: concat!(
            r"(?:gains?|has|have).*?(?:flying|menace|fear|shadow|horsemanship|double strike|intimidate)|(?:creature|",
            r"creatures).*?can't be blocked|all [a-z]+s have (?:fear|flying|menace|shadow)",
        ),
        negative: r"",
        id: "grant-evasion",
    },
    Rule { role: "evasion", pattern: LANDWALK_GRANT, negative: r"", id: "landwalk-grant" },
    Rule { role: "evasion", pattern: DOUBLE_STRIKE_GRANT, negative: r"", id: "double-strike-grant" },
    Rule { role: "stax", pattern: RESTRICTION, negative: r"", id: "restriction" },
    // A stun counter is a lock (JD, 2026-12-19): it keeps a permanent tapped, so it is `stax`, never `counters`.
    Rule { role: "stax", pattern: r"\bstun counters?\b", negative: r"", id: "stun-lock" },
    // New roles (2026-12-22).
    Rule { role: "theft", pattern: GAIN_CONTROL, negative: GAIN_CONTROL_NOT, id: "gain-control" },
    Rule { role: "theft", pattern: CONTROL_AURA, negative: r"", id: "control-aura" },
    Rule { role: "theft", pattern: EXCHANGE, negative: EXCHANGE_NOT, id: "exchange-control" },
    Rule { role: "theft", pattern: FOREIGN_PUT, negative: FOREIGN_PUT_NOT, id: "theft-library" },
    Rule { role: "cheat", pattern: FOREIGN_PUT, negative: CHEAT_LIBRARY_NOT, id: "cheat-library" },
    Rule { role: "cheat", pattern: CHEAT_HAND, negative: r"", id: "cheat-hand" },
    Rule { role: "cheat", pattern: CHEAT_SEARCH, negative: CHEAT_SEARCH_NOT, id: "cheat-search" },
    Rule { role: "cheat", pattern: CHEAT_UNTIL, negative: CHEAT_UNTIL_NOT, id: "cheat-until" },
    Rule { role: "cheat", pattern: CHEAT_TOP, negative: CHEAT_TOP_NOT, id: "cheat-top" },
    Rule { role: "cheat", pattern: CHEAT_CHOSEN, negative: CHEAT_CHOSEN_NOT, id: "cheat-chosen" },
    Rule { role: "cheat", pattern: CHEAT_STORED, negative: r"", id: "cheat-stored" },
    Rule { role: "ramp", pattern: CHEAT_RAMP, negative: CHEAT_RAMP_NOT, id: "cheat-ramp" },
    Rule { role: "draw", pattern: DISCOVER, negative: r"", id: "discover" },
    Rule { role: "protection", pattern: CAST_LOCK, negative: CAST_LOCK_NOT, id: "turn-cast-lock" },
    Rule { role: "protection", pattern: ATTACK_LOCK, negative: r"", id: "turn-attack-lock" },
    Rule { role: "wheel", pattern: WHEEL_DISCARD, negative: WHEEL_NOT, id: "wheel-discard" },
    Rule { role: "wheel", pattern: WHEEL_SHUFFLE, negative: WHEEL_NOT, id: "wheel-shuffle" },
    Rule { role: "wheel", pattern: WHEEL_EXILE, negative: WHEEL_NOT, id: "wheel-exile" },
    Rule { role: "draw", pattern: WHEEL_DISCARD, negative: WHEEL_NOT, id: "wheel-draw-discard" },
    Rule { role: "draw", pattern: WHEEL_SHUFFLE, negative: WHEEL_NOT, id: "wheel-draw-shuffle" },
    Rule { role: "untap", pattern: UNTAP_TARGET, negative: UNTAP_NOT, id: "untap-target" },
    Rule { role: "untap", pattern: UNTAP_ALL, negative: UNTAP_NOT, id: "untap-all" },
    Rule { role: "untap", pattern: UNTAP_COUNT, negative: UNTAP_NOT, id: "untap-count" },
    Rule { role: "untap", pattern: UNTAP_ATTACHED, negative: UNTAP_NOT, id: "untap-attached" },
    Rule { role: "untap", pattern: UNTAP_PRONOUN, negative: UNTAP_NOT, id: "untap-pronoun" },
    Rule { role: "untap", pattern: UNTAP_TEAM, negative: UNTAP_NOT, id: "untap-team" },
    Rule { role: "untap", pattern: UNTAP_TRIGGER, negative: UNTAP_NOT, id: "untap-trigger" },
    Rule { role: "untap", pattern: UNTAP_MODE, negative: UNTAP_NOT, id: "untap-mode" },
    Rule { role: "goad", pattern: GOAD, negative: GOAD_NOT, id: "goad" },
    Rule { role: "goad", pattern: FORCE_GROUP, negative: FORCE_NOT, id: "force-group" },
    Rule { role: "goad", pattern: FORCE_ALL, negative: FORCE_NOT, id: "force-all" },
    Rule { role: "goad", pattern: FORCE_ONE, negative: FORCE_NOT, id: "force-one" },
    Rule { role: "goad", pattern: FORCE_GIVEN, negative: r"", id: "force-given" },
    Rule { role: "goad", pattern: FORCE_AWAY, negative: FORCE_NOT, id: "force-away" },
    Rule { role: "removal", pattern: PUMP_SHRINK, negative: PUMP_SHRINK_NOT, id: "pump-shrink" },
    Rule { role: "removal", pattern: MINUS_SHRINK, negative: MINUS_SHRINK_NOT, id: "minus-shrink" },
    Rule { role: "removal", pattern: CHOSEN_SHRINK, negative: r"", id: "chosen-shrink" },
    Rule { role: "counters", pattern: MINUS_PUT, negative: MINUS_PUT_NOT, id: "minus-put" },
    Rule { role: "wipe", pattern: MASS_MINUS, negative: r"", id: "mass-minus-counters" },
    Rule { role: "wipe", pattern: MASS_PUMP_SHRINK, negative: r"", id: "mass-pump-shrink" },
    // Blind audit and JD's rulings, 2026-12-23.
    Rule { role: "drain", pattern: r"^extort\b", negative: r"", id: "extort-drain" },
    Rule { role: "lifegain", pattern: r"^extort\b", negative: r"", id: "extort-lifegain" },
    Rule { role: "drain", pattern: DAMAGE_EQUAL_PLAYER, negative: r"", id: "drain-damage-equal" },
    Rule { role: "removal", pattern: BITE_X, negative: r"", id: "bite-x" },
    Rule { role: "removal", pattern: AIRBEND, negative: r"", id: "airbend" },
    Rule { role: "wipe", pattern: EDICT_MASS, negative: r"", id: "edict-mass" },
    Rule { role: "protection", pattern: PREVENTION_SHIELD, negative: OWN_DAMAGE_SOURCE, id: "prevention-shield" },
    Rule { role: "stax", pattern: TAPPED_ENTRY, negative: TAPPED_ENTRY_NOT, id: "tapped-entry" },
    Rule { role: "stax", pattern: ATTACK_CAP, negative: r"", id: "attack-cap" },
    Rule { role: "stax", pattern: UNTAP_LOCK, negative: r"", id: "untap-lock" },
    Rule { role: "stax", pattern: ABILITY_LOCK, negative: r"", id: "ability-lock" },
    Rule { role: "stax", pattern: SORCERY_SPEED, negative: r"", id: "sorcery-speed" },
    Rule { role: "stax", pattern: EXTRA_TURN_SKIP, negative: r"", id: "extra-turn-skip" },
    Rule { role: "recursion", pattern: GRAVEYARD_CAST, negative: r"can.t (?:play|cast)", id: "graveyard-cast" },
    Rule { role: "recursion", pattern: GRAVEYARD_EXILE_CAST, negative: r"", id: "graveyard-exile-cast" },
    Rule { role: "recursion", pattern: DIES_TO_HAND, negative: r"", id: "dies-to-hand" },
    Rule { role: "recursion", pattern: GRAVEYARD_SHUFFLE, negative: SHUFFLE_SAFETY, id: "graveyard-shuffle" },
    Rule { role: "reanimate", pattern: DIES_RETURN, negative: r"", id: "dies-return" },
    Rule { role: "reanimate", pattern: CHOSEN_REANIMATE, negative: r"", id: "chosen-reanimate" },
    Rule { role: "reanimate", pattern: RETURN_ALL_CARDS, negative: r"", id: "return-all-cards" },
    Rule { role: "recursion", pattern: GRANTED_TO_HAND, negative: r"", id: "granted-to-hand" },
    Rule { role: "recursion", pattern: GRAVEYARD_CHOSEN, negative: r"", id: "graveyard-chosen" },
    Rule { role: "reanimate", pattern: GRANTED_RETURN, negative: r"", id: "granted-return" },
    Rule { role: "draw", pattern: TOP_CARD_NETTED, negative: r"", id: "top-card-netted" },
    Rule { role: "removal", pattern: EDICT_CLAUSE, negative: r"", id: "edict-clause" },
    Rule { role: "protection", pattern: TARGET_SHIELD, negative: r"", id: "target-shield" },
    Rule { role: "stax", pattern: STEP_SKIP, negative: r"", id: "step-skip" },
    Rule { role: "stax", pattern: AURA_LOCK, negative: r"", id: "aura-lock" },
    // JD's second rulings of 2026-12-23 (16 to 18).
    Rule { role: "gy-hate", pattern: DEATH_EXILE, negative: r"", id: "death-exile" },
    Rule { role: "stax", pattern: ENTRY_LOCK, negative: r"", id: "entry-lock" },
    Rule { role: "stax", pattern: FREEZE_LOCK, negative: r"", id: "freeze-lock" },
    Rule { role: "evasion", pattern: CANT_BLOCK_YOURS, negative: r"", id: "cant-block-yours" },
    Rule { role: "fixing", pattern: EVERY_LAND_TYPE, negative: r"", id: "every-land-type" },
    Rule { role: "fixing", pattern: SPEND_ANY, negative: r"", id: "spend-any" },
    Rule { role: "ramp", pattern: TOP_LAND, negative: r"", id: "top-land" },
    Rule { role: "ramp", pattern: r"\bfirebending (?:[2-9]|[1-9][0-9]+|x)\b", negative: r"", id: "firebending" },
    Rule { role: "tokens", pattern: r"\bendures? (?:[0-9]+|x)\b", negative: r"", id: "endure" },
    Rule { role: "counters", pattern: COUNTER_ENTRY, negative: r"", id: "counter-entry" },
    Rule { role: "anthem", pattern: COUNTER_SUBSET_GRANT, negative: r"", id: "counter-subset-grant" },
    Rule {
        role: "selection",
        pattern: r"\bdiscards? (?:a|one|two|three|x|that many|[0-9]+) (?:[a-z]+ )?cards?\b",
        negative: r"",
        id: "spell-rummage",
    },
];

// The text of a removal that works by lowering toughness (the alternatives of `single-removal` that shrink).
const SHRINK: &str = concat!(
    r"\bgets? (?:an additional )?(?:\+[0-9x]+/-(?:x|[1-9])|-[0-9x]+/-[1-9x])|",
    r"\bput (?:a|one) -1/-1 counter on (?:up to one )?target"
);
/// The sub-tags of rule hits: (rule id, text the accepted part must match, sub-tag of the rule's role). `None`: every
/// hit of the rule earns it. The sub-tags of several hits for one role are united.
pub const RULE_SUBS: &[(&str, Option<&str>, &str)] = &[
    ("minus-counters", None, "shrink"),
    ("aura-shrink", None, "shrink"),
    ("single-removal", Some(SHRINK), "shrink"),
    ("multi-target", Some(SHRINK), "shrink"),
    ("pump-shrink", None, "shrink"),
    ("minus-shrink", None, "shrink"),
    ("chosen-shrink", None, "shrink"),
    ("minus-put", None, "minus"),
    ("gain-control", Some(TEMPORARY), "temporary"),
    ("theft-library", Some(TEMPORARY), "temporary"),
    ("mill", Some(MILL_SELF), "self"),
    ("mill", Some(MILL_BOTH), "self"),
    ("mill", Some(MILL_BOTH), "opponent"),
    ("mill", Some(MILL_OPPONENT), "opponent"),
    ("mill-double", Some(r"\bif a player would\b"), "self"),
    ("mill-double", None, "opponent"),
    ("mill-dredge", None, "self"),
    ("mill-rad", Some(RAD_SELF), "self"),
    ("mill-rad", Some(RAD_OPPONENT), "opponent"),
    ("mill-reveal", Some(MR_SELF), "self"),
    ("mill-reveal", Some(MR_OPPONENT), "opponent"),
    ("counters", Some(r"\bput (?:two|three|four|x) -1/-1 counters on it\b"), "minus"),
];

/// Explicit boilerplate: these explain no deck-building role. Unknown effects must stay visible to routing.
const IGNORE: &[&str] = &[
    r"^$",
    concat!(
        r"^(?:flying|first strike|double strike|deathtouch|defender|flash|haste|hexproof|",
        r"indestructible|lifelink|menace|reach|shroud|trample|vigilance|ward|protection from|",
        r"fear|shadow|infect|wither|toxic|swampwalk|islandwalk|mountainwalk|forestwalk|",
        r"plainswalk|horsemanship)\b",
    ),
    concat!(
        r"^(?:equip|enchant|fortify|crew|saddle|convoke|delve|affinity|kicker|multikicker|",
        r"flashback|aftermath|rebound|suspend|madness|foretell|plot|morph|megamorph|disguise|",
        r"prototype|evoke|escape|buyback|echo|entwine|replicate|storm|strive|cycling|",
        r"basic landcycling|mountaincycling|plainscycling|islandcycling|swampcycling|",
        r"forestcycling|soulbond|bestow|disturb|mutate|partner|choose a background|",
        r"friends forever|companion|prepared|renown|cumulative upkeep|fading|vanishing|",
        r"daybound|nightbound|sunburst|modular|graft)\b",
    ),
    concat!(
        r"^(?:choose (?:one|two|three|a|any)|as an additional cost|",
        r"as long as .*? is on the stack|you may have ~ enter|~ enters|this (?:land|artifact|",
        r"creature|enchantment) enters|as (?:~|this .*?) enters|spend (?:this|only) mana|",
        r"activate only|a deck can have|this spell can't be countered|~ can't be countered)\b",
    ),
    concat!(
        r"^(?:~|this creature|this permanent|enchanted creature|equipped creature) (?:gets?|",
        r"has|is|can|can't|doesn't|must|attacks?|blocks?|enters|costs)\b",
    ),
    r"(?:power and toughness|base power and toughness|power is equal|toughness is equal|legend rule|maximum hand size)",
    r"^\{[^.]*?: add\b",
    r"^the next spell .*can't be countered",
    r"^scry 1\b",
    r"^surveil 1\b",
    r"^(?:threshold|hellbent|delirium|formidable|ferocious) — .*?(?:gets?|has|can|can't)\b",
    r"^(?:at the beginning .*?(?:sacrifice ~|sacrifice this)|when .*? dies, (?:return|exile) (?:it|~))",
];

fn regex(p: &str) -> Result<Regex, String> {
    RegexBuilder::new(&format!("(?i){}", vocabulary(p)))
        .backtrack_limit(10_000_000)
        .build()
        .map_err(|e| format!("role regex {p}: {e}"))
}
fn hit(r: &Regex, s: &str) -> Result<bool, String> {
    r.is_match(s).map_err(|e| format!("role regex {}: {e}", r.as_str()))
}
fn has(s: &str, pieces: &[&str]) -> bool {
    pieces.iter().any(|p| s.contains(p))
}

/// Supplemental sheets/Attractions stay in Oracle, but are not deck-card role assignments.
pub fn is_deck_card(c: &Card) -> bool {
    !c.raw.type_line.split_whitespace().any(|t| matches!(t, "Stickers" | "Attraction"))
}

fn creates(s: &str, kind: &str) -> bool {
    s.split("create").skip(1).any(|object| object.split("token").next().unwrap_or("").contains(kind))
}

/// Inspect the returned object and destination together, not a different return in the same sentence.
fn battlefield_object(s: &str) -> Option<&str> {
    let end = s.find("to the battlefield").or_else(|| s.find("onto the battlefield"))?;
    let before = &s[..end];
    if !before.contains("graveyard") {
        return None;
    }
    let start = before.rfind("return ").or_else(|| before.rfind("put ")).unwrap_or(0);
    // A target chosen earlier supplies the object of a later "return/put it".
    // Some returns name their object after the destination ("Return from ... to the battlefield ... creatures").
    let returned = s[start..].split(". ").next().unwrap_or("");
    let object = if before[start..].contains("card") { &before[start..] } else { returned };
    Some(if has(object, &["card", "land"]) { object } else { before })
}

/// Nested parentheses are stripped, including ward and prepare reminder text. Names are replaced longest first,
/// case-sensitively and at word boundaries (an apostrophe is a boundary, as in a self name's possessive).
pub fn normalize(card: &Card, line: &str) -> String {
    // Basic land types supply this intrinsic mana synopsis; it is evidence, unlike keyword reminders.
    if let Some(synopsis) = line.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let face = card.lines().into_iter().find(|(_, text)| *text == line).and_then(|(face, _)| face);
        let typ = face
            .and_then(|i| card.raw.card_faces.as_ref()?.get(i))
            .map_or(card.raw.type_line.as_str(), |face| face.type_line.as_str());
        if synopsis.starts_with("{T}: Add ")
            && typ.contains("Land")
            && ["Plains", "Island", "Swamp", "Mountain", "Forest"].iter().filter(|t| typ.contains(**t)).count() >= 2
        {
            return synopsis.to_string();
        }
    }
    let mut depth = 0usize;
    let mut out = String::new();
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let mut names = card.self_names();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for name in names {
        let mut next = String::new();
        let mut end = 0;
        for (i, _) in out.match_indices(&name) {
            let j = i + name.len();
            let word = |c: char| c.is_alphanumeric() || c == '_';
            if out[..i].chars().next_back().is_some_and(word) || out[j..].chars().next().is_some_and(word) {
                continue;
            }
            // A verb-named spell can begin an imperative sentence with its name's spelling.
            let sentence_start = out[..i].trim_end().ends_with('.') || out[..i].trim().is_empty();
            let imperative = ["target", "all", "each", "up to"].iter().any(|w| out[j..].trim_start().starts_with(w));
            if sentence_start && imperative && !name.contains(' ') {
                continue;
            }
            next.push_str(&out[end..i]);
            next.push('~');
            end = j;
        }
        next.push_str(&out[end..]);
        out = next;
    }
    out.trim().to_string()
}

// Well above the catalog maximum (645 bytes); bound malformed/future input before backtracking.
const MAX_LINE_BYTES: usize = 2048;

/// Why a line is never read by the classifier or shown to the LLM.
enum Skip {
    /// the land back of an MDFC adds no function
    LandBack,
    /// longer than `MAX_LINE_BYTES`
    TooLong,
}
fn skip_unread(card: &Card, face: Option<usize>, original: &str) -> Option<Skip> {
    let typ = face
        .and_then(|i| card.raw.card_faces.as_ref()?.get(i))
        .map_or(card.raw.type_line.as_str(), |f| f.type_line.as_str());
    // MDFC land backs do not add functions; prepare bodies' own abilities do.
    if card.raw.layout == "modal_dfc" && face.is_some_and(|i| i > 0) && typ.contains("Land") {
        return Some(Skip::LandBack);
    }
    (original.len() > MAX_LINE_BYTES).then_some(Skip::TooLong)
}
/// A planeswalker minus ability costing at least the starting loyalty (`s` is the lower-case normalised line). A printed
/// loyalty of 0 is set as the card enters (Dakkon, Shadow Slayer), so it is unknown here, like X and *.
fn is_ultimate(card: &Card, face: Option<usize>, s: &str) -> bool {
    let f = face.and_then(|i| card.raw.card_faces.as_ref()?.get(i));
    let loyalty = f.and_then(|f| f.loyalty.as_deref()).or(card.raw.loyalty.as_deref());
    s.strip_prefix(['−', '-'])
        .and_then(|s| s.split_once(':'))
        .and_then(|(c, _)| c.parse::<u32>().ok())
        .is_some_and(|cost| loyalty.and_then(|l| l.parse::<u32>().ok()).is_some_and(|l| l > 0 && cost >= l))
}
/// Whether line `i` of `Card::lines()` is one the classifier skips (MDFC land backs, planeswalker ultimates, over-long
/// lines); the LLM stage may not cite such a line either. An index out of range counts as skipped.
pub fn skipped(card: &Card, i: usize) -> bool {
    let lines = card.lines();
    let Some(&(face, original)) = lines.get(i) else { return true };
    skip_unread(card, face, original).is_some() || is_ultimate(card, face, &normalize(card, original).to_lowercase())
}
/// The normalised text of line `i`: reminder text stripped, `~` for the card's name; exactly what the rules and the
/// guards read (empty when `i` is out of range).
pub fn line_text(card: &Card, i: usize) -> String {
    card.lines().get(i).map_or_else(String::new, |(_, line)| normalize(card, line))
}
/// The unnumbered header the LLM is shown before the first line of each later face (`(second face: Instant —
/// Adventure)`), by the index of that line: adventure, split, prepare and transform faces would otherwise run together.
pub fn prompt_headers(card: &Card) -> BTreeMap<usize, String> {
    let lines = card.lines();
    let mut out = BTreeMap::new();
    let mut previous: Option<Option<usize>> = None;
    for (i, _) in prompt_lines(card) {
        let face = lines[i].0;
        if previous.is_some_and(|p| p != face) {
            let type_line = face.and_then(|k| card.raw.card_faces.as_ref()?.get(k)).map(|f| f.type_line.as_str());
            out.insert(i, format!("(second face: {})", type_line.unwrap_or("")));
        }
        previous = Some(face);
    }
    out
}
/// The lines the LLM is shown: every non-skipped line with text left after normalising, with its original index.
pub fn prompt_lines(card: &Card) -> Vec<(usize, String)> {
    card.lines()
        .iter()
        .enumerate()
        .filter_map(|(i, &(face, original))| {
            if skip_unread(card, face, original).is_some() {
                return None;
            }
            let text = normalize(card, original);
            (!text.is_empty() && !is_ultimate(card, face, &text.to_lowercase())).then_some((i, text))
        })
        .collect()
}

/// A colon is an activation separator only outside a quoted granted/token ability.
fn activation_cost(s: &str) -> Option<(&str, &str)> {
    let colon = s.find(':')?;
    if s.find('"').is_some_and(|quote| quote < colon) {
        return None;
    }
    Some((&s[..colon], &s[colon + 1..]))
}
fn effect_text(s: &str) -> &str {
    let s = activation_cost(s).map_or(s, |(_, effect)| effect).trim();
    let trigger = s.find("whenever ").or_else(|| s.find("when ")).or_else(|| s.find("at the beginning "));
    if let Some(trigger) = trigger.filter(|i| {
        let prefix = s[..*i].trim();
        (prefix.is_empty() || prefix.ends_with('—')) && !prefix.contains('"')
    }) {
        if let Some(comma) = s[trigger..].find(", ") {
            return &s[trigger + comma + 2..];
        }
    }
    s
}

/// Named INCIDENTAL conventions, only for a rejected role (not an arbitrary unparsed effect).
/// scry-one; cantrip/loot; self-sacrifice-cost; ward/self-keyword; enters-with-counter;
/// one-turn-lifelink; opponent-compensation; alternate-role (land search/mana/zone); cost-only;
/// self-only-buff; non-role artifact token; player/bookkeeping-counter; self-downside.
fn incidental(role: &str, _card: &Card, full: &str, typ: &str, accepted: &BTreeSet<&str>) -> Option<&'static str> {
    let effect = effect_text(full);
    let spell = has(typ, &["Instant", "Sorcery"]);
    let cost = activation_cost(full).map_or("", |(cost, _)| cost);
    let self_cost = has(cost, &["sacrifice ~", "sacrifice this", "exile ~", "exile this", "discard this"]);
    match role {
        "lifegain" if typ.contains("Land") && grammar!(LAND_ONE_LIFE, full) => Some("a land's one life on entering"),
        "recursion" | "reanimate" if returns_only_self(full) => Some("returns only itself"),
        "blink" if self_flip(_card, effect) => Some("a card turning over"),
        "removal" if grammar!(TARGET_SHIELD, full) => Some("damage prevention"),
        "removal" if full.contains("would enter") && full.contains("wasn't cast") => {
            Some("an entry replacement removes no permanent")
        }
        "gy-hate" if grammar!(OWN_DEATH, full) => Some("the card's own exile"),
        "removal" if mass_edict(effect) => Some("two or more sacrificed each (wipe)"),
        "drain" if grammar!(DAMAGE_EQUAL_PLAYER, effect) => Some("one-shot damage to a player"),
        "stax" if grammar!(ONE_UNTAP, full) => Some("one missed untap step"),
        "stax" if grammar!(r"\bspells you cast[^.]*?\bcost [^.]*?\bmore\b", effect) => Some("a tax on your own spells"),
        "draw" | "selection" if grammar!(TOP_TO_HAND, effect) => Some("the top card to hand"),
        "draw" if spell && line_rummages(full, full) => Some("a spell's rummage"),
        "sac-outlet" if sacrifices_only_tokens(cost) => Some("sacrificing only artifact tokens"),
        "protection" if grammar!(OWN_DAMAGE_PREVENTION, effect) => Some("the creature's own damage"),
        "counters" if effect.contains("bounty counter") => Some("a bounty marker"),
        "cheat" if accepted.contains("ramp") && puts_only_self_or_land(effect) => Some("a land put into play is ramp"),
        "finisher" if full.split(", ").any(|keyword| keyword.trim() == "infect") => {
            Some("printed infect below bomb stats")
        }
        "drain"
            if has(
                effect,
                &["combat damage", "damage to any target", "damage to target creature", "damage to you"],
            ) =>
        {
            Some("combat/creature/self damage")
        }
        "drain" if spell && !has(effect, &["each opponent", "each player"]) => Some("single-player one-shot burn"),
        "drain" if !has(effect, &["lose", "damage"]) => Some("life-loss condition"),
        "evasion" | "protection" | "anthem"
            if ["this creature", "~", "it "].iter().any(|subject| effect.starts_with(subject)) =>
        {
            Some("self-only keyword/buff")
        }
        "anthem"
            if effect.split(". ").all(|sentence| {
                grammar!(
                    concat!(
                        r"^(?:(?:up to NUMBER )?target creatures?(?: you control)?|(?:enchanted|equipped) creature|",
                        r"that creature|(?:all|each) creatures?) |^(?:other )?creatures you control (?:have|gain) ",
                        r"haste(?: until end of turn)?\.?$|^(?:you|each opponent|target (?:player|opponent)) "
                    ),
                    sentence,
                )
            }) =>
        {
            Some("single-subject, haste-only, symmetric or non-creature effect")
        }
        "ramp" | "fixing" if typ.contains("Land") && single_mana_ability(full) => Some("land tapping for one mana"),
        "draw" if self_replacing_draw(typ, full) => Some("self-replacing death draw"),
        "draw" if grammar!(r"^search your library for (?:a|up to [a-z]+) basic land cards?", effect) => {
            Some("land search to hand")
        }
        "removal"
            if grammar!(r"target creatures from the battlefield and/or creature cards from graveyards", effect) =>
        {
            Some("exile from the battlefield or a graveyard (read by multi-target)")
        }
        "removal"
            if grammar!(r"\b(?:destroy|exile) any number of (?:other )?target", effect)
                && grammar!(r"\breturn (?:those|that|it|them|each)\b[^.]*\b(?:to|onto) the battlefield", full) =>
        {
            Some("exile and return (not a class 3 removal)")
        }
        "evasion" if grammar!(LANDWALK_GRANT, effect) => {
            Some("landwalk on the card itself or on an opponent's creature")
        }
        "evasion" if grammar!(DOUBLE_STRIKE_GRANT, effect) => {
            Some("double strike on a creature (read by double-strike-grant)")
        }
        "removal" if grammar!(MASS_SACRIFICE, effect) => Some("mass sacrifice (read by the mass-sacrifice rule)"),
        "removal" if grammar!(GY_EXILE, effect) => Some("exile from a graveyard (read by the graveyard-exile rule)"),
        "removal" if grammar!(HAND_EXILE, effect) => Some("exile from hand (read by the hand-exile discard rule)"),
        "removal" | "counters" if grammar!(OWN_MINUS_COUNTERS, effect) && !has(effect, &["+1/+1", "proliferate"]) => {
            Some("-1/-1 counters on your own creature are a cost or drawback")
        }
        "gy-hate"
            if grammar!(r"target creatures from the battlefield and/or creature cards from graveyards", effect) =>
        {
            Some("exile from the battlefield or a graveyard (removal)")
        }
        "removal" if grammar!(r"power(?: plus [0-9x]+)? to that (?:creature|permanent)", effect) => {
            Some("damage to a creature the card did not target (attacker or blocker trigger)")
        }
        "removal" if effect.contains("combat damage") && grammar!(BITE, effect) => {
            Some("bite behind a combat damage condition")
        }
        "removal" if grammar!(r"^(?:when|whenever) this aura enters, tap enchanted creature\.?$", full) => {
            Some("bare tapping")
        }
        "removal"
            if grammar!(
                concat!(
                    r"^if (?:~|this [a-z]+) would be put into (?:a|your|its owner's) graveyard from anywhere, ",
                    r"exile it instead\.?$"
                ),
                full
            ) =>
        {
            Some("self graveyard replacement")
        }
        "recursion"
            if grammar!(
                concat!(
                    r"^when this (?:aura|equipment) is put into a graveyard from the battlefield, return it ",
                    r"to its owner's hand\.?$"
                ),
                full
            ) =>
        {
            Some("self-returning aura")
        }
        "stax" if accepted.contains("ramp") && grammar!(r"cost (?:\{[^}]+\})+ less to cast", effect) => {
            Some("cost reducer")
        }
        "gy-hate" if grammar!(r"^(?:as an additional cost to cast this spell, exile |escape—[^,]*, exile )", full) => {
            Some("graveyard exile as a cost")
        }
        "lifegain" if full.contains("token") && full.contains("lifelink") => Some("token's printed lifelink"),
        "lifegain" if full.contains("token") && full.contains("\"when this") => Some("token death life rider"),
        "recursion" | "reanimate"
            if !has(
                effect,
                &[
                    "from your graveyard",
                    "in your graveyard",
                    "from a graveyard",
                    "from their graveyard",
                    "from the graveyard",
                    "card in",
                    "cards in",
                    "soulshift",
                    "shuffle your graveyard",
                ],
            ) && !has(effect, &["return", "put", "cast", "play"]) =>
        {
            Some("graveyard event without reuse")
        }
        "counters"
            if !activation_cost(full).is_some()
                && !has(full, &["whenever", "at the beginning"])
                && has(effect, &["on this creature", "on ~"])
                && !has(effect, &["on target", "on each", "instead"]) =>
        {
            Some("one-time self counter")
        }
        "removal" | "counter" if full.contains("its owner shuffles it") && !full.contains("target") => Some("self tuck"),
        "removal" | "wipe"
            if has(effect, &["graveyard", "your hand"])
                && accepted.iter().any(|r| ["recursion", "reanimate", "gy-hate"].contains(r))
                && !has(effect, &["sacrifices all creatures", "destroy target", "damage to target"]) =>
        {
            Some("non-battlefield zone")
        }
        "removal"
            if has(effect, &["return", "exile"])
                && effect.contains("battlefield")
                && accepted.iter().any(|r| ["recursion", "reanimate", "blink"].contains(r)) =>
        {
            Some("return/blink zone")
        }
        "recursion"
            if battlefield_object(effect).is_some_and(|object| {
                object.contains("creature")
                    && !object.contains("permanent card")
                    && !has(object, &["artifact", "enchantment"])
            }) =>
        {
            Some("creature battlefield return")
        }
        "reanimate" if !effect.contains("battlefield") || has(effect, &["return this", "return ~"]) => {
            Some("non-reanimation zone/self return")
        }
        "draw" if full.contains("can't draw") || full.contains("skip") && full.contains("draw step") => {
            Some("draw restriction/downside")
        }
        "lifegain" if full.contains("can't gain life") => Some("life restriction"),
        "lifegain" if spell && has(effect, &["damage", "destroy", "exile", "counter", "put", "draw"]) => {
            Some("spell life rider")
        }
        "lifegain" if creates(full, "food") => Some("one-shot Food"),
        "ramp" if creates(full, "treasure") => Some("single Treasure rider"),
        "ramp" if full.contains("this spell costs") || has(full, &["equip abilities", "this ability costs"]) => {
            Some("self/equip-only discount")
        }
        "selection" if full.contains("look at the top card") && !has(effect, &["put", "shuffle"]) => {
            Some("inspection without filtering")
        }
        "fixing" if grammar!(r"^\{t\}: add \{[wubrgc]\}\.$", full) => Some("one-colour tap mana"),
        "ramp"
            if accepted.contains("ramp")
                && typ.contains("Land")
                && grammar!(r"^\{t\}: add \{[wubrg]\}\{[wubrg]\}\.$", full) =>
        {
            Some("a two-colour bounce land is ramp by the bounce-land rule")
        }
        "fixing" if mana_doubler(full) && !grammar!(r"additional one mana of any colou?r", full) => {
            Some("a mana doubler repeats the mana tapped, it does not fix")
        }
        "fixing" if creates(full, "treasure") && !full.contains("add") => Some("Treasure maker is never fixing (C18)"),
        "fixing" if grammar!(r"^add [^.]*mana of the chosen colou?r\.?$", effect) => {
            Some("one chosen colour is ramp, not fixing (C16)")
        }
        "fixing" if accepted.contains("ramp") && grammar!(r"^add (\{[wubrgc]\})(?:\1)*\.$", effect) => {
            Some("accepted ramp with one repeated mana symbol")
        }
        "fixing" if full.contains("search your library") => Some("non-fixing library search"),
        "tutor" if has(full, &["land card", "plains", "island", "swamp", "mountain", "forest"]) => {
            Some("land-only search")
        }
        "ramp" if typ.contains("Land") && grammar!(r"^\{t\}: add \{[wubrgc]\}\.$", full) => Some("one-mana land tap"),
        "ramp" if mana_filter(full) && accepted.contains("fixing") => Some("net-zero mana filter"),
        "draw"
            if (full.contains("search your library") || full.contains("graveyard"))
                && accepted
                    .iter()
                    .any(|r| ["tutor", "recursion", "reanimate", "mill", "graveyard-fill"].contains(r)) =>
        {
            Some("zone/search role")
        }
        "draw"
            if loot(full) && accepted.contains("selection") || (spell || self_cost) && full.contains("draw a card") =>
        {
            Some("loot/cantrip")
        }
        "draw" if impulse_one(effect) && has(effect, &["may play", "may cast"]) => Some("a single exiled card"),
        "draw" if full.contains("would draw") => Some("replacement condition"),
        "draw" if !effect.contains("draw") && full.contains("draw") => Some("trigger condition"),
        "draw" if creates(full, "clue") || full.contains("investigate") => Some("single Clue"),
        "selection" if accepted.contains("draw") || full.contains("draw") && !loot(full) => Some("net draw"),
        "selection" if has(full, &["scry 1", "surveil 1"]) => Some("scry-one"),
        "graveyard-fill" if accepted.contains("mill") => Some("a mill (read by the mill rule)"),
        "mill"
            if activation_cost(full)
                .is_some_and(|(cost, effect)| cost.contains("mill") && !effect.contains("mill")) =>
        {
            Some("milling as a cost")
        }
        "mill" | "graveyard-fill"
            if has(full, &["sacrifice", "dies", "from anywhere", "discard your hand"])
                || full.contains("discard") && !full.starts_with("discard a card:") =>
        {
            Some("cost/zone change")
        }
        "sac-outlet" if self_cost => Some("self-sacrifice cost"),
        "counters" if effect.contains("stun counter") => Some("stun counter is a lock (stax)"),
        "stax" if full.contains("stun counter") => Some("stun counter on itself is a drawback"),
        "counters" if !effect.contains("counter") && !effect.contains("proliferate") => Some("cost-only counter"),
        "counters"
            if has(full, &["enters with", "enters the battlefield with", " with a ", " with an "])
                || !has(effect, &["+1/+1", "-1/-1", "target", "on each", "on another"]) =>
        {
            Some("enters/player/bookkeeping counter")
        }
        "lifegain" if full.contains("lifelink") && spell || self_cost => Some("one-turn/self-sacrifice life"),
        "lifegain" if full.contains("until end of turn") && activation_cost(full).is_none() => Some("one-turn life"),
        "lifegain" if has(full, &["its controller gains", "that player gains"]) => Some("opponent compensation"),
        "tokens" if accepted.contains("tokens") && grammar!(r"\btokens? would be created|\bwould create ", full) => {
            Some("a token replacement effect, which the token-double rule reads")
        }
        "tokens" if has(full, &["its controller creates", "that player creates", "they create", "owner creates"]) => {
            Some("opponent compensation")
        }
        "tokens" if ["food", "blood", "map", "junk", "powerstone"].iter().any(|k| creates(full, k)) => {
            Some("non-role artifact token")
        }
        "removal" | "wipe"
            if has(full, &["sacrifice this", "sacrifice ~", "return this", "return ~"])
                && !has(effect, &["destroy target", "exile target", "all creatures"]) =>
        {
            Some("self cost/downside")
        }
        "anthem" | "evasion" | "protection"
            if full.starts_with("this creature")
                || full.starts_with('~')
                || full.starts_with("target creature gets +") =>
        {
            Some("self/single pump")
        }
        "anthem"
            if has(full, &["indestructible", "hexproof", "ward", "lifelink"])
                && !has(full, &["get +", "gets +", "flying", "trample"]) =>
        {
            Some("protection/life-only team")
        }
        _ => None,
    }
}

/// An activation, a repeating trigger or a step trigger.
fn repeatable(full: &str) -> bool {
    activation_cost(full).is_some() || has(full, &["whenever", "at the beginning", "each upkeep", "each end step"])
}

/// The `mill` rule's conditions: milling as an activation cost is not the effect; "its controller mills" behind a
/// destroy, exile or counter is a rider; and one card milled once beside another effect is incidental.
fn mills(r: &Rule, s: &str, full: &str) -> bool {
    let body = activation_cost(full).map_or(s, |(_, effect)| effect);
    if !grammar!(r.pattern, body) {
        return false;
    }
    if grammar!(r"\b(?:destroy|exile|counter) target\b", full)
        && grammar!(r"\bits controller mills\b", full)
        && full.matches("mills").count() == 1
    {
        return false;
    }
    // A single card with "for each" is many; a single card that is the whole effect is no rider.
    repeatable(full)
        || grammar!(
            concat!(
                r#"^(?:[a-z ]+ (?:have|has) ")?(?:\{[^}]*\}(?:, [^:"]*)?: )?"#,
                r#"(?:(?:target|each) (?:player|opponent) |you (?:may )?)?mills? a card\."?$"#
            ),
            effect_text(body),
        )
        || grammar!(r"\bfor each\b[^.]*?\bmills? (?:a|one) card", full)
        || grammar!(
            r"\bmills? (?:two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|twenty|x|[0-9]+|half|that many|cards|twice|the top|that much)\b",
            full
        )
}

/// Every object put into play is the card itself, or names only lands (lands are `ramp`, not `cheat`).
fn puts_only_self_or_land(s: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex(r"\bputs? ((?:[^ .]+ ){0,9}?)cards?\b").expect("fixed grammar"));
    re.captures_iter(s).flatten().all(|caps| {
        let object = caps.get(1).map_or("", |m| m.as_str());
        object.starts_with("this ") || land_only(object)
    })
}
fn searches_land_only(s: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex(r"\blibrary\b[^.]*? for ([^.]*?)\bcards?\b").expect("fixed grammar"));
    re.captures(s).ok().flatten().and_then(|caps| caps.get(1)).is_some_and(|object| land_only(object.as_str()))
}
fn land_only(object: &str) -> bool {
    grammar!(r"\b(?:land|plains|island|swamp|mountain|forest|gate|desert|cave)s?\b", object)
        && !grammar!(r"\b(?:creature|artifact|enchantment|planeswalker|permanent|nonland)s?\b", object)
}

/// A stun counter put on something that is not the card itself (a target, or "each of those creatures") locks it down:
/// `stax`. A stun counter on the card itself ("enters tapped with six stun counters on it", "put a stun counter on it"
/// after an attack, a cost) is a drawback and gets neither `stax` nor `counters` (JD, 2026-12-19).
fn stun_lock(s: &str) -> bool {
    grammar!(r"\b(?:put|distribute) (?:twice |three times )?(?:a|an|one|two|three|x|that many|[a-z]+) stun counters? (?:on|among)\b", s)
        && grammar!(
            concat!(
                r"\btarget\b|\beach of (?:those|them)\b|\bthose creatures\b|\bthat creature\b|",
                r"\bcreatures? (?:your opponents|an opponent|opponents) control|\bcreatures? you don.t control\b"
            ),
            s,
        )
        && !grammar!(r"stun counters? on (?:up to one )?(?:another )?target [^.,]*\byou control\b", s)
}

/// C12: tokens that its controller, that player or the card's owner creates compensate the other side of an exile or
/// destroy; they are not the card's own token making. "Target player", "each player" and "you" stay. The owner form
/// needs an exile or destroy on the line (Yes Man's own owner is you) and no graveyard (the owner of a card in a
/// graveyard can be you: Pharika).
fn compensation_creator(s: &str) -> bool {
    (has(s, &["its controller creates", "that player creates", "opponent creates", "they create"])
        || s.contains("owner creates") && !s.contains("graveyard") && has(s, &["exile", "destroy"])
        || grammar!(r"(?:target|that) creature.s controller[^.]*creates?", s))
        && !has(s, &["you create", "each player creates", "another target player creates"])
}

/// C14: a mass effect names what it sweeps ("destroy all creatures", "damage to each creature", "return all creatures to
/// their owners' hands"); a library, graveyard or hand elsewhere in the sentence is a cost, a condition or a rider
/// ("if you cast it from your hand", "then search their library", "where X is the cards in your graveyard"), not the
/// swept object. True when some swept object, read up to the next ", then", ", where" or period, sits on the
/// battlefield and is not only your own. Cards, zones and your own creatures coming back to hand are not swept.
fn sweeps_battlefield(s: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex(concat!(
            r"\b(destroy|exile|return|sacrifices?) (?:all|each)\b([^.]*?)(?:, then |, where |\.|$)|",
            r"\bdamage (?:[^.,]*? )?to (?:each|all)\b([^.]*?)(?:, then |, where |\.|$)|",
            r"\b(?:all|each)\b([^.,]*?)\bgets? -"
        ))
        .expect("fixed grammar")
    });
    re.captures_iter(s).flatten().any(|caps| {
        let verb = caps.get(1).map_or("", |m| m.as_str());
        let clause = [2, 3, 4].iter().find_map(|&i| caps.get(i)).map_or("", |m| m.as_str());
        if verb == "return" {
            return grammar!(
                r"^ (?:[a-z-]+ ){0,2}?(?:creatures?|permanents?|artifacts?|enchantments?|lands?|planeswalkers?|tokens?)\b[^.]* to (?:their|its) owners?.{1,2} hands?$",
                clause
            ) && !has(clause, &["graveyard", "library", "exile", "card", "you control"]);
        }
        !has(clause, &["library", "graveyard", "hand", "card", "you control"])
    })
}

/// A line that doubles (or repeats) the mana a permanent is tapped for: "its controller adds an additional {G}",
/// "adds one mana of any type that land produced", "produces twice as much". It is ramp, not fixing.
fn mana_doubler(s: &str) -> bool {
    grammar!(
        concat!(
            r"for (?:mana\b|\{[wubrgc]\})[^.]*?\badds? (?:(?:an|one) additional|one mana of any type that)|",
            r"produces (?:twice|three times) as much|causes you to add one or more mana"
        ),
        s,
    )
}

/// A mana doubler's `produced_mana` lists whatever it repeats; that is no sign of a missed fixing role.
fn has_mana_doubler(card: &Card) -> bool {
    card.lines().iter().any(|(_, line)| mana_doubler(&normalize(card, line).to_lowercase()))
}

/// The colours of a land's separate plain `{T}: Add {X}.` abilities over all its faces (a Pathway's back face is not
/// read line by line); 0 when the front face is not a Land.
fn land_front_colours(card: &Card) -> usize {
    let front =
        card.raw.card_faces.as_ref().and_then(|f| f.first()).map_or(card.raw.type_line.as_str(), |f| &f.type_line);
    if !front.contains("Land") {
        return 0;
    }
    let mut colours = BTreeSet::new();
    for (_, line) in card.lines() {
        let t = normalize(card, line).to_lowercase();
        let mut rest = t.strip_prefix("{t}: add {").unwrap_or("").chars();
        if let Some(c) = rest.next().filter(|c| "wubrg".contains(*c)).filter(|_| rest.as_str().starts_with("}.")) {
            colours.insert(c);
        }
    }
    colours.len()
}

/// C17: exiling any number of cards from your hand to get that many back (Scroll Rack's shape) filters the hand.
fn hand_swap(s: &str) -> bool {
    grammar!(r"exile any number of cards from your hand[^.]*[.,] (?:then )?(?:draw|put) that many", s)
}

/// C18: a Treasure maker's any-colour `produced_mana` comes from its tokens; when no line of the card itself adds
/// mana, that is no sign of a missed fixing role.
fn treasure_mana_only(card: &Card) -> bool {
    let texts: Vec<String> = card.lines().iter().map(|(_, line)| normalize(card, line).to_lowercase()).collect();
    texts.iter().any(|t| creates(t, "treasure")) && !texts.iter().any(|t| grammar!(r"\badd\b", t))
}

/// C16: a card whose only mana is "one mana of the chosen color" produces one colour at a time, whatever
/// `produced_mana` lists; that is no sign of a missed fixing role.
fn chosen_colour_only(card: &Card) -> bool {
    let text = card.text.to_lowercase();
    text.contains("chosen color") && !grammar!(r"\badd \{[wubrg]\}", &text)
}

/// Equal draws/discards are filtering, including third-person and conditional two-sentence loot.
fn loot(s: &str) -> bool {
    let s = s.replace("draws ", "draw ").replace("discards ", "discard ");
    if grammar!(r"draws? (?:a card for each|NUMBER cards? (?:for each|equal to))", &s) {
        return false;
    }
    if hand_swap(&s) {
        return true;
    }
    if grammar!(r"(?:discard|shuffle)[^.]*cards?[^.]*draw that many", &s)
        || grammar!(
            r"\bdiscard (?:up to [a-z]+|[a-z0-9]+) cards?\. (?:if you do, )?draw that many\b(?! cards? plus)",
            &s
        )
    {
        return true;
    }
    // Drawing N and discarding more than N nets nothing either (Attunement).
    static MORE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let more = MORE.get_or_init(|| {
        regex(r"\bdraws? (NUMBER) cards?,? (?:then |and )?discards? (NUMBER) cards?").expect("fixed grammar")
    });
    if let Ok(Some(c)) = more.captures(&s) {
        let of = |i| c.get(i).and_then(|m| number(m.as_str()));
        if of(1).zip(of(2)).is_some_and(|(drawn, discarded)| discarded >= drawn) {
            return true;
        }
    }
    if s.contains("discards any number") || s.contains("discard any number of cards, then draw that many") {
        return true;
    }
    static PAIR: std::sync::OnceLock<(Regex, Regex)> = std::sync::OnceLock::new();
    let (draw, discard) = PAIR
        .get_or_init(|| (regex(r"\bdraws? (NUMBER) cards?").unwrap(), regex(r"\bdiscards? (NUMBER) cards?").unwrap()));
    let amount = |re: &Regex| {
        re.captures(&s).ok().flatten().and_then(|captures| {
            captures.get(1).map(|m| match m.as_str() {
                "a" | "an" | "one" | "1" => "one".to_string(),
                other => other.to_string(),
            })
        })
    };
    amount(draw).zip(amount(discard)).is_some_and(|(draw, discard)| draw == discard)
}

const SELF_DEATH_DRAW: &str = concat!(
    r"(?:when|if) (?:enchanted creature|equipped creature|this [a-z]+|~) ",
    r"(?:dies|is put into a graveyard from the battlefield)[^.]*draw (?:a|one) card",
    r"\b(?![^.]*(?:for each|equal to|that many))",
);
// C19: a creature or other permanent that draws one FIXED card when it enters or dies replaces itself like a
// cantrip. A variable count ("a card for each ..."), two or more cards and a repeatable trigger are not matched.
const FIXED_ETB_DRAW: &str = concat!(
    r"^(?:when|if) (?:this [a-z]+|~) (?:enters|dies)(?: or (?:enters|dies))?, (?:if [^,.]*, )?",
    r"(?:you )?(?:may )?draw (?:a|one) card\b(?![^.]*(?:for each|equal to|that many))",
);
// C15: an aura or equipment that draws one card once, when it enters, is a cantrip like a spell's.
const ATTACHMENT_CANTRIP: &str = concat!(
    r"^(?:when|if) (?:this (?:aura|equipment)|~) enters, draw (?:a|one) card",
    r"(?: at the beginning of the next turn.s upkeep)?\.?$",
);
/// C10, C15 and C19: a permanent drawing one fixed card when it or its host dies, when it enters, or an
/// aura/equipment cantrip on entering, replaces itself and is not `draw`.
fn self_replacing_draw(typ: &str, full: &str) -> bool {
    let attachment = has(typ, &["Aura", "Equipment"]);
    let spell = has(typ, &["Instant", "Sorcery"]);
    (attachment || !spell) && grammar!(SELF_DEATH_DRAW, full)
        || attachment && grammar!(ATTACHMENT_CANTRIP, full)
        || !spell && grammar!(FIXED_ETB_DRAW, full)
}

/// A land ability that adds exactly one mana, whatever the options: a filter or painland tap, not net ramp.
fn single_mana_ability(s: &str) -> bool {
    activation_cost(s).is_some_and(|(_, effect)| {
        grammar!(
            concat!(
                r"^add (?:one mana of (?:any (?:one )?color|the chosen color|any type)|\{[wubrgc]\}",
                r"(?:(?:, | or |, or )",
                r"\{[wubrgc]\})*(?: or one mana of the chosen color)?)\.(?: this land (?:deals [0-9]+ damage to you|",
                r"doesn't untap during your next untap step)\.)?$"
            ),
            effect.trim(),
        )
    })
}

fn pure_keyword_line(s: &str) -> bool {
    s.split(", ").all(|keyword| {
        grammar!(
            concat!(
                r"^(?:flying|first strike|double strike|deathtouch|defender|flash|haste|hexproof|indest",
                r"ructible|lifelink|menace|reach|shroud|trample|vigilance|fear|shadow|infect|wither|hor",
                r"semanship|(?:plains|island|swamp|mountain|forest)walk|(?:ward|equip|crew|saddle|kicke",
                r"r|multikicker|flashback|cycling|echo|morph|megamorph|disguise|foretell|plot|escape|ev",
                r"oke|buyback|bestow|disturb|mutate|fortify|suspend|madness|aftermath|embalm|eternalize",
                r"|unearth|reinforce|transmute|level up) (?:\{[^}]+\}|[0-9]+|—pay [0-9]+ life)+|enchant",
                r" [a-z ]+|protection from [a-z ]+|(?:renown|modular|graft|fading|vanishing|toxic) [0-9",
                r"]+|convoke|delve|rebound|soulbond|daybound|nightbound|sunburst|[a-z]*cycling (?:\{[^}]+\})+|",
                r"cumulative upkeep (?:\{[^}]+\})+|affinity for [a-z ]+|suspend [0-9]+—(?:\{[^}]+\})+)\.?$",
            ),
            keyword,
        )
    })
}

/// A line made only of keywords, one-mana taps or static boilerplate that carries no deck-building function.
/// Each sentence must match a positive pattern; a missing word never excuses it.
fn plain_line(s: &str, typ: &str) -> bool {
    let spell = has(typ, &["Instant", "Sorcery"]);
    s.split(". ").all(|sentence| {
        let sentence = sentence.trim_end_matches('.');
        pure_keyword_line(sentence)
            || grammar!(r"^\{t\}: add \{[wubrgc]\}$", sentence)
            || grammar!(
                concat!(
                    r"^(?:(?:enchanted|equipped) creature gets [+-][0-9x]+/(?:\+[0-9x]+|-0)|",
                    r"(?:this|~) (?:creature |land |artifact )?enters tapped|",
                    r"as (?:this [a-z]+|~) enters, choose a colou?r|partner|companion — .*|",
                    r"(?:scry|surveil) 1|(?:this creature|~|this spell) (?:can't (?:block|be countered|be blocked",
                    r"(?: by [^.]*)?|attack(?: unless [^.]*)?)|attacks each (?:combat|turn) if able|can block ",
                    r"(?:only [^.]*|an additional creature each combat))|(?:\{[^}]+\}(?:, )?)+: (?:this creature",
                    r"|~) (?:gains [a-z ]+ until end of turn|can't be blocked this turn))$",
                ),
                sentence,
            )
            || spell && sentence == "draw a card"
            // C19: a permanent's fixed one-card enter or death draw is a cantrip, no deck-building function
            || !spell && grammar!(FIXED_ETB_DRAW, sentence)
    })
}

/// Mana amounts are additive symbols or explicit quantities, never inferred from missing words.
fn mana_amount(s: &str) -> Option<u32> {
    if grammar!(r"^(?:\{[0-9wubrgc]+\})+$", s.trim()) {
        return s
            .trim()
            .split('{')
            .skip(1)
            .try_fold(0u32, |n, part| n.checked_add(part.trim_end_matches('}').parse::<u32>().unwrap_or(1)));
    }
    if !grammar!(
        concat!(
            r"^(?:one|two|three|[0-9]+) mana(?: of (?:any (?:one )?color|any type|the chosen color)",
            r"| in any combination of colors)?$"
        ),
        s,
    ) {
        return None;
    }
    let amount = s.split_whitespace().next()?;
    match amount {
        "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        _ => amount.parse().ok(),
    }
}
fn mana_filter(s: &str) -> bool {
    let Some((cost, effect)) = activation_cost(s) else { return false };
    let mana_cost = cost.split(',').next().unwrap_or("").trim();
    let Some(added) = effect.trim().strip_prefix("add ") else { return false };
    let added = added.trim_end_matches('.').split(". ").next().unwrap_or("");
    mana_amount(mana_cost).zip(mana_amount(added)).is_some_and(|(cost, added)| cost > 0 && cost == added)
}
fn draws_for_you(s: &str) -> bool {
    // Gix: the controller of the creature pays life, then draws; the only card with that sentence pair.
    if grammar!(r"\bits controller may pay [0-9x]+ life\. if they do, they draw (?:a|one|[0-9x]+) cards?\b", s) {
        return true;
    }
    // A third-person subject persists through coordinated verbs ("that player exiles ..., then draws").
    s.split(". ").any(|sentence| {
        if !grammar!(r"\bdraws? (?:NUMBER|an additional|cards|that)\b", sentence) {
            return false;
        }
        if grammar!(r"you (?:may )?draw\b|(?:each player|target player)(?! other than you) (?:may )?draws?\b", sentence)
            || grammar!(r"(?:each player|target player)(?! other than you)[^.]*\bdraws?\b", sentence)
        {
            return true;
        }
        // "If target opponent has more cards in hand than you, draw cards equal to the difference."
        grammar!(r"(?:^|, )(?:you (?:may )?)?draw cards equal to the difference\b", sentence)
            // A mode or chapter after a dash counts when it draws more than one card.
            || grammar!(r"— (?:you (?:may )?)?draw (?:two|three|four|five|six|seven|x|[2-9]|cards|a card for each)\b", sentence)
                && !grammar!(r"SUBJECT[^.]*\bdraws?\b", sentence)
            || grammar!(r"(?:^|[,;:] |then |and )(?:• )?(?:you (?:may )?)?draw\b", sentence)
                && !grammar!(r"SUBJECT[^.]*\bdraws?\b", sentence)
    })
}
fn keyword_grant(s: &str) -> bool {
    grammar!(
        concat!(
            r"(?:gains?|has|have) (?:(?!\b(?:for each|with)\b).)*?(?:flying|menace|fear|shadow|hors",
            r"emanship|double strike|intimidate|hexproof|shroud|indestructible|protection from|ward",
            r")",
        ),
        s,
    ) || s.contains("can't be blocked")
}

/// Words a rule's pattern cannot match without (any one of them, lower case). A line with none of them skips the regex:
/// the 2026-12-22 rules would otherwise more than double the time per line. Only speed depends on this table, so a word
/// belongs here only if every alternative of the pattern contains one.
pub const RULE_WORDS: &[(&[&str], &[&str])] = &[
    (&["gain-control", "control-aura", "exchange-control"], &["control"]),
    (
        &[
            "theft-library",
            "cheat-library",
            "cheat-hand",
            "cheat-search",
            "cheat-until",
            "cheat-top",
            "cheat-chosen",
            "cheat-stored",
            "cheat-ramp",
        ],
        &["onto the battlefield"],
    ),
    (&["discover"], &["discover"]),
    (&["explore"], &["explores"]),
    (&["turn-cast-lock", "turn-attack-lock"], &["this turn", "until end of turn"]),
    (&["mill", "mill-double"], &["mill"]),
    (&["mill-dredge"], &["dredge"]),
    (&["mill-rad"], &["rad counter"]),
    (&["mill-reveal", "fill-search", "fill-look"], &["graveyard"]),
    (&["fill-outlet"], &["discard"]),
    (&["fill-manifest"], &["manifest dread"]),
    (&["wheel-discard", "wheel-shuffle", "wheel-exile", "wheel-draw-discard", "wheel-draw-shuffle"], &["hand"]),
    (
        &[
            "untap-target",
            "untap-all",
            "untap-count",
            "untap-attached",
            "untap-pronoun",
            "untap-team",
            "untap-trigger",
            "untap-mode",
        ],
        &["untap"],
    ),
    (&["goad"], &["goad"]),
    (&["force-group", "force-all", "force-one", "force-given", "force-away"], &["attack"]),
    (&["pump-shrink", "chosen-shrink", "mass-pump-shrink"], &["/-"]),
    (&["minus-shrink", "minus-put"], &["-1/-1 counter", "blight"]),
    (&["mass-minus-counters"], &["-1/-1 counter"]),
    (&["extort-drain", "extort-lifegain"], &["extort"]),
    (&["drain-damage-equal", "bite-x"], &["damage"]),
    (&["airbend"], &["airbend"]),
    (&["edict-mass", "edict-clause"], &["sacrifice"]),
    (&["top-card-netted"], &["top card of"]),
    (&["target-shield"], &["would deal"]),
    (&["step-skip"], &["step"]),
    (&["aura-lock"], &["enchanted"]),
    (&["granted-to-hand", "granted-return"], &["dies"]),
    (&["graveyard-chosen"], &["graveyard", "return"]),
    (&["prevention-shield"], &["prevent"]),
    (&["tapped-entry"], &["tapped"]),
    (&["attack-cap"], &["can attack"]),
    (&["untap-lock"], &["untap"]),
    (&["ability-lock"], &["activated abilities"]),
    (&["sorcery-speed"], &["sorcery", "own turns"]),
    (&["extra-turn-skip"], &["extra turn"]),
    (
        &["graveyard-cast", "graveyard-exile-cast", "graveyard-shuffle", "chosen-reanimate", "return-all-cards"],
        &["graveyard"],
    ),
    (&["dies-to-hand", "dies-return"], &["return", "put"]),
    (&["cant-block-yours"], &["block"]),
    (&["every-land-type"], &["land type"]),
    (&["spend-any"], &["mana of any"]),
    (&["top-land"], &["top card"]),
    (&["firebending"], &["firebending"]),
    (&["endure"], &["endure"]),
    (&["counter-entry", "counter-subset-grant"], &["counter"]),
    (&["spell-rummage"], &["discard"]),
    // Older rules whose patterns cost the most on lines they cannot match.
    (
        &["create-token"],
        &["create", "investigate", "amass", "populate", "incubate", "mobilize", "afterlife", "recruit", "fabricate"],
    ),
    (&["gain-life"], &["life", "food"]),
    (&["double-strike-grant"], &["double strike"]),
    (&["landwalk-grant"], &["walk"]),
    (&["graveyard-exile"], &["graveyard"]),
    (&["graveyard-reuse"], &["graveyard", "soulshift"]),
    (&["copy"], &["cop", "casualty", "conspire", "replicate", "storm", "populate"]),
    (
        &["counters"],
        &[
            "counter",
            "proliferate",
            "backup",
            "bolster",
            "support",
            "adapt",
            "awaken",
            "connive",
            "dethrone",
            "mentor",
            "evolve",
            "training",
            "amass",
            "map token",
        ],
    ),
    (&["death-exile"], &["would die", "would be put", "as it resolves", "is put into"]),
    (&["entry-lock"], &["would enter"]),
    (&["freeze-lock"], &["untap"]),
];

pub struct Classifier {
    rules: Vec<(Regex, Regex)>,
    /// the `RULE_WORDS` of each rule; empty = always try the pattern
    words: Vec<&'static [&'static str]>,
    ignore: Vec<Regex>,
    certain: Vec<(&'static str, Regex)>,
    /// the compiled text of each `RULE_SUBS` entry
    rule_subs: Vec<Option<Regex>>,
}
impl Classifier {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            rules: RULES.iter().map(|r| Ok((regex(r.pattern)?, regex(r.negative)?))).collect::<Result<_, String>>()?,
            words: RULES
                .iter()
                .map(|r| RULE_WORDS.iter().find(|(ids, _)| ids.contains(&r.id)).map_or(&[][..], |(_, words)| *words))
                .collect(),
            ignore: IGNORE.iter().map(|p| regex(p)).collect::<Result<_, _>>()?,
            certain: CERTAIN.iter().map(|(role, p)| Ok((*role, regex(p)?))).collect::<Result<_, String>>()?,
            rule_subs: RULE_SUBS.iter().map(|(_, p, _)| p.map(regex).transpose()).collect::<Result<_, _>>()?,
        })
    }

    pub fn classify(&self, card: &Card) -> Result<Assignment, String> {
        let lines = card.lines();
        let mut found: BTreeMap<&str, (usize, Evidence)> = BTreeMap::new();
        let mut sub_tags: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let mut route = BTreeSet::new();
        let mut substantive = false;
        let mut modal_repeat = false;
        let mut modal_face = None;
        // Each face's text, for the roles that depend on the other lines of the face (ruling 11).
        let mut face_texts: BTreeMap<Option<usize>, String> = BTreeMap::new();
        let mut lowered = Vec::with_capacity(lines.len());
        for &(face, original) in &lines {
            let s = normalize(card, original).to_lowercase();
            let text = face_texts.entry(face).or_default();
            text.push_str(&s);
            text.push('\n');
            lowered.push(s);
        }
        for ((line, &(face, original)), s) in lines.iter().enumerate().zip(lowered) {
            let f = face.and_then(|i| card.raw.card_faces.as_ref()?.get(i));
            let typ = f.map_or(card.raw.type_line.as_str(), |f| &f.type_line);
            let land = typ.contains("Land");
            match skip_unread(card, face, original) {
                Some(Skip::TooLong) => {
                    route.insert(RouteReason::RegexError);
                    continue;
                }
                Some(Skip::LandBack) => continue,
                None => {}
            }
            if !s.starts_with('•') {
                modal_repeat =
                    has(&s, &["at the beginning", "whenever", ":"]) && has(&s, &["choose one", "choose up to"]);
                modal_face = face;
            }
            let contextual = if s.starts_with('•') && modal_repeat && face == modal_face {
                format!("whenever a mode is chosen, {s}")
            } else {
                s.clone()
            };
            if is_ultimate(card, face, &s) {
                continue;
            }
            substantive |= !s.is_empty() && !plain_line(&s, typ);
            // Basic land types confer mana abilities even when their only Oracle line is parenthesized reminder text.
            let basic_colors =
                ["Plains", "Island", "Swamp", "Mountain", "Forest"].iter().filter(|t| typ.contains(**t)).count();
            let intrinsic_fixing = land && basic_colors >= 2 && original.starts_with("({T}: Add ");
            let mut accepted = BTreeSet::new();
            let mut matched_any = intrinsic_fixing;
            let mut rejected_roles = BTreeSet::new();
            let mut regex_error = false;
            let mut safe_hit = |pattern: &Regex, text: &str| match hit(pattern, text) {
                Ok(yes) => yes,
                Err(_) => {
                    regex_error = true;
                    false
                }
            };
            for (n, r) in RULES.iter().enumerate() {
                let (positive, negative) = &self.rules[n];
                if !self.words[n].is_empty() && !has(&s, self.words[n]) {
                    continue;
                }
                let matched = (r.id == "fixing" && intrinsic_fixing) || safe_hit(positive, &s);
                if !matched || !applies(r, &s, typ, &face_texts[&face]) {
                    continue;
                }
                matched_any = true;
                // Effects are judged independently of costs, trigger subjects and unrelated sentences.
                // Linked-zone abilities still need the rest of the line to resolve "it/that card".
                let per_sentence = ["removal", "wipe", "counters", "anthem", "protection"].contains(&r.role)
                    && r.id != "chosen-shrink"
                    && r.id != "edict-clause";
                // These roles are judged on the whole line: their cost or trigger is part of the effect.
                let whole_line =
                    ["sac-outlet", "mill", "graveyard-fill", "wheel", "recursion", "reanimate", "lifegain", "stax"]
                        .contains(&r.role)
                        || r.id == "untap-trigger"
                        || r.id == "top-land"
                        || r.id == "top-card-netted"
                        || r.id == "edict-mass"
                        || r.id == "edict-clause"
                        || r.id == "death-exile"
                        || r.id.starts_with("wheel-draw");
                let effect = if whole_line { contextual.as_str() } else { effect_text(&contextual) };
                let candidates: Vec<&str> = if per_sentence
                    && !(r.role == "removal"
                        && effect.contains("tap ")
                        && (effect.contains("doesn't untap") || grammar!(LASTING_FREEZE, effect)))
                {
                    effect.split(". ").collect()
                } else {
                    vec![effect]
                };
                let mut judge = |part: &str| {
                    let part = if whole_line { part } else { effect_text(part) };
                    ((r.id == "fixing" && intrinsic_fixing)
                        || r.role == "selection" && loot(&contextual)
                        || safe_hit(positive, part))
                        && (r.negative.is_empty() || !safe_hit(negative, part))
                        && accept(r, card, part, typ, intrinsic_fixing, &contextual, &face_texts[&face])
                };
                if !candidates.iter().any(|part| judge(part)) {
                    rejected_roles.insert(r.role);
                    continue;
                }
                for ((id, _, sub), text) in RULE_SUBS.iter().zip(&self.rule_subs) {
                    let earns = |part: &&str| {
                        text.as_ref().is_none_or(|t| t.is_match(part).unwrap_or(false))
                            && !(*sub == "shrink" && grammar!(SELF_SHRINK, &s))
                    };
                    if *id == r.id && candidates.iter().filter(|p| earns(p)).any(|part| judge(part)) {
                        sub_tags.entry(r.role).or_default().insert(sub);
                    }
                }
                accepted.insert(r.role);
                let priority = prominence(r.role, &s, line, typ);
                let mut certain = false;
                for (role, template) in &self.certain {
                    if *role == r.role {
                        certain |= safe_hit(template, &s);
                    }
                }
                let e = Evidence { source: Source::Rule, certain, rule: r.id.into(), face, line: Some(line) };
                match found.get_mut(r.role) {
                    Some((p, old)) => {
                        if e.certain && !old.certain || e.certain == old.certain && priority < *p {
                            *p = priority;
                            *old = e;
                        }
                    }
                    None => {
                        found.insert(r.role, (priority, e));
                    }
                }
            }
            let ignored = s.split(". ").all(|sentence| self.ignore.iter().any(|p| safe_hit(p, sentence)));
            if regex_error {
                route.insert(RouteReason::RegexError);
            }
            if rejected_roles.iter().any(|role| incidental(role, card, &contextual, typ, &accepted).is_none()) {
                route.insert(RouteReason::RejectedHit);
            }
            if !ignored && !matched_any {
                route.insert(RouteReason::UnknownLine);
            }
            if accepted.len() > 1
                && !accepted.iter().all(|r| ["ramp", "fixing", "sac-outlet"].contains(r))
                && accepted != BTreeSet::from(["tokens", "draw"])
                && !(accepted == BTreeSet::from(["tokens", "ramp"]) && creates(&s, "treasure"))
            {
                route.insert(RouteReason::SameLine);
            }
        }
        let mut ranked: Vec<_> = found.into_iter().collect();
        ranked.sort_by_key(|(role, (p, _))| (*p, IDS.iter().position(|r| r == role).unwrap()));
        if ranked.len() > 4 {
            route.insert(RouteReason::Overflow);
        }
        // "Creature or planeswalker card" is both graveyard roles; at the cap the creature's outranks the other.
        if ranked.len() > 4 {
            let at = |role| ranked.iter().position(|(r, _)| *r == role);
            if let (Some(to_hand), Some(to_play)) = (at("recursion"), at("reanimate")) {
                let line = |i: usize| (ranked[i].1.1.face, ranked[i].1.1.line);
                // Only when the cap would otherwise drop the creature's (Nicol Bolas); else the order stands.
                if to_play >= 4 && to_hand < to_play && line(to_hand) == line(to_play) {
                    ranked.swap(to_hand, to_play);
                }
            }
        }
        // Ruling 22: at the cap a passive exile line gives way to the active roles, not to a rider or printed lifelink.
        if ranked.len() > 4 {
            if let Some(at) = ranked.iter().position(|(_, (_, e))| e.rule == "death-exile") {
                let passive = ranked.remove(at);
                let end = ranked.iter().position(|(_, (p, _))| *p >= usize::MAX - 1).unwrap_or(ranked.len());
                ranked.insert(end, passive);
            }
        }
        if ranked.len() > 4 && ranked.iter().any(|(r, _)| *r == "copy") {
            let copy_line = ranked.iter().find(|(r, _)| *r == "copy").unwrap().1.1.line;
            ranked.retain(|(r, (_, e))| *r != "tokens" || e.line != copy_line);
        }
        ranked.truncate(4);
        let roles: Vec<String> = ranked.iter().map(|(r, _)| r.to_string()).collect();
        if roles.is_empty() && substantive
            || !roles.iter().any(|r| r == "fixing")
                && card.raw.produced_mana.as_ref().is_some_and(|mana| {
                    mana.iter().filter(|m| ["W", "U", "B", "R", "G"].contains(&m.as_str())).count() >= 2
                })
                && !treasure_mana_only(card)
                && !chosen_colour_only(card)
                && !has_mana_doubler(card)
        {
            route.insert(RouteReason::NoRole);
        }
        let ambiguous = ranked.iter().any(|(r, (_, e))| {
            let s = normalize(card, lines[e.line.unwrap()].1).to_lowercase();
            ROLE_POLICY.iter().any(|(role, _, always)| role == r && *always)
                || *r == "removal" && has(&s, &[",", ". ", " and ", " then ", " if "])
        });
        if ambiguous || !roles.is_empty() && roles.iter().all(|r| role_src(r) != "rules") {
            route.insert(RouteReason::RiskyRole);
        }
        let needs_llm = !route.is_empty();
        let sub_tags = sub_tags
            .into_iter()
            .filter(|(role, _)| roles.iter().any(|r| r == role))
            .map(|(role, subs)| (role.to_string(), subs.into_iter().map(String::from).collect()))
            .collect();
        Ok(Assignment {
            primary: roles.first().cloned().unwrap_or_default(),
            roles,
            evidence: ranked.into_iter().map(|(r, (_, e))| (r.into(), e)).collect(),
            needs_llm,
            route: route.into_iter().collect(),
            llm_failed: false,
            sub_tags,
        })
    }
}

/// Certainty requires a complete direct effect template. Conditional, triggered and modal variants remain hints.
const CERTAIN: &[(&str, &str)] = &[
    ("counter", r"^counter target (?:spell|(?:[a-z]+[, ]*(?:or )?)+spell)\.(?: |$)"),
    (
        "tutor",
        concat!(
            r"^search your library for a (?:card|(?:nonland |creature |artifact |enchantment |instant |",
            r"sorcery )+card), (?:reveal it, )?put (?:it|that card) into your hand, then shuffle\.$"
        ),
    ),
    ("ramp", r"^\{t\}: add \{[wubrg]\}\.$"),
    ("draw", r"^(?:you )?draw (?:two|three|four) cards\.$"),
    ("lifegain", r"^lifelink$"),
];

/// The ranks of one Oracle line are `100 + line * LINE_RANK + rank in the line`: more than any rank a line holds.
const LINE_RANK: usize = IDS.len() + 8;
fn prominence(role: &str, s: &str, line: usize, typ: &str) -> usize {
    let position = |role: &str| IDS.iter().position(|r| *r == role).unwrap_or(IDS.len());
    // Functional costs precede their payoff; printed lifelink is always last. Remaining ties follow Oracle order.
    match role {
        "finisher" => 0,
        "ramp" if s.contains("sacrifice") && s.contains("add") => 10,
        "sac-outlet" => 20,
        "tutor" => 30,
        "wheel" => 100 + line * LINE_RANK + position("fixing"),
        // A shield for a turn that rides on a counter or on the permanent's own entry: the lasting effects lead. An
        // entry that shields your whole team is the card's point (Archangel Avacyn), not a rider.
        "protection"
            if has(s, &["until end of turn", "until your next turn", "this turn"])
                && (grammar!(r"\+1/\+1 counters?\b.*\b(?:gains?|prevent)\b", s)
                    || grammar!(r"^when (?:~|this [a-z]+) enters\b.*\bgains?\b", s)
                        && !s.contains("+1/+1 counter")
                        && !s.contains("creatures you control")) =>
        {
            usize::MAX - 1
        }
        "protection" if has(typ, &["Instant", "Sorcery"]) => 40,
        "counter" => 50,
        "copy" => 60,
        "lifegain" => usize::MAX,
        // In a paired unblockable/shroud grant, evasion is the leading effect in the Oracle sentence.
        // The slot of `counter` (which ranks by its own constant), just before `protection`.
        "evasion" if s.contains("can't be blocked and has") => 100 + line * LINE_RANK + position("counter"),
        // On an instant or sorcery a land from hand or an extra land drop rides on the spell's main effect (Broken Bond,
        // Urban Evolution): it ranks after every other role on its line.
        "ramp" if has(typ, &["Instant", "Sorcery"]) && grammar!(EXTRA_LAND, s) => {
            100 + line * LINE_RANK + IDS.len() + 1
        }
        // A freeze that only the tokens have follows the tokens (Mesmerizing Benthid).
        "stax" if grammar!(r"\bcreates? [^.\x22]*\btokens? with \x22[^\x22]*\buntap\b", s) => {
            100 + line * LINE_RANK + IDS.len() + 1
        }
        _ => 100 + line * LINE_RANK + position(role),
    }
}

/// Preconditions of the rules whose pattern is broad on purpose: without them the line is not a hit at all, so it is
/// neither accepted nor reported as a rejected one.
fn applies(r: &Rule, s: &str, typ: &str, face_text: &str) -> bool {
    match r.id {
        "spell-rummage" => has(typ, &["Instant", "Sorcery"]) && spell_rummage(face_text),
        "edict-mass" => mass_edict(s),
        // One turn, your own cards, only what was damaged or a spell cast this way: not ruling 16's replacement.
        "death-exile" => {
            !has(s, &["this turn", "until end of turn", "dealt damage", "this way"])
                && !has(s, &["your graveyard", "you control ", "you own "])
                && (!s.contains("as it resolves") || s.contains("whenever a player casts"))
        }
        "entry-lock" => !has(s, &["this turn", "until end of turn"]),
        // A one-shot prevention spell or a self-sacrifice is not repeatable.
        "prevention-shield" => {
            !has(typ, &["Instant", "Sorcery"])
                && !activation_cost(s).is_some_and(|(cost, _)| has(cost, &["sacrifice ~", "sacrifice this", "exile ~"]))
        }
        _ => true,
    }
}

/// Ruling 8: every opponent or each player sacrifices two or more permanents, a variable number, "all" or "the rest".
fn mass_edict(s: &str) -> bool {
    // A pile is many permanents (Whims of the Fates).
    !s.contains("unless")
        && (grammar!(
            r"\b(?:each player|each opponent)\b[^.]*?\bpiles?\b[^.]*?\bsacrifices? (?:those|the) (?:permanents|creatures|lands)\b",
            s
        ) || grammar!(
            concat!(
                r"\b(?:each player|each opponent|each other player|each of your opponents)\b[^.]*?\bsacrifices? ",
                r"(?:(?:two|three|four|five|six|seven|eight|nine|ten|x|[2-9]|[1-9][0-9]+|that many|half|all|any number|",
                r"the (?:rest|chosen|creatures))\b|",
                r"(?:a|an|one) (?:(?!and\b|or\b)[a-z-]+ ){0,3}?(?!and\b|or\b)[a-z-]+(?: of their choice)? for each\b|",
                r"(?:a|an|one) [^.]*?(?:,| and| then) (?:then )?(?:sacrifices )?(?:a|an|one) [a-z])"
            ),
            s,
        ))
}

fn number(word: &str) -> Option<u32> {
    let words = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    match word {
        "a" | "an" => Some(1),
        _ => words.iter().position(|w| *w == word).map(|i| i as u32 + 1).or_else(|| word.parse().ok()),
    }
}

/// The largest number of cards `line` has you discard, or draw.
fn your_cards(line: &str, verb: &str) -> u32 {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex(concat!(
            r"(?:^|[.,;:•—] |\bthen |\band |\byou (?:may )?)(discard|draw) ",
            r"(a|an|one|two|three|four|five|six|seven|eight|nine|ten|[0-9]+) (?:(?:additional|[a-z-]+) )?cards?\b",
            // "A card for each Island" is a variable number, not one.
            r"(?!(?: at random)? (?:or\b|for each\b|unless\b(?! you discard)))"
        ))
        .expect("fixed grammar")
    });
    re.captures_iter(line)
        .flatten()
        .filter(|c| {
            c.get(1).is_some_and(|v| v.as_str() == verb && !(verb == "discard" && conditional(line, v.start())))
        })
        .filter_map(|c| c.get(2).and_then(|n| number(n.as_str())))
        .max()
        .unwrap_or(0)
}

/// The verb at `at` is in a sentence that only applies on a condition ("if you control no artifacts, discard a card").
fn conditional(line: &str, at: usize) -> bool {
    let sentence = line[..at].rsplit(['.', '•', '—']).next().unwrap_or("").trim_start();
    sentence.starts_with("if ") && !sentence.starts_with("if you do")
}

/// "Target player draws ..., then discards ..." read as the caster's own loot (Compulsive Research).
fn as_yours(line: &str) -> String {
    if !line.contains("target player draws") {
        return line.to_string();
    }
    line.replace("target player draws", "draw")
        .replace("that player draws", "draw")
        .replace("that player discards", "discard")
        .replace("then discards", "then discard")
        .replace("unless they discard", "unless you discard")
}

/// A mode that replaces the first ("instead ...") and draws more than it discards plus one (Careful Consideration).
fn instead_nets_a_card(line: &str) -> bool {
    line.split(". ").any(|sentence| {
        let mode = sentence.strip_prefix("if ").and_then(|rest| rest.split_once(", instead "));
        mode.is_some_and(|(_, mode)| {
            let mode = as_yours(&format!("target player draws nothing. {mode}"));
            let (drawn, discarded) = (your_cards(&mode, "draw"), your_cards(&mode, "discard"));
            discarded >= 1 && drawn > discarded + 1
        })
    })
}

/// Ruling 11: this line of a spell draws no more than it discards plus the spell itself. A rider beside a counter,
/// destroy or exile effect gives neither role, so it is not read here.
fn line_rummages(line: &str, face_text: &str) -> bool {
    let line = &as_yours(line);
    // X cards for X cards is a loot whatever X is (Laquatus's Creativity).
    if grammar!(r"\bdraws? cards equal to [^.]*?, then discards? that many cards\b", line) {
        return true;
    }
    let cost = face_text
        .lines()
        .filter(|l| l.starts_with("as an additional cost to cast this spell"))
        .map(|l| your_cards(l, "discard"))
        .max()
        .unwrap_or(0);
    let (discarded, drawn) = (your_cards(line, "discard").max(cost), your_cards(line, "draw"));
    discarded >= 1
        && !instead_nets_a_card(line)
        && drawn >= 1
        && drawn <= discarded + 1
        && !line.contains("discard your hand")
        // Cards already drawn are kept whether or not you then discard (Hypothesizzle).
        && !grammar!(r"\bdraws? [^•]*?\bthen you may discard\b", line)
}

fn spell_rummage(face_text: &str) -> bool {
    face_text
        .lines()
        .any(|line| !has(line, &["counter target", "destroy target", "exile target"]) && line_rummages(line, face_text))
}

/// Ruling 3: the cost sacrifices only Treasures, Foods, Clues or Blood (or Maps and Powerstones).
fn sacrifices_only_tokens(cost: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex(concat!(
            r"sacrifice (?:(?:a|an|another|two|three|four|five|six|seven|ten|x|any number of|one or more|[0-9]+) )?",
            r"(?:tapped )?(?:treasures?|clues?|foods?|blood|maps?|powerstones?)\b(?: tokens?)?",
            r"(?:(?:, |,? or |,? and/or |,? and )(?:(?:a|an|another) )?(?:treasures?|clues?|foods?|blood|maps?|powerstones?)",
            r"\b(?: tokens?)?)*(?!,? (?:or|and/or) )"
        ))
        .expect("fixed grammar")
    });
    let rest = re.replace_all(cost, "");
    !grammar!(r"sacrifice (?:a|an|another|two|three|any number|x|[a-z]+ or another) ", &rest)
}

/// Rulings 1 and 2: everything the line brings back is the card itself (Rancor, Reassembling Skeleton).
fn returns_only_self(full: &str) -> bool {
    static RE: std::sync::OnceLock<(Regex, Regex)> = std::sync::OnceLock::new();
    let (quoted, returned) = RE.get_or_init(|| {
        (
            regex(r"\x22[^\x22]*\x22?").expect("fixed grammar"),
            regex(concat!(
                // "Is put into a graveyard" is the trigger; a verb never reaches across a second one.
                r"\b(?<!\bis )(?<!\bwas )(?<!\bare )(?<!\bbe )(?:returns?|puts?|shuffles?) ",
                r"((?:(?!\b(?:returns?|puts?|shuffles?)\b)[^.:])*?)(?: from (?:your|a|their|its owner.s) graveyards?)?",
                r"(?: at [^.,]*?)? (?:(?:to|onto) (?:the battlefield|(?:your|its owner.s|their owners?.) hands?)|",
                // Ruling 20: back into the library.
                r"(?:on top of|on the bottom of|into) (?:(?:your|its owner.s|their owners?.) )?librar(?:y|ies))"
            ))
            .expect("fixed grammar"),
        )
    });
    // A quoted return belongs to whatever gets the ability; any other quote says nothing about the card's own return.
    if quoted.find_iter(full).flatten().any(|q| q.as_str().contains("return")) {
        return false;
    }
    // Nor does whom the card comes back attached to (Accursed Witch).
    let full = &*quoted.replace_all(full, "");
    let full = full.split(" attached to target ").next().unwrap_or(full);
    // Other uses of the graveyard are read on their own; casting some spell is not one.
    if grammar!(
        concat!(
            r"\b(?:may|can) (?:cast|play)\b[^.]*graveyard|\b(?:cast|play) [^.,]*?\bfrom [^.,]*graveyard|",
            r"\bsoulshift\b|\bshuffle[^.]*graveyard|cards? in your graveyard (?:have|has|gains?)\b"
        ),
        full
    ) {
        return false;
    }
    let own_antecedent = grammar!(
        concat!(
            r"\bwhen(?:ever)? (?:~|this [a-z]+) (?:dies|is put into (?:a|your) graveyard from (?:the battlefield|anywhere))\b|",
            r"\bif (?:~|this [a-z]+) would die\b|",
            r"\b(?:~|this card) is in your graveyard\b"
        ),
        full,
    ) && !has(
        full,
        &[
            "target",
            "another",
            "other creature",
            "card in a",
            "enchanted creature",
            "equipped creature",
            "creature card",
            "or a ",
        ],
    );
    let mut any = false;
    for object in returned.captures_iter(full).flatten().filter_map(|c| c.get(1)) {
        let object = object.as_str().trim();
        // A card from hand or library is no graveyard return (Evershrike's Aura).
        if has(object, &["from your hand", "from your library"]) {
            continue;
        }
        let itself = object == "~"
            || grammar!(
                r"^this (?:card|creature|aura|enchantment|artifact|equipment|vehicle|land|spell|saga)$",
                object
            )
            || own_antecedent && ["it", "that card", "her", "him"].contains(&object);
        if !itself {
            return false;
        }
        any = true;
    }
    any
}

/// A transforming card that exiles and returns only itself is turning over, not blinking.
fn self_flip(c: &Card, s: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex(concat!(
            r"\bexile (?:it\b|~|this [a-z]+\b)[^.]*?(?:, then |\. if you do, )",
            r"return (?:it|her|him|them|~) to the battlefield\b"
        ))
        .expect("fixed grammar")
    });
    c.raw.layout == "transform" && re.is_match(s).unwrap_or(false) && !re.replace_all(s, "").contains("exile")
}

fn typ_is_legendary(c: &Card) -> bool {
    c.raw.type_line.contains("Legendary")
}

fn short_name(c: &Card) -> String {
    c.raw.name.split([' ', ',']).next().unwrap_or("").to_lowercase()
}

/// The only exile or destruction in the sentence is a given ability about the creature that has it.
fn own_exile_rider(s: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex(concat!(
            r"\bif this (?:permanent|creature|land|token) would (?:die|leave the battlefield)[^\x22.]*?, exile it\b|",
            r"\bwhen this (?:creature|permanent) dies, exile it\b"
        ))
        .expect("fixed grammar")
    });
    re.is_match(s).unwrap_or(false)
        && !has(&re.replace_all(s, ""), &["destroy ", "exile target", "exile it", "exile up to", "damage"])
}

/// Only creature cards come back, and to the battlefield: `reanimate` alone (C4), whatever a cost or a quote says.
fn creature_cards_only(s: &str) -> bool {
    static RE: std::sync::OnceLock<(Regex, Regex)> = std::sync::OnceLock::new();
    let (returned, other) = RE.get_or_init(|| {
        (
            regex(TARGET_REANIMATE).expect("fixed grammar"),
            // A quoted ability, or the card going back to hand as a cost, says nothing about the graveyard.
            regex(r"\x22[^\x22]*\x22|\breturn this [a-z]+ to its owner.s hand\b").expect("fixed grammar"),
        )
    });
    if !returned.is_match(s).unwrap_or(false) {
        return false;
    }
    let rest = returned.replace_all(s, "");
    !other.replace_all(&rest, "").contains("graveyard")
}

/// An exile or sacrifice that only takes your own cards: the removal it looks like is not one.
fn takes_only_your_own(c: &Card, s: &str, full: &str) -> bool {
    // Behold exiles a card of your own as a cost.
    grammar!(r"^as an additional cost to cast this spell, behold [^.]*? and exile it\b", full)
        && s.contains("exile it")
        // A replacement for your own death, or for a death an opponent's creature would have had anyway (Liesa).
        || grammar!(
            concat!(
                r"^if (?:(?:~|this [a-z]+|it) would (?:die|enter|be put into [^,]*|leave the battlefield)\b(?! this turn)|",
                r"a(?:nother)? (?:nontoken )?creature(?: an opponent controls)? would die\b(?! this turn))",
                r"[^,]*, (?:instead )?exile (?:it|~)"
            ),
            s
        )
        // The permanent ends itself (Nine Lives, Dark Maze, Cinder Wall), or your own creature it pumped.
        || grammar!(r"\bcounters? on (?:~|this [a-z]+), (?:exile|sacrifice) it\b", full) && !s.contains("target")
        || !full.contains("target")
            && grammar!(r"(?:^|: |— )(?:~|this creature) (?:can|gets|gains)\b[^.]*\. (?:exile|sacrifice) it at\b", full)
            && grammar!(r"^(?:exile|sacrifice) it at\b", s)
        || grammar!(
            concat!(
                r"^when(?:ever)? (?:~|this creature) (?:attacks|blocks|attacks or blocks), ",
                r"(?:destroy|sacrifice|exile) it at end of combat\b"
            ),
            full
        )
        || grammar!(r"\btarget creature you control\b[^.]*\. (?:destroy|sacrifice|exile) (?:it|that creature) at\b", full)
            && grammar!(r"^(?:destroy|sacrifice|exile) (?:it|that creature) at\b", s)
        // The creature an Aura returned from a graveyard is your own, whatever the Aura then does to it (Dance of the Dead).
        || s.starts_with("enchanted creature") && c.text.to_lowercase().contains("enchant creature card in a graveyard")
        // Your own creature, exiled as it dies (Nightmare Shepherd).
        ||
    grammar!(r"\bwhen(?:ever)? (?:~|this [a-z]+|[^,.]*?\byou control) dies, (?:you may )?exile (?:it|that card)\b", full)
        && grammar!(r"^(?:you may )?exile (?:it|that card)\b", s)
        // The drawback of the creature the card reanimated (Dance of the Dead).
        || !s.contains("target")
            && grammar!(r"\bthat creature.s controller sacrifices it\b|\b(?:sacrifice|exile) (?:it|that creature|them|those creatures)\b", s)
            && grammar!(
                r"\b(?:return|put)\b[^.]*?\bcreature card\b[^.]*?\b(?:to|onto) the battlefield\b|\bcreature card in a graveyard\b",
                &c.text.to_lowercase()
            )
        // A card the line itself put onto the battlefield, gone again later (Zirilan, Moira and Teshar).
        || !s.contains("target")
            && grammar!(
                concat!(
                    r"\b(?:return|put)s? (?:[^.]*?\bcards?\b[^.]*?\b|the other )(?:to|onto) the battlefield\b|",
                    r"\bput that card onto the battlefield\b|\bconjure [^.]*?\bonto the battlefield\b"
                ),
                full
            )
            && grammar!(
                concat!(
                    r"\b(?:exile|sacrifice) (?:it|that [a-z]+|them|those [a-z]+) at (?:the beginning of|the end of|end of)|",
                    r"^if (?:it|that [a-z]+) would leave the battlefield, exile it instead"
                ),
                s
            )
        // A token the line itself made (Giantbaiting).
        || grammar!(r"\bcreates?\b[^.]*\btoken", full)
            && grammar!(
                concat!(
                    r"^(?:then )?(?:exile|sacrifice|destroy) (?:it|that token|them|those tokens|the tokens?)\b[^.]*",
                    r"\bat (?:the beginning of|end of)|",
                    r"^at the beginning of [^,]*, (?:exile|sacrifice|destroy) (?:it|that token|them|those tokens)\b"
                ),
                s
            )
        // The legendary's own death replaced, by its short name (Darigaaz).
        || typ_is_legendary(c) && s.starts_with(&format!("if {} would ", short_name(c))) && s.contains("exile")
        // Your targeted creature or Wall, ended afterwards (Goblin Sappers, Glyph of Destruction).
        || grammar!(r"\btarget (?:[a-z-]+ )*?(?:creature|wall) you control\b", full)
            && grammar!(r"^(?:destroy|sacrifice|exile) (?:it|that creature)(?: and (?:~|this creature))? at\b", s)
        // A rider the returned card is given, about itself (The Eighth Doctor, Rivaz of the Claw).
        || full.contains('"') && own_exile_rider(s)
        // The permanent ends itself (Regenerations Restored, Demonlord of Ashmouth, Meandering Towershell).
        || grammar!(r"\bif (?:~|this [a-z]+|it) has no [a-z]+ counters on it, exile it\b", s)
        || grammar!(
            concat!(
                r"^when(?:ever)? (?:~|this [a-z]+) (?:attacks|blocks|attacks or blocks|deals damage|enters), ",
                r"(?:exile|sacrifice|destroy) it\b"
            ),
            full
        ) && grammar!(r"\b(?:exile|sacrifice|destroy) it\b", s) && !s.contains("target")
        // Your own card, exiled once it has left (Colfenor's Urn, Bag of Devouring, Timothar, Eater of Virtue).
        || !s.contains("target")
            && grammar!(r"\bexile it\b", s)
            && grammar!(
                concat!(
                    r"\bwhen(?:ever)? (?:[^,.]*? you control [^,.]*?dies|[^,.]*? you control dies|",
                    r"you sacrifice [^,.]*?|equipped creature dies|",
                    r"[^,.]*? is put into your graveyard from the battlefield), [^.]*?\bexile it\b"
                ),
                full
            )
        // The creature shrinking or tapping is the card itself (Jungle Wurm, Homarid, Mishra's War Machine).
        || grammar!(SELF_SHRINK, full) && grammar!(r"\bit gets -", s) && !s.contains("target")
        || grammar!(r"\btap it\b", s)
            && grammar!(r"\b(?:this creature|this artifact)\b", full)
            && !grammar!(r"\b(?:target|enchanted|blocks?|blocked|(?:a|an|another|each|that) creature)\b", full)
        // A card in a library, a graveyard or on the stack is no permanent (Gonti, Thada Adel, Eye of the Storm).
        || !s.contains("target")
            && !has(s, &["destroy", "permanent you", "creature you"])
            && grammar!(r"\bexile (?:it|that card)\b", s)
            && grammar!(
                concat!(
                    r"(?:\btop card of (?:your|their|that player.s) library\b|",
                    r"\bsearch (?:your|their|that player.s) library for (?:a|an) (?:[a-z-]+ )?card\b|",
                    r"\bcard is put into your graveyard from your library\b|\bcasts an instant or sorcery card\b)",
                    r"[^\x22]*?\bexile (?:it|that card)\b"
                ),
                full
            )
        // Libraries are not permanents (Doomsday Excruciator).
        || !has(s, &["destroy", "target creature", "permanent"])
            && grammar!(
                r"\bexiles? [^.]*?\bcards? (?:of|from) (?:the (?:top|bottom) of )?(?:their|your|that player.s|its owner.s) librar",
                s
            )
}

fn accept(r: &Rule, c: &Card, s: &str, typ: &str, intrinsic: bool, full: &str, face_text: &str) -> bool {
    let land = typ.contains("Land");
    let spell = has(typ, &["Instant", "Sorcery"]);
    let activation = activation_cost(full).is_some();
    let repeat = activation || has(full, &["whenever", "at the beginning", "each upkeep", "each end step"]);
    let self_sac = has(
        activation_cost(full).map_or("", |(cost, _)| cost),
        &["sacrifice ~", "sacrifice this", "exile ~", "exile this", "discard this", "discard ~"],
    );
    let grant = grammar!(r"TEAM (?:have|has|gains?|gets?)", s)
        || has(
            s,
            &[
                "target creature",
                "target commander",
                "creature you control",
                "equipped creature",
                "enchanted creature",
                "creatures you control",
                "permanents you control",
                "both creatures",
                "other creatures",
                "you have protection",
                "another target",
                "legendary permanent you control",
                "vehicles you control",
                "those creatures",
                "each other ",
                "target permanent",
                "target artifact",
                "target enchantment",
                "target land",
                "target planeswalker",
                "permanent you control",
            ],
        );
    match r.role {
        "finisher" => {
            if s.contains("infect") {
                // A team pump with infect is meant to kill (Triumph of the Hordes).
                return grammar!(TEAM_INFECT, s)
                    || c.raw.power.as_deref().and_then(|p| p.parse::<u32>().ok()).is_some_and(|p| p >= 10);
            }
            let trigger = s.split(',').next().unwrap_or(s);
            !(trigger.contains("loses the game") && has(trigger, &["when ", "whenever ", "if "]))
                && !has(s, &["if you win the game", "can't win"])
                && (!s.contains("get +") || s.contains("trample"))
        }
        "ramp" => {
            if mana_filter(full) {
                return false;
            }
            if r.id == "firebending" || r.id == "top-land" {
                return true;
            }
            // A life payment or another cost in place of the card's own mana cost is not ramp (Snuff Out).
            if grammar!(r"\brather than pay (?:this spell.s|~.s|its) mana cost\b", s) && !s.contains("add") {
                return false;
            }
            if creates(s, "treasure") {
                // C12: the exclusion below also covers Treasure that its controller or that player is given.
                if has(s, &["its controller", "that player adds", "opponent adds"]) {
                    return false;
                }
                return repeat || !grammar!(r"create (?:a|one|1) treasure token\b", s);
            }
            if r.id == "extra-land" {
                return true;
            }
            // Behind another effect of a spell, the permanent put into play is a rider (Flood of Tears).
            if r.id == "cheat-ramp" {
                return !spell || !grammar!(r"^(?:destroy|exile|return|counter) ", s) || grammar!(CONTROLLER_PUT, full);
            }
            if r.id == "mana-double" {
                return true;
            }
            if r.id == "x-land" && land {
                return true;
            }
            if r.id == "bounce-land"
                && land
                && c.text.to_lowercase().contains("return a land you control to its owner's hand")
            {
                return true;
            }
            if r.id == "land-ramp" {
                // Someone else's search beside your own does not undo yours (Tempt with Discovery).
                return !land
                    && (!has(s, &["its controller", "their library", "that player"])
                        || grammar!(r"(?:^|, |\. |— |\byou may )search your library\b", s));
            }
            if has(s, &["untap", "land creature token", "has affinity", "have affinity", "land card"])
                && !s.contains("add")
            {
                return !land;
            }
            if s.contains("less") {
                return !has(
                    s,
                    &["this spell costs", "~ costs", "this ability costs", "equip abilities", "ability costs"],
                );
            }
            if land {
                return s.contains("add")
                    && (full.contains("sacrifice") && !self_sac
                        || s.contains("{c}{c}")
                        || s.contains("two mana")
                        || s.contains("three mana"));
            }
            !has(s, &["its controller", "that player adds", "opponent adds"])
        }
        "fixing" => {
            if intrinsic || mana_filter(full) || r.id == "every-land-type" || r.id == "spend-any" {
                return true;
            }
            // Mana the card's own Treasures give is not the card's own (C18, Goldspan Dragon).
            if grammar!(r"\btreasures you control have\b", s) && creates(&c.text.to_lowercase(), "treasure") {
                return false;
            }
            // A doubler that repeats the mana tapped does not fix; one that adds a mana of any colour does (Regal Behemoth).
            if mana_doubler(full) && !full.contains("enchanted land") && !grammar!(r"additional one mana of any colou?r", full) {
                return false;
            }
            if r.id == "dual-land" {
                return full.starts_with("{t}: add {") && land_front_colours(c) >= 2;
            }
            if r.id == "chosen-colour-land" {
                return land
                    && full.starts_with("{t}: ")
                    && (chosen_colour_only(c) || grammar!(r"choose a colou?r(?: of a permanent you control)?\.", full));
            }
            if s.contains("enchanted land is") {
                return ["plains", "island", "swamp", "mountain", "forest"].iter().filter(|t| s.contains(**t)).count()
                    >= 2;
            }
            if s.contains("search your library") {
                let searched = s.split("search your library").nth(1).unwrap().split("card").next().unwrap_or("");
                let types = ["plains", "island", "swamp", "mountain", "forest"]
                    .iter()
                    .filter(|t| searched.contains(**t))
                    .count();
                return searched.contains("land") && !searched.contains("nonland") || types >= 2;
            }
            // C16: one mana of a chosen colour is one colour (ramp); it fixes only beside another colour on the card.
            let colours = ['w', 'u', 'b', 'r', 'g']
                .iter()
                .filter(|ch| s.split("add").nth(1).unwrap_or("").contains(&format!("{{{ch}}}")))
                .count();
            s.contains("basic landcycling")
                || s.contains("add")
                    && !creates(s, "treasure")
                    && (has(
                        s,
                        &[
                            "any color",
                            "any one color",
                            "any combination of colors",
                            "different colors",
                            "each color",
                            "any type",
                        ],
                    ) || colours >= 2
                        || s.contains("chosen color")
                            && (colours >= 1 || grammar!(r"\badd \{[wubrg]\}", &c.text.to_lowercase())))
        }
        "tutor" => {
            if s.starts_with("transmute") || r.id == "name-tutor" {
                return true;
            }
            let q = s.split("search your library").nth(1).unwrap_or("").split([',', '.']).next().unwrap_or("");
            !q.contains("card named ~")
                && !q.contains("cards named ~")
                && !has(q, &["land card", "land cards", "plains", "island", "swamp", "mountain", "forest"])
                || q.contains("nonland") && !q.contains("named ~")
        }
        "counter" if r.id == "tuck-spell" => grammar!(r"\btarget [^.]*?\bspells?\b", full),
        "counter" => !has(full, &["whenever this creature becomes the target", "whenever ~ becomes the target"]),
        "wipe" if ["tuck-all", "mass-minus-counters", "mass-pump-shrink"].contains(&r.id) => true,
        "wipe" => {
            if r.id == "mass-sacrifice" || r.id == "edict-mass" {
                return true;
            }
            // Only your own permanents leave (Day of the Dragons).
            if grammar!(r"\b(?:exile|sacrifice|destroy|return) all (?:[a-z-]+ ){0,3}?you control\b", s)
                && !has(s, &["opponent", "player", "all other"])
            {
                return false;
            }
            if grammar!(r"\breturns? (?:each|all)\b[^.]*? (?:to|onto) the battlefield\b", s)
                && !has(s, &["destroy", "exile", "hand", "sacrifice"])
            {
                return false;
            }
            // A creature that sweeps as it leaves (Night Incarnate) is a wipe; one that only sacrifices or returns is not.
            if full.contains("leaves the battlefield")
                && has(full, &["when ~", "when this"])
                && !grammar!(r"all creatures get -[0-9x]+/-[0-9x]+", s)
                || has(s, &["library", "graveyard", "hand"])
                    && !has(
                        s,
                        &[
                            "return all creatures",
                            "return all nonland",
                            "return each nonland",
                            "return all permanents",
                            "sacrifices all creatures",
                        ],
                    )
                    && !sweeps_battlefield(s)
            {
                return false;
            }
            if s.contains("overload") {
                // Overloading a target in a graveyard sweeps nothing (Mizzix's Mastery).
                return c.text.to_lowercase().contains("damage")
                    || grammar!(
                        r"\b(?:destroy|exile|return)\b[^.]*?\btarget\b(?![^.]*?\bcards?\b)",
                        &c.text.to_lowercase()
                    );
            }
            // C14: "1 damage to each opponent and each creature they control" still sweeps the creatures.
            let sweeps_creatures = grammar!(r"\beach (?:other )?creature", s);
            if has(s, &["damage to each opponent", "damage to each player"]) && !sweeps_creatures
                || s.contains("return all other permanent cards")
                // "Exile all" needs a permanent noun: cards (revealed, in a zone) are not swept permanents.
                || grammar!(r"\bexile (?:all|each) [^,.]*\bcards?\b(?!.s)", s)
                || has(
                    s,
                    &[
                        "exile all cards",
                        "exile all other cards",
                        "exile all graveyards",
                        "exile each graveyard",
                        "return all cards",
                        "exile all spells",
                        "sacrifice all",
                    ],
                )
            {
                return false;
            }
            // C14: damage to each creature, or each creature of one group, sweeps it even for 1 damage.
            (!s.contains("damage") || !s.contains("combat damage"))
                && !s.contains("each of up to")
                && !(s.contains("exile") && s.contains("return") && s.contains("you control"))
        }
        "removal" => {
            let s = s.split(", where x is ").next().unwrap_or(s);
            if r.id == "edict-clause" {
                return !s.contains("unless") && !mass_edict(s);
            }
            // A spell exiled as it resolves was no permanent (Niv-Mizzet's Diary).
            if s.contains("exile it as it resolves") {
                return false;
            }
            // Ruling 17: exiling what would enter removes no permanent.
            if s.contains("would enter") && s.contains("wasn't cast") {
                return false;
            }
            if grammar!(TARGET_SHIELD, s) || grammar!(EXILE_RIDER, s) && !grammar!(RIDER_DAMAGE, full) {
                return false;
            }
            // "Each player sacrifices all permanents": a mass sacrifice (read by mass-sacrifice), not an edict.
            // "At the beginning of each player's upkeep, that player sacrifices ... for each" (Smokestack).
            if grammar!(MASS_SACRIFICE, s)
                || mass_edict(s)
                || s.starts_with("that player sacrifices") && mass_edict(full)
            {
                return false;
            }
            if r.id == "airbend" || r.id == "bite-x" {
                return true;
            }
            if takes_only_your_own(c, s, full) {
                return false;
            }
            // An opponent sacrificing as the effect is removal, whatever else the sentence names.
            if s.contains("annihilator") || grammar!(EDICT, s) && !grammar!(EDICT_TRIGGER, s) && !s.contains("unless") {
                return true;
            }
            // A fight takes on a creature that is not yours; "fights another target creature you control" is not removal.
            if r.id == "fight" {
                // "Those creatures fight each other": the targets were chosen earlier on the card; one must not be yours.
                if s.contains("fight each other") {
                    return grammar!(
                        r"\btarget creature (?:you don.t control|an opponent controls|of an opponent.s choice they control)",
                        full
                    );
                }
                return !s.split("fights ").nth(1).unwrap_or("").contains("you control");
            }
            if ["targeted-damage", "minus-counters", "chosen-shrink"].contains(&r.id) {
                return true;
            }
            // A +N/-M on a target creature can kill an opposing one; only your own creature is a pump.
            if r.id == "pump-shrink" {
                return !s.contains("you control")
                    || has(s, &["don't control", "opponent controls", "opponents control"]);
            }
            if r.id == "minus-shrink" {
                return !grammar!(
                    r"target creature you control|creature you control gets|on a creature you control",
                    full
                );
            }
            // -1/-1 counters on your own creature are a cost, not removal (Baleful Ammit, Ornery Kudu).
            if grammar!(OWN_MINUS_COUNTERS, s) {
                return false;
            }
            // The multi-target exile that gives the creatures back (Morningtide's Light) is a blink. A polymorph that
            // replaces them from the library (Chaos Mutation) keeps `removal` (2026-12-22 standard).
            if r.id == "multi-target" {
                return !grammar!(r"\breturn (?:those|that|it|them|each)\b[^.]*\b(?:to|onto) the battlefield", full);
            }
            // A bite is not a combat damage trigger, and "that creature" must be a target the card chose earlier that is not
            // yours (Abyssal Hunter, Moonlight Hunt).
            if r.id == "bite" {
                return !s.contains("combat damage")
                    && (!grammar!(r"power(?: plus [0-9x]+)? to that (?:creature|permanent)", s)
                        || grammar!(
                            r"\btarget (?:creature|permanent)[^.]*?(?:you don.t control|an opponent controls|that player controls)|(?:tap|choose) target creature\b(?! you control)",
                            full
                        ));
            }
            // A tuck needs a targeted permanent (a spell, a card in a zone or the card itself is not one).
            if r.id == "tuck" {
                return s.contains("and target creature")
                    || grammar!(r"\bchoose target creature an opponent controls\b", &c.text.to_lowercase())
                    || grammar!(
                        r"\btarget [^.]*?\b(?:permanent|creature|artifact|enchantment|planeswalker|land)\b(?! spell)",
                        full
                    );
            }
            // A shrink aura is removal only on an Aura that enchants a creature that is not yours, and not for one turn only
            // unless an activated ability repeats a -N/-N (Manacles of Decay; Flowstone Embrace's +2/-2 is a pump).
            if r.id == "aura-shrink" {
                return typ.contains("Aura")
                    && (!s.contains("until end of turn")
                        || activation_cost(full).is_some()
                            && grammar!(r"\benchanted creature gets? -[1-9x][0-9]*/-[1-9x]", s))
                    && !grammar!(r"enchant (?:creature|permanent) you control", &c.text.to_lowercase());
            }
            if s.contains("exile")
                && has(s, &["you own", "you control"])
                && has(full, &["return", "put both"])
                && full.contains("battlefield")
            {
                return false;
            }
            if has(full, &["reveals their hand", "reveal their hand"])
                && s.contains("exile")
                && !grammar!(
                    r"(?:destroy|exile) target (?:artifact|enchantment|creature|permanent|planeswalker|land)",
                    s,
                )
            {
                return false;
            }
            if has(s, &["tap it", "tap enchanted creature"]) && !full.contains("at the beginning") {
                return false;
            }
            if s.trim_start().starts_with("search your library") {
                return false;
            }
            if has(s, &["from their hand", "from your hand"]) && s.contains("exile") {
                return false;
            }
            if s.contains("exile") && has(s, &["graveyard", "exile this", "exile ~"]) && !s.contains("exile target") {
                return false;
            }
            if s.contains("unless") && has(s, &["pay", "pays"]) && s.contains("sacrific") {
                return false;
            }
            let counted = s.replace("cards in your hand", "cards held");
            if has(&counted, &["graveyard", "your hand", "target card"])
                || grammar!(r"\btarget spells?\b(?! or (?:nonland )?permanent\b)", s)
            {
                return false;
            }
            // "-1/-1 for each Swamp you control" counts your permanents; it does not target them.
            let object = if s.contains(" gets -") { s.split(" for each ").next().unwrap_or(s) } else { s };
            // Nor does a freeze's duration, "for as long as you control this creature" (Merchant Raiders).
            let object = if s.contains("untap") {
                object.split(" for as long as you control ").next().unwrap_or(object)
            } else {
                object
            };
            if object.contains("you control")
                && !has(
                    s,
                    &[
                        "don't control",
                        "doesn't control",
                        "opponent controls",
                        "fights",
                        "fight each other",
                        "damage to",
                        "deals damage",
                        "each opponent",
                        "-1/-1 counter",
                        "opponents control",
                    ],
                )
            {
                return false;
            }
            if s.contains("return") && s.contains("battlefield") {
                return false;
            }
            if has(s, &["deals combat damage", "deal combat damage"]) {
                return false;
            }
            !s.contains("gain control of this") && !s.contains("gain control of ~")
        }
        "blink" => !s.contains("owner's hand") && !s.contains("your hand") && !self_flip(c, s),
        // A one-turn lock is protection; behind a counterspell or a bounce it is a rider with no role of its own.
        "protection" if r.id == "turn-cast-lock" || r.id == "turn-attack-lock" => {
            // "Players dealt damage this way can't cast ..." is a rider on the damage, not a lock of its own.
            !grammar!(r"\bthis way can.t\b", s)
                && !grammar!(
                    r"\bcounter target\b|\breturn [^.]*?\bto (?:its|their) owner.{1,2} hands?\b",
                    &c.text.to_lowercase()
                )
        }
        "protection" => {
            if r.id == "prevention-shield" || r.id == "target-shield" {
                return true;
            }
            if grammar!(OWN_DAMAGE_PREVENTION, s) && !s.contains("dealt to") {
                return false;
            }
            if grammar!(PLAYER_SHIELD, s) || grammar!(CLASS_SHIELD, s) {
                return true;
            }
            let for_a_turn = has(s, &["until end of turn", "until your next turn", "this turn"]);
            if for_a_turn && grammar!(TARGET_THEN_SHIELDED, full) && grammar!(PRONOUN_SHIELDED, s)
                || grammar!(COUNTER_ON_CREATURE, full) && grammar!(THEN_SHIELDED, s)
                || grammar!(TEAM_THEN_SHIELDED, full)
                    && grammar!(r"^(?:until end of turn, )?(?:they|those creatures)\b", s)
                || grammar!(COUNTERED_SHIELD, s)
                || !spell && !self_sac && grammar!(PREVENT_YOURS, s)
            {
                return true;
            }
            (grant && keyword_grant(s)
                || s.contains("phase")
                || has(
                    s,
                    &[
                        "prevent all",
                        "prevent the next",
                        "regenerate target",
                        "regenerate another",
                        "regenerate each",
                        "indestructible counter on each",
                        "umbra armor",
                    ],
                ))
                && !(s.contains("attacking") && s.contains("unless"))
                && !s.contains("loses all other abilities")
        }
        "draw" => {
            if r.id == "discover" {
                return true;
            }
            if r.id == "top-card-netted" {
                return repeat && !self_sac && !spell;
            }
            // A wheel you get nets cards whatever the count (a wheel is not a loot).
            if r.id.starts_with("wheel-draw") {
                return !opponent_wheel(s);
            }
            if wheel_line(s) && opponent_wheel(s) {
                return false;
            }
            if hand_swap(s) {
                return false;
            }
            if s.contains("you become the monarch") {
                return true;
            }
            if spell && line_rummages(full, face_text) {
                return false;
            }
            if !s.contains("draw") {
                if repeat && !self_sac && !spell && grammar!(TOP_TO_HAND, s) {
                    return true;
                }
                // The countered spell's controller gets the card (Tibalt's Trickery).
                if grammar!(r"\bcounter target\b", full) && grammar!(r"\bthey may (?:cast|play)\b", s) {
                    return false;
                }
                // Casting the card itself again later is not another card (Spara's Adjudicators).
                if grammar!(r"\byou may cast (?:this card|~)(?: from exile\b| for as long as)", s)
                    && !grammar!(
                        r"\b(?:cast|play) (?:it|them|that card|those cards|cards|spells)\b|top of your library",
                        s
                    )
                {
                    return false;
                }
            }
            if !s.contains("draw") && (s.contains("investigate") || creates(s, "clue") || creates(s, "junk")) {
                return repeat && !self_sac && !spell;
            }
            if s.trim().starts_with("cascade") || s.contains("mill a card") && s.contains("may play that card") {
                return true;
            }
            if s.contains("draw") {
                if !(draws_for_you(s) || grammar!(r"each player.s[^.]*that player draws?", full))
                    || self_replacing_draw(typ, full)
                {
                    return false;
                }
                if has(s, &["whenever an opponent draws", "whenever you draw"])
                    && !has(s, &["you may draw", "you draw", ": draw", ", draw"])
                {
                    return false;
                }
                if full.contains("would draw") && !grammar!(r"draws? NUMBER cards? instead", s) {
                    return false;
                }
                if !grammar!(r"\bdraws? (?:NUMBER|an additional|cards|that)\b", s) {
                    return false;
                }
                if loot(full) && !s.contains("draw an additional") {
                    return false;
                }
                if has(s, &["draw a card", "draws a card"])
                    && !has(s, &["for each", "equal to"])
                    // Two or more for you beside one for someone else (Words of Wisdom) is not a cantrip.
                    && !grammar!(r"\bdraws? (?:two|three|four|five|six|seven|x) cards?, then each (?:other player|opponent) draws a card\b", s)
                    && (spell || self_sac)
                    && !c.text.to_lowercase().contains("choose the same mode more than once")
                    && !c.text.to_lowercase().contains("choose one or more")
                {
                    return false;
                }
                return true;
            }
            if s.contains("search your library") || grammar!(NAME_TUTOR, s) {
                return false;
            }
            if s.contains("repeat this process") && s.contains("into your hand") {
                return true;
            }
            if has(s, &["look at the top", "reveal the top"])
                && s.contains("from among them")
                && !has(s, &["cast the exiled", "play the exiled"])
            {
                return false;
            }
            if has(s, &["exile the top"])
                && has(s, &["may play", "may cast"])
                && impulse_one(s)
                && (spell || !repeat && !grammar!(r"^(?:i|ii|iii|iv|v), (?:ii|iii|iv|v|vi)\b", full))
            {
                return false;
            }
            has(
                s,
                &[
                    "top of your library",
                    "exile the top",
                    "exile a nonland card",
                    "shuffle your library, then exile",
                    "remains exiled",
                    "cast the exiled",
                    "play the exiled",
                    "cast cards exiled",
                    "play cards exiled",
                    "exile the top card of each player's library",
                ],
            ) && has(s, &["may play", "may cast", "may plot"])
                || !spell
                    && !s.contains("search your library")
                    && !s.contains("graveyard")
                    && !has(s, &["look at the top", "reveal the top"])
                    && s.contains("into your hand")
                || s.contains("pile into your hand")
        }
        "selection" => {
            if r.id == "spell-rummage" {
                return true;
            }
            if wheel_line(full) || has(s, &["cast the exiled", "play the exiled"]) {
                return false;
            }
            if grammar!(TOP_TO_HAND, s) && !has(s, &["scry", "surveil"]) {
                return false;
            }
            // A land to the battlefield, anything else to hand: nothing is chosen (Coiling Oracle).
            if grammar!(FORCED_TOP_CARD, full) && !has(full, &["scry", "surveil", "you may"]) {
                return false;
            }
            if creates(s, "blood") {
                return repeat && !self_sac && !spell;
            }
            if has(s, &["connive", "recruit", "learn"]) {
                return true;
            }
            if has(
                s,
                &[
                    "repeat this process",
                    "search your library",
                    "opponent's library",
                    "opponent’s library",
                    "separates",
                    "you win the game",
                    "discard your hand",
                    "draw an additional",
                ],
            ) {
                return false;
            }
            if loot(full) && !has(full, &["counter target", "destroy target", "exile target"]) {
                return true;
            }
            // Looting is selection only when it does not also net cards. Optional discard after drawing is incidental.
            if s.contains("draw") && s.contains("discard") {
                if has(s, &["counter target", "destroy target", "exile target"]) {
                    return false;
                }
                return loot(full);
            }
            s.contains("scry")
                || s.contains("surveil")
                || has(s, &["into your hand", "from among them into your hand"])
                || s.contains("look at the top") && has(s, &["put", "shuffle"])
        }
        "discard" if wheel_line(full) => false,
        "discard" if r.id == "reveal-discard" || r.id == "hand-exile" => true,
        "discard" => {
            let loot = as_yours(s);
            // A draw-then-discard aimed at one player is one loot, not a discard effect (ruling 11).
            !(s.contains("draw") && grammar!(r"(?:each player|players)\b[^.,]*?\bdiscards?\b", s))
                && !(spell
                    && loot != s
                    && line_rummages(s, face_text)
                    && your_cards(&loot, "discard") <= your_cards(&loot, "draw"))
        }
        "gy-hate" => {
            if r.id == "death-exile" {
                return true;
            }
            // The card's own exile as it dies stops nobody's graveyard (ruling 16; Ugin's Nexus).
            if grammar!(OWN_DEATH, s) {
                return false;
            }
            // Exile of creatures from the battlefield or a graveyard (Angel of Serenity) is removal; the graveyard is a rider.
            if grammar!(r"target creatures from the battlefield and/or creature cards from graveyards", s) {
                return false;
            }
            // Exiling cards from another player's graveyard; the graveyard exile that is your own cost or value is not read here.
            if r.id == "graveyard-exile" {
                return !s.contains("your graveyard");
            }
            // Paying with your own graveyard is a cost, not disruption. Exile must act on a graveyard card,
            // not put a card from exile into a graveyard or borrow cards before returning them to play.
            if has(s, &["instead exile", "graveyard can't", "graveyards can't", "can't cast", "can't enter"]) {
                return !s.contains("your graveyard");
            }
            !s.contains("your graveyard") && !s.contains("onto the battlefield") && !s.contains("then puts all cards")
        }
        "recursion" => {
            if ["graveyard-cast", "graveyard-exile-cast", "dies-to-hand", "granted-to-hand", "graveyard-chosen"]
                .contains(&r.id)
            {
                return true;
            }
            if r.id == "graveyard-shuffle" {
                return !s.contains("hand") && !returns_only_self(full);
            }
            if creature_cards_only(s) {
                return false;
            }
            // Counting graveyard cards to cast this card returns nothing (Serpent of the Pass).
            if returns_only_self(full)
                || s.contains("cast this spell") && !grammar!(r"\b(?:return|put)\b|from (?:your|a) graveyard", s)
            {
                return false;
            }
            if !has(s, &["hand", "library"]) {
                if let Some(object) = battlefield_object(s) {
                    return (s.contains("your graveyard")
                        || s.contains("a graveyard") && object.contains("planeswalker"))
                        && has(
                            object,
                            &["artifact", "enchantment", "planeswalker", "land card", "permanent card", "noncreature"],
                        );
                }
            }
            !has(s, &["cast this card", "cast ~", "additional cost"])
                && (s.contains("soulshift")
                    || s.contains("shuffle your graveyard")
                    || s.contains("from your graveyard")
                    || s.contains("in your graveyard")
                    || s.contains("into your graveyard") && s.contains("into your library")
                    || s.contains("is in your graveyard")
                    || s.contains("card in your graveyard")
                    || s.contains("from their graveyard")
                    || s.contains("from a graveyard")
                    || s.contains("your graveyard has")
                    || s.contains("cards in graveyards"))
        }
        "reanimate" => {
            if r.id == "chosen-reanimate" || r.id == "return-all-cards" || r.id == "granted-return" {
                return true;
            }
            if grammar!(TARGET_REANIMATE, s) {
                return true;
            }
            if has(s, &["return this", "return ~", "from anywhere"]) || returns_only_self(full) {
                return false;
            }
            if r.id == "dies-return" {
                return true;
            }
            if let Some(object) = battlefield_object(s) {
                return !object.contains("noncreature")
                    && (object.contains("creature") || object.contains("permanent card"));
            }
            s.contains("creature") && s.contains("dies, return it to the battlefield")
                || s.contains("opponent sacrifices a nontoken permanent") && s.contains("put that card onto")
        }
        "mill" if r.id == "mill" => mills(r, s, full),
        "mill" => true,
        "graveyard-fill" => {
            // Manifest dread behind another effect of a spell is a rider.
            r.id != "fill-manifest" || !spell || full.trim_start_matches("• ").starts_with("manifest dread")
        }
        "theft" => true,
        // Lands put into play are `ramp`, whoever owned them (Oblivion Sower).
        "cheat" if grammar!(r"\bputs? (?:[^ .]+ ){0,9}?land cards?\b", s) && puts_only_self_or_land(s) => false,
        "cheat" => match r.id {
            // "That player may put" is someone else's card, unless each player (you too) gets the turn (Braids style).
            "cheat-hand" => {
                !puts_only_self_or_land(s)
                    && (full.contains("each player") || !grammar!(CHEAT_HAND_NOT, s) || grammar!(CONTROLLER_PUT, full))
            }
            "cheat-stored" => {
                grammar!(r"\bexiles? the top [^.]*?\bof (?:your|their) library\b", &c.text.to_lowercase())
            }
            "cheat-search" => !searches_land_only(s),
            "cheat-library" => !grammar!(r"\bfor (?:a|an|up to [a-z]+) (?:basic )?land cards?\b", s),
            _ => true,
        },
        "wheel" => true,
        "untap" => match r.id {
            "untap-attached" => repeatable(full) && !c.text.to_lowercase().contains("you control enchanted"),
            "untap-pronoun" => repeatable(full) && !grammar!(r"\buntap (?:~|this)", s),
            "untap-team" | "untap-trigger" => true,
            // The prefix `classify` puts on a bullet under a repeating "choose one".
            "untap-mode" => full.starts_with("whenever a mode is chosen, "),
            // On an instant or sorcery the untap leads the line or is "untap up to N lands"; others are riders.
            _ => {
                !spell
                    || grammar!(UNTAP_LEAD, full)
                    || grammar!(r"\buntaps? (?:up to )?(?:one|two|three|four|five|six|seven|x|[0-9]+) lands\b", full)
            }
        },
        "goad" => r.id != "force-one" || !s.contains("equipped creature"),
        "copy" => s.contains("create") || !s.contains("a copy of ~") && !s.contains("copy of this"),
        "tokens" => {
            if r.id == "token-double" || r.id == "endure" {
                return true;
            }
            if compensation_creator(s) {
                return false;
            }
            if has(
                s,
                &["investigate", "amass", "populate", "incubate", "mobilize", "afterlife", "recruit", "fabricate"],
            ) {
                return true;
            }
            // Inspect the created object, not an unrelated creature in the trigger, target or later sentence.
            let object = s.split("create").nth(1).unwrap_or("").split("token").next().unwrap_or("");
            has(object, &["creature", "treasure", "clue"])
                || s.contains("token that's a copy")
                    && (has(object, &["attacking", "a "])
                        || has(s.split("copy").nth(1).unwrap_or(""), &["creature", "permanent"]))
        }
        "anthem" => {
            // C8: deathtouch for one turn alone is no stat pump, evasion or combat-damage keyword.
            let one_turn_deathtouch = s.contains("deathtouch")
                && s.contains("until end of turn")
                && !has(
                    s,
                    &[
                        "get +",
                        "gets +",
                        "double strike",
                        "flying",
                        "menace",
                        "trample",
                        "vigilance",
                        "first strike",
                        "fear",
                        "+1/+1 counter on each",
                    ],
                );
            if one_turn_deathtouch {
                return false;
            }
            if r.id == "counter-subset-grant" {
                return true;
            }
            if grammar!(r"up to NUMBER target creatures", s)
                || grammar!(
                    r"\b(?:two|three|one or two) (?:other )?target creatures(?: you control)? (?:each )?(?:get|gain)\b",
                    s
                )
            {
                return false;
            }
            if s.contains("+1/+1 counter on each creature") {
                return has(s, &["each creature you control", "each creature target player controls"]);
            }
            let subject = s
                .split([',', '.', ':'])
                .find(|part| {
                    grammar!(r"TEAM", part) && has(part, &[" get ", " gets ", " have ", " has ", " gain ", " gains "])
                })
                .unwrap_or("");
            // Only the team itself may receive the buff; a cost or condition mentioning your team is insufficient.
            let buff = [" get ", " gets "]
                .iter()
                .filter_map(|v| subject.find(v))
                .min()
                .or_else(|| [" have ", " has ", " gain ", " gains "].iter().filter_map(|v| subject.rfind(v)).max());
            let Some(buff) = buff else {
                return false;
            };
            let team = &subject[..buff];
            let payoff = &subject[buff..];
            (grammar!(r"TEAM", team) || team.trim().starts_with("all "))
                && !has(
                    team,
                    &[
                        "target creature ",
                        "this creature",
                        "this token",
                        "~",
                        "equipped creature",
                        "enchanted creature",
                    ],
                )
                && has(
                    payoff,
                    &[
                        "get +",
                        "gets +",
                        "get an additional",
                        "double strike",
                        "flying",
                        "menace",
                        "trample",
                        "vigilance",
                        "first strike",
                        "deathtouch",
                        "fear",
                    ],
                )
        }
        "sac-outlet" => {
            activation && !self_sac && !activation_cost(full).is_some_and(|(cost, _)| sacrifices_only_tokens(cost))
        }
        "drain" if r.id == "extort-drain" => true,
        "drain" if r.id == "drain-damage-equal" => {
            // "That much damage to each other opponent" drains the table, though combat damage sets it off.
            if grammar!(r"\bdeals? that much damage to each other opponent\b", s) {
                return repeat && !self_sac;
            }
            !s.contains("combat damage") && (repeat && !self_sac || s.contains("each opponent"))
        }
        "drain" => {
            !s.contains("prevent that damage")
                && !has(
                    s,
                    &[
                        "combat damage",
                        "damage to any target",
                        "damage to target creature",
                        "damage to you",
                        "whenever an opponent loses",
                        "whenever a player loses",
                    ],
                )
                && (repeat || s.contains("each opponent"))
        }
        "lifegain" => {
            if r.id == "extort-lifegain" {
                return true;
            }
            // A land's one life as it enters is incidental.
            if land && grammar!(LAND_ONE_LIFE, full) {
                return false;
            }
            if creates(s, "food") {
                return repeat && !self_sac && !spell;
            }
            if s.contains("\"when this") || s.contains("\"whenever this") {
                return false;
            }
            if s.contains("double") && s.contains("life total") {
                return true;
            }
            if s.contains("lifelink") {
                return !spell
                    && (!s.contains("until end of turn") || activation)
                    && (grant
                        || grammar!(SELF_LIFELINK, s)
                        || !has(s, &["gain", "has", "have"]) && s.split(", ").any(|w| w == "lifelink"));
            }
            if repeat && has(s, &["target player gains", "target opponent gains"]) {
                return true;
            }
            if !has(
                full,
                &[
                    "you gain",
                    "you may gain",
                    "its controller gains",
                    "you've gained",
                    "you gained",
                    "whenever you gain",
                ],
            ) {
                return false;
            }
            (repeat && !self_sac)
                || !has(
                    s,
                    &[
                        "destroy",
                        "exile target",
                        "search your library",
                        "look at",
                        "draw a card",
                        "put it into your hand",
                    ],
                ) && (!spell
                    || s.contains("life lost this way")
                    || s.contains("gain x")
                    || s.contains("gain 7")
                    || s.starts_with("you gain"))
        }
        "counters" => {
            // Time counters are bookkeeping (convention 4).
            if grammar!(
                r"\b(?:a|an|another|one|two|three|four|five|six|seven|x|that many|of|each|with a|more) time counters?\b",
                s
            ) && !has(s, &["+1/+1", "-1/-1", "proliferate"])
            {
                return false;
            }
            if r.id == "counter-double" || r.id == "counter-entry" {
                return true;
            }
            // A bounty counter only marks a creature.
            if s.contains("bounty counter") && !has(s, &["+1/+1", "proliferate"]) {
                return false;
            }
            // One counter on the creature a one-time effect just returned rides on the reanimation (Kardur's).
            let first = c.raw.name.split([' ', ',']).next().unwrap_or("").to_lowercase();
            if (grammar!(
                r"^(?:[ivx, ]+ — )?put (?:a|an additional) \+1/\+1 counter on (?:it|that creature|~|this creature)\b",
                s
            ) || s.starts_with(&format!("put a +1/+1 counter on {first}")))
                && (spell || grammar!(r"^(?:[ivx]+(?:, [ivx]+)* — |exhaust )", full))
                && grammar!(
                    r"\b(?:return|put) [^.]*?\bcreature\b[^.]*?\bcards?\b[^.]*?\b(?:to|onto) the battlefield\b",
                    full
                )
            {
                return false;
            }
            // Explore puts a +1/+1 counter or a land in hand: counters when it repeats, not once as a creature enters.
            if r.id == "explore" {
                return !spell
                    && !self_sac
                    && (repeat || full.contains("would explore") && s.contains("explores again"));
            }
            if r.id == "minus-put" {
                return true;
            }
            // -1/-1 counters count only when an opponent's creature can get them, not as your own cost or drawback.
            if s.contains("-1/-1 counter") && !has(s, &["+1/+1", "proliferate"]) {
                let chosen =
                    s.contains("-1/-1 counters on it") && c.text.to_lowercase().contains("choose target creature");
                return (chosen || grammar!(MINUS_PUT, s)) && !grammar!(MINUS_PUT_NOT, s);
            }
            // A stun counter is a lock (`stax`), so only the other counters on the sentence can make `counters`.
            if s.contains("stun counter") {
                let rest = s.replace("stun counters", "").replace("stun counter", "");
                if !has(&rest, &["counter", "proliferate", "backup", "bolster", "support", "adapt", "awaken", "amass"]) {
                    return false;
                }
            }
            if s.contains("proliferate") {
                return true;
            }
            // A +1/+1 counter on the creature about to fight serves the fight: a rider on the spell, like a pump.
            if spell && grammar!(r"\bfights?\b", full) {
                return false;
            }
            if s.contains("amass") || creates(s, "map") {
                return repeat && !self_sac && !spell;
            }
            let effect = s;
            // Zone-change annotations are bookkeeping, independent of the counter's name.
            // "Each creature you control with a +1/+1 counter on it" names the targets, not an annotation.
            if has(effect, &["with a ", "with an "])
                && effect.contains("counter on it")
                && !grammar!(r"counters? on each [^.]*? with (?:a|an) [^.]*?counter on (?:it|them)", effect)
            {
                return false;
            }
            if !has(
                effect,
                &[
                    "+1/+1",
                    "-1/-1",
                    "target creature",
                    "target artifact",
                    "target permanent",
                    "oil counter",
                    "on each",
                    "on another",
                    "backup",
                    "bolster",
                    "support",
                    "adapt",
                    "awaken",
                    "connive",
                    "dethrone",
                    "mentor",
                    "evolve",
                    "training",
                ],
            ) {
                return false;
            }
            if !repeat && has(effect, &["on this creature", "on ~"]) && !has(effect, &["target", "on each", "instead"])
            {
                return false;
            }
            if s.contains("charge counter")
                && !has(s, &["counter on target artifact", "counter on another", "counter on each artifact"])
            {
                return false;
            }
            !has(s, &["enters with", "enters the battlefield with", "put ~'s counters", "put this creature's counters"])
                && !(spell && full.contains("if it's a creature") && has(full, &["hexproof", "indestructible"]))
                && (has(
                    s,
                    &[
                        "+1/+1",
                        "-1/-1",
                        "proliferate",
                        "backup",
                        "bolster",
                        "support",
                        "adapt",
                        "awaken",
                        "connive",
                        "dethrone",
                        "mentor",
                        "evolve",
                        "training",
                        "target creature",
                        "target artifact",
                        "on each",
                        "on another",
                    ],
                ) || repeat)
        }
        "extra-phase" => true,
        // "It" or "that creature" gains double strike: the attacker of a trigger on another creature, or a target named
        // earlier on the card (Rafiq of the Many, Reyav, Violent Urge).
        "evasion"
            if r.id == "double-strike-grant"
                && !grammar!(r"\btarget [^.]*?\bdouble strike\b", s)
                && grammar!(r"\b(?:it|that creature) (?:gains?|has)\b[^.]*?\bdouble strike\b", s) =>
        {
            (grammar!(DOUBLE_STRIKE_TRIGGER, full)
                || s.contains("that creature")
                    && grammar!(
                        r"\btarget (?:[a-z-]+ )*creature\b[^.]*\.[^.]*\bthat creature\b",
                        &c.text.to_lowercase()
                    ))
                && !has(full, &["an opponent controls", "opponents control", "defending player controls"])
        }
        // One enchanted blocker is a restriction on it, not evasion for your team.
        "evasion" if r.id == "cant-block-yours" => !s.contains("enchanted creature"),
        // The grant must go to another creature: not "this creature" (a self grant) and not an opponent's creature.
        "evasion" if r.id == "landwalk-grant" || r.id == "double-strike-grant" => {
            // A grant the card makes to itself (Camato Scout, Veldrane of Sengir) is not a grant to another creature.
            let own = grammar!(
                r"(?:~|this creature|it) (?:gets [^.]*? and )?(?:gains?|has)\b|^[a-z-]+ gets [^.]*? and gains\b",
                s
            );
            !(own && !has(s, &["target", "other ", "equipped", "enchanted", "creatures"]))
                && !has(s, &["an opponent controls", "opponents control", "defending player controls"])
        }
        "evasion" => (grant || s.starts_with("all ")) && keyword_grant(s) && !s.contains("can't attack"),
        "stax" if r.id == "stun-lock" => stun_lock(s),
        "stax" if r.id == "freeze-lock" => repeatable_freeze(full, typ),
        // Ruling 21: a lasting freeze that happens once is no standing lock.
        "stax" if grammar!(LASTING_FREEZE, s) && !repeatable_freeze(full, typ) => false,
        "stax" if r.id != "restriction" => true,
        "stax" => {
            // A tax on your own spells only is a drawback (the Leeches).
            if grammar!(r"\bspells you cast[^.]*?\bcost [^.]*?\bmore\b", s) && !s.contains("opponent") {
                return false;
            }
            // A one-turn lock is `protection`, and one missed untap step is no lock: the restriction must still read in
            // what is left without them.
            let one_shot = |x: &str| turn_lock(x) || grammar!(ONE_UNTAP, x);
            if one_shot(s) {
                let standing: Vec<&str> = s.split(". ").filter(|sentence| !one_shot(sentence)).collect();
                if !grammar!(RESTRICTION, &standing.join(". ")) {
                    return false;
                }
            }
            !(s.contains("cost") && s.contains("less"))
                && !s.contains("this spell")
                && !s.contains("~ can't")
                && !s.contains("this creature can't")
                && !s.contains("you can't")
                && !s.contains("unless you")
        }
        _ => false,
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Override {
    pub name: String,
    pub roles: Vec<String>,
    /// role -> sub-tags, for roles of `roles`
    #[serde(default)]
    pub sub_tags: BTreeMap<String, Vec<String>>,
    pub note: String,
}
/// A per-role correction of the rules' answer for one card: `remove` roles must be present, `add` roles absent, and
/// `sub_tags` replaces the sub-tags of a role the card has afterwards (an empty list clears them). Every other role
/// keeps its rule evidence, and `needs_llm` and `route` are untouched.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub name: String,
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub remove: Vec<String>,
    #[serde(default)]
    pub sub_tags: BTreeMap<String, Vec<String>>,
    pub note: String,
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Overrides {
    #[serde(default)]
    card: Vec<Override>,
    #[serde(default)]
    patch: Vec<Patch>,
}
/// The one place that says where the hand overrides live: beside `oracle.json`. Both `roles --rules` and
/// `Index::load` (for the staleness fingerprint) read this file, so they always agree.
pub fn overrides_path(oracle: &Path) -> PathBuf {
    oracle.with_file_name("roles_overrides.toml")
}
/// The overrides text beside `oracle.json`; a missing file is an empty one.
pub fn read_overrides(oracle: &Path) -> Result<String, String> {
    let path = overrides_path(oracle);
    match std::fs::read_to_string(&path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Hand-given sub-tags, each known to the catalog's taxonomy (parsed once, when first needed) and not repeated; sorted.
fn hand_subs(
    index: &Index,
    taxonomy: &mut Option<Taxonomy>,
    what: &str,
    given: &BTreeMap<String, Vec<String>>,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let mut out = BTreeMap::new();
    for (role, subs) in given {
        if taxonomy.is_none() {
            *taxonomy = Some(Taxonomy::parse(index.taxonomy_text())?);
        }
        let taxonomy = taxonomy.as_ref().expect("parsed above");
        let mut sorted = subs.clone();
        sorted.sort();
        for s in &sorted {
            taxonomy.check_sub(role, s).map_err(|e| format!("{what}: {e}"))?;
        }
        if sorted.windows(2).any(|w| w[0] == w[1]) {
            return Err(format!("{what}: a sub-tag of {role} is given twice"));
        }
        out.insert(role.clone(), sorted);
    }
    Ok(out)
}

/// The hand overrides as assignments by Oracle id (source `Override`, no line evidence). Each must name one deck card.
pub fn overrides(index: &Index, text: &str) -> Result<BTreeMap<String, Assignment>, String> {
    let parsed: Overrides = toml::from_str(text).map_err(|e| format!("roles_overrides.toml: {e}"))?;
    let mut out = BTreeMap::new();
    let mut taxonomy = None;
    for o in parsed.card {
        if o.note.trim().is_empty()
            || o.roles.len() > 4
            || o.roles.iter().collect::<BTreeSet<_>>().len() != o.roles.len()
        {
            return Err(format!("invalid override for {}: need a note and at most four unique roles", o.name));
        }
        for r in &o.roles {
            check_role(r)?;
        }
        let what = format!("override for {}", o.name);
        let mut sub_tags = hand_subs(index, &mut taxonomy, &what, &o.sub_tags)?;
        if let Some(r) = sub_tags.keys().find(|r| !o.roles.contains(r)) {
            return Err(format!("{what}: sub-tags for '{r}', which is not one of its roles"));
        }
        sub_tags.retain(|_, subs| !subs.is_empty());
        let ids = index.lookup(&o.name);
        if ids.len() != 1 {
            return Err(format!("override '{}' resolves to {} cards; use an unambiguous full name", o.name, ids.len()));
        }
        let card = &index.cards[ids[0] as usize];
        if !is_deck_card(card) {
            return Err(format!("override '{}' is not a deck card", o.name));
        }
        let id = card.raw.oracle_id.clone();
        if out.contains_key(&id) {
            return Err(format!("duplicate override for {}", o.name));
        }
        let evidence = o
            .roles
            .iter()
            .map(|r| {
                (
                    r.clone(),
                    Evidence { source: Source::Override, certain: false, rule: o.note.clone(), face: None, line: None },
                )
            })
            .collect();
        out.insert(
            id,
            Assignment {
                primary: o.roles.first().cloned().unwrap_or_default(),
                roles: o.roles,
                evidence,
                needs_llm: false,
                route: vec![],
                llm_failed: false,
                sub_tags,
            },
        );
    }
    Ok(out)
}

/// The per-role patches of `text` as (Oracle id, patch), each naming one deck card with no full override of its own.
pub fn patches(
    index: &Index,
    text: &str,
    overrides: &BTreeMap<String, Assignment>,
) -> Result<Vec<(String, Patch)>, String> {
    let parsed: Overrides = toml::from_str(text).map_err(|e| format!("roles_overrides.toml: {e}"))?;
    let mut seen = BTreeSet::new();
    let mut out = vec![];
    let mut taxonomy = None;
    for mut p in parsed.patch {
        let uniq = |v: &Vec<String>| v.iter().collect::<BTreeSet<_>>().len() == v.len();
        if p.note.trim().is_empty()
            || (p.add.is_empty() && p.remove.is_empty() && p.sub_tags.is_empty())
            || !uniq(&p.add)
            || !uniq(&p.remove)
            || p.add.iter().any(|r| p.remove.contains(r))
            || p.sub_tags.keys().any(|r| p.remove.contains(r))
        {
            return Err(format!(
                "invalid patch for {}: need a note, at least one role or sub-tag change, and no role twice",
                p.name
            ));
        }
        for r in p.add.iter().chain(&p.remove) {
            check_role(r)?;
        }
        p.sub_tags = hand_subs(index, &mut taxonomy, &format!("patch for {}", p.name), &p.sub_tags)?;
        let ids = index.lookup(&p.name);
        if ids.len() != 1 {
            return Err(format!("patch '{}' resolves to {} cards; use an unambiguous full name", p.name, ids.len()));
        }
        let card = &index.cards[ids[0] as usize];
        if !is_deck_card(card) {
            return Err(format!("patch '{}' is not a deck card", p.name));
        }
        let id = card.raw.oracle_id.clone();
        if overrides.contains_key(&id) {
            return Err(format!("patch '{}' and a full override name the same card", p.name));
        }
        if !seen.insert(id.clone()) {
            return Err(format!("duplicate patch for {}", p.name));
        }
        out.push((id, p));
    }
    Ok(out)
}

/// Apply the patches to the rules' assignments. A patch that no longer fits its card (a role to remove that the rules no
/// longer give, a role to add that they already give, a certain role, more than four roles) is an error, so a rule
/// change that makes a patch stale is noticed, not silently ignored.
pub fn apply_patches(map: &mut RoleMap, patches: &[(String, Patch)]) -> Result<(), String> {
    for (id, p) in patches {
        let a = map.cards.get_mut(id).ok_or_else(|| format!("patch '{}': no rule assignment for the card", p.name))?;
        for r in &p.remove {
            let Some(e) = a.evidence.get(r).filter(|_| a.roles.contains(r)) else {
                return Err(format!("patch '{}': the rules no longer give '{r}'; drop or update the patch", p.name));
            };
            if e.certain {
                return Err(format!("patch '{}': '{r}' is certain; use a full override", p.name));
            }
        }
        for r in &p.add {
            if a.roles.contains(r) {
                return Err(format!("patch '{}': the rules already give '{r}'; drop or update the patch", p.name));
            }
        }
        for (r, subs) in &p.sub_tags {
            if !a.roles.contains(r) && !p.add.contains(r) {
                return Err(format!("patch '{}': sub-tags for '{r}', which the card does not have", p.name));
            }
            if !p.add.contains(r) && a.sub_tags.get(r).map_or(&[][..], Vec::as_slice) == subs.as_slice() {
                return Err(format!(
                    "patch '{}': the rules already give those sub-tags of '{r}'; drop or update the patch",
                    p.name
                ));
            }
        }
        a.roles.retain(|r| !p.remove.contains(r));
        for r in &p.remove {
            a.evidence.remove(r);
            a.sub_tags.remove(r);
        }
        for r in &p.add {
            a.roles.push(r.clone());
            a.evidence.insert(
                r.clone(),
                Evidence { source: Source::Override, certain: false, rule: p.note.clone(), face: None, line: None },
            );
        }
        if a.roles.len() > 4 {
            return Err(format!("patch '{}': the result has {} roles, at most four are allowed", p.name, a.roles.len()));
        }
        for (r, subs) in &p.sub_tags {
            if subs.is_empty() {
                a.sub_tags.remove(r);
            } else {
                a.sub_tags.insert(r.clone(), subs.clone());
            }
        }
        a.primary = a.roles.first().cloned().unwrap_or_default();
    }
    Ok(())
}

pub fn generate(index: &Index, overrides_text: &str) -> Result<RoleMap, String> {
    if index.sync_fnv.as_ref().is_some_and(|hash| *hash != index.oracle_fnv) {
        return Err(
            "Oracle fingerprint differs from sync.lock; run `cardgen bulk-sync`, then `cardgen roles --rules`".into()
        );
    }
    let classifier = Classifier::new()?;
    let mut result = RoleMap {
        meta: RoleMeta {
            taxonomy: index.taxonomy_fnv.clone(),
            rules_fnv: rules_hash(overrides_text.as_bytes()),
            oracle_fnv: index.oracle_fnv.clone(),
            count: index.cards.iter().filter(|c| is_deck_card(c)).count(),
            prompt_fnv: String::new(),
            model: String::new(),
            table_fnv: String::new(), // filled in by bytes()
        },
        cards: BTreeMap::new(),
    };
    for c in index.cards.iter().filter(|c| is_deck_card(c)) {
        result.insert(c.raw.oracle_id.clone(), classifier.classify(c)?);
    }
    let ovr = overrides(index, overrides_text)?;
    apply_patches(&mut result, &patches(index, overrides_text, &ovr)?)?;
    result.cards.extend(ovr);
    Ok(result)
}

/// Read a table, refusing one whose card bytes do not match `meta.table_fnv` (a hand edit or a truncated write).
pub fn load(path: &Path) -> Result<RoleMap, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}; run `cardgen roles --rules`", path.display()))?;
    let (meta, end) = parse_meta(&bytes)?;
    if table_digest(&meta, &bytes[end..]) != meta.table_fnv {
        return Err(format!("{}: damaged card table or metadata; run `cardgen roles --rules`", path.display()));
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}; run `cardgen roles --rules`", path.display()))
}
pub fn bytes(map: &RoleMap) -> Result<Vec<u8>, String> {
    // The hash covers the bytes after the metadata object, so it is written over a fixed-width placeholder.
    let mut marked = map.clone();
    marked.meta.table_fnv = "0".repeat(16);
    let mut out = serde_json::to_vec_pretty(&marked).map_err(|e| e.to_string())?;
    out.push(b'\n');
    let (_, end) = parse_meta(&out)?;
    let hash = table_digest(&marked.meta, &out[end..]);
    let at = out[..end].windows(16).rposition(|w| w == b"0000000000000000").ok_or("meta placeholder")?;
    out[at..at + 16].copy_from_slice(hash.as_bytes());
    Ok(out)
}
fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(Default)]
struct Options {
    mode: String,
    dir: Option<PathBuf>,
    gold: Option<PathBuf>,
    json: bool,
    name: Option<String>,
    seed: Option<u64>,
    n: Option<usize>,
    rule: Option<String>,
    certain: bool,
    limit: Option<usize>,
    ids: Option<PathBuf>,
    only_routed: bool,
    batch: Option<usize>,
    dry_run: bool,
    endpoint: Option<String>,
    model: Option<String>,
    pending: bool,
    stage: Option<String>,
    routes: Vec<RouteReason>,
    no_think: bool,
    include_not_legal: bool,
    legal_only: bool,
}
fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        i += 1;
        match a {
            "--rules" | "--validate" | "--stats" | "--show" | "--audit" | "--lint" | "--llm" | "--merge" => {
                if !o.mode.is_empty() {
                    return Err(concat!(
                        "roles: choose exactly one of --rules, --llm, --merge, --validate, --stats, --show NAME, ",
                        "--audit, --lint"
                    )
                    .into());
                }
                o.mode = a.into();
                if a == "--show" {
                    let v = args.get(i).filter(|s| !s.starts_with("--")).ok_or("--show needs a name")?;
                    o.name = Some(v.clone());
                    i += 1;
                }
            }
            "--seed" | "--n" | "--rule" => {
                let v = args.get(i).ok_or_else(|| format!("{a} needs a value"))?;
                match a {
                    "--seed" if o.seed.is_none() => o.seed = Some(v.parse().map_err(|_| "invalid audit seed")?),
                    "--n" if o.n.is_none() => o.n = Some(v.parse().map_err(|_| "invalid audit size")?),
                    "--rule" if o.rule.is_none() && RULES.iter().any(|r| r.id == v) => o.rule = Some(v.clone()),
                    _ => return Err(format!("invalid or repeated {a}")),
                }
                i += 1;
            }
            "--only-routed" if !o.only_routed => o.only_routed = true,
            "--dry-run" if !o.dry_run => o.dry_run = true,
            "--pending" if !o.pending => o.pending = true,
            "--no-think" if !o.no_think => o.no_think = true,
            "--include-not-legal" if !o.include_not_legal => o.include_not_legal = true,
            "--legal-only" if !o.legal_only => o.legal_only = true,
            "--routes" if o.routes.is_empty() => {
                let v = args.get(i).filter(|s| !s.starts_with("--")).ok_or("--routes needs a list")?;
                o.routes = v.split(',').map(RouteReason::parse).collect::<Result<_, _>>()?;
                i += 1;
            }
            "--limit" | "--batch" | "--ids" | "--endpoint" | "--model" | "--stage" => {
                let v = args.get(i).filter(|s| !s.starts_with("--")).ok_or_else(|| format!("{a} needs a value"))?;
                let number = || v.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(|| format!("invalid {a} '{v}'"));
                let repeated = || format!("{a} given twice");
                match a {
                    "--limit" if o.limit.is_none() => o.limit = Some(number()?),
                    "--batch" if o.batch.is_none() => o.batch = Some(number()?),
                    "--ids" if o.ids.is_none() => o.ids = Some(PathBuf::from(v)),
                    "--endpoint" if o.endpoint.is_none() => o.endpoint = Some(v.clone()),
                    "--model" if o.model.is_none() => o.model = Some(v.clone()),
                    "--stage" if o.stage.is_none() => o.stage = Some(v.clone()),
                    _ => return Err(repeated()),
                }
                i += 1;
            }
            "--certain" if !o.certain => o.certain = true,
            "--json" if !o.json => o.json = true,
            "--data-dir" | "--gold" => {
                let v = args.get(i).filter(|s| !s.starts_with("--")).ok_or_else(|| format!("{a} needs a path"))?;
                let slot = if a == "--gold" { &mut o.gold } else { &mut o.dir };
                if slot.is_some() {
                    return Err(format!("{a} given twice"));
                }
                *slot = Some(PathBuf::from(v));
                i += 1;
            }
            _ => return Err(format!("unknown roles argument '{a}'")),
        }
    }
    let llm_flag = o.limit.is_some()
        || o.ids.is_some()
        || o.only_routed
        || o.batch.is_some()
        || o.dry_run
        || o.endpoint.is_some()
        || !o.routes.is_empty()
        || o.include_not_legal
        || o.legal_only;
    if o.include_not_legal && o.legal_only {
        return Err("roles: --legal-only (the default) and --include-not-legal exclude each other".into());
    }
    if llm_flag && o.mode != "--llm"
        || o.no_think && !["--llm", "--merge"].contains(&o.mode.as_str())
        || o.model.is_some() && !["--llm", "--merge"].contains(&o.mode.as_str())
        || o.pending && !["--llm", "--merge"].contains(&o.mode.as_str())
        || o.stage.as_ref().is_some_and(|s| o.mode != "--validate" || !["rules", "merged"].contains(&s.as_str()))
    {
        return Err(concat!(
            "roles: --llm takes [--limit N] [--ids FILE] [--only-routed] [--routes A,B] [--legal-only | --include-not-legal] ",
            "[--batch N] [--dry-run] [--endpoint URL] [--model ID] [--pending] [--no-think]; --merge takes ",
            "[--model ID] [--pending] [--no-think]; --validate takes [--stage rules|merged]"
        )
        .into());
    }
    if o.mode.is_empty()
        || o.gold.is_some() && o.mode != "--validate"
        || o.json && o.mode != "--validate"
        || (o.seed.is_some() || o.n.is_some() || o.rule.is_some() || o.certain) && o.mode != "--audit"
    {
        return Err(concat!(
            "roles: choose --rules, --llm, --merge, --show NAME, --stats, --lint, ",
            "--validate [--gold PATH] [--json] [--stage rules|merged], ",
            "or --audit [--seed N] [--n N] [--rule ID] [--certain]"
        )
        .into());
    }
    Ok(o)
}

/// Stable seeded sampling without replacement, independent of catalog order and saved overrides.
/// SplitMix64 mixes a fixed FNV-1a Oracle-id hash; no shared engine RNG or platform hash state.
pub fn audit(
    index: &Index,
    gold: &str,
    seed: u64,
    n: usize,
    rule: Option<&str>,
    certain_only: bool,
) -> Result<String, String> {
    if n == 0 {
        return Err("audit size must be positive".into());
    }
    if rule.is_some_and(|id| !RULES.iter().any(|r| r.id == id)) {
        return Err("unknown audit rule".into());
    }
    let gold: Gold = toml::from_str(gold).map_err(|e| format!("gold: {e}"))?;
    let excluded: BTreeSet<_> = gold.card.iter().map(|c| c.oracle_id.as_str()).collect();
    let key = |id: &str| {
        let h = id.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3));
        let mut z = (h ^ seed).wrapping_add(0x9e3779b97f4a7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    };
    let mut cards: Vec<_> = index
        .cards
        .iter()
        .filter(|c| is_deck_card(c) && c.legal == Legal::Legal && !excluded.contains(c.raw.oracle_id.as_str()))
        .collect();
    cards.sort_by_key(|c| (key(&c.raw.oracle_id), &c.raw.oracle_id));
    let classifier = Classifier::new()?;
    let mut out = format!(
        "AUDIT seed={seed} requested={n} rule={} certain_only={certain_only} (legal, gold excluded)\n",
        rule.unwrap_or("all")
    );
    let (mut shown, mut assignments, mut finals, mut final_assignments) = (0, 0, 0, 0);
    for c in cards {
        let a = classifier.classify(c)?;
        if !a.evidence.values().any(|e| rule.is_none_or(|id| e.rule == id) && (!certain_only || e.certain))
            && (rule.is_some() || certain_only)
        {
            continue;
        }
        shown += 1;
        assignments += a.roles.len();
        finals += usize::from(!a.needs_llm);
        if !a.needs_llm {
            final_assignments += a.roles.len();
        }
        let _ = writeln!(out, "\n[{shown}] {} | {} | {}", c.raw.name, c.raw.oracle_id, c.raw.type_line);
        for (face, line) in c.lines() {
            let _ = writeln!(out, "  Oracle face={face:?}: {line}");
        }
        let _ = writeln!(out, "  roles: {} | needs_llm={}", a.roles.join(", "), a.needs_llm);
        let _ = writeln!(out, "  route: {:?}", a.route);
        for r in &a.roles {
            let e = &a.evidence[r];
            let _ = writeln!(out, "    {r}: {} certain={} face={:?} line={:?}", e.rule, e.certain, e.face, e.line);
        }
        if shown == n {
            break;
        }
    }
    let _ = writeln!(
        out,
        "\nSHOWN {shown} cards, {assignments} assignments; rules-final {finals} cards, {final_assignments} assignments"
    );
    Ok(out)
}

const SPARSE_NEW: &str = "A printed wording of a 2026-12-22 role that few cards use.";
const SPARSE_AUDIT: &str = "A printed wording from the 2026-12-23 audit, rulings or review that few cards use.";
/// Rare alternatives are frozen here with semantic reasons; new sparse alternatives fail lint.
const EXCEPTIONS: &[(&str, &str)] = &[
    (
        r"target (?:creature|permanent).s controller sacrifices it",
        concat!(
            "C12 requires a controlled object's edict to remain removal when compensation tokens are rejected; ",
            "ordinary player edicts require a quantity and cannot resolve this targeted pronoun."
        ),
    ),
    (
        r"double all damage that sources you control",
        "Frozen whole-team damage multiplier; narrow finisher hint always routed.",
    ),
    (
        r"each creature[^.]*loses all abilities[^.]*1/1",
        "Frozen mass base-stat replacement; distinct from targeted shrink.",
    ),
    (
        r"exile any number of cards from your hand[^.]*[.,] (?:then )?(?:draw|put) that many",
        "C17: a hand filter that nets no cards (one catalog card); selection, never draw.",
    ),
    (r"return (?:~|this creature) and another target", "Frozen paired self/opponent bounce; separate object ordering."),
    (r"chosen creatures fight", "Frozen non-targeted fight wording; needs removal review."),
    (
        r"exile[^.]*creature you own.*?put both cards onto the battlefield",
        "Frozen two-card exile-return wording; blink destination is explicit.",
    ),
    (
        r"put an indestructible counter on each",
        "Frozen durable team protection; counters also requires same-line review.",
    ),
    (r"you have protection", "Frozen player protection grant rather than a self creature keyword."),
    (
        r"controller reveals their hand, then discards",
        "Frozen reveal/discard subject elision; direct opposing discard.",
    ),
    (
        r"choose target [^.]*card in your graveyard.*?return it to your hand",
        "Frozen target chosen before pronoun return; recursion always routed.",
    ),
    (r"graveyard[^.]*put it into your library", "Frozen pronoun library recursion; source must be checked."),
    (r"return all [^.]*cards in graveyards[^.]*hands", "Frozen symmetric graveyard-to-hand recursion; not a wipe."),
    (
        r"(?:creature|permanent) card in your graveyard.*?put it onto the battlefield",
        concat!(
            "C4 requires the chosen card's type and source across sentences to distinguish recursion ",
            "from reanimation; pronoun-only destinations cannot establish either."
        ),
    ),
    (r"return from your graveyard to the battlefield", "Frozen destination-first reanimation object ordering."),
    (
        r"opponent sacrifices a nontoken permanent[^.]*put that card onto the battlefield",
        "Frozen sacrifice-to-battlefield reuse; non-targeted object reference.",
    ),
    (r"deals damage equal [^.]*to the chosen player", "Frozen chosen-player damage; drain always routed."),
    (
        r"all [a-z]+s have (?:fear|flying|menace|shadow)",
        "Frozen universal tribal keyword grant; evasion always routed.",
    ),
    (
        r"if an opponent[^.]*would put a land[^.]*then sacrifices a land",
        "Frozen land replacement restriction; stax always routed.",
    ),
    (r"controller can't cast spells", "Frozen controller restriction; stax always routed."),
    (
        r"shuffle their library, that player puts a card from their hand",
        "Frozen shuffle-to-hand replacement restriction; stax always routed.",
    ),
    (r"each noncreature artifact loses all abilities", "Frozen static mass ability loss; stax always routed."),
    (
        r"\badds? an additional[^.]*\bany combination of colou?rs",
        "Land Auras that add two mana in any mix of colors (Dawn's Reflection, Market Festival); fixing as well as mana.",
    ),
    (
        r"\bexile up to [a-z]+ other target creatures from the battlefield and/or creature cards from graveyards",
        "One target list over the battlefield and graveyards (Angel of Serenity); removal, unlike a graveyard-only exile.",
    ),
    (
        r"\bshuffle (?:~|this [a-z]+) and target creature[^.]*into their owners.? libraries",
        "The source is shuffled away with its target (Floodpits Drowner); the other tuck wording reads its owner.",
    ),
    (
        r"\bfor each (?:[a-z]+ )?creature, its owner puts it on (?:their choice of )?the (?:top|bottom)(?: or bottom)? of their library",
        "Mass tuck where each owner chooses top or bottom (Aetherspouts); a wipe with no destroy, exile or return verb.",
    ),
    (
        r"\bchoose target card in a graveyard other than a basic land card",
        "The target is chosen one sentence before the exile (Extirpate, Surgical Extraction); graveyard hate.",
    ),
    (
        r"\beach (?:[a-z]+ )*attacking creature (?:gains?|has)\b[^.]*?\bdouble strike\b",
        "Double strike for each attacker of a kind (D\u{e1}in Ironfoot); neither a target nor a pronoun.",
    ),
    (r"deals? (?:[0-9]+|x) damage to another target (?:creature|planeswalker)", SPARSE_NEW),
    (r"\byou and [^.]*? each gain control of\b", SPARSE_NEW),
    (r"\bputs? (?:[^ .]+ ){0,9}?cards?\b[^.]*?\bonto the battlefield[^.]*?\bfrom (?:your|their) hand\b", SPARSE_NEW),
    (r"(?:^|, )(?:all )?creatures can.t attack this turn\b", SPARSE_NEW),
    (r"\bif (?:an opponent|a player|one or more opponents) would mill\b[^.]*?\binstead\b", SPARSE_NEW),
    (r"\bgive each player\b[^.]*?\brad counters?\b", SPARSE_NEW),
    (r"\bputs? the (?:top|bottom) [^.]*?cards? of their library into their graveyard", SPARSE_NEW),
    (r"\bsearch target player.s library\b.*\binto that player.s graveyard\b", SPARSE_NEW),
    (
        r"\bchoose an? (?:creature|permanent) card and/or an? land card\b.*?\bputs? the chosen cards\b[^.]*?\bonto the battlefield\b",
        SPARSE_NEW,
    ),
    (r"\beach opponent must attack\b", SPARSE_NEW),
    // The 2026-12-23 audit and rulings: each is the only printed form of its wording.
    (
        r"\btarget creature you control deals x damage to (?:any other target|another target (?:creature|planeswalker|permanent))[^.]*?, where x is its power",
        SPARSE_AUDIT,
    ),
    (r"\bcards? in your graveyard (?:gain|gains|have|has) .[^\x22]*?\bcast this card\b", SPARSE_AUDIT),
    (
        r"\breturn to the battlefield (?:tapped )?all [^.]*?\bcreature\b[^.]*?cards? in (?:your|all) graveyards?",
        SPARSE_AUDIT,
    ),
    (r"\b(?:you|players) may spend mana as though it were mana of any (?:colou?r|type)(?=\.|$| and )", SPARSE_AUDIT),
    (
        r"\b(?:each player|each opponent|each other player) chooses (?:a|an|one) [^.]*?(?:\band|, then) sacrifices it\b",
        SPARSE_AUDIT,
    ),
    (
        r"\bfor each (?:player|opponent), choose [^.]*?(?:permanent|creature|land|artifact|enchantment)[^.]*\. those players sacrifice those\b",
        SPARSE_AUDIT,
    ),
    (r"\benchanted (?:creature|permanent).s controller sacrifices (?:a|an|one) ", SPARSE_AUDIT),
    (
        r"\byour opponents control [^.]*?\bgain \x22if this (?:creature|permanent) would die, exile it instead\b",
        SPARSE_AUDIT,
    ),
    (r"\bexile it (?:instead of putting it into a graveyard )?as it resolves\b", SPARSE_AUDIT),
    (
        r"\bwhenever (?:a|another) card is put into (?:a|an opponent.s) graveyard from anywhere, exile that card\b",
        SPARSE_AUDIT,
    ),
    (r"\btap all [^.]*\. they don.t untap during their controllers. untap steps?\b", SPARSE_AUDIT),
    (r"(?:^|\. )each [a-z]+ with [^.]*? doesn.t untap during its controller.s untap step\b", SPARSE_AUDIT),
    (r"^if a permanent with [^.]*? would untap during its controller.s untap step, remove\b", SPARSE_AUDIT),
    (
        r"\bfor as long as [^,.]*, [^.]*?\btarget [^.]*?\bdoesn.t untap during its controller.s untap step\b",
        SPARSE_AUDIT,
    ),
    (r"\bcreature gains \x22(?:~|this creature) doesn.t untap during your untap step if it has\b", SPARSE_AUDIT),
    (
        r"\btap [^.]*?target[^.]*\. (?:those [a-z]+ don't untap during [^.]*?|that [a-z]+ can't become untapped) for as long as\b",
        SPARSE_AUDIT,
    ),
    (
        r"\b(?:each player|each opponent|your opponents|opponents|players) can (?:cast spells|activate abilities)(?: and activate abilities)? only during their own turns\b",
        SPARSE_AUDIT,
    ),
    (r"\bmay cast target (?:[a-z-]+ )*?cards? in (?:a|your) graveyard\b", SPARSE_AUDIT),
    (r"\bvotes for [^.]*?\bcards? in your graveyard\. return [^.]*?to your hand\b", SPARSE_AUDIT),
    (
        r#"\bexiles all (?:artifact|enchantment|land)(?: and (?:artifact|enchantment|land))? cards from their graveyard[^\x22]*?\bputs all cards they exiled this way onto the battlefield\b"#,
        SPARSE_AUDIT,
    ),
    (
        r"\bcreature card is put into (?:a|an opponent.s) graveyard from anywhere, [^.]*\. if you do, put it onto the battlefield\b",
        SPARSE_AUDIT,
    ),
    (
        r"\b(?:look at|reveal) the top card of your library\. you may (?:reveal (?:it|that card) and )?put (?:it|that card) into your hand\b",
        SPARSE_AUDIT,
    ),
    (r"^• untap that (?:creature|land|permanent|artifact)\b", SPARSE_NEW),
    (
        r#"\btarget (?:players?|opponents?)\b[^"]*?\bcreatures? (?:they|those players) controls? attacks?\b[^.]*?\bif able\b"#,
        SPARSE_NEW,
    ),
    (r"\bcreatures of (?:the |a )?(?:creature type|colou?r) of your choice attacks?\b[^.]*?\bif able\b", SPARSE_NEW),
    (r#"\battacks?\b[^.]*?\bif able\b[^"]*?\bcan.t attack you\b"#, SPARSE_NEW),
    (
        r#"\bchoose (?:up to one )?target creature\b(?! you control)[^"]*?\b(?:the|that) creature gets -[0-9x]+/-[1-9x]"#,
        SPARSE_NEW,
    ),
    (
        r"\bdistribute (?:a|an|one|two|three|four|five|six|seven|eight|nine|ten|x|[0-9]+) -1/-1 counters? among [^.]*?\btarget creatures\b",
        SPARSE_NEW,
    ),
    (r"\bcounter on this creature and a -1/-1 counter on target creature\b", SPARSE_NEW),
    (r"\b(?:put|puts) that many -1/-1 counters? on (?:that creature|target|each)\b", SPARSE_NEW),
    (r"\band (?:a|an|one|two|x|[0-9]+) -1/-1 counters? on (?:another )?target creature\b", SPARSE_NEW),
    (
        r"\b(?:all|each) (?:other )?(?:[a-z-]+ )?creatures?\b(?! you control)[^.]*?\bgets? \+[0-9x]+/-(?:x|[1-9])",
        SPARSE_NEW,
    ),
    (r"\bif a creature dealt damage by [^,.]*? this turn died, put that card onto the battlefield\b", SPARSE_AUDIT),
    (r"^[0-9]+(?:[—–+-][0-9]*)? \| [^|]*?\breturn (?:that card|those cards) to your hand\b", SPARSE_AUDIT),
    (r"\bcards? of your graveyard\b[^.]*\. [^.]*?\bput the (?:other|rest)(?: one)? into your hand\b", SPARSE_AUDIT),
    (
        r"\bwhenever [^,.]*?\b(?:permanent|artifact|enchantment|land)s? [^,.]*?(?:is|are) put into (?:a|your) graveyard from the battlefield, (?:you may )?return (?:that card|it) to (?:its owner.s|your) hand\b",
        SPARSE_AUDIT,
    ),
    (r"\beach player reveals the top card of their library\b[^.]*?\bthen puts it into their hand\b", SPARSE_AUDIT),
    (
        r"\byou and [^.]*? each reveal the top card of your library\.[^\x22]*?\byou each put the card you revealed into your hand\b",
        SPARSE_AUDIT,
    ),
    (
        r"\b(?:each player|each opponent|each other player|target opponent|target player) chooses (?:a|an|one) [^.]*?(?:\band|, then) sacrifices it\b",
        SPARSE_AUDIT,
    ),
    (r"\benchanted creature.s controller, that player sacrifices that creature\b", SPARSE_AUDIT),
    (r"\bchoose a creature that player controls\b[^\x22]*?\bthat player sacrifices those creatures\b", SPARSE_AUDIT),
];

fn alternatives(pattern: &str) -> Vec<&str> {
    let (mut depth, mut class, mut escaped, mut start) = (0usize, false, false, 0);
    let mut out = vec![];
    for (i, ch) in pattern.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '[' => class = true,
            ']' => class = false,
            '(' if !class => depth += 1,
            ')' if !class => depth -= 1,
            '|' if !class && depth == 0 => {
                out.push(&pattern[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&pattern[start..]);
    out
}
pub fn lint(index: &Index) -> Result<(String, bool), String> {
    let mut out =
        String::from("RULE ALTERNATIVES matching fewer than 3 catalog cards\nrule\tcount\talternative\treason\n");
    let mut passed = true;
    let lines: Vec<Vec<String>> = index
        .cards
        .iter()
        .filter(|c| is_deck_card(c))
        .map(|c| c.lines().iter().map(|(_, line)| normalize(c, line)).collect())
        .collect();
    for rule in RULES {
        for alternative in alternatives(rule.pattern) {
            let re = regex(alternative)?;
            let count = lines
                .iter()
                .filter(|lines| {
                    lines.iter().any(|line| line.len() <= MAX_LINE_BYTES && re.is_match(line).unwrap_or(false))
                })
                .count();
            if count >= 3 {
                continue;
            }
            let reason = EXCEPTIONS.iter().find(|(p, _)| *p == alternative).map(|(_, reason)| *reason);
            passed &= reason.is_some();
            let _ = writeln!(out, "{}\t{count}\t{alternative}\t{}", rule.id, reason.unwrap_or("UNDOCUMENTED"));
        }
    }
    let _ = writeln!(out, "{}", if passed { "PASS" } else { "FAIL: undocumented sparse alternatives" });
    Ok((out, passed))
}

/// Text and success are separate so a failing validation still prints its entire report before exiting nonzero.
pub fn command(project: &Project, args: &[String]) -> Result<(String, bool), String> {
    let o = options(args)?;
    let dir = knowledge::knowledge_dir(project, o.dir.as_deref())?;
    let mut index = Index::load(&dir.join("oracle.json"))?;
    // the taxonomy comes from the same bytes the index fingerprinted and `attach_roles` checks guards against
    if !dir.join("roles.toml").is_file() {
        return Err(format!("{}: no roles.toml beside the catalog", dir.join("roles.toml").display()));
    }
    let taxonomy = Taxonomy::parse(index.taxonomy_text())?;
    if o.mode == "--lint" {
        return lint(&index);
    }
    if o.mode == "--audit" {
        let gold = read(&project.data("knowledge/roles_gold.toml"))?;
        return Ok((audit(&index, &gold, o.seed.unwrap_or(0), o.n.unwrap_or(80), o.rule.as_deref(), o.certain)?, true));
    }
    let path = dir.join("roles.json");
    let oracle = dir.join("oracle.json");
    if o.mode == "--rules" {
        let map = generate(&index, &read_overrides(&oracle)?)?;
        let data = bytes(&map)?;
        let tmp = dir.join(format!("roles.{}.tmp", std::process::id()));
        std::fs::write(&tmp, data).map_err(|e| format!("{}: {e}", tmp.display()))?;
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("{}: {e}", path.display()));
        }
        let s = stats(&index, &map);
        return Ok((format!("wrote {} ({} cards)\n{}", path.display(), map.len(), s.text()), true));
    }
    if o.mode == "--llm" {
        let opts = crate::llm::LlmOptions {
            limit: o.limit,
            ids: o.ids,
            only_routed: o.only_routed,
            batch: o.batch.unwrap_or(crate::llm::DEFAULT_BATCH),
            dry_run: o.dry_run,
            endpoint: o.endpoint.unwrap_or_else(|| crate::llm::DEFAULT_ENDPOINT.into()),
            model: o.model,
            pending: o.pending,
            routes: o.routes,
            no_think: o.no_think,
            include_not_legal: o.include_not_legal,
        };
        // The rules are generated only after the server has answered, so an unreachable one fails at once.
        let rules = || {
            let text = read_overrides(&oracle)?;
            Ok((generate(&index, &text)?, overrides(&index, &text)?.into_keys().collect()))
        };
        return crate::llm::run(&index, &taxonomy, &rules, &dir, &opts).map(|text| (text, true));
    }
    if o.mode == "--merge" {
        let text = read_overrides(&oracle)?;
        let mut rules = generate(&index, "")?;
        rules.meta.rules_fnv = rules_hash(text.as_bytes());
        let ovr = overrides(&index, &text)?;
        // a patch corrects the rules' answer, so it is applied before the LLM merge sees the card
        apply_patches(&mut rules, &patches(&index, &text, &ovr)?)?;
        return crate::llm::run_merge(&index, &taxonomy, &rules, &ovr, &dir, o.model.as_deref(), o.pending, o.no_think)
            .map(|text| (text, true));
    }
    let map = load(&path)?;
    index.attach_roles(&map)?;
    if o.mode == "--validate" {
        let gold = o.gold.unwrap_or_else(|| project.data("knowledge/roles_gold.toml"));
        // The rules stage is scored without hand overrides: a manual role set can never improve rule validation.
        let rules = generate(&index, "")?;
        let stage = o.stage.as_deref().unwrap_or("rules");
        let (scored, excluded) = if stage == "merged" {
            if map.meta.prompt_fnv.is_empty() {
                return Err("roles.json is a rules-only table; run `cardgen roles --merge` first".into());
            }
            // Override and patched cards are left out of the merged score, so a hand change never improves validation either.
            let text = read_overrides(&oracle)?;
            let ovr = overrides(&index, &text)?;
            let mut excluded: BTreeSet<String> = patches(&index, &text, &ovr)?.into_iter().map(|(id, _)| id).collect();
            excluded.extend(ovr.into_keys());
            (&map, excluded)
        } else {
            (&rules, BTreeSet::new())
        };
        let cache = if stage == "merged" { crate::llm::load_cache(&dir)? } else { Default::default() };
        let alone = |c: &Card| crate::llm::alone_roles(c, &taxonomy, &cache, &map.meta.prompt_fnv, &map.meta.model);
        let ctx = Scoring {
            scored,
            excluded: &excluded,
            stage,
            llm: Some(crate::llm::read_stats(&dir)),
            alone: (stage == "merged").then_some(&alone),
        };
        let report = validate_with(project, &index, &rules, &ctx, &read(&gold)?, &taxonomy)?;
        let passed = report.passed;
        return Ok((
            if o.json { format!("{}\n", serde_json::to_string_pretty(&report).unwrap()) } else { report.text() },
            passed,
        ));
    }
    if o.mode == "--stats" {
        return Ok((stats(&index, &map).text(), true));
    }
    let ids = index.lookup(o.name.as_deref().unwrap());
    if ids.is_empty() {
        return Err(format!("no card named '{}'", o.name.unwrap()));
    }
    let mut out = String::new();
    for &i in ids {
        let c = &index.cards[i as usize];
        if !is_deck_card(c) {
            let _ = writeln!(out, "{}: excluded from roles (not a deck card)", c.raw.name);
            continue;
        }
        let a = &map[&c.raw.oracle_id];
        let _ = writeln!(
            out,
            "{}\nroles: {}\nprimary: {}\nneeds_llm: {}{}",
            c.raw.name,
            a.labels().join(", "),
            a.primary,
            a.needs_llm,
            if a.llm_failed { " llm_failed=true" } else { "" }
        );
        let _ = writeln!(out, "route: {:?}", a.route);
        let lines = c.lines();
        for r in &a.roles {
            let e = &a.evidence[r];
            let _ = writeln!(
                out,
                "  {r}: {:?} {} certain={} face={:?} line={:?}",
                e.source, e.rule, e.certain, e.face, e.line
            );
            if let Some((_, text)) = e.line.and_then(|i| lines.get(i)) {
                let _ = writeln!(out, "    {text}");
            }
        }
    }
    Ok((out, true))
}

#[derive(Default, Serialize)]
pub struct Stats {
    pub total: usize,
    pub skipped: usize,
    pub needs_llm: usize,
    pub no_role: usize,
    pub per_role: BTreeMap<String, usize>,
    pub routing: BTreeMap<String, (usize, usize)>,
    pub route_causes: BTreeMap<String, usize>,
    pub legal_route_causes: BTreeMap<String, usize>,
    pub legal_route_exclusive: BTreeMap<String, usize>,
    pub legal_route_only: BTreeMap<String, usize>,
}
pub fn stats(index: &Index, map: &RoleMap) -> Stats {
    let causes = [
        RouteReason::UnknownLine,
        RouteReason::NoRole,
        RouteReason::RejectedHit,
        RouteReason::SameLine,
        RouteReason::RiskyRole,
        RouteReason::Overflow,
        RouteReason::RegexError,
    ];
    let counts = || causes.iter().map(|cause| (format!("{cause:?}"), 0)).collect();
    let mut s = Stats {
        route_causes: counts(),
        legal_route_causes: counts(),
        legal_route_exclusive: counts(),
        legal_route_only: counts(),
        per_role: IDS.iter().map(|r| (r.to_string(), 0)).collect(),
        ..Stats::default()
    };
    for c in &index.cards {
        if !is_deck_card(c) {
            s.skipped += 1;
            continue;
        }
        let a = &map[&c.raw.oracle_id];
        for cause in &a.route {
            *s.route_causes.entry(format!("{cause:?}")).or_default() += 1;
            if c.legal == Legal::Legal {
                *s.legal_route_causes.entry(format!("{cause:?}")).or_default() += 1;
            }
        }
        if c.legal == Legal::Legal {
            if let Some(first) = a.route.first() {
                *s.legal_route_exclusive.entry(format!("{first:?}")).or_default() += 1;
                if a.route.len() == 1 {
                    *s.legal_route_only.entry(format!("{first:?}")).or_default() += 1;
                }
            }
        }
        s.total += 1;
        s.needs_llm += usize::from(a.needs_llm);
        s.no_role += usize::from(a.roles.is_empty());
        for r in &a.roles {
            *s.per_role.entry(r.clone()).or_default() += 1;
        }
        let group = s.routing.entry(format!("{} / {}", c.legal.as_str(), c.raw.layout)).or_default();
        group.0 += 1;
        group.1 += usize::from(a.needs_llm);
    }
    s
}
impl Stats {
    pub fn text(&self) -> String {
        let mut s = format!("ROUTING: {} cards, {} needs_llm, {} no role\n", self.total, self.needs_llm, self.no_role);
        let _ = writeln!(s, "SKIPPED: {} Stickers/Attractions (not deck cards)", self.skipped);
        let legal: Vec<_> = self.routing.iter().filter(|(g, _)| g.starts_with("legal / ")).map(|(_, n)| n).collect();
        let legal_total: usize = legal.iter().map(|n| n.0).sum();
        let legal_llm: usize = legal.iter().map(|n| n.1).sum();
        let _ = writeln!(
            s,
            "LEGAL ROUTING: {legal_llm}/{legal_total} = {:.2}% needs_llm",
            100.0 * ratio(legal_llm, legal_total)
        );
        for (cause, count) in &self.legal_route_causes {
            let _ = writeln!(
                s,
                "  cause {cause}: {count} legal (overlapping), {} partition, {} sole cause",
                self.legal_route_exclusive.get(cause).unwrap_or(&0),
                self.legal_route_only.get(cause).unwrap_or(&0)
            );
        }
        for (r, n) in &self.per_role {
            let _ = writeln!(s, "  {r:<12} {n}");
        }
        for (g, (all, llm)) in &self.routing {
            let _ = writeln!(s, "  {g:<30} {llm:>6} / {all:<6} needs_llm");
        }
        s
    }
}

/// Fixed recall-only translation. A tag is not evidence for classification. Some engine tags encode an
/// approximation or an AI action, so expected pairs can conflict with the deck-building conventions.
/// Every tag in TAGS is reported with this mapping or the explicit unmapped reason below.
pub fn tag_roles(tag: &str, value: &serde_json::Value) -> (&'static [&'static str], &'static str) {
    let roles: &'static [&'static str] = match tag {
        "rem" | "edictetb" | "brushoff" | "primalmight" | "snuff" | "verdict" => &["removal"],
        "wipe" | "deluge" => &["wipe"],
        "ctr" | "ctrexile" | "denial" | "fierce" | "fon" | "lapse" | "misstep" | "offer" | "pact" | "remand"
        | "swan" | "undermine" => &["counter"],
        "tut" | "seal" | "top" | "gifts" | "intuition" | "threedreams" => &["tutor"],
        "rock" | "dork" | "lr" | "lrt" | "treas" | "fastmana" | "chromemox" | "moxd" | "led" | "grim" | "tomb"
        | "birgi" | "rishkar" | "jeska" => &["ramp"],
        "draw" | "fbdraw" | "drawcre" | "eng" | "eotdraw" | "enddraw" | "spelldraw" | "remora" | "rhystic"
        | "sphinx" | "clamp" | "adnaus" | "necro" | "onering" | "callring" | "citadel" => &["draw"],
        "rean" | "unearth" | "necromancer" | "suntitan" | "reenact" => &["reanimate"],
        "fill" if value.as_str() == Some("dispute") => &[],
        // Stitcher's Supplier mills; the other fills search or choose what goes to the graveyard.
        "dredge" => &["mill"],
        "fill" if value.as_str() == Some("stitcher") => &["mill"],
        "fill" => &["graveyard-fill"],
        "sac" => &["sac-outlet"],
        "bartist" | "drain" | "drainetb" | "wurmdrain" | "xdrain" | "gray" | "sheoA" => &["drain"],
        "prot" if value.as_str() == Some("blink") => &["blink"],
        "prot" | "mother" | "melira" | "helm" => &["protection"],
        "tok" | "mktok" | "tokatk" | "tokbig" | "tokdt" | "tokfly" | "toklife" | "tokp" | "tokpw" | "tokup"
        | "tokx" | "spelltok" | "spelltokfly" | "titan" | "rhys" | "populate" | "tithe" => &["tokens"],
        "anth" | "anthem2" | "anthemnh" | "pumpall" | "crusade" => &["anthem"],
        "lifelink" | "fblife" | "lh" => &["lifegain"],
        "prolif" | "prolif1" | "prolifall" | "pvprolif" | "upkprolif" | "ozolith" => &["counters"],
        "spellloot" => &["selection"],
        "discard1" | "pwdiscard" => &["discard"],
        "clone" | "dualcaster" | "twinflame" | "mirror" | "panoptic" => &["copy"],
        "wisp" | "vkitten" => &["blink"],
        "witness" | "yawg" | "breach" | "loam" | "fbgrant" => &["recursion"],
        "assault" | "warleader" | "ralzarek" => &["extra-phase"],
        "passage" => &["evasion"],
        _ => &[],
    };
    if !roles.is_empty() {
        let reason = if tag == "prot" {
            "prot=blink maps to blink; other prot values map to protection"
        } else {
            "engine effect translated to the deck-building taxonomy"
        };
        return (roles, reason);
    }
    let reason = match tag {
        "fill" => {
            "fill=dispute is an additional-cost sacrifice (convention 2); fill=stitcher maps to mill, others to \
             graveyard-fill"
        }
        "xtutor" => "X-spell engine flag, not a library search; unmapped",
        "vaultping" => "damage to its own controller; not opposing drain",
        "c" | "oneclr" | "f" | "bounceland" | "rland" => {
            "mana/land metadata; does not by itself imply extra mana or multiple colours"
        }
        "fly" | "dt" | "haste" | "reach" | "trample" | "vig" | "fs" | "swampwalk" => {
            "printed self keyword; conventions exclude evasion/protection"
        }
        "bomb" | "pow" | "tgh" | "amt" | "tgt" | "kick" | "lose" | "selfdmg" | "rgain" | "rtok" => {
            "effect magnitude, target, cost or opponent compensation; not a main role"
        }
        "flash" | "free" | "freecmd" | "pactpay" | "phyU" | "fb" | "etb" | "needsac" | "nountap" | "ck" | "pain" => {
            "casting, timing or cost metadata; does not establish a role"
        }
        "human" | "warrior" | "wizard" | "rogue" | "shaman" | "knight" | "leg" | "aura" => {
            "type metadata, not a deck-building role"
        }
        _ => "engine hook/AI flag or narrow modifier; requires Oracle interpretation, no universal role implication",
    };
    (roles, reason)
}

#[derive(Default, Debug, Clone, Serialize)]
pub struct Score {
    pub tp: usize,
    pub fp: usize,
    pub missed: usize,
}
impl Score {
    pub fn precision(&self) -> f64 {
        ratio(self.tp, self.tp + self.fp)
    }
    pub fn recall(&self) -> f64 {
        ratio(self.tp, self.tp + self.missed)
    }
    pub fn f1(&self) -> f64 {
        let (p, r) = (self.precision(), self.recall());
        if p + r == 0.0 { 0.0 } else { 2.0 * p * r / (p + r) }
    }
    fn add(&mut self, s: &Self) {
        self.tp += s.tp;
        self.fp += s.fp;
        self.missed += s.missed;
    }
}
fn ratio(a: usize, b: usize) -> f64 {
    if b == 0 { 1.0 } else { a as f64 / b as f64 }
}
#[derive(Serialize)]
pub struct TagTranslation {
    pub roles: Vec<String>,
    pub reason: String,
}
#[derive(Serialize)]
pub struct Validation {
    pub passed: bool,
    /// `rules` (the deterministic stage alone) or `merged` (rules, LLM cache and overrides through the merge policy)
    pub stage: String,
    pub hand: BTreeMap<String, Score>,
    pub hand_micro: Score,
    pub gold_all: BTreeMap<String, Score>,
    pub gold_certain: BTreeMap<String, Score>,
    pub gold_micro: Score,
    pub primary_correct: usize,
    pub primary_total: usize,
    pub gold_rules_micro: Score,
    pub gold_other_micro: Score,
    pub certain_micro: Score,
    pub rules_final_micro: Score,
    pub rules_final_cards: usize,
    /// gold cards the rules routed to the LLM: the rules' score and the scored stage's score on them
    pub routed_cards: usize,
    pub routed_rules_micro: Score,
    pub routed_scored_micro: Score,
    /// the LLM can change no role (no `llm_add`, every `keep_rule`), so the merged stage is the rules stage exactly
    pub llm_additions_off: bool,
    /// the LLM's cached answers alone (guards applied) on the routed gold cards they cover, apart from the merge
    pub llm_alone_cards: usize,
    pub llm_alone_micro: Score,
    pub llm_alone: BTreeMap<String, Score>,
    pub llm: Option<crate::llm::LlmStats>,
    pub not_roles: Vec<String>,
    pub certain_not_roles: Vec<String>,
    pub failures: Vec<String>,
    pub hand_misses: Vec<String>,
    pub gold_differences: Vec<String>,
    /// sub-tags missing or extra on the gold cards that list `sub_tags` (reported, not gated)
    pub sub_tag_differences: Vec<String>,
    pub tag_mapping: BTreeMap<String, TagTranslation>,
    pub routing: Stats,
}
#[derive(Deserialize)]
struct Gold {
    card: Vec<GoldCard>,
}
#[derive(Deserialize)]
struct GoldCard {
    name: String,
    oracle_id: String,
    roles: Vec<String>,
    primary: String,
    #[serde(default)]
    not_roles: Vec<String>,
    /// role -> expected sub-tags; an entry without the table is not scored for sub-tags
    #[serde(default)]
    sub_tags: Option<BTreeMap<String, Vec<String>>>,
}

/// What a validation scores: the map itself, the override cards to leave out, the stage's name and the LLM numbers.
pub struct Scoring<'a> {
    pub scored: &'a RoleMap,
    pub excluded: &'a BTreeSet<String>,
    pub stage: &'a str,
    pub llm: Option<crate::llm::LlmStats>,
    /// the roles the cached LLM answers alone propose for a card (guards applied), `None` when it has no answer
    pub alone: Option<&'a dyn Fn(&Card) -> Option<Vec<String>>>,
}
/// Score the rule stage's own map (no overrides, no LLM).
pub fn validate(
    project: &Project,
    index: &Index,
    rules: &RoleMap,
    gold: &str,
    taxonomy: &Taxonomy,
) -> Result<Validation, String> {
    let none = BTreeSet::new();
    validate_with(
        project,
        index,
        rules,
        &Scoring { scored: rules, excluded: &none, stage: "rules", llm: None, alone: None },
        gold,
        taxonomy,
    )
}
/// Score `ctx.scored` against the hand tags and the gold set. `rules` is the rule stage's map, used for the routed
/// comparison and for routing, which the gates below do not read from the scored map.
pub fn validate_with(
    project: &Project,
    index: &Index,
    rules: &RoleMap,
    ctx: &Scoring,
    gold: &str,
    taxonomy: &Taxonomy,
) -> Result<Validation, String> {
    let scored = ctx.scored;
    let mut v = Validation {
        passed: true,
        stage: ctx.stage.to_string(),
        hand: BTreeMap::new(),
        hand_micro: Score::default(),
        gold_all: BTreeMap::new(),
        gold_certain: BTreeMap::new(),
        gold_micro: Score::default(),
        primary_correct: 0,
        primary_total: 0,
        gold_rules_micro: Score::default(),
        gold_other_micro: Score::default(),
        certain_micro: Score::default(),
        rules_final_micro: Score::default(),
        rules_final_cards: 0,
        routed_cards: 0,
        routed_rules_micro: Score::default(),
        routed_scored_micro: Score::default(),
        llm_additions_off: taxonomy.llm_inert(),
        llm_alone_cards: 0,
        llm_alone_micro: Score::default(),
        llm_alone: BTreeMap::new(),
        llm: ctx.llm.clone(),
        not_roles: vec![],
        certain_not_roles: vec![],
        failures: vec![],
        hand_misses: vec![],
        gold_differences: vec![],
        sub_tag_differences: vec![],
        tag_mapping: BTreeMap::new(),
        routing: stats(index, scored),
    };
    for (_, tag, _) in sim_core::tag::TAGS {
        let (roles, reason) = tag_roles(tag, &serde_json::Value::Null);
        v.tag_mapping.insert(
            tag.into(),
            TagTranslation { roles: roles.iter().map(|s| s.to_string()).collect(), reason: reason.into() },
        );
    }
    let decks: serde_json::Value =
        serde_json::from_str(&read(&project.data("decks.json"))?).map_err(|e| e.to_string())?;
    let mine = decks["mine"].as_array().ok_or("decks.json: expected mine array")?;
    let mut names = BTreeSet::new();
    for d in mine {
        let deck: knowledge::Deck = serde_json::from_value(d.clone()).map_err(|e| format!("mine deck: {e}"))?;
        let (members, unresolved) = index.deck_members(&deck);
        for n in unresolved {
            v.hand_misses.push(format!("unresolved deck member: {n}"));
        }
        for (i, _) in members.iter().enumerate().filter(|(_, m)| **m) {
            names.insert(i as u32);
        }
    }
    let cards: serde_json::Value =
        serde_json::from_str(&read(&project.data("cards.json"))?).map_err(|e| e.to_string())?;
    let mut pairs = BTreeSet::new();
    for c in cards["cards"].as_array().ok_or("cards.json: expected cards array")? {
        if !matches!(c["source"].as_str(), Some("manual" | "pool")) {
            continue;
        }
        let name = c["name"].as_str().ok_or("engine card missing name")?;
        let tags = c["tags"].as_object().ok_or("engine card missing tags")?;
        for &i in index
            .lookup(name)
            .iter()
            .filter(|i| names.contains(i) && !ctx.excluded.contains(&index.cards[**i as usize].raw.oracle_id))
        {
            // Ruling 11: the engine counts the two cards an "additional cost: discard a card" spell draws; the role is
            // `selection`, so its `draw` tag is no evidence for the `draw` role (Big Score).
            let rummage = matches!(c["types"].as_str(), Some("I" | "S"))
                && tags.contains_key("discard1")
                && tags.get("draw").is_some_and(|n| n.as_str() == Some("2") || n.as_u64() == Some(2));
            for (tag, value) in tags {
                for &role in tag_roles(tag, value).0 {
                    if rummage && role == "draw" {
                        continue;
                    }
                    pairs.insert((i, role));
                }
            }
        }
    }
    if pairs.is_empty() {
        return Err("hand-tag validation found no mapped pairs".into());
    }
    for (i, role) in pairs {
        let c = &index.cards[i as usize];
        let score = v.hand.entry(role.into()).or_default();
        if scored[&c.raw.oracle_id].roles.iter().any(|r| r == role) {
            score.tp += 1;
        } else {
            score.missed += 1;
            v.hand_misses.push(format!("{} -> {role}", c.raw.name));
        }
    }
    for s in v.hand.values() {
        v.hand_micro.add(s);
    }
    let gold: Gold = toml::from_str(gold).map_err(|e| format!("gold: {e}"))?;
    if gold.card.is_empty() {
        return Err("gold set is empty".into());
    }
    let mut ids = BTreeSet::new();
    for g in gold.card {
        if !ids.insert(g.oracle_id.clone()) {
            return Err(format!("duplicate gold id {}", g.oracle_id));
        }
        for r in g.roles.iter().chain(&g.not_roles) {
            check_role(r)?;
        }
        if g.roles.len() > 4
            || g.roles.iter().collect::<BTreeSet<_>>().len() != g.roles.len()
            || g.roles.first().map_or("", String::as_str) != g.primary
            || g.roles.iter().any(|r| g.not_roles.contains(r))
        {
            return Err(format!("inconsistent gold labels for {}", g.name));
        }
        let i = index
            .by_oracle_id(&g.oracle_id)
            .ok_or_else(|| format!("gold card absent: {} ({})", g.name, g.oracle_id))?;
        if !is_deck_card(&index.cards[i as usize]) {
            return Err(format!("gold card is not a deck card: {}", g.name));
        }
        if ctx.excluded.contains(&g.oracle_id) {
            continue;
        }
        let a = &scored[&index.cards[i as usize].raw.oracle_id];
        if let Some(expected) = &g.sub_tags {
            for (role, subs) in expected {
                for sub in subs {
                    taxonomy.check_sub(role, sub)?;
                }
            }
            let pairs = |m: &BTreeMap<String, Vec<String>>| -> BTreeSet<String> {
                m.iter().flat_map(|(role, subs)| subs.iter().map(move |sub| format!("{role}:{sub}"))).collect()
            };
            let (want, got) = (pairs(expected), pairs(&a.sub_tags));
            v.sub_tag_differences.extend(want.difference(&got).map(|t| format!("{} -> {t}: missing", g.name)));
            v.sub_tag_differences.extend(got.difference(&want).map(|t| format!("{} -> {t}: unexpected", g.name)));
        }
        let routed = rules[&index.cards[i as usize].raw.oracle_id].needs_llm;
        v.routed_cards += usize::from(routed);
        let alone = if routed { ctx.alone.and_then(|f| f(&index.cards[i as usize])) } else { None };
        v.llm_alone_cards += usize::from(alone.is_some());
        v.primary_total += 1;
        v.primary_correct += usize::from(a.primary == g.primary);
        v.rules_final_cards += usize::from(!a.needs_llm);
        for &role in &IDS {
            let expected = g.roles.iter().any(|r| r == role);
            let predicted = a.roles.iter().any(|r| r == role);
            let certain = a.evidence.get(role).is_some_and(|e| e.certain);
            for (map, got) in [(&mut v.gold_all, predicted), (&mut v.gold_certain, certain)] {
                let score = map.entry(role.into()).or_default();
                match (expected, got) {
                    (true, true) => score.tp += 1,
                    (false, true) => score.fp += 1,
                    (true, false) => score.missed += 1,
                    _ => {}
                }
            }
            if routed && alone.is_some() {
                let said = alone.as_ref().unwrap().iter().any(|r| r == role);
                let per_role = v.llm_alone.entry(role.into()).or_default();
                match (expected, said) {
                    (true, true) => per_role.tp += 1,
                    (false, true) => per_role.fp += 1,
                    (true, false) => per_role.missed += 1,
                    _ => {}
                }
            }
            if routed {
                let by_rules = rules[&index.cards[i as usize].raw.oracle_id].roles.iter().any(|r| r == role);
                for (score, got) in [(&mut v.routed_rules_micro, by_rules), (&mut v.routed_scored_micro, predicted)] {
                    match (expected, got) {
                        (true, true) => score.tp += 1,
                        (false, true) => score.fp += 1,
                        (true, false) => score.missed += 1,
                        _ => {}
                    }
                }
            }
            if !a.needs_llm {
                match (expected, predicted) {
                    (true, true) => v.rules_final_micro.tp += 1,
                    (false, true) => v.rules_final_micro.fp += 1,
                    (true, false) => v.rules_final_micro.missed += 1,
                    _ => {}
                }
            }
            if expected != predicted {
                v.gold_differences.push(format!(
                    "{} -> {role}: {}",
                    g.name,
                    if predicted { "unexpected" } else { "missing" }
                ));
            }
            if predicted && g.not_roles.iter().any(|r| r == role) {
                let pair = format!("{} -> {role}", g.name);
                v.not_roles.push(pair.clone());
                if certain {
                    v.certain_not_roles.push(pair);
                }
            }
        }
    }
    for role in &taxonomy.role {
        let dest = if role.src == "rules" { &mut v.gold_rules_micro } else { &mut v.gold_other_micro };
        dest.add(&v.gold_all[&role.id]);
        v.certain_micro.add(&v.gold_certain[&role.id]);
        v.gold_micro.add(&v.gold_all[&role.id]);
    }
    if v.hand_micro.recall() < 0.95 {
        v.failures.push("hand micro recall < 0.95".into());
    }
    for (r, s) in &v.hand {
        if s.tp + s.missed >= 10 && s.recall() < 0.85 {
            v.failures.push(format!("hand {r} recall < 0.85"));
        }
    }
    if v.gold_rules_micro.precision() < 0.90 {
        v.failures.push("gold rules precision < 0.90".into());
    }
    if v.gold_rules_micro.recall() < 0.85 {
        v.failures.push("gold rules recall < 0.85".into());
    }
    if v.rules_final_micro.precision() < 0.93 {
        v.failures.push("rules-final precision < 0.93".into());
    }
    if v.rules_final_micro.recall() < 0.85 {
        v.failures.push("rules-final recall < 0.85".into());
    }
    if v.certain_micro.precision() < 0.95 {
        v.failures.push("certain precision < 0.95".into());
    }
    if !v.certain_not_roles.is_empty() {
        v.failures.push("certain not_roles violations".into());
    }
    for s in v.llm_alone.values() {
        v.llm_alone_micro.add(s);
    }
    if ctx.stage == "merged" && v.routed_scored_micro.f1() < v.routed_rules_micro.f1() {
        v.failures.push("merged F1 on the routed gold cards is below the rules alone".into());
    }
    v.passed = v.failures.is_empty();
    Ok(v)
}
impl Validation {
    pub fn text(&self) -> String {
        let row = |out: &mut String, r: &str, s: &Score| {
            let _ = writeln!(
                out,
                "  {r:<16} {:>4} {:>4} {:>4}   {:.4}   {:.4}   {:.4}",
                s.tp,
                s.fp,
                s.missed,
                s.precision(),
                s.recall(),
                s.f1()
            );
        };
        let mut out = format!("STAGE: {}\n", self.stage);
        out.push_str("HAND-TAG RECALL (tags are not exhaustive; precision is not measured)\n");
        out.push_str("  role               tp miss   recall\n");
        for (r, s) in self.hand.iter().map(|(r, s)| (r.as_str(), s)).chain([("micro", &self.hand_micro)]) {
            let _ = writeln!(out, "  {r:<16} {:>4} {:>4}   {:.4}", s.tp, s.missed, s.recall());
        }
        for (title, scores) in [("GOLD ALL RULES", &self.gold_all), ("GOLD CERTAIN ONLY", &self.gold_certain)] {
            let _ = writeln!(out, "{title}\n  role               tp   fp miss   precision recall      f1");
            for (r, s) in scores {
                row(&mut out, r, s);
            }
        }
        out.push_str("GOLD MICRO (all rules / all other roles / certain assignments)\n");
        row(&mut out, "overall micro", &self.gold_micro);
        let _ = writeln!(
            out,
            "PRIMARY ACCURACY: {}/{} = {:.4}",
            self.primary_correct,
            self.primary_total,
            ratio(self.primary_correct, self.primary_total)
        );
        row(&mut out, "rules micro", &self.gold_rules_micro);
        row(&mut out, "other micro", &self.gold_other_micro);
        row(&mut out, "certain micro", &self.certain_micro);
        let _ = writeln!(out, "RULES-FINAL SUBSET ({} cards; all roles)", self.rules_final_cards);
        row(&mut out, "final micro", &self.rules_final_micro);
        let _ = writeln!(out, "ROUTED GOLD CARDS ({} cards the rules sent to the LLM; all roles)", self.routed_cards);
        row(&mut out, "rules alone", &self.routed_rules_micro);
        row(&mut out, &format!("{} stage", self.stage), &self.routed_scored_micro);
        if self.stage == "merged" && self.llm_additions_off {
            out.push_str("LLM additions are off for every role: the merged stage equals the rules stage\n");
        }
        if self.llm_alone_cards > 0 && self.llm_additions_off {
            out.push_str("LLM ALONE: not scored, every role has llm_add off, so no cached proposal is counted\n");
        } else if self.llm_alone_cards > 0 {
            let _ = writeln!(
                out,
                "LLM ALONE (its cached answers, guards applied, no rules: {} of {} routed gold cards answered)",
                self.llm_alone_cards, self.routed_cards
            );
            out.push_str("  role               tp   fp miss   precision recall      f1\n");
            for (r, s) in &self.llm_alone {
                row(&mut out, r, s);
            }
            row(&mut out, "llm alone micro", &self.llm_alone_micro);
        }
        let _ = writeln!(
            out,
            "not_roles violations: {} all, {} certain",
            self.not_roles.len(),
            self.certain_not_roles.len()
        );
        for (title, items) in [
            ("Hand misses", &self.hand_misses),
            ("Gold differences", &self.gold_differences),
            ("Sub-tag differences", &self.sub_tag_differences),
            ("not_roles", &self.not_roles),
        ] {
            let _ = writeln!(out, "{title}:");
            for s in items {
                let _ = writeln!(out, "  {s}");
            }
        }
        out.push_str(&self.routing.text());
        if let Some(llm) = &self.llm {
            out.push_str("LLM STAGE\n");
            match &llm.run {
                Some(r) => {
                    let _ = writeln!(
                        out,
                        "  last run: model {}, {} classified, {} failed, {} batch retries, {} per-card retries, \
                         {} chat requests",
                        r.model, r.classified, r.failed, r.batch_retries, r.card_retries, r.chat_requests
                    );
                }
                None => out.push_str("  last run: no report (reports/llm-run.json)\n"),
            }
            match &llm.merge {
                Some(m) => {
                    let _ = writeln!(
                        out,
                        "  last merge: {} routed cards, {} with an answer, {} without (llm_failed)",
                        m.routed, m.with_answer, m.llm_failed
                    );
                    for (route, kinds) in &m.disagreements {
                        let _ = writeln!(
                            out,
                            "    disagreements {route}: {}",
                            kinds.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ")
                        );
                    }
                }
                None => out.push_str("  last merge: no report (reports/merge.json)\n"),
            }
        }
        out.push_str("TAG TRANSLATION (recall only):\n");
        for (tag, t) in &self.tag_mapping {
            let _ = writeln!(
                out,
                "  {tag}: {} — {}",
                if t.roles.is_empty() { "unmapped".into() } else { t.roles.join(",") },
                t.reason
            );
        }
        let _ = writeln!(
            out,
            "{}",
            if self.passed { "PASS".into() } else { format!("FAIL: {}", self.failures.join("; ")) }
        );
        out
    }
}
