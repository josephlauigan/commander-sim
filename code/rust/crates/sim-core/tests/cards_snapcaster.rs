//! Snapcaster Mage (impls/snapcaster.rs) against its Oracle text: "Flash. When this creature enters, target instant or
//! sorcery card in your graveyard gains flashback until end of turn. The flashback cost is equal to its mana cost."
//! Each expectation follows that text and the comprehensive rules (118.9: no alternative cost with flashback, 702.34:
//! a flashback card is exiled whenever it leaves the stack), not what the engine did before.

mod play_common;
use play_common::*;
use sim_core::ai::brain::{self, Situation};
use sim_core::engine::{cast, stack, zones};
use sim_core::hooks::Action;
use sim_core::human::legal::{GyKind, check_cast_gy};
use sim_core::ids::CardId;
use sim_core::impls::snapcaster::marked;
use sim_core::state::{Ctx, Step};
use sim_core::testkit::parts::gy_mode;
use std::sync::{Arc, Mutex};

const SNAP: &str = "Snapcaster Mage";

fn tbl() -> Game {
    let mut g = table(&["tymna_esior", "yshtola", "karn"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn to_gy(g: &mut Game, p: PlayerId, names: &[&str]) -> Vec<CardId> {
    let cs: Vec<CardId> = names.iter().map(|n| take(g, p, n)).collect();
    g.player_mut(p).gy.extend(&cs);
    cs
}

fn names(g: &Game, cs: &[CardId]) -> Vec<String> {
    cs.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn in_exile(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).exile.iter().any(|&c| &*g.db.get(c).name == name)
}

fn in_hand(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).hand.iter().any(|&c| &*g.db.get(c).name == name)
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

/// P0 casts Snapcaster Mage from the hand (paid for: the card code is what is under test)
fn cast_snap(g: &mut Game, p: PlayerId) -> CardId {
    let c = hand(g, p, &[SNAP])[0];
    let _ = cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
    c
}

/// a person at P0 who answers a question by `pick` (None: decline), always passing priority; every question is recorded
type Asked = Arc<Mutex<Vec<(String, Vec<String>)>>>;
fn person(g: &mut Game, pick: impl Fn(&Request) -> Option<usize> + Send + 'static) -> Asked {
    let asked: Asked = Arc::new(Mutex::new(vec![]));
    let a2 = asked.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        a2.lock().unwrap().push((r.prompt.to_string(), r.choices.iter().map(|c| c.to_string()).collect()));
        match pick(r) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    g.humans.add(P0, h);
    asked
}

fn choice_with(r: &Request, word: &str) -> Option<usize> {
    r.choices.iter().position(|c| c.contains(word))
}

// ------------------------------------------------------------------ the trigger and its target
#[test]
fn the_ai_marks_one_instant_or_sorcery_of_its_own_graveyard() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Swords to Plowshares", "Demonic Tutor", "Sol Ring", "Dockside Extortionist"]);
    to_gy(&mut g, P1, &["Counterspell"]);
    cast_snap(&mut g, P0);
    let m = marked(&g, P0);
    assert_eq!(m.len(), 1, "one target: {:?}", names(&g, &m));
    let n = &*g.db.get(m[0]).name;
    assert!(n == "Swords to Plowshares" || n == "Demonic Tutor", "an instant or sorcery of its own: {n}");
    assert!(marked(&g, P1).is_empty(), "nothing is marked for the opponent");
}

#[test]
fn a_person_chooses_among_their_own_instants_and_sorceries_only() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Swords to Plowshares", "Demonic Tutor", "Sol Ring", "Dockside Extortionist"]);
    to_gy(&mut g, P1, &["Counterspell"]);
    let asked = person(&mut g, |r| choice_with(r, "Demonic Tutor"));
    cast_snap(&mut g, P0);
    let a = asked.lock().unwrap();
    assert_eq!(a.len(), 1, "asked once: {a:?}");
    assert!(a[0].0.contains("Snapcaster"), "{a:?}");
    let c = &a[0].1;
    assert_eq!(c.len(), 2, "two instants or sorceries of their own: {c:?}");
    assert!(c.iter().any(|x| x.contains("Swords")) && c.iter().any(|x| x.contains("Demonic Tutor")), "{c:?}");
    assert!(!c.iter().any(|x| x.contains("Counterspell")), "not the opponent's graveyard: {c:?}");
    assert!(!c.iter().any(|x| x.contains("Sol Ring") || x.contains("Dockside")), "not a permanent card: {c:?}");
    drop(a);
    assert_eq!(names(&g, &marked(&g, P0)), ["Demonic Tutor"]);
}

#[test]
fn with_no_instant_or_sorcery_in_the_graveyard_the_trigger_does_nothing() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Sol Ring"]);
    cast_snap(&mut g, P0);
    assert!(marked(&g, P0).is_empty());
    assert!(has_perm(&g, P0, SNAP), "Snapcaster is a 2/1 flash body all the same");
}

