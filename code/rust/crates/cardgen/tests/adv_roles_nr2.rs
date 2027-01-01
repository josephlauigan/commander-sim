//! Second adversarial pass on the 2026-12-22 new-role rules: one test per defect family found by reading the whole
//! catalog's role changes. Expectations follow the approved standard and its clarifications; Oracle records are
//! verbatim from the 2026-12-11 catalog.
use cardgen::knowledge::Index;
use cardgen::roles::{self, Assignment, RoleMap};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

const ORACLE: &str = include_str!("fixtures/adv_roles_nr2_oracle.json");

#[derive(Deserialize)]
struct Expectations {
    expectations: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    family: String,
    name: String,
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
        let dir = std::env::temp_dir().join(format!("adv-roles-nr2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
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

fn check(family: &str) {
    let mut checked = 0;
    let mut failures = Vec::new();
    for case in cases().iter().filter(|c| c.family == family) {
        checked += 1;
        let actual = assigned(&case.name);
        let has_sub = |role: &str, sub: &str| actual.sub_tags.get(role).is_some_and(|s| s.iter().any(|t| t == sub));
        let mut wrong = Vec::new();
        wrong.extend(case.roles.iter().filter(|r| !actual.roles.contains(r)).map(|r| format!("missing {r}")));
        wrong.extend(case.not_roles.iter().filter(|r| actual.roles.contains(r)).map(|r| format!("unexpected {r}")));
        for (role, subs) in &case.subs {
            wrong.extend(subs.iter().filter(|s| !has_sub(role, s)).map(|s| format!("missing {role}:{s}")));
        }
        for (role, subs) in &case.not_subs {
            wrong.extend(subs.iter().filter(|s| has_sub(role, s)).map(|s| format!("unexpected {role}:{s}")));
        }
        if !wrong.is_empty() {
            failures.push(format!("{}: {} (roles {:?})", case.name, wrong.join(", "), actual.roles));
        }
    }
    assert!(checked > 0, "unexercised family: {family}");
    let note = cases().iter().find(|c| c.family == family).map(|c| c.note.as_str()).unwrap_or_default();
    assert!(failures.is_empty(), "{note}\n{} of {checked} wrong:\n{}", failures.len(), failures.join("\n"));
}

macro_rules! families {
    ($($test:ident => $family:literal,)*) => {
        $(
            #[test]
            fn $test() {
                check($family);
            }
        )*

        #[test]
        fn every_fixture_family_has_a_test() {
            let tested = [$($family),*];
            let labelled: BTreeSet<&str> = cases().iter().map(|c| c.family.as_str()).collect();
            assert_eq!(labelled, tested.into_iter().collect());
        }
    };
}

families! {
    cards_put_from_library_or_hand_are_cheat => "cheat-from-library-or-hand",
    a_permanents_controller_putting_a_card_is_cheat => "cheat-permanents-controller",
    a_nonland_permanent_card_is_not_ramp => "nonland-permanent-is-not-ramp",
    untap_as_a_main_effect_is_untap => "untap-main-effect",
    rad_counters_and_dredge_are_mill => "rad-and-dredge-mill",
    a_one_card_mill_that_is_the_effect_is_mill => "one-card-mill-as-only-effect",
    an_attackers_controller_is_not_you => "mill-self-when-you-cannot-be-milled",
    control_ending_at_the_next_end_step_is_temporary => "theft-temporary",
    gaining_control_is_theft => "theft-missed",
    forcing_others_to_attack_is_goad => "goad-missed",
    toughness_loss_removal_is_shrink => "shrink-missed",
    mass_toughness_loss_is_a_wipe => "mass-toughness-drop-is-wipe",
    exiling_your_hand_for_new_cards_is_a_wheel => "wheel-exile-hand",
    keeping_discards_out_of_the_graveyard_is_not_graveyard_fill => "graveyard-fill-replacement",
    a_creature_that_only_shrinks_itself_is_not_removal_shrink => "self-shrink-is-not-removal-shrink",
}
