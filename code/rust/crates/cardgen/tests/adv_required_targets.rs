//! Adversarial review of `targets::required` (round 8 of the copy-effect repairs): the targets a spell has to have. An
//! ignored test is an open defect and fails with `--ignored`.
use cardgen::targets::required;

/// (the text the scryfall cache gives, a target it has to have)
#[test]
fn optional_and_alternative_targets_ask_for_nothing() {
    for text in [
        "Destroy up to one target artifact.",
        "Destroy any number of target creatures.",
        "Destroy X target artifacts.",
        "Return target nonland permanent you don't control to its owner's hand.\nOverload {6}{U}",
        "Choose one —\n• Destroy target artifact.\n• Draw a card.",
        "Destroy all creatures.",
    ] {
        assert!(required(text, false).is_none(), "{text}");
    }
    for text in [
        "Destroy target artifact.",
        "Choose one —\n• Destroy target artifact.\n• Destroy target enchantment.",
        "Return target creature card from your graveyard to your hand.",
        "Counter target spell.",
    ] {
        assert!(required(text, false).is_some(), "{text}");
    }
}

/// a split card casts either half, and the text given is the first half's alone: what it needs says nothing of the other
#[test]
#[ignore = "adv9: a split card's first half decides what the whole card needs (Wear // Tear), open (new)"]
fn a_split_card_is_not_held_to_the_targets_of_its_first_half() {
    let wear = "Destroy target artifact.\nFuse (You may cast one or both halves of this card from your hand.)";
    assert!(required(wear, true).is_none());
}

/// "target creature or legendary spell" may take a legendary spell that is no creature
#[test]
#[ignore = "adv9: Icy Reception is held to a creature spell, a legendary one is not enough, open (new)"]
fn a_creature_or_legendary_spell_is_not_a_creature_spell() {
    let both = required("Counter target creature or legendary spell unless its controller pays {3}.", false);
    let creature = required("Counter target creature spell unless its controller pays {3}.", false);
    let text = |j: Option<cardgen::json::J>| j.map(|j| format!("{j:?}"));
    assert_ne!(text(both), text(creature));
}