// ------------------------------------------------------------------ the cast: cost, no alternative cost, exile
#[test]
fn the_flashback_cost_is_the_mana_cost_and_a_person_casts_it_once_then_it_is_exiled() {
    let mut g = tbl();
    let c = to_gy(&mut g, P0, &["Dark Ritual"])[0];
    assert_eq!(gy_mode(&g, P0, c), None, "no flashback before Snapcaster");
    let _asked = person(&mut g, |_| Some(0));
    cast_snap(&mut g, P0);
    assert_eq!(gy_mode(&g, P0, c), Some((GyKind::Flashback, 0, "B".to_string())), "its mana cost, {{B}}");
    // without {B} it can't be cast (the flashback cost is not free)
    let _h = seat(&mut g, P0, vec![act(json!({"do": "cast", "zone": "gy", "card": 0})), pass()]);
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert!(in_gy(&g, P0, "Dark Ritual"), "no mana, no cast");
    // with {B} it is (the mana it adds empties with the phase)
    pool(&mut g, P0, &[('B', 1)]);
    let _h = seat(&mut g, P0, vec![act(json!({"do": "cast", "zone": "gy", "card": 0})), pass()]);
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert!(in_exile(&g, P0, "Dark Ritual"), "exiled after it resolved");
    assert!(!in_gy(&g, P0, "Dark Ritual"));
    assert_eq!(gy_mode(&g, P0, c), None, "gone: it cannot be cast twice");
}

#[test]
fn force_of_will_from_the_graveyard_costs_its_mana_cost_with_no_alternative_cost() {
    let mut g = tbl();
    let c = to_gy(&mut g, P0, &["Force of Will"])[0];
    let _asked = person(&mut g, |_| Some(0));
    cast_snap(&mut g, P0);
    // {3}{U}{U}: the card's mana cost; flashback is itself an alternative cost (CR 118.9), so no pitch is offered
    assert_eq!(gy_mode(&g, P0, c), Some((GyKind::Flashback, 3, "UU".to_string())));
    hand(&mut g, P0, &["Brainstorm"]); // a blue card in hand that Force's pitch would exile
    // a counterspell is cast from the graveyard at a spell on the stack (gycast-c): with the stack empty there is nothing to counter
    pool(&mut g, P0, &[('U', 2), ('C', 3)]);
    let why = check_cast_gy(&g, P0, c).expect("a counterspell is refused from the graveyard with nothing to counter");
    assert!(why.contains("counters a spell"), "{why}");
}

