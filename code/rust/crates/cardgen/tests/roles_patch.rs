//! `[[patch]]` entries in roles_overrides.toml: a per-role correction of the rules' answer for one card. Offline.
use cardgen::knowledge::Index;
use cardgen::roles::{self, Assignment, Source};
use std::path::PathBuf;

fn fixture() -> Index {
    Index::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/roles_oracle.json")).unwrap()
}
fn name_of(i: &Index, id: &str) -> String {
    i.cards.iter().find(|c| c.raw.oracle_id == id).unwrap().raw.name.clone()
}
/// a deck card whose rules answer satisfies `pick`, with its unpatched assignment
fn find(i: &Index, pick: impl Fn(&Assignment) -> bool) -> (String, String, Assignment) {
    let base = roles::generate(i, "").unwrap();
    base.iter()
        .filter(|(id, a)| pick(a) && i.lookup(&name_of(i, id)).len() == 1)
        .map(|(id, a)| (id.clone(), name_of(i, id), a.clone()))
        .next()
        .expect("the fixture has a card of this shape")
}
fn t(s: &str) -> String {
    format!("{s:?}")
}
fn role_not_in(a: &Assignment) -> String {
    roles::IDS.iter().find(|r| !a.roles.iter().any(|x| x == *r)).unwrap().to_string()
}

#[test]
fn a_patch_removes_one_role_and_leaves_everything_else_alone() {
    let i = fixture();
    let (id, name, before) = find(&i, |a| a.roles.len() >= 2 && a.roles.iter().all(|r| !a.evidence[r].certain));
    let gone = before.roles[0].clone();
    let text = format!("[[patch]]\nname={}\nremove=[{}]\nnote='audit'\n", t(&name), t(&gone));
    let after = roles::generate(&i, &text).unwrap()[&id].clone();
    assert_eq!(after.roles, before.roles[1..], "the removed role is gone, the order of the rest is kept");
    assert_eq!(after.primary, before.roles[1], "the primary moves to the first role left");
    assert!(!after.evidence.contains_key(&gone));
    for r in &after.roles {
        assert_eq!(after.evidence[r].source, before.evidence[r].source, "{r} keeps its rule evidence");
        assert_eq!(after.evidence[r].rule, before.evidence[r].rule);
    }
    assert_eq!((after.needs_llm, after.route.len()), (before.needs_llm, before.route.len()), "routing untouched");
}

#[test]
fn a_patch_adds_a_role_last_with_override_evidence_and_the_note() {
    let i = fixture();
    let (id, name, before) = find(&i, |a| a.roles.len() <= 2);
    let new = role_not_in(&before);
    let text = format!("[[patch]]\nname={}\nadd=[{}]\nnote='audited yes'\n", t(&name), t(&new));
    let after = roles::generate(&i, &text).unwrap()[&id].clone();
    assert_eq!(after.roles.last(), Some(&new));
    assert_eq!(after.roles[..before.roles.len()], before.roles[..]);
    assert_eq!(after.primary, before.primary, "adding never changes the primary of a card that has one");
    let e = &after.evidence[&new];
    assert_eq!((e.source, e.certain, e.rule.as_str()), (Source::Override, false, "audited yes"));
    assert_eq!(after.needs_llm, before.needs_llm);
}

#[test]
fn a_patch_changes_the_fingerprint_and_only_its_own_card() {
    let i = fixture();
    let (id, name, before) = find(&i, |a| a.roles.len() >= 1 && a.roles.iter().all(|r| !a.evidence[r].certain));
    let text = format!("[[patch]]\nname={}\nremove=[{}]\nnote='x'\n", t(&name), t(&before.roles[0]));
    let base = roles::generate(&i, "").unwrap();
    let patched = roles::generate(&i, &text).unwrap();
    assert_ne!(base.meta.rules_fnv, patched.meta.rules_fnv);
    for (k, a) in base.iter() {
        if *k != id {
            assert_eq!(a, &patched[k], "{k}");
        }
    }
}

#[test]
fn a_patch_that_does_not_fit_the_rules_answer_is_an_error() {
    let i = fixture();
    let (_, name, before) = find(&i, |a| a.roles.len() >= 1 && a.roles.iter().all(|r| !a.evidence[r].certain));
    let have = before.roles[0].clone();
    let lack = role_not_in(&before);
    let n = t(&name);
    for (why, text) in [
        ("remove a role the rules do not give", format!("[[patch]]\nname={n}\nremove=[{}]\nnote='x'\n", t(&lack))),
        ("add a role the rules already give", format!("[[patch]]\nname={n}\nadd=[{}]\nnote='x'\n", t(&have))),
        ("same role added and removed", format!("[[patch]]\nname={n}\nadd=[{0}]\nremove=[{0}]\nnote='x'\n", t(&lack))),
        ("nothing to do", format!("[[patch]]\nname={n}\nnote='x'\n")),
        ("blank note", format!("[[patch]]\nname={n}\nadd=[{}]\nnote='  '\n", t(&lack))),
        ("missing note", format!("[[patch]]\nname={n}\nadd=[{}]\n", t(&lack))),
        ("unknown role", format!("[[patch]]\nname={n}\nadd=['nope']\nnote='x'\n")),
        ("role twice", format!("[[patch]]\nname={n}\nadd=[{0},{0}]\nnote='x'\n", t(&lack))),
        ("unknown card", "[[patch]]\nname='Not A Card In The Catalog'\nadd=['ramp']\nnote='x'\n".to_string()),
        ("unknown field", format!("[[patch]]\nname={n}\nadd=[{}]\nroles=['ramp']\nnote='x'\n", t(&lack))),
        (
            "two patches for one card",
            format!("[[patch]]\nname={n}\nadd=[{0}]\nnote='x'\n[[patch]]\nname={n}\nadd=[{0}]\nnote='y'\n", t(&lack)),
        ),
        (
            "a patch and a full override for one card",
            format!("[[patch]]\nname={n}\nadd=[{}]\nnote='x'\n[[card]]\nname={n}\nroles=[]\nnote='y'\n", t(&lack)),
        ),
    ] {
        assert!(roles::generate(&i, &text).is_err(), "must reject ({why}): {text:?}");
    }
}

#[test]
fn a_patch_cannot_take_a_card_over_four_roles_or_remove_a_certain_role() {
    let i = fixture();
    let (_, name, before) = find(&i, |a| a.roles.len() == 4);
    let extra = role_not_in(&before);
    let text = format!("[[patch]]\nname={}\nadd=[{}]\nnote='x'\n", t(&name), t(&extra));
    let err = roles::generate(&i, &text).unwrap_err();
    assert!(err.contains("at most four"), "{err}");
    let (_, cname, cert) = find(&i, |a| a.roles.iter().any(|r| a.evidence[r].certain));
    let r = cert.roles.iter().find(|r| cert.evidence[*r].certain).unwrap();
    let err =
        roles::generate(&i, &format!("[[patch]]\nname={}\nremove=[{}]\nnote='x'\n", t(&cname), t(r))).unwrap_err();
    assert!(err.contains("certain"), "{err}");
}
