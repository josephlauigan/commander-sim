//! A destroy, exile or bounce effect is compiled only when every word of its object is one the filter says: a
//! condition left out would make the effect reach more than the card does.

use cardgen::dsl_parse::compile_card;
use cardgen::json::{J, dumps};

/// the compiled abilities as compact JSON
fn compiled(oracle: &str) -> String {
    let (abil, _) = compile_card("Test Card", oracle, "I", None);
    dumps(&J::Arr(abil.into_iter().map(J::Obj).collect()), None, false)
}

#[test]
fn a_word_nothing_says_leaves_the_effect_unread() {
    for oracle in [
        "Destroy all Equipment attached to that creature.",
        "Destroy all Auras and Equipment.",
        "Destroy target artifact or enchantment if its mana value is less than or equal to the number of cards in your hand.",
        "Destroy all attacking creatures.",
        "Exile all creatures dealt damage this turn.",
        "Destroy target nonbasic creature.",
        "Destroy target non-Angel, non-Demon, non-Devil, non-Dragon creature.",
        "Exile target noncreature, nonland permanent.",
    ] {
        let c = compiled(oracle);
        assert!(!c.contains(r#""do": "destroy""#) && !c.contains(r#""do": "exile""#), "{oracle} -> {c}");
    }
}

#[test]
fn the_words_the_filter_says_are_kept() {
    for (oracle, filter) in [
        ("Destroy target creature, enchantment, or planeswalker.", r#"{"type": "cep"}"#),
        ("Exile target noncreature artifact or noncreature enchantment.", r#"{"type": "ae", "not_type": "creature"}"#),
        ("Exile up to one other target non-Fox creature.", r#""subtype": "non-fox""#),
        ("Destroy target creature with no counters on it.", r#""counters": false"#),
        (
            "Return another target permanent you control and all Auras you control attached to it to their owner's hand.",
            r#""do": "bounce""#,
        ),
        ("Destroy all creatures that aren't enchanted.", r#""enchanted": false"#),
        ("Destroy all nonland permanents your opponents control.", r#"{"type": "nonland", "controller": "opp"}"#),
    ] {
        let c = compiled(oracle);
        assert!(c.contains(filter), "{oracle} -> {c}");
    }
}