#[test]
fn a_sorcery_is_castable_from_the_graveyard_only_at_sorcery_speed() {
    let mut g = tbl();
    let c = to_gy(&mut g, P0, &["Demonic Tutor"])[0];
    let _asked = person(&mut g, |_| Some(0));
    cast_snap(&mut g, P0);
    pool(&mut g, P0, &[('B', 2)]);
    assert_eq!(check_cast_gy(&g, P0, c), None, "your main phase, empty stack");
    g.step = Step::End;
    assert!(check_cast_gy(&g, P0, c).is_some(), "not in your end step: it is a sorcery");
    g.step = Step::Main1;
    g.active = Some(P1);
    // the turn stamp changed too (it is the opponent's turn), so the flashback has ended; check timing on its own
    assert!(check_cast_gy(&g, P0, c).is_some());
}

#[test]
fn an_instant_is_castable_from_the_graveyard_on_the_opponents_turn_the_turn_it_was_marked() {
    let mut g = tbl();
    g.active = Some(P1);
    g.step = Step::End;
    let c = to_gy(&mut g, P0, &["Dark Ritual"])[0];
    let _asked = person(&mut g, |_| Some(0));
    cast_snap(&mut g, P0);
    assert_eq!(gy_mode(&g, P0, c), Some((GyKind::Flashback, 0, "B".to_string())));
    pool(&mut g, P0, &[('B', 1)]);
    assert_eq!(check_cast_gy(&g, P0, c), None, "an instant at the opponent's end step");
}

#[test]
fn the_ai_pays_the_mana_cost_through_do_cast_and_the_card_is_exiled() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Cyclonic Rift"]);
    cast_snap(&mut g, P0);
    assert_eq!(names(&g, &marked(&g, P0)), ["Cyclonic Rift"]);
    lands(&mut g, P0, "Island", 2, false);
    perm(&mut g, P1, "Sol Ring");
    let c = card(&g, "Cyclonic Rift");
    let before = sim_core::engine::mana::total_mana(&g, P0, false);
    assert!(brain::do_cast(&mut g, P0, c, Some(sim_core::sym::intern("gy"))).unwrap());
    assert_eq!(before - sim_core::engine::mana::total_mana(&g, P0, false), 2, "{{1}}{{U}}");
    assert!(in_exile(&g, P0, "Cyclonic Rift"), "exiled, not in the graveyard");
    assert!(!in_gy(&g, P0, "Cyclonic Rift"));
}

#[test]
fn the_ai_is_offered_the_marked_card_as_a_flashback_option_at_its_cost() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Demonic Tutor"]);
    cast_snap(&mut g, P0);
    lands(&mut g, P0, "Swamp", 2, false);
    let s = Situation::new(&g, P0);
    let opts = brain::extra_options(&mut g, P0, &s, false, true);
    let o = opts.iter().find(|o| matches!(&o.act, Some(Action::Cast { zone: Some("gy"), .. })));
    assert!(
        o.is_some_and(|o| o.label.contains("Demonic Tutor")),
        "offered: {:?}",
        opts.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    // no mana: not offered
    let mut g2 = tbl();
    to_gy(&mut g2, P0, &["Demonic Tutor"]);
    cast_snap(&mut g2, P0);
    let s2 = Situation::new(&g2, P0);
    let opts2 = brain::extra_options(&mut g2, P0, &s2, false, true);
    assert!(!opts2.iter().any(|o| matches!(&o.act, Some(Action::Cast { zone: Some("gy"), .. }))), "unaffordable");
}

#[test]
fn an_additional_cost_is_still_paid_diabolic_intent_sacrifices_a_creature() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Diabolic Intent"]);
    cast_snap(&mut g, P0);
    let fodder = perm(&mut g, P0, "Sol Ring");
    let _ = fodder;
    perm(&mut g, P0, "Dockside Extortionist");
    lands(&mut g, P0, "Swamp", 2, false);
    let c = card(&g, "Diabolic Intent");
    let before = g.player(P0).perms.iter().filter(|&&m| g.is_creature(m)).count();
    assert!(brain::do_cast(&mut g, P0, c, Some(sim_core::sym::intern("gy"))).unwrap());
    let after = g.player(P0).perms.iter().filter(|&&m| g.is_creature(m)).count();
    assert_eq!(after, before - 1, "a creature was sacrificed as the additional cost");
    assert!(in_exile(&g, P0, "Diabolic Intent"));
}

