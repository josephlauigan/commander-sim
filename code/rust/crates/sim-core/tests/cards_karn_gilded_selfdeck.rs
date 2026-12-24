//! Karn, Gilded Guardian: the self-deck backup win (impls/karn_gilded_selfdeck.rs) and Karn's decking guard with an outlet
//! (impls/karn_gilded.rs). Laboratory Maniac or Jace, Wielder of Mysteries on the battlefield, then Demonic Consultation or
//! Tainted Pact exiles the library and a draw wins. The expected results come from the Oracle text of the five cards and the
//! brief (`/tmp/handoff/kg-selfdeck-brief.md`), not from what the engine did before. A person's casts are in
//! `practice_karn_gilded_selfdeck.rs`; the Oracle line of the Tymna/Thrasios deck keeps its own tests.

mod play_common;
use play_common::*;
use sim_core::ai::{act, brain};
use sim_core::hooks::Action;
use sim_core::ids::CardId;
use sim_core::impls::karn_gilded::{DECKING, WIN, reenter_bonus};
use sim_core::impls::karn_gilded_selfdeck::LINE;
use sim_core::state::{Step, TurnStamp};
use sim_core::testkit::parts;
use std::sync::{Arc, Mutex};

const MANIAC: &str = "Laboratory Maniac";
const JACE: &str = "Jace, Wielder of Mysteries";
const CONSULT: &str = "Demonic Consultation";
const PACT: &str = "Tainted Pact";
const BRAINSTORM: &str = "Brainstorm";
const KARN: &str = "Karn, Gilded Guardian";

/// P0 plays the karn_gilded deck in its first main phase with an empty hand; P1 plays another deck (a full library)
fn tbl() -> Game {
    let mut g = table(&["karn_gilded", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.log = Some(vec![]);
    g
}

/// the line's own option, if the AI offers it now
fn line(g: &mut Game) -> Option<String> {
    brain::main_options(g, P0, false)
        .unwrap()
        .into_iter()
        .find(|o| o.label.starts_with("self-deck win"))
        .map(|o| o.label)
}

/// perform the line's option the way the AI does
fn go(g: &mut Game) -> bool {
    let opts = brain::main_options(g, P0, false).unwrap();
    let o = opts.iter().find(|o| o.label.starts_with("self-deck win")).expect("the line is offered");
    act::perform(g, P0, o.act.as_ref().unwrap()).unwrap()
}

/// the labels of the AI's options (for a failure message)
fn labels(g: &mut Game) -> Vec<String> {
    brain::main_options(g, P0, false).unwrap().iter().map(|o| o.label.clone()).collect()
}

/// P0's casts of these two cards among the AI's options
fn casts_of(g: &mut Game, names: &[&str]) -> Vec<String> {
    brain::main_options(g, P0, false)
        .unwrap()
        .into_iter()
        .filter(|o| matches!(&o.act, Some(Action::Cast { card, .. }) if names.contains(&&*g.db.get(*card).name)))
        .map(|o| o.label)
        .collect()
}

/// `outlet` on the battlefield, `cards` in hand, `islands` Islands and `swamps` Swamps untapped
fn setup(outlet: &str, cards: &[&str], islands: usize, swamps: usize) -> Game {
    let mut g = tbl();
    if !outlet.is_empty() {
        perm(&mut g, P0, outlet);
    }
    hand(&mut g, P0, cards);
    lands(&mut g, P0, "Island", islands, false);
    lands(&mut g, P0, "Swamp", swamps, false);
    if cards.contains(&PACT) {
        pact_library(&mut g);
    }
    g
}

/// Pact's success cases require distinct names, independently of the live list's repeated basics.
fn pact_library(g: &mut Game) {
    g.player_mut(P0).library =
        ["Command Tower", "City of Brass", "Arcane Signet", "Sol Ring", "Plains", "Island", "Swamp", "Mountain"]
            .map(|n| card(g, n))
            .to_vec();
}

fn log_has(g: &Game, s: &str) -> bool {
    g.log.as_ref().unwrap().iter().any(|l| l.contains(s))
}

fn won(g: &Game) -> bool {
    g.over && g.winner == Some(P0)
}

// ------------------------------------------------------------------ the two wins
#[test]
fn maniac_consultation_brainstorm_wins() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    assert_eq!(line(&mut g).as_deref(), Some("self-deck win: Demonic Consultation"));
    assert!(go(&mut g));
    assert!(won(&g), "the draw from the empty library wins\n{:?}", g.log);
    assert!(
        g.player(P0).library.is_empty(),
        "Consultation named a card that is not in the library: all of it is exiled"
    );
    assert!(g.player(P0).exile.len() > 90);
    assert_eq!(g.wintype, Some("Laboratory Maniac"));
    assert!(g.player(P0).gy.contains(&card(&g, CONSULT)) && g.player(P0).gy.contains(&card(&g, BRAINSTORM)));
}

/// the AI's own main phase (`brain::main`: its options by utility, the look-ahead when it is on) takes the line and wins
#[test]
fn the_main_phase_takes_the_line() {
    for outlet_and_hand in [(MANIAC, [CONSULT, BRAINSTORM]), (JACE, [PACT, BRAINSTORM])] {
        let (outlet, cards) = outlet_and_hand;
        let mut g = setup(outlet, &cards, 1, 2);
        brain::main(&mut g, P0, false).unwrap();
        assert!(won(&g), "{outlet}: {:?}", g.log);
    }
}

#[test]
fn jace_pact_and_his_own_plus_one_win() {
    let mut g = setup(JACE, &[PACT], 0, 2);
    assert_eq!(line(&mut g).as_deref(), Some("self-deck win: Tainted Pact"));
    assert!(go(&mut g));
    assert!(won(&g), "{:?}", g.log);
    assert!(log_has(&g, "uses Jace, Wielder of Mysteries (+1)"), "the draw was Jace's +1");
    assert!(g.player(P0).library.is_empty());
}

/// Jace's +1 is spent this turn: the draw is Brainstorm, paid for with the mana left after the Pact ({1}{B} then {U})
#[test]
fn jace_pact_brainstorm_when_the_plus_one_is_spent() {
    let mut g = setup(JACE, &[PACT, BRAINSTORM], 1, 2);
    let jace = perms_named(&g, P0, JACE)[0];
    g.perm_mut(jace).loyalty = Some(5);
    g.perm_mut(jace).loyalty_used = Some(TurnStamp { round: g.round, active: Some(P0) });
    assert_eq!(line(&mut g).as_deref(), Some("self-deck win: Tainted Pact"));
    assert!(go(&mut g));
    assert!(won(&g), "{:?}", g.log);
    assert!(!log_has(&g, "uses Jace, Wielder of Mysteries"), "no second activation");
    assert!(g.player(P0).gy.contains(&card(&g, BRAINSTORM)));
}

#[test]
fn visions_of_beyond_is_a_draw_too() {
    let mut g = setup(MANIAC, &[CONSULT, "Visions of Beyond"], 1, 1);
    assert!(line(&mut g).is_some());
    assert!(go(&mut g));
    assert!(won(&g), "{:?}", g.log);
}

/// both cards in hand: the cheaper (Consultation, {B}) is the one cast, and the Pact stays in hand
#[test]
fn consultation_is_cast_before_the_pact() {
    let mut g = setup(MANIAC, &[PACT, CONSULT, BRAINSTORM], 1, 2);
    assert_eq!(line(&mut g).as_deref(), Some("self-deck win: Demonic Consultation"));
    assert!(go(&mut g));
    assert!(won(&g));
    assert!(!g.player(P0).gy.contains(&card(&g, PACT)), "the Pact was not cast");
}

/// a Pact is the line only when its library has no repeated name: with a repeat the Consultation is cast instead
#[test]
fn pact_is_not_cast_with_a_repeated_name_in_the_library() {
    let mut g = setup(JACE, &[PACT], 0, 2);
    let top = *g.player(P0).library.last().unwrap();
    g.player_mut(P0).library.insert(0, top); // two cards of one name
    assert_eq!(line(&mut g), None, "Pact would stop at the first repeat: {:?}", labels(&mut g));
    hand(&mut g, P0, &[CONSULT]);
    assert_eq!(line(&mut g).as_deref(), Some("self-deck win: Demonic Consultation"), "Consultation does not care");
}

// ------------------------------------------------------------------ not without the pieces
/// no outlet: neither card is offered as a line, and the deck's own card (Consultation) is not cast as a tutor or a draw
/// spell, with mana for everything. Tainted Pact left the karn_gilded list on 2026-12-05, so the plan's value-0 row for it
/// is gone and the AI may cast a Pact in hand as a plain tutor: the plain-cast checks cover Consultation only (the Tymna/Thrasios
/// deck, which still plays Pact, pins both exile spells in cards_tymna_outlets.rs).
#[test]
fn never_cast_without_an_outlet() {
    let mut g = setup("", &[CONSULT, PACT, BRAINSTORM], 3, 3);
    assert_eq!(line(&mut g), None);
    assert_eq!(casts_of(&mut g, &[CONSULT]), Vec::<String>::new(), "no plain cast either: {:?}", labels(&mut g));
    // Jace in hand (not on the battlefield) is not an outlet either
    let mut g = setup("", &[CONSULT, JACE, BRAINSTORM], 4, 3);
    assert_eq!(line(&mut g), None);
    assert_eq!(casts_of(&mut g, &[CONSULT]), Vec::<String>::new());
}

/// an outlet and the cards, but no card of the deck is cast as a plain tutor even then
#[test]
fn never_cast_without_a_winning_draw() {
    // no draw spell at all
    let mut g = setup(MANIAC, &[CONSULT, PACT], 3, 3);
    assert_eq!(line(&mut g), None);
    assert_eq!(casts_of(&mut g, &[CONSULT]), Vec::<String>::new()); // Pact: see the note above (no plan row since 12-05)
    // a draw spell, but the mana pays for one of the two spells only
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 0, 1);
    assert_eq!(line(&mut g), None, "{{B}} and {{U}} from one Swamp");
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 0);
    assert_eq!(line(&mut g), None, "no {{B}}");
    // the same hand with the mana: the line is on (the checks above are not vacuous)
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    assert!(line(&mut g).is_some());
}

