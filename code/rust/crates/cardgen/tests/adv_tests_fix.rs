//! Independent review of the stacked role-test fixes, using verbatim frozen Oracle records.
use cardgen::knowledge::{Card, Index};
use cardgen::roles::{self, Assignment, Classifier, Evidence, RouteReason, Source, Taxonomy};
use serde_json::Value;
use std::sync::OnceLock;

const TAXONOMY: &str = include_str!("../../../../data/knowledge/roles.toml");

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(load_index)
}

fn load_index() -> Index {
    let mut fixture: Value = serde_json::from_str(include_str!("fixtures/adv_tests_fix_oracle.json")).unwrap();
    for text in [include_str!("fixtures/adv_roles_3b_oracle.json"), include_str!("fixtures/adv_roles_3c_oracle.json")] {
        let other: Value = serde_json::from_str(text).unwrap();
        for card in other["cards"].as_array().unwrap() {
            if !fixture["cards"].as_array().unwrap().iter().any(|c| c["oracle_id"] == card["oracle_id"]) {
                fixture["cards"].as_array_mut().unwrap().push(card.clone());
            }
        }
    }
    fixture["meta"]["count"] = fixture["cards"].as_array().unwrap().len().into();
    let dir = std::env::temp_dir().join(format!("adv-tests-fix-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("oracle.json");
    std::fs::write(&path, serde_json::to_vec(&fixture).unwrap()).unwrap();
    let index = Index::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    index
}

fn card(name: &str) -> &'static Card {
    let index = index();
    let hits = index.lookup(name);
    assert_eq!(hits.len(), 1, "fixture lookup {name}");
    &index.cards[hits[0] as usize]
}

fn assigned(name: &str) -> Assignment {
    Classifier::new().unwrap().classify(card(name)).unwrap()
}

#[test]
fn cascade_and_opponent_library_gold_relabels_have_draw_evidence() {
    for name in [
        "Bloodbraid Elf",
        "Shardless Agent",
        "Maelstrom Wanderer",
        "Stolen Strategy",
        "Cunning Rhetoric",
        "Inside Information",
        "Robber of the Rich",
    ] {
        let a = assigned(name);
        assert!(a.roles.iter().any(|r| r == "draw"), "{name}: {a:?}");
        let evidence = &a.evidence["draw"];
        assert_eq!(evidence.rule, "card-advantage", "{name}: {a:?}");
        let line = evidence.line.unwrap();
        assert!(!roles::skipped(card(name), line), "{name}: {a:?}");
        assert!(
            Taxonomy::parse(TAXONOMY)
                .unwrap()
                .guard("draw")
                .unwrap()
                .is_match(&roles::line_text(card(name), line))
                .unwrap(),
            "{name}: {a:?}"
        );
    }
}

#[test]
fn own_library_one_shot_impulse_stays_out_of_draw_after_revert() {
    for name in ["Abbot of Keral Keep", "Silicate Surveyor", "Sizzling Changeling"] {
        let a = assigned(name);
        assert!(!a.roles.iter().any(|r| r == "draw"), "{name}: {a:?}");
        assert!(a.needs_llm && a.route.contains(&RouteReason::NoRole), "{name}: {a:?}");
    }
    for name in ["Outpost Siege", "Chandra, Pyromaster", "Jeska's Will", "Wrenn's Resolve"] {
        let a = assigned(name);
        assert!(a.roles.iter().any(|r| r == "draw"), "{name}: {a:?}");
    }
}

#[test]
fn routing_checks_still_cover_rejected_hits_and_unread_later_sentences() {
    let a = assigned("Victimize");
    assert!(a.needs_llm && a.route.contains(&RouteReason::RejectedHit), "{a:?}");
    let a = assigned("Plumb the Forbidden");
    assert!(a.needs_llm && a.route.contains(&RouteReason::UnknownLine), "{a:?}");
    let a = assigned("Cabal Therapy");
    assert_eq!(a.roles, ["discard"], "{a:?}");
    assert_eq!(a.evidence["discard"].rule, "reveal-discard");
    let a = assigned("Dawn's Reflection");
    assert_eq!(a.roles, ["ramp", "fixing"], "{a:?}");
    assert!(!a.needs_llm, "{a:?}");
    let a = assigned("Gaea's Cradle");
    assert_eq!(a.roles, ["ramp"], "{a:?}");
    assert!(a.needs_llm && a.route.contains(&RouteReason::RejectedHit), "{a:?}");
}

#[test]
fn widened_discard_guard_keeps_real_hand_exile_and_optional_choices() {
    let taxonomy = Taxonomy::parse(TAXONOMY).unwrap();
    for name in ["Skullcap Snail", "Severance Priest", "Specter's Shriek"] {
        let a = assigned(name);
        assert!(a.roles.iter().any(|r| r == "discard"), "{name}: {a:?}");
        let line = a.evidence["discard"].line.unwrap();
        assert!(taxonomy.guard("discard").unwrap().is_match(&roles::line_text(card(name), line)).unwrap(), "{name}");
    }
}

#[test]
#[ignore = "BUG: widened discard guard accepts Arcane Artisan's draw-then-exile hand filter as LLM evidence"]
fn discard_guard_rejects_draw_then_exile_hand_filter() {
    // Arcane Artisan: "Target player draws a card, then exiles a card from their hand."
    // This is a hand filter, not net hand disruption. The old guard rejected this cited line.
    let text = roles::line_text(card("Arcane Artisan"), 0);
    assert!(text.contains("Target player draws a card, then exiles a card from their hand."));
    let old_guard = fancy_regex::Regex::new(
        "(?i)discard|target player exiles a card from their hand|reveals their hand. you choose",
    )
    .unwrap();
    assert!(!old_guard.is_match(&text).unwrap(), "this must exercise newly accepted text");
    let mut index = load_index();
    let mut map = roles::generate(&index, "").unwrap();
    index.attach_roles(&map).unwrap();
    map.meta.prompt_fnv = cardgen::llm::prompt_fnv_v(&Taxonomy::parse(TAXONOMY).unwrap(), cardgen::llm::Variant::Plain);
    let a = map.get_mut(&card("Arcane Artisan").raw.oracle_id).unwrap();
    a.roles = vec!["discard".into()];
    a.primary = "discard".into();
    a.evidence = [(
        "discard".into(),
        Evidence { source: Source::Llm, certain: false, rule: "llm".into(), face: None, line: Some(0) },
    )]
    .into();
    assert!(index.attach_roles(&map).is_err(), "loader accepted LLM discard evidence on {text:?}");
}

#[test]
#[ignore = "BUG: Chimil was relabelled draw in regression gold but discover still has no draw rule"]
fn relabelled_discover_gold_has_the_required_draw_role() {
    // Newly relabelled gold: "At the beginning of your end step, discover 5."
    let gold: toml::Value =
        toml::from_str(include_str!("../../../../data/knowledge/roles_gold_regression.toml")).unwrap();
    let entry =
        gold["card"].as_array().unwrap().iter().find(|c| c["name"].as_str() == Some("Chimil, the Inner Sun")).unwrap();
    assert_eq!(entry["roles"].as_array().unwrap()[0].as_str(), Some("draw"));
    let a = assigned("Chimil, the Inner Sun");
    assert!(a.roles.iter().any(|r| r == "draw"), "newly relabelled gold has no matching rule: {a:?}");
}