#[test]
fn a_countered_flashback_spell_is_exiled_not_put_in_the_graveyard() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Dark Ritual"]);
    cast_snap(&mut g, P0);
    perm(&mut g, P1, "Jin-Gitaxias, Progress Tyrant"); // counters the first instant, artifact or sorcery each turn
    pool(&mut g, P0, &[('B', 1)]);
    let c = card(&g, "Dark Ritual");
    let ok = cast::cast_card(&mut g, P0, c, sim_core::sym::intern("gy"), Ctx::default())
        .map(sim_core::engine::cast::CastOutcome::resolved)
        .unwrap();
    assert!(!ok, "countered");
    assert!(in_exile(&g, P0, "Dark Ritual"), "exiled");
    assert!(!in_gy(&g, P0, "Dark Ritual"), "and not in the graveyard");
}

#[test]
fn a_flashback_spell_with_no_legal_target_fizzles_and_is_exiled() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Swords to Plowshares"]);
    cast_snap(&mut g, P0);
    let t = token(&mut g, P1, 2);
    let c = card(&g, "Swords to Plowshares");
    let ctx = Ctx { target: Some(t), ..Ctx::default() };
    zones::die(&mut g, t, "dies").unwrap(); // gone before it resolves
    let _ = cast::cast_card(&mut g, P0, c, sim_core::sym::intern("gy"), ctx).unwrap();
    assert!(in_exile(&g, P0, "Swords to Plowshares"), "exiled whether it resolved or fizzled");
    assert!(!in_gy(&g, P0, "Swords to Plowshares"));
}

// ------------------------------------------------------------------ how long the mark lasts
#[test]
fn the_mark_ends_at_end_of_turn() {
    let mut g = tbl();
    let c = to_gy(&mut g, P0, &["Dark Ritual"])[0];
    cast_snap(&mut g, P0);
    assert_eq!(marked(&g, P0), vec![c]);
    g.active = Some(P1); // the next turn
    assert!(marked(&g, P0).is_empty(), "until end of turn");
    assert_eq!(gy_mode(&g, P0, c), None);
}

#[test]
fn a_card_that_leaves_the_graveyard_and_comes_back_is_a_new_object_with_no_flashback() {
    let mut g = tbl();
    let c = to_gy(&mut g, P0, &["Dark Ritual"])[0];
    cast_snap(&mut g, P0);
    assert_eq!(marked(&g, P0), vec![c]);
    // returned to the hand (Regrowth) and discarded again
    g.player_mut(P0).gy.retain(|&x| x != c);
    g.player_mut(P0).hand.push(c);
    assert!(marked(&g, P0).is_empty(), "not in the graveyard: no flashback");
    zones::discard_cards(&mut g, P0, &[c]).unwrap();
    assert!(in_gy(&g, P0, "Dark Ritual"));
    assert!(marked(&g, P0).is_empty(), "back in the graveyard as a new object: the mark is gone");
    assert_eq!(gy_mode(&g, P0, c), None);
}

#[test]
fn a_marked_card_returned_to_the_hand_and_cast_from_there_loses_the_mark() {
    let mut g = tbl();
    let c = to_gy(&mut g, P0, &["Dark Ritual"])[0];
    cast_snap(&mut g, P0);
    g.player_mut(P0).gy.retain(|&x| x != c);
    g.player_mut(P0).hand.push(c);
    let _ = cast::cast_card(&mut g, P0, c, sim_core::sym::intern("hand"), Ctx::default()).unwrap();
    assert!(in_gy(&g, P0, "Dark Ritual"), "cast from the hand: it goes to the graveyard");
    assert!(marked(&g, P0).is_empty());
    assert_eq!(gy_mode(&g, P0, c), None, "no flashback for the new object");
}