/// a card exiled with a play-it-from-exile permission is staged in `hand`, but it is not in the real hand
#[test]
fn a_staged_exile_card_is_not_a_draw_spell_or_an_exile_spell() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    let b = card(&g, BRAINSTORM);
    g.player_mut(P0).impulse.push(b);
    assert_eq!(line(&mut g), None, "Brainstorm is in exile");
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    let c = card(&g, CONSULT);
    g.player_mut(P0).impulse.push(c);
    assert_eq!(line(&mut g), None, "Consultation is in exile");
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    let c = card(&g, CONSULT);
    g.player_mut(P0).impulse_long.push((c, 99));
    assert_eq!(line(&mut g), None, "a long-lived impulse card is in exile too");
}

/// a Maniac or Jace that is phased out, or has lost its abilities, is not an outlet
#[test]
fn a_phased_out_outlet_or_one_without_abilities_does_not_count() {
    for outlet in [MANIAC, JACE] {
        let cards: &[&str] = &[CONSULT, BRAINSTORM];
        let mut g = setup(outlet, cards, 1, 1);
        assert!(line(&mut g).is_some(), "{outlet} alone is an outlet");
        let mut g = setup(outlet, cards, 1, 1);
        let m = perms_named(&g, P0, outlet)[0];
        g.perm_mut(m).phased = true;
        assert_eq!(line(&mut g), None, "{outlet} phased out");
        assert_eq!(casts_of(&mut g, &[CONSULT]), Vec::<String>::new());
        let mut g = setup(outlet, cards, 1, 1);
        let m = perms_named(&g, P0, outlet)[0];
        g.perm_mut(m).neutered = true;
        assert_eq!(line(&mut g), None, "{outlet} with no abilities");
    }
    // Jace phased out is no draw either: with a Maniac as the outlet the draw is Brainstorm, not his +1
    let mut g = setup(MANIAC, &[CONSULT], 1, 1);
    let j = perm(&mut g, P0, JACE);
    g.perm_mut(j).phased = true;
    assert_eq!(line(&mut g), None, "a phased-out Jace has no +1 to use");
}

/// the exile spell cannot be cast: Silence on the table (no noncreature spells)
#[test]
fn not_when_the_exile_spell_cannot_be_cast() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    assert!(line(&mut g).is_some());
    g.locks_used = true;
    g.silence = Some((g.turn_stamp(), P1));
    assert_eq!(line(&mut g), None);
    // Rule of Law: one spell each turn, so the exile spell and Brainstorm cannot both be cast; Jace's +1 is not a spell
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    perm(&mut g, P1, "Rule of Law");
    assert_eq!(line(&mut g), None, "the second spell is locked");
    let mut g = setup(JACE, &[CONSULT], 0, 1);
    perm(&mut g, P1, "Rule of Law");
    assert!(line(&mut g).is_some(), "Jace's +1 is an ability: one spell is enough");
}

/// Void Mirror counters a spell paid with no coloured mana: the exile spell and Brainstorm are paid with {B} and {U}, so it
/// stops nothing; Chalice of the Void with one counter counters both (mana value 1), with two counters it counters the Pact
#[test]
fn cast_counters_on_the_table_are_read_from_how_the_spells_are_paid() {
    let chalice = |g: &mut Game, x: i64| {
        let m = perm(g, P1, "Chalice of the Void");
        g.perm_mut(m).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(x));
    };
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    perm(&mut g, P1, "Void Mirror");
    assert!(line(&mut g).is_some(), "coloured mana is spent: the Mirror counters nothing");
    assert!(go(&mut g));
    assert!(won(&g), "{:?}", g.log);
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    chalice(&mut g, 1);
    assert_eq!(line(&mut g), None, "Consultation and Brainstorm both have mana value 1");
    let mut g = setup(JACE, &[PACT], 0, 2);
    chalice(&mut g, 1);
    assert!(line(&mut g).is_some(), "the Pact has mana value 2 and Jace's +1 is no spell");
    let mut g = setup(JACE, &[PACT], 0, 2);
    chalice(&mut g, 2);
    assert_eq!(line(&mut g), None, "the Pact would be countered");
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    chalice(&mut g, 2);
    assert!(line(&mut g).is_some(), "mana value 1 is spared at two counters");
}

