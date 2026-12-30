//! Adversarial T3b: which compiled dies listeners ALSO have hand-written dies code or a tagged drain observer (the
//! look-back would then count their deaths twice if both paths see a death); prints the census.

mod play_common;
use play_common::*;
use sim_core::dsl::model::Ability;
use sim_core::tag::Tag;

#[test]
fn compiled_dies_listeners_that_also_have_hand_written_dies_code_or_a_drain_tag() {
    let g = table(&["lurrus_edicts_retired", "mikaeus_retired", "molecule_man"]);
    let mut both = vec![];
    for d in db().iter().filter(|d| d.perm) {
        let listens = d.abilities.iter().any(|a| {
            matches!(a, Ability::Triggered { event, source, .. } if event == "dies" && source.as_deref() != Some("self"))
        });
        if !listens {
            continue;
        }
        let imp = g.registry.get(d.id);
        let hand = imp.is_some_and(|i| i.dies.is_some());
        let selfd = imp.is_some_and(|i| i.self_dies.is_some());
        let tagged = d.tag(Tag::Bartist) || d.tag(Tag::Drain);
        println!("LISTENER {:34} hand_dies={hand} self_dies={selfd} drain_tag={tagged} reg={}", d.name, imp.is_some());
        if hand || tagged {
            both.push(d.name.to_string());
        }
    }
    assert!(both.is_empty(), "compiled listeners that another dies path also handles: {both:?}");
}
