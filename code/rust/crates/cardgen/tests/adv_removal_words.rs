//! Adversarial tests for the words of a removal's object (`dsl_parse::narrowed`), written by a reviewer.

use cardgen::dsl_parse::compile_card;
use cardgen::json::{J, dumps};

fn compiled(oracle: &str) -> String {
    let (abil, _) = compile_card("Test Card", oracle, "I", None);
    dumps(&J::Arr(abil.into_iter().map(J::Obj).collect()), None, false)
}

/// words that look plain keep their meaning, or leave the effect unread
#[test]
fn a_condition_is_kept_or_leaves_the_effect_unread() {
    for (oracle, filter) in [
        ("Destroy target tapped creature.", r#""tapped": true"#),
        ("Destroy target enchanted creature.", r#""enchanted": true"#),
        ("Destroy target legendary creature.", r#""legendary": true"#),
        ("Destroy target white creature.", r#""color": "W""#),
        ("Destroy target creature you don't control.", r#""controller": "opp""#),
        ("Destroy another target creature.", r#""other": true"#),
    ] {
        assert!(compiled(oracle).contains(filter), "{oracle} -> {}", compiled(oracle));
    }
    for oracle in [
        "Destroy one or two target creatures.",
        "Destroy two target creatures.",
        "Destroy target nonbasic land.",
        "Destroy target red or green creature.",
        "Destroy target creature that's red or green.",
        "Destroy the creature.",
    ] {
        assert_eq!(compiled(oracle), "[]", "{oracle}");
    }
}

/// two types side by side are both asked for: "artifact creature" is no plain creature
#[test]
#[ignore = "adv8: \"artifact creature\" is read as creature, open (no card in cards.json has it)"]
fn an_artifact_creature_is_not_any_creature() {
    let mut bad = vec![];
    for oracle in ["Destroy target artifact creature.", "Destroy target enchantment creature."] {
        let c = compiled(oracle);
        if c.contains(r#""filter": {"type": "creature"}"#) {
            bad.push(oracle);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// a spell on the stack is no permanent (Reprieve: "Return target spell to its owner's hand")
#[test]
#[ignore = "adv8: \"target spell\" is read as an object of removal, open (older)"]
fn a_spell_is_no_permanent_to_return() {
    let c = compiled("Return target spell to its owner's hand.");
    assert!(!c.contains(r#""do": "bounce""#), "{c}");
}
