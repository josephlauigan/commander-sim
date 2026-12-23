//! Independent adversarial labels from the approved 2026-12-22 new-role standard and gold-set conventions.
//! Oracle records, including all faces, are verbatim from the 2026-12-11 catalog. No classifier output was used
//! to choose expectations. These are semantic assertions, not assertions about particular rule names.
use cardgen::knowledge::Index;
use cardgen::roles::{self, Assignment, RoleMap, RouteReason};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

const ORACLE: &str = include_str!("fixtures/adv_roles_nr_oracle.json");
const GROUPS: &[&str] =
    &["theft", "mill", "graveyard-fill", "wheel", "cheat", "untap", "goad", "shrink-minus", "changed-calls"];

#[derive(Deserialize)]
struct Expectations {
    expectations: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    group: String,
    roles: Vec<String>,
    not_roles: Vec<String>,
    subs: BTreeMap<String, BTreeSet<String>>,
    not_subs: BTreeMap<String, BTreeSet<String>>,
    note: String,
}

fn cases() -> &'static [Case] {
    static CASES: OnceLock<Vec<Case>> = OnceLock::new();
    CASES.get_or_init(|| serde_json::from_str::<Expectations>(ORACLE).unwrap().expectations)
}

fn fixture() -> &'static (Index, RoleMap) {
    static FIXTURE: OnceLock<(Index, RoleMap)> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("adv-roles-nr-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("oracle.json");
        std::fs::write(&path, ORACLE).unwrap();
        let result = Index::load(&path);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
        let index = result.unwrap();
        let map = roles::generate(&index, "").unwrap();
        (index, map)
    })
}

fn assigned(name: &str) -> &'static Assignment {
    let (index, map) = fixture();
    let hits = index.lookup(name);
    assert_eq!(hits.len(), 1, "fixture lookup: {name}");
    &map[&index.cards[hits[0] as usize].raw.oracle_id]
}

fn check_group(group: &str) {
    let mut checked = 0;
    let mut failures = Vec::new();
    for case in cases().iter().filter(|c| c.group == group) {
        checked += 1;
        let actual = assigned(&case.name);
        for role in &case.roles {
            if !actual.roles.contains(role) {
                failures.push(format!("{}: missing {role}; {} Actual: {actual:?}", case.name, case.note));
            }
        }
        for role in &case.not_roles {
            if actual.roles.contains(role) {
                failures.push(format!("{}: unexpected {role}; {} Actual: {actual:?}", case.name, case.note));
            }
        }
    }
    assert!(checked > 0, "unexercised group: {group}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn fixture_covers_87_unique_commander_legal_cards_with_consistent_expectations() {
    let (index, _) = fixture();
    assert_eq!(cases().len(), 87);
    assert_eq!(index.cards.len(), cases().len());
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for case in cases() {
        assert!(names.insert(&case.name), "duplicate expectation: {}", case.name);
        assert!(GROUPS.contains(&case.group.as_str()), "unknown group: {}", case.group);
        assert!(!case.note.trim().is_empty(), "missing boundary explanation: {}", case.name);
        let hits = index.lookup(&case.name);
        assert_eq!(hits.len(), 1, "fixture lookup: {}", case.name);
        let raw = &index.cards[hits[0] as usize].raw;
        assert_eq!(raw.name, case.name);
        assert_eq!(raw.legalities.commander.as_deref(), Some("legal"), "{}", case.name);
        assert!(ids.insert(&raw.oracle_id), "duplicate oracle_id: {}", raw.oracle_id);
        assert!(case.roles.len() <= 4, "expectations exceed role cap: {}", case.name);
        for role in &case.roles {
            assert!(!case.not_roles.contains(role), "contradictory role {role}: {}", case.name);
        }
    }
}

#[test]
fn theft_covers_exchanges_spells_conditional_control_gifts_and_independent_removal() {
    check_group("theft");
}

#[test]
fn mill_tracks_the_player_not_selection_leftovers_or_an_untap_trigger() {
    check_group("mill");
}

#[test]
fn graveyard_fill_covers_chosen_cards_leftovers_and_free_discard_but_not_discard_costs() {
    check_group("graveyard-fill");
}

#[test]
fn wheels_keep_draw_without_discard_including_own_hand_shuffle_and_split_card_modes() {
    check_group("wheel");
}

#[test]
fn cheat_covers_tutors_and_polymorph_but_excludes_lands_graveyards_blink_and_free_casting() {
    check_group("cheat");
}

#[test]
fn untap_keeps_land_riders_but_excludes_self_untap_extra_combat_and_vigilance() {
    check_group("untap");
}

#[test]
fn goad_includes_forced_opponent_attacks_but_not_own_team_attacks_or_forced_blocks() {
    check_group("goad");
}

#[test]
fn toughness_reduction_and_minus_counters_count_only_when_they_can_affect_opponents() {
    check_group("shrink-minus");
}

#[test]
fn one_turn_protection_standing_stax_fabricate_and_discover_follow_the_changed_calls() {
    check_group("changed-calls");
}

#[test]
fn required_and_forbidden_sub_tags_match_the_standard_and_never_replace_their_roles() {
    // Keep EVERY access to that provisional field in this one test so API adaptation stays local.
    let mut failures = Vec::new();
    for case in cases() {
        for (role, tags) in &case.subs {
            assert!(case.roles.contains(role), "expected sub-tag without role {role}: {}", case.name);
            for tag in tags {
                assert!(
                    !case.not_subs.get(role).is_some_and(|forbidden| forbidden.contains(tag)),
                    "contradictory sub-tag {role}:{tag}: {}",
                    case.name
                );
            }
        }
        let actual = assigned(&case.name);
        let subs: BTreeMap<String, BTreeSet<String>> =
            actual.sub_tags.iter().map(|(role, tags)| (role.clone(), tags.iter().cloned().collect())).collect();
        for (role, tags) in &case.subs {
            for tag in tags {
                if !subs.get(role).is_some_and(|actual_tags| actual_tags.contains(tag)) {
                    failures.push(format!("{}: missing {role}:{tag}; {} Actual: {actual:?}", case.name, case.note));
                }
            }
        }
        for (role, tags) in &case.not_subs {
            for tag in tags {
                if subs.get(role).is_some_and(|actual_tags| actual_tags.contains(tag)) {
                    failures.push(format!("{}: unexpected {role}:{tag}; {} Actual: {actual:?}", case.name, case.note));
                }
            }
        }
        for (role, tags) in &subs {
            if !tags.is_empty() && !actual.roles.contains(role) {
                failures.push(format!("{}: sub-tags {tags:?} without role {role}; Actual: {actual:?}", case.name));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn assignments_respect_the_role_cap_and_retire_self_mill_without_regex_errors() {
    let (_, map) = fixture();
    assert_eq!(map.len(), cases().len());
    for case in cases() {
        let actual = assigned(&case.name);
        assert!(actual.roles.len() <= 4, "{}: {actual:?}", case.name);
        assert_eq!(actual.roles.iter().collect::<BTreeSet<_>>().len(), actual.roles.len(), "{}", case.name);
        assert!(!actual.roles.iter().any(|r| r == "self-mill"), "{}: obsolete role; {actual:?}", case.name);
        assert!(!actual.route.contains(&RouteReason::RegexError), "{}: {actual:?}", case.name);
    }
}

#[test]
fn independent_fixture_rule_generation_is_byte_deterministic() {
    let (index, first) = fixture();
    let second = roles::generate(index, "").unwrap();
    assert_eq!(serde_json::to_vec(first).unwrap(), serde_json::to_vec(&second).unwrap());
}
