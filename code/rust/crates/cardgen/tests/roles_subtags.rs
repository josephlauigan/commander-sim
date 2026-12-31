//! The seven role ids added beside `mill` and the searchable sub-tags (`--role ROLE:SUB`). Offline.
use cardgen::data::Project;
use cardgen::digest::{self, Prev, Spec};
use cardgen::knowledge::{self, FindError, Index};
use cardgen::llm::{self, LlmCard, MergeEnv};
use cardgen::roles::{self, Assignment, IDS, RULE_SUBS, RULES, Taxonomy};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const TAXONOMY: &str = include_str!("../../../../data/knowledge/roles.toml");

// Real records (classifier fields only, 2026-12-11 bulk catalog).
const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-11T22:01:57.523+00:00"},"cards":[
{"name":"Buried Alive","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Search your library for up to three creature cards, put them into your graveyard, then shuffle.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8203c621-a1a0-4865-8c9a-0d4064c86107"},
{"name":"Skinrender","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Creature — Phyrexian Zombie","oracle_text":"When this creature enters, put three -1/-1 counters on target creature.","power":"3","toughness":"3","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c5c225a6-6a5e-4905-9412-dad15ba645b4"},
{"name":"Weakness","mana_cost":"{B}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -2/-1.","color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f07a24c0-bf3c-4733-9473-c6be3b16950e"},
{"name":"Disfigure","mana_cost":"{B}","cmc":1.0,"type_line":"Instant","oracle_text":"Target creature gets -2/-2 until end of turn.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"77eafe49-b9c5-461d-89c5-cec217dd2974"},
{"name":"Murder","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Instant","oracle_text":"Destroy target creature.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"938b4e2c-88d9-4637-bc00-e228920c9a78"},
{"name":"Stitcher's Supplier","mana_cost":"{B}","cmc":1.0,"type_line":"Creature — Zombie","oracle_text":"When this creature enters or dies, mill three cards. (Put the top three cards of your library into your graveyard.)","power":"1","toughness":"1","color_identity":["B"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7fd61a18-6e4f-40c5-aa00-3d101ec1ec82"}
]}"###;

// More real records, apart from `ORACLE` because the search tests list that catalog in full.
const GAPS: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-11T22:01:57.523+00:00"},"cards":[
{"name":"Manacles of Decay","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature can't attack.\n{B}: Enchanted creature gets -1/-1 until end of turn.\n{R}: Enchanted creature can't block this turn.","color_identity":["B","R","W"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"69095c25-6ae6-42f5-9c3d-1d8f86f03fae"},
{"name":"Flowstone Embrace","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{T}: Enchanted creature gets +2/-2 until end of turn.","color_identity":["R"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"18a45b81-1946-4be6-8f2c-8c21d11c86f8"},
{"name":"Dakkon, Shadow Slayer","mana_cost":"{W}{U}{B}","cmc":3.0,"type_line":"Legendary Planeswalker — Dakkon","oracle_text":"Dakkon enters with a number of loyalty counters on him equal to the number of lands you control.\n+1: Surveil 2.\n−3: Exile target creature.\n−6: You may put an artifact card from your hand or graveyard onto the battlefield.","color_identity":["B","U","W"],"keywords":["Surveil"],"layout":"normal","loyalty":"0","legalities":{"commander":"legal"},"oracle_id":"335b5302-2272-405a-b2b8-3943b3df335f"}
]}"###;

/// A scratch project whose catalog is `ORACLE`.
struct Env(PathBuf);
impl Env {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let name = format!("roles-subtags-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst));
        let root = std::env::temp_dir().join(name);
        let dir = root.join("data/knowledge");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("oracle.json"), ORACLE).unwrap();
        std::fs::write(dir.join("roles.toml"), TAXONOMY).unwrap();
        std::fs::write(dir.join("roles_overrides.toml"), "").unwrap();
        std::fs::write(root.join("data/decks.json"), r#"{"mine":[]}"#).unwrap();
        std::fs::write(root.join("data/cards.json"), r#"{"cards":[]}"#).unwrap();
        Self(root)
    }
    fn dir(&self) -> PathBuf {
        self.0.join("data/knowledge")
    }
    fn args(&self, args: &[&str]) -> Vec<String> {
        let dir = self.dir().display().to_string();
        args.iter().map(|s| s.to_string()).chain(["--data-dir".into(), dir]).collect()
    }
    fn rules(&self) {
        roles::command(&Project::new(&self.0), &self.args(&["--rules"])).unwrap();
    }
    fn find(&self, args: &[&str]) -> Result<String, FindError> {
        knowledge::find(&Project::new(&self.0), &self.args(args))
    }
    fn index(&self) -> Index {
        Index::load(&self.dir().join("oracle.json")).unwrap()
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn id(i: &Index, name: &str) -> String {
    i.cards[i.lookup(name)[0] as usize].raw.oracle_id.clone()
}
/// The card's assignment under `overrides`.
fn assigned(overrides: &str, name: &str) -> Assignment {
    let e = Env::new();
    let i = e.index();
    roles::generate(&i, overrides).unwrap()[&id(&i, name)].clone()
}
/// The rule assignment of a card of `GAPS`.
fn gap(name: &str) -> Assignment {
    let e = Env::new();
    std::fs::write(e.dir().join("oracle.json"), GAPS).unwrap();
    let i = e.index();
    roles::generate(&i, "").unwrap()[&id(&i, name)].clone()
}
fn subs(pairs: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    pairs.iter().map(|(r, s)| (r.to_string(), s.iter().map(|s| s.to_string()).collect())).collect()
}

#[test]
fn the_taxonomy_has_the_new_ids_and_sub_tags_outside_the_prompt() {
    let t = Taxonomy::parse(TAXONOMY).unwrap();
    assert_eq!((IDS.len(), t.role.len()), (32, 32));
    for new in ["theft", "mill", "graveyard-fill", "wheel", "cheat", "untap", "goad"] {
        roles::check_role(new).unwrap();
        assert!(t.keep_rule(new) && !t.llm_add(new), "{new}");
    }
    assert!(roles::check_role("self-mill").is_err());
    let with: Vec<(&str, Vec<&str>)> = t
        .role
        .iter()
        .filter(|r| !r.sub_tags.is_empty())
        .map(|r| (r.id.as_str(), r.sub_tags.iter().map(String::as_str).collect()))
        .collect();
    let expected = [
        ("removal", vec!["shrink"]),
        ("theft", vec!["temporary"]),
        ("mill", vec!["self", "opponent"]),
        ("counters", vec!["minus"]),
    ];
    assert_eq!(with.len(), expected.len());
    for e in &expected {
        assert!(with.contains(e), "{e:?} {with:?}");
    }
    // the sub-tag lists are not prompt text: without them the prompt and its fingerprint are the same
    let stripped: String =
        TAXONOMY.lines().filter(|l| !l.starts_with("sub_tags = ")).map(|l| format!("{l}\n")).collect();
    assert_eq!(Taxonomy::parse(&stripped).unwrap().prompt_text(), t.prompt_text());
    assert!(!t.prompt_text().contains("self-mill"));
    for bad in [r#"sub_tags = ["Shrink"]"#, r#"sub_tags = ["shrink", "shrink"]"#, r#"sub_tags = [""]"#] {
        let text = TAXONOMY.replace(r#"sub_tags = ["shrink"]"#, bad);
        assert!(Taxonomy::parse(&text).is_err(), "{bad}");
    }
}

#[test]
fn every_rule_sub_tag_names_a_rule_and_a_sub_tag_of_its_role() {
    let t = Taxonomy::parse(TAXONOMY).unwrap();
    for (rule, _, sub) in RULE_SUBS {
        let role = RULES.iter().find(|r| r.id == *rule).unwrap_or_else(|| panic!("no rule {rule}")).role;
        t.check_sub(role, sub).unwrap();
    }
}

#[test]
fn rules_give_shrink_to_toughness_removal_only() {
    // 2026-12-22 standard: -1/-1 counters are also `counters:minus`.
    let skinrender = assigned("", "Skinrender");
    assert_eq!(skinrender.roles, ["removal", "counters"]);
    assert_eq!(skinrender.sub_tags, subs(&[("counters", &["minus"]), ("removal", &["shrink"])]));
    for name in ["Weakness", "Disfigure"] {
        let a = assigned("", name);
        assert_eq!(a.roles, ["removal"], "{name}");
        assert_eq!(a.sub_tags, subs(&[("removal", &["shrink"])]), "{name}");
        assert_eq!(a.labels(), ["removal:shrink"]);
        assert!(a.has_role("removal") && a.has_role("removal:shrink") && !a.has_role("removal:minus"));
    }
    let murder = assigned("", "Murder");
    assert_eq!(murder.roles, ["removal"]);
    assert!(murder.sub_tags.is_empty() && !murder.has_role("removal:shrink"));
    assert_eq!(assigned("", "Buried Alive").roles, ["tutor", "graveyard-fill"]);
    assert_eq!(assigned("", "Stitcher's Supplier").roles, ["mill"]);
    // omitted from the table when empty, and a row without the field reads
    let row = serde_json::to_value(&murder).unwrap();
    assert!(row.get("sub_tags").is_none());
    assert_eq!(serde_json::from_value::<Assignment>(row).unwrap(), murder);
}

#[test]
fn a_repeatable_minus_on_an_aura_is_shrink_and_a_one_turn_pump_is_not() {
    let manacles = gap("Manacles of Decay");
    assert_eq!(manacles.roles, ["removal"]);
    assert_eq!(manacles.sub_tags, subs(&[("removal", &["shrink"])]));
    assert!(!gap("Flowstone Embrace").has_role("removal"));
}

#[test]
fn a_planeswalker_printed_with_loyalty_zero_keeps_its_minus_abilities() {
    let dakkon = gap("Dakkon, Shadow Slayer");
    assert!(dakkon.has_role("removal") && dakkon.has_role("cheat") && dakkon.has_role("selection"), "{dakkon:?}");
}

#[test]
fn an_override_sets_sub_tags_of_its_own_roles() {
    let text = |roles: &str, tags: &str| format!("[[card]]\nname='Murder'\nroles={roles}\nsub_tags={tags}\nnote='x'\n");
    let a = assigned(&text("['mill','theft']", "{mill=['self','opponent'],theft=['temporary']}"), "Murder");
    assert_eq!(a.sub_tags, subs(&[("mill", &["opponent", "self"]), ("theft", &["temporary"])]));
    assert_eq!(a.labels(), ["mill:opponent+self", "theft:temporary"]);
    assert_eq!(a.sub_labels(), ["mill:opponent", "mill:self", "theft:temporary"]);
    assert!(assigned(&text("['mill']", "{mill=[]}"), "Murder").sub_tags.is_empty());
    let i = Env::new().index();
    for (why, tags) in [
        ("unknown sub-tag", "{removal=['nope']}"),
        ("a sub-tag of another role", "{removal=['minus']}"),
        ("a role without sub-tags", "{ramp=['shrink']}"),
        ("a role the card does not have", "{theft=['temporary']}"),
        ("twice", "{removal=['shrink','shrink']}"),
    ] {
        let roles = if why == "a role without sub-tags" { "['removal','ramp']" } else { "['removal']" };
        assert!(roles::generate(&i, &text(roles, tags)).is_err(), "{why}");
    }
}

#[test]
fn a_patch_sets_clears_and_drops_sub_tags() {
    let patch = |name: &str, body: &str| format!("[[patch]]\nname=\"{name}\"\n{body}\nnote='x'\n");
    let a = assigned(&patch("Murder", "sub_tags={removal=['shrink']}"), "Murder");
    assert_eq!((a.roles.clone(), a.sub_tags), (vec!["removal".to_string()], subs(&[("removal", &["shrink"])])));
    let a = assigned(&patch("Murder", "add=['mill']\nsub_tags={mill=['self']}"), "Murder");
    assert_eq!(a.labels(), ["removal", "mill:self"]);
    assert!(assigned(&patch("Disfigure", "sub_tags={removal=[]}"), "Disfigure").sub_tags.is_empty());
    let a = assigned(&patch("Disfigure", "remove=['removal']\nadd=['wipe']"), "Disfigure");
    assert!(a.sub_tags.is_empty(), "a removed role takes its sub-tags with it");
    let i = Env::new().index();
    for (why, name, body) in [
        ("the rules already give it", "Disfigure", "sub_tags={removal=['shrink']}"),
        ("nothing to clear", "Murder", "sub_tags={removal=[]}"),
        ("unknown sub-tag", "Murder", "sub_tags={removal=['nope']}"),
        ("a role the card does not have", "Murder", "sub_tags={mill=['self']}"),
        ("a removed role", "Disfigure", "remove=['removal']\nsub_tags={removal=['shrink']}"),
    ] {
        assert!(roles::generate(&i, &patch(name, body)).is_err(), "{why}");
    }
}

#[test]
fn a_table_with_a_bad_sub_tag_is_refused_on_load() {
    let e = Env::new();
    let base = roles::generate(&e.index(), "").unwrap();
    e.index().attach_roles(&base).unwrap();
    let murder = id(&e.index(), "Murder");
    for bad in [
        subs(&[("removal", &["nope"])]),
        subs(&[("theft", &["temporary"])]),
        subs(&[("removal", &[])]),
        subs(&[("removal", &["shrink", "shrink"])]),
    ] {
        let mut map = base.clone();
        map.get_mut(&murder).unwrap().sub_tags = bad.clone();
        assert!(e.index().attach_roles(&map).is_err(), "{bad:?}");
    }
}

#[test]
fn a_merge_keeps_the_rule_sub_tags_of_the_roles_that_stay() {
    let mut rule = assigned("", "Disfigure");
    rule.needs_llm = true;
    let env = MergeEnv { keep: &|_| true, check: &|_, _| Some(None) };
    let said = LlmCard {
        roles: vec!["draw".into()],
        primary: Some("draw".into()),
        evidence: [("draw".to_string(), 0)].into(),
        why: None,
    };
    let (a, _) = llm::merge(&rule, Some(&said), None, &env);
    assert_eq!(a.labels(), ["draw", "removal:shrink"]);
    let env = MergeEnv { keep: &|_| false, check: &|_, _| Some(None) };
    let (a, _) = llm::merge(&rule, Some(&said), None, &env);
    assert_eq!(a.roles, ["draw"]);
    assert!(a.sub_tags.is_empty());
}

/// The tracked LLM cache holds rows of the retired role: reading them must not fail, other unknown roles still do.
#[test]
fn cached_rows_with_the_retired_role_still_read() {
    let e = Env::new();
    let row = |role: &str| {
        json!({"key": "k", "name": "n", "roles": [role], "primary": role, "evidence": {role: 0}, "model": "m",
               "taxonomy": "t", "prompt": "p"})
        .to_string()
    };
    let path = e.dir().join("rows.jsonl");
    std::fs::write(&path, row("self-mill")).unwrap();
    assert_eq!(llm::read_rows(&path).unwrap().len(), 1);
    std::fs::write(&path, row("nope")).unwrap();
    assert!(llm::read_rows(&path).is_err());
}

fn names(json: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(json).unwrap();
    let mut out: Vec<String> = v.as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap().into()).collect();
    out.sort();
    out
}

#[test]
fn find_filters_by_sub_tag_and_shows_it() {
    let e = Env::new();
    e.rules();
    assert_eq!(
        names(&e.find(&["--role", "removal", "--json"]).unwrap()),
        ["Disfigure", "Murder", "Skinrender", "Weakness"]
    );
    let shrink = e.find(&["--role", "removal:shrink", "--json"]).unwrap();
    assert_eq!(names(&shrink), ["Disfigure", "Skinrender", "Weakness"]);
    let rows: Value = serde_json::from_str(&shrink).unwrap();
    assert_eq!((&rows[0]["roles"], &rows[0]["sub_tags"]), (&json!(["removal"]), &json!(["removal:shrink"])));
    let murder: Value = serde_json::from_str(&e.find(&["--name", "Murder", "--json"]).unwrap()).unwrap();
    assert!(murder[0].get("sub_tags").is_none());
    let full = e.find(&["--name", "Disfigure", "--full"]).unwrap();
    assert!(full.contains("roles: removal:shrink\n") && full.contains("  removal:shrink: rule "), "{full}");
    for (filter, lists) in [
        ("removal:nope", "removal:shrink"),
        ("removal:", "removal:shrink"),
        ("mill:nope", "mill:self, mill:opponent"),
        ("ramp:shrink", "theft:temporary"),
    ] {
        let err = e.find(&["--role", filter]).unwrap_err();
        assert!(matches!(err, FindError::Usage(_)) && err.to_string().contains(lists), "{filter}: {err}");
    }
    assert!(matches!(e.find(&["--role", "nope:shrink"]), Err(FindError::Usage(_))));
}

#[test]
fn a_digest_role_page_filters_by_sub_tag_and_shows_it() {
    let e = Env::new();
    e.rules();
    let project = Project::new(&e.0);
    let (index, table) = digest::open(&project, Some(&e.dir())).unwrap();
    let page = |role: &str| {
        let spec = Spec {
            deck: None,
            ident: Some(0b11111),
            role: Some(role),
            view: None,
            limit: None,
            offset: 0,
            budget_tokens: None,
            prev: &Prev::Missing,
        };
        digest::build(&index, &table, &spec)
    };
    let shrink = page("removal:shrink").unwrap();
    assert_eq!(shrink.lines, 3);
    assert_eq!(shrink.text.matches("|removal:shrink|").count(), 2, "{}", shrink.text);
    assert_eq!(shrink.text.matches("|removal:shrink,counters:minus|").count(), 1, "{}", shrink.text);
    assert_eq!(page("removal").unwrap().lines, 4);
    let err = page("removal:nope").unwrap_err().to_string();
    assert!(err.contains("removal:shrink"), "{err}");
    let args = |r: &str| digest::Args::parse(&["--ident".into(), "B".into(), "--role".into(), r.into()]);
    assert_eq!(args("removal:shrink").unwrap().role.as_deref(), Some("removal:shrink"));
    assert!(args("nope:shrink").is_err());
}