/// when every opponent's library is already empty the mill route wins at their next draw: the line is not started
#[test]
fn not_when_the_mill_route_has_already_won() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    assert!(line(&mut g).is_some());
    g.player_mut(P1).library.clear();
    assert_eq!(line(&mut g), None, "every opponent is out of cards: keep the mill");
    // one opponent with cards left: the mill is not forced
    let mut g = table(&["karn_gilded", "sheoldred", "kefka"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    perm(&mut g, P0, MANIAC);
    hand(&mut g, P0, &[CONSULT, BRAINSTORM]);
    lands(&mut g, P0, "Island", 1, false);
    lands(&mut g, P0, "Swamp", 1, false);
    g.player_mut(P1).library.clear();
    assert!(line(&mut g).is_some(), "the third seat still has a library");
}

#[test]
fn only_in_the_own_main_phase() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    g.step = Step::Combat;
    assert_eq!(line(&mut g), None);
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    g.active = Some(P1);
    assert_eq!(line(&mut g), None);
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    g.player_mut(P0).library.clear();
    assert_eq!(line(&mut g), None, "nothing to exile");
}

// ------------------------------------------------------------------ the table answers
/// P1 is a person holding `removal` with `mana` in the pool: they cast it on the permanent whose label contains `target` the
/// first time they get priority with a prompt containing `when`
fn p1_removal_when(
    g: &mut Game,
    removal: &'static str,
    mana: &[(char, u32)],
    when: &'static str,
    target: &'static str,
) -> Arc<ScriptHuman> {
    g.player_mut(P1).hand.clear();
    hand(g, P1, &[removal]);
    for &(k, n) in mana {
        g.player_mut(P1).pool.add(k, n);
    }
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains(when) {
                *d = true;
                return Answer::Action(serde_json::json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains(target)) {
            Some(i) => Answer::Pick(i),
            None => Answer::Pick(0),
        }
    }));
    h.set_autopass("all");
    g.humans.add(P1, h.clone());
    h
}

/// the outlet is exiled in response to the Pact: the Pact takes the first card and stops; nothing is exiled for nothing,
/// Brainstorm stays in hand, and the AI has not lost
#[test]
fn outlet_removed_in_response_to_the_pact_takes_a_card_and_stops() {
    let mut g = setup(MANIAC, &[PACT, BRAINSTORM], 1, 2);
    let len = g.player(P0).library.len();
    let top = *g.player(P0).library.last().unwrap();
    let h = p1_removal_when(&mut g, "Swords to Plowshares", &[('W', 1)], "Tainted Pact", MANIAC);
    assert!(line(&mut g).is_some());
    assert!(go(&mut g));
    assert!(h.asked().iter().any(|r| r.prompt.contains("Tainted Pact")), "the table had its window");
    assert!(perms_named(&g, P0, MANIAC).is_empty(), "Maniac was exiled in response");
    assert!(!g.over && g.player(P0).alive, "no loss: {:?}", g.log);
    assert_eq!(g.player(P0).library.len(), len - 1, "one card exiled and taken");
    assert!(g.player(P0).hand.contains(&top), "the Pact took the top card");
    assert!(g.player(P0).hand.contains(&card(&g, BRAINSTORM)), "no draw spell was cast into a library with cards");
    assert!(g.player(P0).exile.is_empty() || g.player(P0).exile.iter().all(|&c| c != top));
}

/// the same for Consultation: the outlet is gone as it resolves, so it names a card it knows its library holds (a name, chosen
/// before the six are exiled), and puts it into the hand if it is among the cards below the six: no outcome is guaranteed
#[test]
fn outlet_removed_in_response_to_consultation_names_a_card_and_stops() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    let len = g.player(P0).library.len();
    p1_removal_when(&mut g, "Swords to Plowshares", &[('W', 1)], "Demonic Consultation", MANIAC);
    assert!(line(&mut g).is_some());
    assert!(go(&mut g));
    assert!(perms_named(&g, P0, MANIAC).is_empty(), "Maniac was exiled in response");
    assert!(!g.over && g.player(P0).alive, "no loss yet: {:?}", g.log);
    let pl = g.player(P0);
    assert!(pl.hand.contains(&card(&g, BRAINSTORM)), "no draw spell was cast");
    let found = pl.hand.len() == 2;
    let from_library = len - pl.library.len() - usize::from(found);
    assert!(from_library >= 6, "at least the six were exiled: {from_library}");
    assert_eq!(pl.exile.len(), from_library + 1, "those cards and the Maniac Swords exiled");
    assert!(
        found || pl.library.is_empty(),
        "the card named is found, or it was among the six and the library went with it"
    );
}

/// the card named without an outlet is a function of the library's cards, not of their order (the AI does not know the order):
/// the same library in two orders, the same name
#[test]
fn the_name_consultation_gets_without_an_outlet_does_not_depend_on_the_library_order() {
    let named = |reverse: bool| -> String {
        let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
        if reverse {
            g.player_mut(P0).library.reverse();
        }
        p1_removal_when(&mut g, "Swords to Plowshares", &[('W', 1)], "Demonic Consultation", MANIAC);
        assert!(go(&mut g));
        let l = g.log.as_ref().unwrap().iter().find(|l| l.contains(" names ")).expect("a name was chosen").clone();
        l.split(" names ").nth(1).unwrap().to_string()
    };
    let (a, b) = (named(false), named(true));
    assert_eq!(a, b, "only the order of the library differs");
    assert!(!a.starts_with("a card that is not"), "the outlet was gone: a card of the library is named");
}

/// Jace removed in response to the Pact (Jace is the only outlet): the same
#[test]
fn jace_removed_in_response_to_the_pact_stops_the_line() {
    let mut g = setup(JACE, &[PACT], 0, 2);
    let len = g.player(P0).library.len();
    p1_removal_when(&mut g, "Anguished Unmaking", &[('W', 2), ('B', 1)], "Tainted Pact", "Jace");
    assert!(line(&mut g).is_some());
    assert!(go(&mut g));
    assert!(!g.over && g.player(P0).alive);
    assert_eq!(perms_named(&g, P0, JACE).len(), 0, "Jace was exiled in response");
    assert_eq!(g.player(P0).library.len(), len - 1, "the Pact took a card and stopped");
}

/// the exile spell is countered: the line ends with the library whole and the outlet still out
#[test]
fn a_countered_exile_spell_ends_the_line() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
    let len = g.player(P0).library.len();
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &["Counterspell"]);
    g.player_mut(P1).pool.add('U', 2);
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains("Demonic Consultation") {
                *d = true;
                return Answer::Action(serde_json::json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        Answer::Pick(0)
    }));
    h.set_autopass("all");
    g.humans.add(P1, h);
    assert!(line(&mut g).is_some());
    assert!(go(&mut g));
    assert!(!g.over, "{:?}", g.log);
    assert_eq!(g.player(P0).library.len(), len, "nothing was exiled");
    assert!(g.player(P0).hand.contains(&card(&g, BRAINSTORM)), "Brainstorm was not cast");
    assert!(g.player(P0).gy.contains(&card(&g, CONSULT)), "Consultation was countered");
}