// ------------------------------------------------------------------ Elesh Norn, Hushbringer, blinking
#[test]
fn your_elesh_norn_runs_the_trigger_twice_and_the_second_picks_another_card() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Swords to Plowshares", "Demonic Tutor", "Dark Ritual"]);
    perm(&mut g, P0, "Elesh Norn, Mother of Machines");
    cast_snap(&mut g, P0);
    let m = marked(&g, P0);
    assert_eq!(m.len(), 2, "two instances, two different cards: {:?}", names(&g, &m));
    assert_ne!(m[0], m[1]);
}

#[test]
fn an_opposing_elesh_norn_stops_the_trigger() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Swords to Plowshares", "Demonic Tutor"]);
    perm(&mut g, P1, "Elesh Norn, Mother of Machines");
    cast_snap(&mut g, P0);
    assert!(marked(&g, P0).is_empty(), "permanents entering cause no abilities of yours to trigger");
}

#[test]
fn hushbringer_stops_the_trigger_of_a_creature() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Swords to Plowshares", "Demonic Tutor"]);
    perm(&mut g, P1, "Hushbringer");
    cast_snap(&mut g, P0);
    assert!(marked(&g, P0).is_empty(), "creatures entering don't cause abilities to trigger");
}

#[test]
fn blinking_snapcaster_marks_another_card() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Dark Ritual", "Swords to Plowshares"]);
    cast_snap(&mut g, P0);
    assert_eq!(marked(&g, P0).len(), 1);
    let m = perms_named(&g, P0, SNAP)[0];
    zones::bounce(&mut g, m).unwrap();
    let c = g.player(P0).hand.iter().copied().find(|&c| &*g.db.get(c).name == SNAP).unwrap();
    let _ = cast::cast_card(&mut g, P0, c, sim_core::sym::intern("hand"), Ctx::default()).unwrap(); // enters again
    assert_eq!(marked(&g, P0).len(), 2, "each entering is another flashback: {:?}", names(&g, &marked(&g, P0)));
}

// ------------------------------------------------------------------ interactions
#[test]
fn hexing_squelcher_makes_the_flashback_spell_uncounterable() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Cyclonic Rift"]);
    cast_snap(&mut g, P0);
    perm(&mut g, P1, "Sol Ring");
    let c = card(&g, "Cyclonic Rift");
    // a counterspell answers the flashback cast like any other cast of the card
    hand(&mut g, P1, &["Counterspell"]);
    lands(&mut g, P1, "Island", 2, false);
    let it = stack::spell_item(&mut g, P0, c, Ctx::default(), 9.0);
    assert!(stack::counterable(&g, &it), "an ordinary spell can be countered");
    perm(&mut g, P0, "Hexing Squelcher");
    let it = stack::spell_item(&mut g, P0, c, Ctx::default(), 9.0);
    assert!(!stack::counterable(&g, &it), "spells you control can't be countered, the flashback cast too");
    lands(&mut g, P0, "Island", 2, false);
    let ok = cast::cast_card(&mut g, P0, c, sim_core::sym::intern("gy"), Ctx::default())
        .map(sim_core::engine::cast::CastOutcome::resolved)
        .unwrap();
    assert!(ok, "it resolved");
    assert!(in_exile(&g, P0, "Cyclonic Rift"), "exiled after resolving");
    assert!(in_hand(&g, P1, "Counterspell"), "the counterspell was never cast");
}

