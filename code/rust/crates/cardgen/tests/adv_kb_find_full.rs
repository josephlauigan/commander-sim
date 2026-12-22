//! Adversarial checks of `find --full`, using only disposable copies of the find fixtures.
use cardgen::data::Project;
use cardgen::knowledge::{self, FindOutput, Index};
use cardgen::roles::{self, Evidence, RoleMap, RouteReason, Source};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct Env(PathBuf);

impl Env {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "adv-kb-find-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let dir = root.join("data/knowledge");
        std::fs::create_dir_all(&dir).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        std::fs::copy(fixtures.join("find_oracle.json"), dir.join("oracle.json")).unwrap();
        std::fs::copy(fixtures.join("find_decks.json"), root.join("data/decks.json")).unwrap();
        std::fs::write(dir.join("roles.toml"), include_str!("../../../../data/knowledge/roles.toml")).unwrap();
        Self(root)
    }

    fn dir(&self) -> PathBuf {
        self.0.join("data/knowledge")
    }

    fn edit_catalog(&self, edit: impl FnOnce(&mut Value)) {
        let path = self.dir().join("oracle.json");
        let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        edit(&mut v);
        v["meta"]["count"] = json!(v["cards"].as_array().unwrap().len());
        std::fs::write(path, serde_json::to_vec(&v).unwrap()).unwrap();
    }

    fn index(&self) -> Index {
        Index::load(&self.dir().join("oracle.json")).unwrap()
    }

    fn map(&self) -> RoleMap {
        roles::generate(&self.index(), "").unwrap()
    }

    fn write(&self, map: &RoleMap) {
        std::fs::write(self.dir().join("roles.json"), roles::bytes(map).unwrap()).unwrap();
    }

    fn find(&self, args: &[&str]) -> FindOutput {
        let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        a.extend(["--data-dir".into(), self.dir().display().to_string()]);
        knowledge::find_with_notes(&Project::new(&self.0), &a).unwrap()
    }

    fn json(&self, args: &[&str]) -> Vec<Value> {
        let mut a = args.to_vec();
        a.push("--json");
        serde_json::from_str(&self.find(&a).out).unwrap()
    }

    fn cli(&self, bin: &Path, args: &[&str]) -> Output {
        let o = Command::new(bin)
            .current_dir(&self.0)
            .env("COMMANDER_SIM_ROOT", &self.0)
            .args(args)
            .args(["--root", self.0.to_str().unwrap()])
            .args(["--data-dir", self.dir().to_str().unwrap()])
            .output()
            .unwrap();
        assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
        o
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn id(index: &Index, name: &str) -> String {
    index.cards.iter().find(|c| c.raw.name == name).unwrap().raw.oracle_id.clone()
}

fn role_line(out: &str) -> &str {
    out.lines().find(|l| l.starts_with("roles: ")).unwrap()
}

#[test]
fn stale_metadata_and_incomplete_tables_never_leak_roles() {
    let e = Env::new();
    let original = e.map();
    for field in ["rules", "taxonomy", "oracle", "count", "missing-row"] {
        let mut map = original.clone();
        match field {
            "rules" => map.meta.rules_fnv = "different rules".into(),
            "taxonomy" => map.meta.taxonomy = "different taxonomy".into(),
            "oracle" => map.meta.oracle_fnv = "different catalog".into(),
            "count" => map.meta.count += 1,
            "missing-row" => {
                map.cards.pop_last();
            }
            _ => unreachable!(),
        }
        e.write(&map);
        let full = e.find(&["--name", "Sol Ring", "--full"]);
        assert!(role_line(&full.out).starts_with("roles: unavailable ("), "{field}: {full:?}");
        assert!(!full.out.contains("  ramp: rule"), "{field}: {full:?}");
        assert!(full.role_note.as_deref().unwrap().contains("stale"), "{field}: {full:?}");
        assert!(e.json(&["--name", "Sol Ring"])[0].get("roles").is_none());
    }
}

#[test]
fn missing_and_unreadable_tables_have_one_block_and_stderr_diagnostic() {
    let e = Env::new();
    let bin = Path::new(env!("CARGO_BIN_EXE_cardgen"));
    for contents in [None, Some("not json")] {
        if let Some(contents) = contents {
            std::fs::write(e.dir().join("roles.json"), contents).unwrap();
        }
        let o = e.cli(bin, &["find", "--name", "Sol Ring", "--full"]);
        let stdout = String::from_utf8(o.stdout).unwrap();
        let stderr = String::from_utf8(o.stderr).unwrap();
        assert_eq!(stdout.matches("roles: unavailable (").count(), 1, "{stdout}");
        assert!(!stdout.contains("(roles unavailable:"), "{stdout}");
        assert_eq!(stderr.matches("(roles unavailable:").count(), 1, "{stderr}");
    }
}

#[test]
fn all_fixture_cards_agree_with_json_order_primary_and_rule_evidence() {
    let e = Env::new();
    let mut index = e.index();
    let map = e.map();
    e.write(&map);
    index.attach_roles(&map).unwrap();
    let mut multi = 0;
    let mut certain = 0;
    let mut uncertain = 0;
    let mut routed = 0;
    for row in e.json(&["--legal", "any", "--meld", "--limit", "all"]) {
        let oid = row["oracle_id"].as_str().unwrap();
        let card = &index.cards[index.by_oracle_id(oid).unwrap() as usize];
        let a = map.get(oid).unwrap();
        let full = e.find(&["--name", &card.raw.name, "--legal", "any", "--meld", "--full"]);
        assert!(full.role_note.is_none(), "{full:?}");
        let expected = if a.roles.is_empty() { "none".into() } else { a.roles.join(", ") };
        assert!(full.out.contains(&format!("roles: {expected}\n")), "{full:?}");
        assert_eq!(row["roles"], json!(a.roles));
        assert_eq!(row["primary"], json!(a.primary));
        multi += usize::from(a.roles.len() > 1);
        for role in &a.roles {
            let evidence = &a.evidence[role];
            let line = roles::line_text(card, evidence.line.unwrap());
            let shown: String = line.chars().take(160).collect();
            let suffix = if evidence.certain { ", certain" } else { "" };
            assert!(
                full.out.contains(&format!("  {role}: rule {}{suffix}  \"{shown}\"", evidence.rule)),
                "{}: {full:?}",
                card.raw.name
            );
            certain += usize::from(evidence.certain);
            uncertain += usize::from(!evidence.certain);
        }
        for reason in &a.route {
            assert!(full.out.contains(&format!("{reason:?}")), "{full:?}");
            routed += 1;
        }
    }
    assert!(multi > 0 && certain > 0 && uncertain > 0 && routed > 0);
}

#[test]
fn override_llm_and_every_route_reason_are_visible() {
    let e = Env::new();
    let index = e.index();
    let mut map = e.map();
    let sol = map.get_mut(&id(&index, "Sol Ring")).unwrap();
    *sol.evidence.get_mut("ramp").unwrap() =
        Evidence { source: Source::Override, certain: false, rule: "override".into(), face: None, line: None };
    sol.route = RouteReason::ALL.to_vec();
    sol.needs_llm = true;
    let opt = map.get_mut(&id(&index, "Opt")).unwrap();
    opt.roles = vec!["draw".into()];
    opt.primary = "draw".into();
    opt.evidence.clear();
    opt.evidence.insert(
        "draw".into(),
        Evidence { source: Source::Llm, certain: false, rule: "llm".into(), face: None, line: Some(0) },
    );
    let tax = roles::Taxonomy::parse(index.taxonomy_text()).unwrap();
    map.meta.prompt_fnv = cardgen::llm::prompt_fnv(&tax);
    e.write(&map);
    let full = e.find(&["--name", "Sol Ring", "--full"]);
    assert!(full.role_note.is_none(), "{full:?}");
    assert!(full.out.contains("roles: ramp\n  ramp: override\n"), "{full:?}");
    for reason in RouteReason::ALL {
        assert!(full.out.contains(&format!("{reason:?}")), "{full:?}");
    }
    let opt = e.find(&["--name", "Opt", "--full"]);
    assert!(opt.role_note.is_none(), "{opt:?}");
    assert!(opt.out.contains("roles: draw\n  draw: llm  \"Scry 1, then draw a card.\""), "{opt:?}");
    assert_eq!(e.json(&["--name", "Opt"])[0]["roles"], json!(["draw"]));
}

#[test]
fn later_face_indices_do_not_use_front_face_text() {
    for layout in ["modal_dfc", "split", "adventure", "transform"] {
        let e = Env::new();
        e.edit_catalog(|v| {
            let c = v["cards"].as_array_mut().unwrap().iter_mut().find(|c| c["name"] == "Opt").unwrap();
            c["name"] = json!("Test Front // Test Back");
            c["layout"] = json!(layout);
            c.as_object_mut().unwrap().remove("oracle_text");
            c["card_faces"] = json!([
                {"name":"Test Front", "type_line":"Creature", "oracle_text":"Flying\nVigilance"},
                {"name":"Test Back", "type_line":"Instant", "oracle_text":"Scry 1.\nDraw two cards."}
            ]);
        });
        let index = e.index();
        let mut map = e.map();
        let oid = id(&index, "Test Front // Test Back");
        let a = map.get_mut(&oid).unwrap();
        let evidence = a.evidence.get_mut("draw").unwrap();
        assert_eq!((evidence.face, evidence.line), (Some(1), Some(3)), "{layout}: {a:?}");
        let rule = a.evidence["draw"].rule.clone();
        e.write(&map);
        let full = e.find(&["--name", "Test Back", "--full"]);
        assert!(full.role_note.is_none(), "{layout}: {full:?}");
        let line = full.out.lines().find(|l| l.starts_with("  draw: ")).unwrap();
        assert!(line.starts_with(&format!("  draw: rule {rule}")), "{layout}: {line}");
        assert!(line.ends_with("\"Draw two cards.\""), "{layout}: {line}");
    }
}

#[test]
fn long_unicode_quotes_and_empty_normalized_lines_are_safe() {
    let e = Env::new();
    let long = format!("Draw a card. \"{}\" trailing text", "é🦀".repeat(100));
    e.edit_catalog(|v| {
        for c in v["cards"].as_array_mut().unwrap() {
            if c["name"] == "Opt" {
                c["oracle_text"] = json!(long);
            }
        }
    });
    let index = e.index();
    let mut map = e.map();
    let oid = id(&index, "Opt");
    let a = map.get_mut(&oid).unwrap();
    a.roles = vec!["draw".into()];
    a.primary = "draw".into();
    a.evidence.clear();
    a.evidence.insert(
        "draw".into(),
        Evidence {
            source: Source::Rule,
            certain: false,
            rule: roles::RULES.iter().find(|r| r.role == "draw").unwrap().id.into(),
            face: None,
            line: Some(0),
        },
    );
    e.write(&map);
    let full = e.find(&["--name", "Opt", "--full"]);
    let line = full.out.lines().find(|l| l.starts_with("  draw: ")).unwrap();
    let expected: String = long.chars().take(160).collect();
    assert!(line.ends_with(&format!("\"{expected}\"")), "{line}");
    assert_eq!(e.json(&["--name", "Opt"])[0]["oracle_text"], long);

    // An accepted rule assignment can cite a reminder-only line; normalizing it yields no quoted text.
    e.edit_catalog(|v| {
        for c in v["cards"].as_array_mut().unwrap() {
            if c["name"] == "Opt" {
                c["oracle_text"] = json!("(Reminder only.)\nDraw two cards.");
            }
        }
    });
    let mut map = e.map();
    map.get_mut(&oid).unwrap().evidence.get_mut("draw").unwrap().line = Some(0);
    e.write(&map);
    let full = e.find(&["--name", "Opt", "--full"]);
    assert!(full.role_note.is_none(), "{full:?}");
    let line = full.out.lines().find(|l| l.starts_with("  draw: ")).unwrap();
    assert!(!line.contains('"'), "{line}");
}

#[test]
fn role_filter_deck_paging_and_count_do_not_duplicate_blocks() {
    let e = Env::new();
    e.write(&e.map());
    let args = ["--deck", "azorius", "--role", "counter", "--full", "--sort", "name"];
    let all = e.find(&args);
    let json = e.json(&args);
    assert!(json.len() > 1);
    assert_eq!(all.out.matches("\nroles: ").count(), json.len(), "{all:?}");
    assert!(all.role_note.is_none());
    let mut paged = args.to_vec();
    paged.extend(["--offset", "1", "--limit", "1"]);
    let page = e.find(&paged);
    assert_eq!(page.out.matches("\nroles: ").count(), 1, "{page:?}");
    assert!(page.out.starts_with(json[1]["name"].as_str().unwrap()), "{page:?}");
    paged.push("--count");
    let count = e.find(&paged);
    assert_eq!(count.out, format!("{}\n", json.len()));
    assert!(count.notes_on_stderr);
    assert!(count.role_note.is_none());
    let bin = Path::new(env!("CARGO_BIN_EXE_cardgen"));
    let cli = e.cli(bin, &["find", "--full", "--count", "--name", "Opt"]);
    assert_eq!(cli.stdout, b"1\n");
    std::fs::write(e.dir().join("roles.json"), "not json").unwrap();
    let cli = e.cli(bin, &["find", "--full", "--count", "--name", "Opt"]);
    assert_eq!(cli.stdout, b"1\n");
    assert_eq!(String::from_utf8(cli.stderr).unwrap().matches("(roles unavailable:").count(), 1);
}

#[test]
fn nonlegal_deck_cards_still_have_evidence_with_legal_any() {
    let e = Env::new();
    e.write(&e.map());
    for name in ["Primeval Titan", "Pick Your Poison", "Little Girl"] {
        let full = e.find(&["--name", name, "--legal", "any", "--full"]);
        assert!(full.out.starts_with(name), "{full:?}");
        assert!(full.role_note.is_none(), "{full:?}");
        assert!(e.json(&["--name", name, "--legal", "any"])[0]["roles"].is_array());
    }
}

#[test]
fn excluded_supplemental_cards_are_not_reported_as_classified_roleless() {
    let e = Env::new();
    e.edit_catalog(|v| {
        for (n, typ) in ["Stickers", "Artifact — Attraction"].iter().enumerate() {
            let mut card = v["cards"][0].clone();
            card["name"] = json!(format!("Supplement {n}"));
            card["oracle_id"] = json!(format!("supplement-{n}"));
            card["type_line"] = json!(typ);
            card["legalities"]["commander"] = json!("not_legal");
            v["cards"].as_array_mut().unwrap().push(card);
        }
    });
    let map = e.map();
    assert!(!map.contains_key("supplement-0") && !map.contains_key("supplement-1"));
    e.write(&map);
    let mut misleading = vec![];
    for name in ["Supplement 0", "Supplement 1"] {
        let full = e.find(&["--name", name, "--legal", "any", "--full"]);
        assert!(full.role_note.is_none(), "the complete current table must attach: {full:?}");
        if role_line(&full.out) == "roles: none" {
            misleading.push(name);
        }
    }
    assert!(misleading.is_empty(), "outside the role universe but printed roles: none: {misleading:?}");
}

#[test]
fn baseline_json_and_plain_output_are_byte_identical_and_full_has_no_gross_slowdown() {
    let Some(baseline) = std::env::var_os("CARDGEN_FIND_BASELINE") else {
        eprintln!("Set CARDGEN_FIND_BASELINE to a pre-change cardgen binary to run the compatibility comparison.");
        return;
    };
    let before = Env::new();
    let after = Env::new();
    let old = Path::new(&baseline);
    let new = Path::new(env!("CARGO_BIN_EXE_cardgen"));
    for with_table in [false, true] {
        if with_table {
            before.cli(old, &["roles", "--rules"]);
            after.write(&after.map());
        }
        for args in [
            vec!["find", "--name", "Opt"],
            vec!["find", "--name", "Sol Ring", "--json"],
            vec!["find", "--name", "Petty Theft", "--json", "--full"],
            vec!["find", "--legal", "any", "--limit", "all", "--json"],
            vec!["find", "--deck", "azorius", "--limit", "2"],
            vec!["find", "--count"],
        ] {
            let a = before.cli(old, &args);
            let b = after.cli(new, &args);
            assert_eq!(a.stdout, b.stdout, "with_table={with_table}, args={args:?}");
        }
    }
    let args = ["find", "--name", "Opt", "--full"];
    let start = Instant::now();
    let previous = before.cli(old, &args);
    let old_time = start.elapsed();
    assert!(!String::from_utf8(previous.stdout).unwrap().contains("\nroles: "), "baseline must predate the change");
    let start = Instant::now();
    let current = after.cli(new, &args);
    let new_time = start.elapsed();
    assert!(!String::from_utf8(current.stderr).unwrap().contains("roles unavailable"));
    eprintln!("41-card fixture, one --full call: before={old_time:?}, after={new_time:?}");
    assert!(
        new_time.as_millis() < 250 || new_time < old_time * 10,
        "gross fixture regression: {old_time:?} -> {new_time:?}"
    );
}