// ------------------------------------------------------------------ the response window of the exile spell
/// P1 is an AI holding Counterspell with two untapped Islands: no person at the table, no Oracle line. The exile spell of a
/// player with a live outlet is a win spell: the table's counter decision gets its window and uses it (a counter is a
/// probability, `ai::wants_counter`: over twenty seeds it happens often, and every time it happens the line is stopped)
#[test]
fn an_ai_opponent_gets_its_window_on_the_exile_spell_and_counters_it() {
    let mut countered = 0;
    for seed in 1..=20u64 {
        let mut g = table_with(&["karn_gilded", "sheoldred"], seed, 40);
        g.active = Some(P0);
        g.step = Step::Main1;
        g.player_mut(P0).hand.clear();
        g.log = Some(vec![]);
        perm(&mut g, P0, JACE);
        hand(&mut g, P0, &[CONSULT]);
        lands(&mut g, P0, "Swamp", 1, false);
        g.player_mut(P1).hand.clear();
        hand(&mut g, P1, &["Counterspell"]);
        lands(&mut g, P1, "Island", 2, false);
        assert!(!g.humans.any(), "an AI-only table");
        let len = g.player(P0).library.len();
        assert!(line(&mut g).is_some());
        assert!(go(&mut g));
        if g.player(P1).gy.contains(&card(&g, "Counterspell")) {
            countered += 1;
            assert!(g.player(P0).gy.contains(&card(&g, CONSULT)), "Consultation was countered");
            assert_eq!(g.player(P0).library.len(), len, "nothing was exiled");
            assert!(!g.over);
        } else {
            assert!(won(&g), "no counter: the line wins: {:?}", g.log);
        }
    }
    assert!(countered >= 5, "the table countered {countered} times in 20 games");
}

/// what the table reads, all of it public: the exile spell is a win spell only with a live outlet, a draw spell only with the
/// outlet and an empty library
#[test]
fn the_importance_of_the_line_spells_is_read_from_the_board() {
    use sim_core::engine::cast::spell_imp;
    use sim_core::state::Ctx;
    let imp = |g: &Game, n: &str| spell_imp(g, P0, card(g, n), &Ctx::default()).0;
    let g = setup("", &[CONSULT, PACT, BRAINSTORM, "Visions of Beyond"], 1, 1);
    for n in [CONSULT, PACT] {
        assert_eq!(imp(&g, n), 0.0, "{n} with no outlet: as before");
    }
    for n in [BRAINSTORM, "Visions of Beyond"] {
        assert_eq!(imp(&g, n), 4.0, "{n}: an ordinary draw spell");
    }
    let mut g = setup(MANIAC, &[CONSULT, PACT, BRAINSTORM, "Visions of Beyond"], 1, 1);
    // the Maniac needs a draw: at the next draw step it is very likely, with a way to draw now it wins
    for n in [CONSULT, PACT] {
        assert_eq!(imp(&g, n), 8.0, "{n} with an outlet");
    }
    assert_eq!(imp(&g, BRAINSTORM), 4.0, "a library full of cards: an ordinary draw");
    let stone = perm(&mut g, P0, "Mind Stone");
    lands(&mut g, P0, "Island", 1, false);
    for n in [CONSULT, PACT] {
        assert_eq!(imp(&g, n), 9.0, "{n} with an outlet and a draw");
    }
    g.perm_mut(stone).tapped = true;
    g.player_mut(P0).library.clear();
    for n in [BRAINSTORM, "Visions of Beyond"] {
        assert!(imp(&g, n) >= 9.0, "{n}: the draw from an empty library wins");
    }
    let o = perms_named(&g, P0, MANIAC)[0];
    g.perm_mut(o).phased = true;
    assert_eq!(imp(&g, BRAINSTORM), 4.0, "a phased-out outlet wins nothing");
}

// ------------------------------------------------------------------ Jace under an ability lock
/// a Pithing Needle naming Jace: his +1 cannot be activated (his static replacement still works: he is an outlet)
fn needle_on_jace(g: &mut Game) {
    let n = perm(g, P1, "Pithing Needle");
    let c = card(g, JACE);
    g.perm_mut(n).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
}

#[test]
fn a_locked_jace_is_no_draw() {
    let mut g = setup(JACE, &[CONSULT], 0, 1);
    assert!(line(&mut g).is_some(), "control: Jace's +1 is the draw");
    needle_on_jace(&mut g);
    assert_eq!(line(&mut g), None, "the Needle stops the +1, the only draw: {:?}", labels(&mut g));
    assert_eq!(casts_of(&mut g, &[CONSULT]), Vec::<String>::new());
}

/// with a draw spell that can be paid for, a locked Jace is still the outlet and the spell is the draw
#[test]
fn a_locked_jace_is_still_an_outlet_for_a_draw_spell() {
    let mut g = setup(JACE, &[CONSULT, BRAINSTORM], 1, 1);
    needle_on_jace(&mut g);
    assert!(line(&mut g).is_some());
    assert!(go(&mut g));
    assert!(won(&g), "{:?}", g.log);
    assert!(!log_has(&g, "uses Jace, Wielder of Mysteries"), "the +1 was never activated");
}

/// Phyrexian Revoker names Jace the same way
#[test]
fn a_revoker_on_jace_is_the_same_lock() {
    let mut g = setup(JACE, &[CONSULT], 0, 1);
    let n = perm(&mut g, P1, "Phyrexian Revoker");
    let c = card(&g, JACE);
    g.perm_mut(n).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
    assert_eq!(line(&mut g), None);
}

// ------------------------------------------------------------------ the effect is the spell's resolution
/// Jin-Gitaxias, Progress Tyrant copies the Pact; the table counters the original. The copy resolved first and exiled the
/// library: the line carries on with the draw and wins
#[test]
fn a_copy_of_the_pact_exiles_the_library_when_the_original_is_countered() {
    let mut g = setup(MANIAC, &[PACT, BRAINSTORM], 1, 2);
    perm(&mut g, P0, "Jin-Gitaxias, Progress Tyrant");
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &["Counterspell"]);
    g.player_mut(P1).pool.add('U', 2);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" && r.prompt.contains("casts Tainted Pact") {
            return Answer::Action(serde_json::json!({"do": "cast", "card": 0}));
        }
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        Answer::Pick(0)
    }));
    h.set_autopass("all");
    g.humans.add(P1, h.clone());
    assert!(line(&mut g).is_some());
    assert!(go(&mut g));
    assert!(g.player(P1).gy.contains(&card(&g, "Counterspell")), "the original was countered: {:?}", g.log);
    assert!(g.player(P0).library.is_empty(), "the copy exiled the library");
    assert!(won(&g), "and the draw followed: {:?}", g.log);
}

/// a StackItem for `c` of P0's, as the look-ahead rebuilds one
fn stack_item(g: &Game, c: &str) -> sim_core::state::StackItem {
    use sim_core::state::{Ctx, StackItem, StackKind};
    StackItem {
        id: 1,
        controller: P0,
        card: Some(card(g, c)),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 0.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: c.to_string(),
        passed: vec![],
        countered: false,
        countered_by: None,
    }
}