#[test]
fn underworld_breach_and_flashback_on_one_card_make_one_cast() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Dark Ritual", "Sol Ring", "Mana Vault", "Mox Opal"]);
    perm(&mut g, P0, "Underworld Breach");
    let _asked = person(&mut g, |_| Some(0));
    cast_snap(&mut g, P0);
    let c = card(&g, "Dark Ritual");
    assert_eq!(marked(&g, P0), vec![c]);
    // both permissions give its mana cost; the person casts it once, by flashback, so nothing is sacrificed and the
    // card is exiled the ordinary way
    assert_eq!(gy_mode(&g, P0, c), Some((GyKind::Flashback, 0, "B".to_string())));
    pool(&mut g, P0, &[('B', 1)]);
    let gy_idx = g.player(P0).gy.iter().position(|&x| x == c).unwrap();
    let _h = seat(&mut g, P0, vec![act(json!({"do": "cast", "zone": "gy", "card": gy_idx})), pass()]);
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert!(in_exile(&g, P0, "Dark Ritual"));
    assert_eq!(g.player(P0).gy.len(), 3, "the other three cards stayed: no escape cost was paid");
}

// ------------------------------------------------------------------ the AI's choice and the Oracle line
#[test]
fn the_ai_marks_a_castable_card_over_one_it_cannot_pay_for() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Force of Will", "Dark Ritual"]);
    lands(&mut g, P0, "Swamp", 1, false);
    cast_snap(&mut g, P0);
    assert_eq!(names(&g, &marked(&g, P0)), ["Dark Ritual"], "{{3}}{{U}}{{U}} is out of reach, {{B}} is not");
}

#[test]
fn the_ai_rebuys_demonic_consultation_for_the_oracle_line_and_wins() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Demonic Consultation", "Swords to Plowshares"]);
    hand(&mut g, P0, &["Thassa's Oracle"]);
    lands(&mut g, P0, "Island", 4, false);
    lands(&mut g, P0, "Swamp", 1, false);
    cast_snap(&mut g, P0);
    assert_eq!(names(&g, &marked(&g, P0)), ["Demonic Consultation"], "the Oracle line comes first");
    let i = sim_core::impls::combos::combo_index("Oracle + Demonic Consultation").expect("the combo");
    assert!(sim_core::impls::combos::ready(&g, P0, i), "Oracle in hand, Consultation castable from the graveyard");
    sim_core::impls::combos::attempt(&mut g, P0, i as i64).unwrap();
    assert!(g.over && g.winner == Some(P0), "Oracle with an empty library wins");
    assert!(in_exile(&g, P0, "Demonic Consultation"), "Consultation was cast from the graveyard and exiled");
}

#[test]
fn the_ai_offers_to_cast_snapcaster_when_the_graveyard_has_a_spell_to_rebuy() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Demonic Tutor"]);
    hand(&mut g, P0, &[SNAP]);
    lands(&mut g, P0, "Island", 2, false);
    lands(&mut g, P0, "Swamp", 2, false);
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    let labels: Vec<String> = opts.iter().map(|o| format!("{} {:.2}", o.label, o.utility)).collect();
    assert!(opts.iter().any(|o| o.label.contains(SNAP)), "Snapcaster is an option: {labels:?}");
}

#[test]
fn a_marked_counterspell_is_refused_for_a_person_with_nothing_on_the_stack() {
    let mut g = tbl();
    let c = to_gy(&mut g, P0, &["Counterspell"])[0];
    let _asked = person(&mut g, |_| Some(0));
    cast_snap(&mut g, P0);
    assert_eq!(marked(&g, P0), vec![c]);
    pool(&mut g, P0, &[('U', 2)]);
    let why = check_cast_gy(&g, P0, c).expect("a counterspell has no spell to counter");
    assert!(why.contains("counters a spell"), "{why}");
}

#[test]
fn with_no_target_the_trigger_is_not_put_on_the_stack() {
    let mut g = tbl();
    to_gy(&mut g, P0, &["Sol Ring"]);
    let before = g.stack_pushes;
    cast_snap(&mut g, P0);
    assert_eq!(g.stack_pushes, before + 1, "only Snapcaster's own spell was on the stack: no trigger (CR 603.3d)");
}
