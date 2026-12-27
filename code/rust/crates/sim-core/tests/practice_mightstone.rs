//! The Mightstone and Weakstone played by a person: "choose one: draw two cards, or target creature gets -5/-5". A targeted
//! mode needs a legal target, so with no creature on the table the person is not asked to pick one (a practice game once
//! panicked with `index out of bounds` in `pick_perm` on an empty candidate list).

mod play_common;
use play_common::*;

fn person(g: &mut Game, mode: Option<&'static str>) -> std::sync::Arc<ScriptHuman> {
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| match &*r.kind {
        "priority" => Answer::Action(json!({"do": "pass"})),
        "mode" => Answer::Pick(r.choices.iter().position(|c| c.contains(mode.expect("no mode question"))).unwrap()),
        "target" => Answer::Pick(0),
        _ => Answer::Decline,
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    h
}

fn enter(g: &mut Game, m: PermId) {
    let imp = g.registry.get(card(g, "The Mightstone and Weakstone")).unwrap();
    (imp.etb.unwrap())(g, m, P0, m).unwrap();
}

#[test]
fn with_no_creature_the_person_just_draws_two() {
    let mut g = table(&["tymna_esior", "jin_gitaxias_retired"]);
    let m = perm(&mut g, P0, "The Mightstone and Weakstone");
    let h = person(&mut g, None);
    let n = g.player(P0).hand.len();
    enter(&mut g, m);
    assert_eq!(g.player(P0).hand.len(), n + 2);
    assert!(h.asked().iter().all(|r| &*r.kind != "mode" && &*r.kind != "target"), "no mode or target question");
}

#[test]
fn with_a_creature_the_person_may_still_shrink_it() {
    let mut g = table(&["tymna_esior", "jin_gitaxias_retired"]);
    let m = perm(&mut g, P0, "The Mightstone and Weakstone");
    let victim = perm(&mut g, P1, "Guttersnipe");
    let h = person(&mut g, Some("-5/-5"));
    let n = g.player(P0).hand.len();
    enter(&mut g, m);
    assert!(!g.player(P1).perms.contains(&victim), "the creature died to -5/-5");
    assert_eq!(g.player(P0).hand.len(), n, "no cards drawn");
    assert!(h.asked().iter().any(|r| &*r.kind == "mode"));
}