/// the look-ahead's rebuilt stack resolves the spell through the same resolution: the Consultation on the stack of a copied game,
/// settled, exiles the library when the line is casting it (`exile_intent`), and does nothing under a bare attempt mark
#[test]
fn a_rebuilt_stack_resolves_the_exile_spell_under_the_intent_only() {
    for name in [CONSULT, PACT] {
        let mut g = setup(MANIAC, &[], 0, 0);
        pact_library(&mut g);
        g.exile_intent = Some((P0, card(&g, name)));
        let i = stack_item(&g, name);
        g.stack.push(i);
        sim_core::engine::stack::settle_stack(&mut g).unwrap();
        assert!(g.player(P0).library.is_empty(), "{name} exiled the library");
    }
    // the attempt record of the line, an Oracle attempt's record, and the intent of another card or another seat: nothing
    let turns = |g: &Game| g.player(P0).turns;
    for (mark, intent) in [
        (Some(LINE), None),
        (Some("Thassa's Oracle + Demonic Consultation / Tainted Pact"), None),
        (None, Some((P1, CONSULT))),
        (None, Some((P0, PACT))),
    ] {
        let mut g = setup(MANIAC, &[], 0, 0);
        let len = g.player(P0).library.len();
        let t = turns(&g);
        g.player_mut(P0).combo_turn = mark.map(|m| (t, m));
        g.exile_intent = intent.map(|(p, n)| (p, card(&g, n)));
        let i = stack_item(&g, CONSULT);
        g.stack.push(i);
        sim_core::engine::stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.player(P0).library.len(), len, "{mark:?} {intent:?}: resolves as it always did");
    }
}

// ------------------------------------------------------------------ nothing leaks out of the line's cast
/// P1 is a person with Counterspell and {U}{U}: they counter the first spell of theirs prompt containing `when`
fn p1_counters(g: &mut Game, when: &'static str) {
    g.player_mut(P1).hand.clear();
    hand(g, P1, &["Counterspell"]);
    g.player_mut(P1).pool.add('U', 2);
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains(when) {
                *d = true;
                return Answer::Action(serde_json::json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        Answer::Pick(0)
    }));
    h.set_autopass("all");
    g.humans.add(P1, h);
}

/// pay for and cast `name` from P0's hand the plain way (a flashback grant, a tutor cast: nothing of the line)
fn plain_cast(g: &mut Game, name: &str) {
    let c = card(g, name);
    let (gn, pips) = parts::cost_of(g, P0, c);
    assert!(parts::pay_spell(g, P0, c, gn, &pips, false).unwrap());
    let resolved = sim_core::engine::cast::cast_card(g, P0, c, "hand", sim_core::state::Ctx::default())
        .map(sim_core::engine::cast::CastOutcome::resolved)
        .unwrap();
    assert!(resolved, "the plain cast resolved: {:?}", g.log);
}

/// T1: an Oracle attempt whose Consultation was countered leaves its record in `combo_turn`; a Pact cast the plain way later
/// that turn, with no outlet and no Oracle win pending, must not exile the library
#[test]
fn a_stopped_oracle_attempt_arms_nothing() {
    use sim_core::impls::combos;
    let mut g = table(&["kraum-tymna-blue-breach-midrange", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    g.player_mut(P0).hand.clear();
    lands(&mut g, P0, "Island", 2, false);
    lands(&mut g, P0, "Swamp", 4, false);
    hand(&mut g, P0, &["Thassa's Oracle", CONSULT, PACT]);
    p1_counters(&mut g, "casts Demonic Consultation");
    let i = combos::combo_index("Oracle + Demonic Consultation").unwrap();
    assert!(combos::attempt(&mut g, P0, i as i64).unwrap());
    assert!(g.player(P1).gy.contains(&card(&g, "Counterspell")), "the Consultation was countered: {:?}", g.log);
    assert!(g.player(P0).combo_turn.is_some(), "the attempt is recorded");
    let len = g.player(P0).library.len();
    assert!(len > 0 && !g.over);
    plain_cast(&mut g, PACT);
    assert_eq!(g.player(P0).library.len(), len, "a plain Pact does what it always did here: nothing");
}

/// T2: the line with its exile spell countered, then the other exile spell cast the plain way the same turn with the outlet
/// live: the line's record does not make it exile the library
#[test]
fn a_countered_line_arms_nothing() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM, PACT], 1, 4);
    p1_counters(&mut g, "casts Demonic Consultation");
    let len = g.player(P0).library.len();
    assert!(line(&mut g).is_some());
    assert!(go(&mut g));
    assert!(g.player(P1).gy.contains(&card(&g, "Counterspell")), "countered: {:?}", g.log);
    assert_eq!(g.player(P0).library.len(), len);
    assert!(g.exile_intent.is_none(), "the intent ended with the cast");
    // the same card, recast from the graveyard the plain way (the card Flashback): nothing
    sim_core::engine::cast::flashback_grant(&mut g, P0).unwrap();
    assert!(!g.player(P0).gy.contains(&card(&g, CONSULT)), "the Consultation was recast");
    assert_eq!(g.player(P0).library.len(), len, "the same card, outside the line, did nothing");
    plain_cast(&mut g, PACT);
    assert_eq!(g.player(P0).library.len(), len, "the Pact, cast outside the line, did nothing");
    assert!(!g.over);
}

/// S1: a copy made inside the line's cast (the look-ahead's counter search clones the game at the counter window) inherits
/// `exile_intent` for the stack it inherited; once that stack is settled the copy's own turn goes on without it, so the same
/// card recast later in the copy (a flashback grant, a plain cast) does nothing
#[test]
fn a_counter_search_copy_drops_the_intent_when_its_inherited_stack_settles() {
    let mut g = setup(MANIAC, &[], 0, 2);
    let pact = card(&g, PACT);
    g.exile_intent = Some((P0, pact)); // the line is casting the Pact
    let mut g2 = sim_core::ai::search::clone(&mut g); // the copy of the counter window
    assert_eq!(g2.exile_intent, Some((P0, pact)), "the copy has it for the stack it inherited");
    let mut it = stack_item(&g2, PACT);
    it.countered = true; // the playout where the table counters the original
    g2.stack.push(it);
    sim_core::engine::stack::settle_stack(&mut g2).unwrap();
    assert!(g2.exile_intent.is_none(), "settled: the copy's own turn has no permission");
    assert!(g2.player(P0).gy.contains(&pact), "the countered original is in the graveyard");
    let len = g2.player(P0).library.len();
    sim_core::engine::cast::flashback_grant(&mut g2, P0).unwrap();
    assert!(!g2.player(P0).gy.contains(&pact), "the same card was recast later in the copy");
    assert_eq!(g2.player(P0).library.len(), len, "and did nothing");
    assert_eq!(g.exile_intent, Some((P0, pact)), "the real game's own restore is untouched");
}

/// the same copy taken inside the cast with nothing pending (an empty stack and queue): the look-ahead's continuation clears the
/// permission too
#[test]
fn a_copy_with_nothing_pending_drops_the_intent_when_it_plays_on() {
    let mut g = setup(MANIAC, &[], 0, 0);
    g.exile_intent = Some((P0, card(&g, PACT)));
    let mut g2 = sim_core::ai::search::clone(&mut g);
    g2.work_cap = g2.work + 2_000; // (it need not finish its turns: the permission is cleared first)
    let _ = sim_core::ai::search::play_on(&mut g2, P0, None);
    assert!(g2.exile_intent.is_none());
}

