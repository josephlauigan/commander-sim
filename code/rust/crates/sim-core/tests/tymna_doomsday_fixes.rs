//! Regression tests for the review fixes to the novel Doomsday piles (tymna_thrasios_retired, `impls/doomsday.rs`): Doomsday keeps
//! five cards, not five names; the Gifts intent of a look-ahead copy expires with the inherited spell; the one-spell limits of
//! the controller's own permanents; the dispatch to the novel options after an earlier Doomsday. Expected results come from the
//! Oracle text (Doomsday: "five cards"; Gifts Ungiven: "up to four cards with different names"; Rule of Law: "Each player
//! can't cast more than one spell each turn"; Deafening Silence: "more than one noncreature spell").

mod play_common;
use play_common::*;
use sim_core::ai::{brain, search};
use sim_core::engine::{cast, stack, tutors};
use sim_core::ids::CardId;
use sim_core::impls::doomsday::{self, NovelKind};
use sim_core::state::{Ctx, StackItem, StackKind, Step};

const DD: &str = "Doomsday";
const DOOM: &str = "Doctor Doom, Unrivaled";
const FB: &str = "Fblthp, Impossibly Lost";
const NECRO: &str = "Necropotence";
const NDE: &str = "Near-Death Experience";
const TP: &str = "Teferi's Protection";
const GIFTS: &str = "Gifts Ungiven";

fn tbl() -> Game {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    g.player_mut(P0).life = 40;
    g.log = Some(vec![]);
    g
}

fn set_library(g: &mut Game, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(P0).library = cs;
    g.player_mut(P0).gy.clear();
}

fn labels(g: &mut Game) -> Vec<String> {
    brain::main_options(g, P0, false).unwrap().into_iter().map(|o| o.label).collect()
}

fn go(g: &mut Game, prefix: &str) {
    let o = brain::main_options(g, P0, false)
        .unwrap()
        .into_iter()
        .find(|o| o.label.starts_with(prefix))
        .unwrap_or_else(|| panic!("missing {prefix}: {:?}", labels(g)));
    assert!(sim_core::ai::act::perform(g, P0, o.act.as_ref().unwrap()).unwrap(), "{:?}", g.log);
}

fn pile_names(g: &Game) -> Vec<String> {
    let mut v: Vec<String> = g.player(P0).library.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    v.sort();
    v
}

/// finding 6: five cards, repeats of a name only when there are fewer than five names
#[test]
fn doomsday_keeps_five_cards_when_names_repeat() {
    let mut g = tbl();
    set_library(&mut g, &["Island", "Island", "Island", "Swamp", "Swamp", "Swamp"]);
    hand(&mut g, P0, &[DD]);
    let c = card(&g, DD);
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).library.len(), 5, "{:?}", g.log);
}

#[test]
fn doomsday_prefers_different_names_and_fills_with_repeats() {
    // five names among nine cards: the pile is the five names, no Island
    let mut g = tbl();
    set_library(&mut g, &["Island", "Island", "Island", FB, TP, DOOM, "Force of Will", "Counterspell", "Island"]);
    hand(&mut g, P0, &[DD]);
    let c = card(&g, DD);
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    let mut want: Vec<String> = [DOOM, "Counterspell", FB, "Force of Will", TP].iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(pile_names(&g), want);
    // four names among six cards: five cards, one repeat
    let mut g = tbl();
    set_library(&mut g, &["Island", "Island", FB, TP, "Counterspell", DOOM]);
    hand(&mut g, P0, &[DD]);
    let c = card(&g, DD);
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).library.len(), 5, "{:?}", g.log);
}

/// Gifts needs four different names: two names are not enough, four names and a repeat are
#[test]
fn gifts_plan_needs_four_different_names() {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    hand(&mut g, P0, &[DD, GIFTS]);
    lands(&mut g, P0, "Swamp", 3, false);
    lands(&mut g, P0, "Island", 4, false);
    set_library(&mut g, &["Island", "Island", "Island", "Swamp", "Swamp", "Swamp"]);
    let c = card(&g, DD);
    assert_ne!(doomsday::novel_plan(&g, P0, c), Ok(NovelKind::Gifts));
    set_library(&mut g, &["Island", "Island", FB, TP, "Counterspell"]);
    assert_eq!(doomsday::novel_plan(&g, P0, c), Ok(NovelKind::Gifts), "{:?}", g.log);
    go(&mut g, "Doomsday (Gifts, Doctor Doom line)");
    assert_eq!(g.winner, Some(P0), "{:?}", g.log);
    assert_eq!(g.wintype, Some("Doctor Doom"));
    // Gifts took four different names: one Island, the other stayed for Doom's draw
    let line = g.log.as_ref().unwrap().iter().find(|l| l.contains("gets ") && l.contains("bins ")).unwrap();
    assert_eq!(line.matches("Island").count(), 1, "{line}");
}

