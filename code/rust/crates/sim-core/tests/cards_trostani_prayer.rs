//! Prayer of Binding ({3}{W} Enchantment, flash: "When this enchantment enters, exile up to one target nonland permanent an
//! opponent controls until this enchantment leaves the battlefield. You gain 2 life."), as the Trostani deck uses it. The card's
//! own rules are checked in `cards_zur.rs`; this file checks that the AI casts it from the deck's lands only when there is
//! something worth exiling, that Archangel of Thune sees one life gain, and that Sunpearl Kirin's AI never returns a Prayer
//! that holds an opponent's card. Every expected number comes from the Oracle texts of the cards named.

mod play_common;
use play_common::*;
use sim_core::engine::cast::cast_card;
use sim_core::engine::stack::flush_triggers;
use sim_core::engine::values::card_name;
use sim_core::engine::zones;
use sim_core::hooks::Opt;
use sim_core::state::{Ctx, Step};

const PRAYER: &str = "Prayer of Binding";
const KIRIN: &str = "Sunpearl Kirin";
const NIV: &str = "Niv-Mizzet, Parun";
const WALL: &str = "Wall of Omens";

fn tbl() -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| g.perm(m).on_bf && card_name(g, m) == Some(name))
}

fn ai_option(g: &mut Game) -> Option<Opt> {
    sim_core::ai::brain::main_options(g, P0, false).unwrap().into_iter().find(|o| o.label.contains("Prayer"))
}

fn four_lands(g: &mut Game) {
    lands(g, P0, "Plains", 2, false);
    lands(g, P0, "Forest", 2, false);
}

/// {3}{W}: with the deck's lands and an opposing Niv-Mizzet the AI is offered the cast, pays four lands, exiles the Dragon and
/// gains 2 life
#[test]
fn the_ai_casts_prayer_at_a_worthy_target_and_exiles_it() {
    let mut g = tbl();
    four_lands(&mut g);
    let niv = perm(&mut g, P1, NIV);
    hand(&mut g, P0, &[PRAYER]);
    let life = g.player(P0).life;
    let o = ai_option(&mut g).expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    flush_triggers(&mut g).unwrap();
    assert!(on_bf(&g, P0, PRAYER).is_some());
    assert!(!g.perm(niv).on_bf, "the Dragon is exiled");
    assert_eq!(g.player(P0).life, life + 2);
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "four lands paid for it");
}

/// with nothing on the other side worth exiling the AI keeps the card (four mana for 2 life is not a play)
#[test]
fn the_ai_holds_prayer_when_nothing_is_worth_exiling() {
    let mut g = tbl();
    four_lands(&mut g);
    hand(&mut g, P0, &[PRAYER]);
    assert!(ai_option(&mut g).is_none());
}

/// the white mana is needed: four Forests cannot cast it
#[test]
fn prayer_needs_white_mana() {
    let mut g = tbl();
    lands(&mut g, P0, "Forest", 4, false);
    perm(&mut g, P1, NIV);
    hand(&mut g, P0, &[PRAYER]);
    assert!(ai_option(&mut g).is_none());
}

/// "You gain 2 life" is one life-gain event: Archangel of Thune puts one +1/+1 counter on each creature you control for it
#[test]
fn archangel_of_thune_sees_one_life_gain_for_prayer() {
    let mut g = tbl();
    perm(&mut g, P0, "Archangel of Thune");
    let wall = perm(&mut g, P0, WALL);
    perm(&mut g, P1, NIV);
    let before = g.perm(wall).plus;
    let c = hand(&mut g, P0, &[PRAYER])[0];
    assert!(
        cast_card(&mut g, P0, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
    );
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.perm(wall).plus, before + 1, "one gain event, one counter");
}

/// "until this enchantment leaves the battlefield": when Prayer dies the Dragon comes back under its owner's control
#[test]
fn the_exiled_card_returns_when_prayer_leaves() {
    let mut g = tbl();
    perm(&mut g, P1, NIV);
    let pr = perm(&mut g, P0, PRAYER);
    assert!(on_bf(&g, P1, NIV).is_none());
    zones::die(&mut g, pr, "destroy").unwrap();
    assert!(on_bf(&g, P1, NIV).is_some());
}

/// Sunpearl Kirin's AI: a Prayer that holds a card is not returned to hand (the exiled card would come back); the other
/// permanent worth replaying, Wall of Omens, is
#[test]
fn kirin_returns_the_wall_and_not_a_prayer_that_holds_a_card() {
    let mut g = tbl();
    perm(&mut g, P1, NIV);
    perm(&mut g, P0, PRAYER);
    let wall = perm(&mut g, P0, WALL);
    perm(&mut g, P0, KIRIN);
    assert!(on_bf(&g, P0, PRAYER).is_some(), "Prayer stays");
    assert!(on_bf(&g, P1, NIV).is_none(), "and the Dragon stays exiled");
    assert!(!g.perm(wall).on_bf, "the Wall went back to the hand");
}

/// with Prayer as the only candidate that holds a card, Kirin returns nothing
#[test]
fn kirin_alone_with_a_loaded_prayer_returns_nothing() {
    let mut g = tbl();
    perm(&mut g, P1, NIV);
    perm(&mut g, P0, PRAYER);
    perm(&mut g, P0, KIRIN);
    assert!(on_bf(&g, P0, PRAYER).is_some());
    assert!(on_bf(&g, P1, NIV).is_none());
    assert!(g.player(P0).hand.is_empty());
}

/// the fix is narrow: a Prayer that exiled nothing (no opposing permanent to take) is an ordinary enters-trigger permanent and
/// Kirin may still return it to cast again
#[test]
fn kirin_may_still_return_a_prayer_that_holds_nothing() {
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRAYER);
    perm(&mut g, P0, KIRIN);
    assert!(!g.perm(pr).on_bf, "an empty Prayer is worth replaying");
}

/// a person is offered only permanents Prayer can exile: a permanent with hexproof from white is not in the list
#[test]
fn a_person_is_not_offered_a_permanent_with_hexproof_from_white() {
    use std::sync::{Arc, Mutex};
    let mut g = tbl();
    let niv = perm(&mut g, P1, NIV);
    g.perm_mut(niv).eot_kw.push("hx_W");
    let wall = perm(&mut g, P1, WALL);
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let copy = seen.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        copy.lock().unwrap().extend(r.choices.iter().map(ToString::to_string));
        r.choices.iter().position(|s| s.contains("Wall")).map_or(Answer::Decline, Answer::Pick)
    }));
    g.humans.add(P0, h);
    perm(&mut g, P0, PRAYER);
    let offered = seen.lock().unwrap().clone();
    assert!(offered.iter().any(|s| s.contains("Wall")), "the Wall is offered: {offered:?}");
    assert!(!offered.iter().any(|s| s.contains("Niv")), "hexproof from white: not offered: {offered:?}");
    assert!(!g.perm(wall).on_bf && g.perm(niv).on_bf, "the chosen Wall is exiled and the Dragon stays");
}