/// T3: the Oracle combo with Jin-Gitaxias (the copy resolves, the original is countered) is what it was on main: the combo
/// stops and the library is whole, the AI does not deck itself
#[test]
fn the_oracle_combo_ignores_a_copy_of_its_exile_spell_as_on_main() {
    use sim_core::impls::combos;
    let mut g = table(&["kraum-tymna-blue-breach-midrange", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    g.player_mut(P0).hand.clear();
    lands(&mut g, P0, "Island", 2, false);
    lands(&mut g, P0, "Swamp", 2, false);
    perm(&mut g, P0, "Jin-Gitaxias, Progress Tyrant");
    hand(&mut g, P0, &["Thassa's Oracle", PACT]);
    let lib: Vec<_> = ["Sol Ring", "Counterspell", "Brainstorm"].iter().map(|n| card(&g, n)).collect();
    g.player_mut(P0).library = lib;
    p1_counters(&mut g, "casts Tainted Pact");
    let i = combos::combo_index("Oracle + Demonic Consultation").unwrap();
    assert!(combos::attempt(&mut g, P0, i as i64).unwrap());
    assert!(g.player(P1).gy.contains(&card(&g, "Counterspell")), "the original Pact was countered: {:?}", g.log);
    assert!(!g.over && g.player(P0).alive);
    assert_eq!(g.player(P0).library.len(), 3, "the copy did nothing here, as on main: the library is whole");
}

/// T4: the look-ahead's counter playout settles the stack of a copy of the game: an Oracle-line Consultation on it does nothing
/// there, as on main (no intent, only the combo's record)
#[test]
fn a_counter_playout_of_the_oracle_line_does_not_exile_the_library() {
    let mut g = table(&["kraum-tymna-blue-breach-midrange", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    let t = g.player(P0).turns;
    g.player_mut(P0).combo_turn = Some((t, "Thassa's Oracle + Demonic Consultation / Tainted Pact"));
    let len = g.player(P0).library.len();
    let i = stack_item(&g, CONSULT);
    g.stack.push(i);
    sim_core::engine::stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).library.len(), len);
}

// ------------------------------------------------------------------ the Oracle line is another line
/// the Tymna/Thrasios deck's Thassa's Oracle + Consultation / Pact line plays as it did: the new line is not offered (no outlet)
/// and the combo still wins through its own steps
#[test]
fn the_oracle_line_of_the_tymna_deck_is_untouched() {
    use sim_core::impls::combos;
    let mut g = table(&["kraum-tymna-blue-breach-midrange", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    g.player_mut(P0).hand.clear();
    lands(&mut g, P0, "Island", 2, false);
    lands(&mut g, P0, "Swamp", 2, false);
    hand(&mut g, P0, &["Thassa's Oracle", CONSULT, BRAINSTORM]);
    assert_eq!(line(&mut g), None, "no outlet in the Oracle deck");
    let i = combos::combo_index("Oracle + Demonic Consultation").unwrap();
    assert!(combos::ready_to_go(&g, P0, i));
    assert!(combos::attempt(&mut g, P0, i as i64).unwrap());
    assert!(won(&g), "{:?}", g.log);
    assert!(!log_has(&g, "self-deck"));
    assert!(g.player(P0).library.is_empty());
}

// ------------------------------------------------------------------ Karn's decking guard
/// one coloured artifact creature token of P0's for each letter of `cols`: that many colours among Karn's other artifacts
fn tokens(g: &mut Game, cols: &str) {
    use sim_core::cards::Colors;
    use sim_core::engine::zones::{self, Tokens};
    for ch in cols.chars() {
        let spec = Tokens {
            types: vec!["thopter", "artifact"],
            color: Some(Colors::from_letters(&ch.to_string())),
            sick: false,
            ..Tokens::new(1, 1)
        };
        zones::make_tokens(g, P0, spec).unwrap();
    }
}

/// Karn on the battlefield as P0's commander, put down before any artifact (his trigger draws nothing), then `cols` coloured
/// artifact tokens: his re-entering draws that many cards
fn karn_with(g: &mut Game, cols: &str) -> PermId {
    set_commander(g, P0, KARN);
    let m = perm(g, P0, KARN);
    g.player_mut(P0).cmd_in_zone = false;
    g.perm_mut(m).is_cmd = true;
    tokens(g, cols);
    m
}

fn library_of(g: &mut Game, n: usize) {
    g.player_mut(P0).library.truncate(n);
}

/// no outlet: the guard is as it was (a draw that leaves three or fewer is a blink the AI does not make)
#[test]
fn the_guard_still_blocks_a_blink_that_would_deck_without_an_outlet() {
    let mut g = tbl();
    let k = karn_with(&mut g, "WB");
    library_of(&mut g, 5);
    assert_eq!(reenter_bonus(&g, P0, k, false), Some(DECKING));
    library_of(&mut g, 1);
    assert_eq!(reenter_bonus(&g, P0, k, false), Some(DECKING));
}

/// an outlet on the battlefield: more draws than cards is a win, and a draw that leaves a few cards is just a draw
#[test]
fn an_outlet_lets_the_winning_draw_through() {
    for outlet in [MANIAC, JACE] {
        for (lib, want) in [(1, WIN), (0, WIN), (5, 3.0), (3, 3.0)] {
            let mut g = tbl();
            let k = karn_with(&mut g, "WB");
            perm(&mut g, P0, outlet);
            library_of(&mut g, lib);
            // two draws: more than one card or an empty library wins; five or three cards left no floor to keep
            assert_eq!(reenter_bonus(&g, P0, k, false), Some(want), "{outlet}, library {lib}");
        }
    }
}

/// an outlet that is phased out or without abilities lifts nothing
#[test]
fn a_dead_outlet_lifts_nothing_from_the_guard() {
    for how in ["phased", "neutered"] {
        let mut g = tbl();
        let k = karn_with(&mut g, "WB");
        let o = perm(&mut g, P0, MANIAC);
        match how {
            "phased" => g.perm_mut(o).phased = true,
            _ => g.perm_mut(o).neutered = true,
        }
        library_of(&mut g, 1);
        assert_eq!(reenter_bonus(&g, P0, k, false), Some(DECKING), "{how}");
    }
}

/// Karn's own cast (his card-code priority): no outlet and a library no larger than his draw is a loss, so he is not cast
#[test]
fn karn_is_not_cast_when_his_draw_would_deck_without_an_outlet() {
    use sim_core::ai::decks::deck_prio_f;
    let prio = |g: &mut Game, lib: usize| -> f64 {
        library_of(g, lib);
        let c: CardId = card(g, KARN);
        deck_prio_f(g, P0, c)
    };
    // two colours among his other artifacts: two cards
    let mut g = tbl();
    tokens(&mut g, "WB");
    assert!(prio(&mut g, 3) > 0.0, "two draws leave a card");
    assert_eq!(prio(&mut g, 2), 0.0, "two draws take the whole library");
    assert_eq!(prio(&mut g, 1), 0.0, "the second draw is from an empty library");
    // an outlet: he is worth casting again, and his draw wins
    perm(&mut g, P0, MANIAC);
    assert!(prio(&mut g, 2) > 0.0);
    assert!(prio(&mut g, 1) > 0.0);
    // the outlet phased out: no
    let o = perms_named(&g, P0, MANIAC)[0];
    g.perm_mut(o).phased = true;
    assert_eq!(prio(&mut g, 1), 0.0);
}

/// Roaming Throne naming Golem gives Karn's enter trigger one more instance, which the cast guard has to see: white and black
/// artifacts make two draws, doubled four, from three cards
#[test]
fn karn_is_not_cast_when_roaming_throne_doubles_a_draw_that_would_deck_him() {
    use sim_core::ai::decks::deck_prio_f;
    let prio = |g: &mut Game, lib: usize| -> f64 {
        library_of(g, lib);
        deck_prio_f(g, P0, card(g, KARN))
    };
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    tokens(&mut g, "WB");
    assert!(prio(&mut g, 3) > 0.0, "control, no Throne: two draws leave a card");
    let t = perm(&mut g, P0, "Roaming Throne");
    g.perm_mut(t).data.set(sim_core::state::DataKey::Ctype, sim_core::state::Val::Str("golem"));
    assert_eq!(prio(&mut g, 3), 0.0, "Throne: two instances of two draws, the fourth is from an empty library");
}

/// an opposing Elesh Norn blanks his trigger: nothing is drawn, so nothing decks (the guard reads the real dispatch)
#[test]
fn karn_is_cast_when_his_draw_is_blanked() {
    use sim_core::ai::decks::deck_prio_f;
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    tokens(&mut g, "WB");
    library_of(&mut g, 1);
    assert_eq!(deck_prio_f(&g, P0, card(&g, KARN)), 0.0, "control: the draw decks");
    perm(&mut g, P1, "Elesh Norn, Mother of Machines");
    assert!(deck_prio_f(&g, P0, card(&g, KARN)) > 0.0, "nothing is drawn under the Norn");
}

/// Sol's board: five colours among his other artifacts, Panharmonicon, Gandalf the White, the AI's own Elesh Norn, Starfield
/// Vocalist and Roaming Throne naming Golem give six instances of a five-card draw: thirty cards from a library of twenty-six
fn six_instance_board() -> Game {
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    tokens(&mut g, "WUBRG");
    for n in ["Panharmonicon", "Gandalf the White", "Elesh Norn, Mother of Machines", "Starfield Vocalist"] {
        perm(&mut g, P0, n);
    }
    let t = perm(&mut g, P0, "Roaming Throne");
    g.perm_mut(t).data.set(sim_core::state::DataKey::Ctype, sim_core::state::Val::Str("golem"));
    g
}

/// T6: the library is within what the board lets him draw, so the forecast runs and sees thirty draws
#[test]
fn karn_is_not_cast_when_six_instances_draw_more_than_twenty_five_cards() {
    use sim_core::ai::decks::deck_prio_f;
    let mut g = six_instance_board();
    library_of(&mut g, 26);
    assert_eq!(deck_prio_f(&g, P0, card(&g, KARN)), 0.0, "thirty draws from twenty-six cards");
}

/// S2: other entry listeners draw as he enters: Guardian Project draws for a creature with a new name. One blue artifact (the
/// Sculptor), no outlet, two cards: Karn draws one and the Project one, leaving none
#[test]
fn karn_is_not_cast_when_another_listener_draws_with_him_and_empties_the_library() {
    use sim_core::ai::decks::deck_prio_f;
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    perm(&mut g, P0, "Etherium Sculptor");
    perm(&mut g, P0, "Guardian Project");
    library_of(&mut g, 2);
    assert_eq!(deck_prio_f(&g, P0, card(&g, KARN)), 0.0, "one card each from Karn and the Project");
    // control: more cards than the board lets both draw
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    perm(&mut g, P0, "Etherium Sculptor");
    perm(&mut g, P0, "Guardian Project");
    library_of(&mut g, 12);
    assert!(deck_prio_f(&g, P0, card(&g, KARN)) > 0.0);
    // and with no artifact at all the Project alone is still read
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    perm(&mut g, P0, "Guardian Project");
    library_of(&mut g, 1);
    assert_eq!(deck_prio_f(&g, P0, card(&g, KARN)), 0.0, "Karn draws nothing, the Project draws the last card");
}

/// control: above what the board lets him draw nothing is forecast and he is cast
#[test]
fn karn_is_cast_when_the_library_is_beyond_what_the_board_lets_him_draw() {
    use sim_core::ai::decks::deck_prio_f;
    let mut g = six_instance_board();
    library_of(&mut g, 60);
    assert!(deck_prio_f(&g, P0, card(&g, KARN)) > 0.0);
}

/// T6b: a forecast that cannot be played (the copy runs out of steps) with the library within the bound is a draw that decks
/// him: the guard fails closed
#[test]
fn karn_is_not_cast_when_the_forecast_cannot_be_played() {
    use sim_core::ai::decks::deck_prio_f;
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    tokens(&mut g, "WB");
    // a Throne naming another type: the board allows two instances of two draws (bound 4), he really draws two
    let t = perm(&mut g, P0, "Roaming Throne");
    g.perm_mut(t).data.set(sim_core::state::DataKey::Ctype, sim_core::state::Val::Str("elf"));
    library_of(&mut g, 4);
    assert!(
        deck_prio_f(&g, P0, card(&g, KARN)) > 0.0,
        "control: within the bound, the forecast runs and leaves two cards"
    );
    g.board_cap = Some(0); // the copy inherits it: out of steps at its first tick
    assert_eq!(deck_prio_f(&g, P0, card(&g, KARN)), 0.0, "an unplayable forecast within the bound counts as decking");
}

/// T9 (N2): the generic "do not draw yourself out" rule of a deck without a hand AI ignores a live outlet in karn_gilded only
#[test]
fn a_live_outlet_lifts_the_dont_draw_yourself_out_rule_in_karn_gilded_only() {
    use sim_core::ai::brain::{Situation, card_utility};
    const VISIONS: &str = "Visions of Beyond";
    let util = |g: &mut Game| -> Option<f64> {
        let c = card(g, VISIONS);
        let s = Situation::new(g, P0);
        card_utility(g, P0, &s, c)
    };
    let mut g = setup(MANIAC, &[VISIONS], 1, 0);
    library_of(&mut g, 3);
    assert!(util(&mut g).is_some(), "Maniac live, three cards: the draw can win");
    let mut g = setup("", &[VISIONS], 1, 0);
    library_of(&mut g, 3);
    assert_eq!(util(&mut g), None, "no outlet: still not cast");
    let o = perm(&mut g, P0, MANIAC);
    g.perm_mut(o).phased = true;
    assert_eq!(util(&mut g), None, "a phased-out outlet is none");
    // another deck (a pool deck with its own Laboratory Maniac): unchanged, whatever its outlet
    let mut g = table(&["chulane-bant-value-combo", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    perm(&mut g, P0, MANIAC);
    hand(&mut g, P0, &[VISIONS]);
    lands(&mut g, P0, "Island", 1, false);
    library_of(&mut g, 3);
    assert_eq!(util(&mut g), None, "another deck: the rule is as it was");
}

/// the whole thing in the engine: Karn enters with an outlet and a small library, and the draws win; without it the AI loses
#[test]
fn karns_enter_draw_wins_with_an_outlet_and_decks_without() {
    let mut g = tbl();
    perm(&mut g, P0, MANIAC);
    tokens(&mut g, "WB");
    library_of(&mut g, 1);
    perm(&mut g, P0, KARN); // his trigger draws two: the second draw is from an empty library
    assert!(won(&g), "{:?}", g.log);
    let mut g = tbl();
    tokens(&mut g, "WB");
    library_of(&mut g, 1);
    perm(&mut g, P0, KARN);
    assert!(g.player(P0).decked || !g.player(P0).alive, "without an outlet the draw from an empty library loses");
}

// ------------------------------------------------------------------ what the offer may depend on, what it costs
/// both spells need the one dual land: no split pays for both, the line is declined (thirteen other sources, no draw for them)
#[test]
fn the_worst_mana_case_is_declined() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 0, 0);
    lands(&mut g, P0, "Underground Sea", 1, false);
    lands(&mut g, P0, "Plains", 13, false);
    assert_eq!(line(&mut g), None, "{{B}} and {{U}} both need the one Sea");
}

/// T7: four taxes make the spells {4}{B} and {4}{U}: the one Island has to be kept for Brainstorm while nine Llanowar Wastes pay
/// for Consultation (a split a cap on the held sources could not find)
#[test]
fn a_taxed_draw_is_still_paid_for_with_the_one_blue_source_held_back() {
    let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 0);
    lands(&mut g, P0, "Llanowar Wastes", 9, false);
    for n in ["Sphere of Resistance", "Thorn of Amethyst", "Thalia, Guardian of Thraben", "Vryn Wingmare"] {
        perm(&mut g, P1, n);
    }
    assert!(line(&mut g).is_some(), "{:?}", labels(&mut g));
    assert!(go(&mut g));
    assert!(won(&g), "{:?}", g.log);
}

/// the offer is a preflight of locks, counters on the table and mana: nothing the table holds or draws is read. Sol's two
/// states with the same public information (an opponent's library of three, a hand of one): the Counterspell is in the
/// library in one and in the hand in the other, Rhystic Study out, two Islands open. Offered in both, whatever the seed
#[test]
fn the_offer_does_not_depend_on_where_an_opponents_hidden_cards_are() {
    for seed in 1..=20u64 {
        for in_library in [true, false] {
            let mut g = table_with(&["karn_gilded", "sheoldred"], seed, 40);
            g.active = Some(P0);
            g.step = Step::Main1;
            g.player_mut(P0).hand.clear();
            perm(&mut g, P0, JACE);
            hand(&mut g, P0, &[CONSULT]);
            lands(&mut g, P0, "Swamp", 1, false);
            perm(&mut g, P1, "Rhystic Study");
            lands(&mut g, P1, "Island", 2, false);
            let (counter, island) = (card(&g, "Counterspell"), card(&g, "Island"));
            let (aw, sig) = (card(&g, "Adarkar Wastes"), card(&g, "Arcane Signet"));
            g.player_mut(P1).hand = vec![if in_library { island } else { counter }];
            g.player_mut(P1).library = vec![aw, sig, if in_library { counter } else { island }];
            assert!(line(&mut g).is_some(), "seed {seed}, Counterspell in the library: {in_library}");
        }
    }
}

/// Sol's S3 states: an opponent with Rhystic Study, Laboratory Maniac, Young Pyromancer, Talrand and two open Islands, a hand of
/// one card and a library of two; the Twincast is the second card of the library in one state and the card in the hand in the
/// other (the same public information). A Twincast drawn during the dry run would copy Visions of Beyond by its own hand hook
/// (no priority is involved) and empty its owner's library on a draw with its own Maniac: the offer is there in both states
#[test]
fn the_offer_does_not_depend_on_a_copier_among_an_opponents_hidden_cards() {
    for seed in 1..=20u64 {
        for in_library in [true, false] {
            let mut g = table_with(&["karn_gilded", "sheoldred"], seed, 40);
            g.active = Some(P0);
            g.step = Step::Main1;
            g.player_mut(P0).hand.clear();
            perm(&mut g, P0, MANIAC);
            hand(&mut g, P0, &[CONSULT, "Visions of Beyond"]);
            lands(&mut g, P0, "Swamp", 1, false);
            lands(&mut g, P0, "Island", 1, false);
            for n in ["Rhystic Study", MANIAC, "Young Pyromancer", "Talrand, Sky Summoner"] {
                perm(&mut g, P1, n);
            }
            lands(&mut g, P1, "Island", 2, false);
            let (twincast, island) = (card(&g, "Twincast"), card(&g, "Island"));
            g.player_mut(P1).hand = vec![if in_library { island } else { twincast }];
            g.player_mut(P1).library = vec![if in_library { twincast } else { island }, island];
            assert!(line(&mut g).is_some(), "seed {seed}, Twincast in the library: {in_library}");
        }
    }
}

/// the same cards in two orders: the offer is there in both (it was only compared before, which two absent offers satisfy)
#[test]
fn the_offer_does_not_depend_on_the_order_of_an_opponents_library() {
    for top in [true, false] {
        let mut g = setup(MANIAC, &[CONSULT, BRAINSTORM], 1, 1);
        perm(&mut g, P1, "Rhystic Study");
        lands(&mut g, P1, "Island", 2, false);
        let c = take(&mut g, P1, "Counterspell");
        if top {
            g.player_mut(P1).library.push(c);
        } else {
            g.player_mut(P1).library.insert(0, c);
        }
        assert!(line(&mut g).is_some(), "Counterspell on top: {top}");
    }
}

// ------------------------------------------------------------------ the counter window under the sims' own AI
/// N4, a report and not a rule: the AI-only counter test again, under `AiMode::Lookahead` with the loose profile (what the sims
/// run; the tests above run Adaptive and conservative). Prints how often the opposing AI counters the exile spell out of 40
/// seeds for each draw. Run with `--ignored --nocapture`
#[test]
#[ignore = "a report: run with --ignored --nocapture"]
fn n4_the_opponent_counters_the_exile_spell_under_lookahead_and_loose() {
    use sim_core::settings::{AiMode, Profile, Settings};
    for (label, outlet, cards, islands) in [
        ("Jace", JACE, vec![CONSULT], 0),
        ("Maniac + Brainstorm", MANIAC, vec![CONSULT, BRAINSTORM], 1),
        ("Maniac + Visions of Beyond", MANIAC, vec![CONSULT, "Visions of Beyond"], 1),
    ] {
        let (mut countered, mut won_n, mut other) = (0, 0, 0);
        for seed in 1..=40u64 {
            let mut g = table_with(&["karn_gilded", "sheoldred"], seed, 40);
            let mut st = Settings::new(Profile::Loose, AiMode::Lookahead, 1.0);
            st.rules = g.settings.rules;
            g.settings = Arc::new(st);
            g.active = Some(P0);
            g.step = Step::Main1;
            g.player_mut(P0).hand.clear();
            g.log = Some(vec![]);
            perm(&mut g, P0, outlet);
            hand(&mut g, P0, &cards);
            lands(&mut g, P0, "Island", islands, false);
            lands(&mut g, P0, "Swamp", 1, false);
            g.player_mut(P1).hand.clear();
            hand(&mut g, P1, &["Counterspell"]);
            lands(&mut g, P1, "Island", 2, false);
            if line(&mut g).is_none() {
                other += 1;
                continue;
            }
            go(&mut g);
            if g.player(P1).gy.contains(&card(&g, "Counterspell")) {
                countered += 1;
            } else if won(&g) {
                won_n += 1;
            } else {
                other += 1;
            }
        }
        eprintln!("N4 {label}: countered {countered}, won uncontested {won_n}, other {other} (of 40)");
    }
}