/// finding 7: the intent goes with the inherited spell while it resolves (Gifts takes four, Doom being ready) and is gone after
#[test]
fn inherited_gifts_intent_acts_for_the_spell_and_then_expires() {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    let gf = card(&g, GIFTS);
    hand(&mut g, P0, &[GIFTS]);
    set_library(&mut g, &["Island", FB, TP, "Counterspell", "Force of Will"]);
    g.gifts_intent = Some((P0, gf));
    g.player_mut(P0).hand.clear();
    g.stack.push(StackItem {
        id: 991,
        kind: StackKind::Spell,
        controller: P0,
        card: Some(gf),
        ctx: Ctx::default(),
        name: GIFTS.into(),
        zone: "hand",
        imp: 3.0,
        aff: vec![],
        passed: vec![],
        countered: false,
        countered_by: None,
        generic: false,
    });
    let mut copy = search::clone(&mut g);
    copy.in_search = true;
    stack::settle_stack(&mut copy).unwrap();
    assert_eq!(copy.player(P0).library.len(), 1, "Gifts took four with Doom ready: {:?}", copy.log);
    assert!(copy.gifts_intent.is_none());
    // a later Gifts, Doom gone: it searches as usual
    copy.player_mut(P0).library =
        ["Island", FB, TP, "Counterspell", "Force of Will"].iter().map(|n| card(&copy, n)).collect();
    tutors::pile_tutor(&mut copy, P0, 4, 2).unwrap();
    assert_eq!(copy.player(P0).library.len(), 1);
}

/// finding 9: the lines of two spells in a turn under the controller's own one-spell limit
#[test]
fn own_one_spell_limit_stops_only_the_lines_that_need_a_second_spell() {
    // Gifts
    for limit in ["Rule of Law", "Archon of Emeria", "Deafening Silence", "Ethersworn Canonist"] {
        let mut g = tbl();
        perm(&mut g, P0, DOOM);
        perm(&mut g, P0, limit);
        hand(&mut g, P0, &[DD, GIFTS]);
        lands(&mut g, P0, "Swamp", 3, false);
        lands(&mut g, P0, "Island", 4, false);
        let c = card(&g, DD);
        assert!(doomsday::novel_plan(&g, P0, c).is_err(), "{limit}: Gifts is a second spell");
    }
    // the Vault with Doom needs only Doomsday: the limit does not stop it
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    perm(&mut g, P0, NECRO);
    perm(&mut g, P0, "Rule of Law");
    hand(&mut g, P0, &[DD]);
    lands(&mut g, P0, "Swamp", 3, false);
    let c = card(&g, DD);
    assert_eq!(doomsday::novel_plan(&g, P0, c), Ok(NovelKind::VaultDoom));
    // Fblthp from the hand is a second spell, a creature spell: Deafening Silence lets it through, Rule of Law does not
    for (limit, ok) in [("Rule of Law", false), ("Deafening Silence", true)] {
        let mut g = tbl();
        perm(&mut g, P0, NECRO);
        perm(&mut g, P0, limit);
        token(&mut g, P0, 2);
        hand(&mut g, P0, &[DD, FB]);
        lands(&mut g, P0, "Swamp", 3, false);
        lands(&mut g, P0, "Island", 2, false);
        let c = card(&g, DD);
        assert_eq!(
            doomsday::novel_plan(&g, P0, c) == Ok(NovelKind::VaultFblthp),
            ok,
            "{limit}: {:?}",
            doomsday::novel_plan(&g, P0, c)
        );
    }
    // Last Breath casts Teferi's Protection at the end step of the same turn
    let mut g = tbl();
    perm(&mut g, P0, NDE);
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[DD]);
    lands(&mut g, P0, "Swamp", 3, false);
    lands(&mut g, P0, "Plains", 3, false);
    let c = card(&g, DD);
    assert_eq!(doomsday::novel_plan(&g, P0, c), Ok(NovelKind::LastBreath));
    perm(&mut g, P0, "Rule of Law");
    assert_ne!(doomsday::novel_plan(&g, P0, c), Ok(NovelKind::LastBreath));
}

/// finding 10: a novel seat is offered its line whatever Doomsday resolved earlier in the game
#[test]
fn a_novel_seat_is_offered_doomsday_after_an_earlier_one_resolved() {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[DD]);
    lands(&mut g, P0, "Swamp", 3, false);
    g.player_mut(P0).stat("doomsday", 1);
    assert!(doomsday::active(&g, P0));
    let c = card(&g, DD);
    let o = doomsday::doomsday_options(&mut g, c, P0, Some(false)).unwrap();
    assert!(o.iter().any(|o| o.label.starts_with("Doomsday (Vault, Doctor Doom")), "{:?}", g.log);
}

/// the Oracle seat keeps its old behaviour: no option once a Doomsday has resolved
#[test]
fn an_oracle_seat_has_no_option_while_its_pile_is_in_play() {
    let mut g = table(&["thrasios", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[DD]);
    lands(&mut g, P0, "Swamp", 3, false);
    g.player_mut(P0).stat("doomsday", 1);
    let c = card(&g, DD);
    assert!(doomsday::doomsday_options(&mut g, c, P0, Some(false)).unwrap().is_empty());
}

/// a look-ahead copy made while Fblthp's trigger window is open (`lib_win_pending` raised by the Rust frame of the real game)
/// must not keep an outlet that nothing in the copy lowers: after its stack settles the count is back to 0
#[test]
fn lib_win_pending_does_not_outlive_a_settled_search_copy() {
    let mut g = tbl();
    g.player_mut(P0).lib_win_pending = 1;
    assert!(sim_core::impls::library_out::outlet_live(&g, P0), "a pending Fblthp trigger is an outlet");
    let mut copy = search::clone(&mut g);
    copy.in_search = true;
    stack::settle_stack(&mut copy).unwrap();
    assert_eq!(copy.player(P0).lib_win_pending, 0);
    assert!(!sim_core::impls::library_out::outlet_live(&copy, P0), "no Doom, no Lab Man, no pending trigger");
}
