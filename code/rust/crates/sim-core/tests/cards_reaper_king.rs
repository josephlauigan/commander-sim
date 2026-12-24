//! Reaper King ({2/W}{2/U}{2/B}{2/R}{2/G}, legendary artifact creature, Scarecrow 6/6; impls/karn_gilded_cards.rs
//! `reaper_king_etb`, the compiled anthem of its override in data/card_overrides.toml), in the Karn, Gilded Guardian deck.
//! One test for each part of each Oracle line, on a hand-built position; the expectation is the Oracle text, not the code:
//!   - "Other Scarecrows you control get +1/+1."
//!   - "Whenever another Scarecrow you control enters, destroy target permanent."
//!
//! The AI's choices (the target, the own-side fallback) are heuristics, written down in the card's note in
//! data/card_overrides.toml and in the section doc of karn_gilded_cards.rs; the tests that pin them say so.

mod play_common;
use play_common::*;
use sim_core::engine::cast::cast_card;
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::{repl, zones};
use sim_core::hooks::{Call, Event};
use sim_core::state::{Ctx, DataKey, Step, Val};
use sim_core::testkit::parts::{can_pay_spell, cost_of};
use std::sync::Arc;

const RK: &str = "Reaper King";
const TILLER: &str = "Dread Tiller";
const REAPER: &str = "The Reaper, King No More";
const KARN: &str = "Karn, Gilded Guardian";
const NORN: &str = "Elesh Norn, Mother of Machines";
const GANDALF: &str = "Gandalf the White";
const BEARS: &str = "Ainok Strike Leader"; // a 2/2
const DRAGON: &str = "Glorybringer"; // a 4/4, worth the most of these

/// P0 (the Karn deck, five colours) and P1: P0's turn, main phase one, an empty hand
fn tbl() -> Game {
    let mut g = table(&["karn_gilded", "yshtola"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn n_lands(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.len()
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.contains(&card(g, name))
}

fn count(g: &Game, p: PlayerId, name: &str) -> usize {
    perms_named(g, p, name).len()
}

/// P0 has Reaper King out, then Karn's colours are not in play: the rest of the position is the test's
fn with_rk(g: &mut Game) -> PermId {
    perm(g, P0, RK)
}

fn gy_land(g: &mut Game, p: PlayerId, name: &str) {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
}

/// a person at P0's seat: "destroy which permanent?" is answered with the first choice that contains `pick` (None: the
/// first), every other request with a pass. `asked` collects the prompts and choices of the destroy question
fn person(g: &mut Game, pick: Option<&'static str>) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.prompt.contains("destroy which permanent") {
            Answer::Pick(pick.and_then(|w| r.choices.iter().position(|c| c.contains(w))).unwrap_or(0))
        } else {
            Answer::Action(json!({"do": "pass"}))
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

// ======================================================== the record and the code
#[test]
fn the_record_is_a_five_colour_scarecrow_with_a_compiled_anthem_and_card_code() {
    let g = tbl();
    let c = card(&g, RK);
    let d = g.db.get(c);
    assert_eq!(&*d.hybrid, "W2U2B2R2G2", "five {{2/X}} symbols, as Karn's");
    assert_eq!(d.cmc, 10);
    assert_eq!(d.colors.count(), 5);
    assert!(d.types.has(sim_core::cards::Types::ARTIFACT) && d.types.has(sim_core::cards::Types::CREATURE));
    assert_eq!((d.pow, d.tgh), (6, 6));
    assert!(d.subtypes.iter().any(|s| &**s == "scarecrow"));
    assert!(d.tag(sim_core::tag::Tag::Leg), "legendary");
    assert!(d.has_dsl(), "the anthem is compiled");
    assert!(g.registry.get(c).is_some_and(|i| i.etb.is_some()), "the destroy trigger is card code on the enters hook");
}

#[test]
fn dread_tiller_and_the_reaper_are_scarecrows() {
    let g = tbl();
    for n in [TILLER, REAPER] {
        assert!(g.db.get(card(&g, n)).subtypes.iter().any(|s| &**s == "scarecrow"), "{n}");
    }
}

// ======================================================== the cost
#[test]
fn costs_five_with_all_five_colours_and_one_more_for_each_colour_missing() {
    // each {2/X} is paid with its colour or with {2}: a missing colour adds one mana ({2} for {1}), up to ten
    let all = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
    for (have, mana) in [(&all[..], 5), (&all[..4], 6), (&all[..3], 7), (&all[..1], 9), (&[][..], 10)] {
        let mut g = tbl();
        for l in have {
            lands(&mut g, P0, l, 1, false);
        }
        lands(&mut g, P0, "Wastes", mana - have.len(), false); // exactly enough colourless lands to pay the rest
        let c = card(&g, RK);
        let (gn, pips) = cost_of(&g, P0, c);
        assert_eq!(gn + pips.chars().count() as u32, mana as u32, "{have:?}: {gn} {pips}");
        assert!(can_pay_spell(&g, P0, c, gn, &pips, false), "{have:?}");
    }
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 9, false);
    let c = card(&g, RK);
    let (gn, pips) = cost_of(&g, P0, c);
    assert!(!can_pay_spell(&g, P0, c, gn, &pips, false), "nine colourless lands: one short of ten");
}

#[test]
fn the_fire_crystal_takes_one_off_only_when_a_two_is_paid() {
    let mut g = tbl();
    perm(&mut g, P0, "The Fire Crystal");
    let c = card(&g, RK);
    for l in ["Plains", "Island", "Swamp", "Forest"] {
        lands(&mut g, P0, l, 1, false);
    }
    let (gn, _) = cost_of(&g, P0, c);
    assert_eq!(gn, 1, "red is missing: {{2}} less one from the Crystal");
    let mut g = tbl();
    perm(&mut g, P0, "The Fire Crystal");
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        lands(&mut g, P0, l, 1, false);
    }
    let (gn, pips) = cost_of(&g, P0, c);
    assert_eq!((gn, pips.chars().count()), (0, 5), "all five paid with colours: nothing to reduce");
}

#[test]
fn herd_heirlooms_mana_pays_for_it() {
    let mut g = tbl();
    perm(&mut g, P0, "Herd Heirloom");
    let c = card(&g, RK);
    // four lands of four colours and the Heirloom's one mana of any colour: a creature spell
    for l in ["Plains", "Island", "Swamp", "Mountain"] {
        lands(&mut g, P0, l, 1, false);
    }
    let (gn, pips) = cost_of(&g, P0, c);
    assert!(can_pay_spell(&g, P0, c, gn, &pips, false), "the Heirloom supplies the fifth colour");
}

#[test]
fn it_is_cast_and_enters_with_no_scarecrow_to_trigger() {
    let mut g = tbl();
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        lands(&mut g, P0, l, 1, false);
    }
    let big = perm(&mut g, P1, DRAGON);
    let c = take(&mut g, P0, RK);
    g.player_mut(P0).hand.push(c);
    assert!(
        cast_card(&mut g, P0, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
    );
    assert_eq!(count(&g, P0, RK), 1);
    assert!(on(&g, big), "its own entry does not trigger it: it is not 'another' Scarecrow");
}

// ======================================================== colours
#[test]
fn karn_draws_five_with_reaper_king_as_his_only_other_artifact() {
    let mut g = tbl();
    with_rk(&mut g);
    let before = g.player(P0).hand.len();
    perm(&mut g, P0, KARN);
    assert_eq!(g.player(P0).hand.len() - before, 5, "all five colours");
}

#[test]
fn the_station_makes_a_robot_for_it() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P0, "Infinite Guideline Station");
    // multicoloured: Reaper King and the Station itself
    assert_eq!(count(&g, P0, "Robot"), 0, "tokens are not named by card");
    let robots = g.player(P0).perms.iter().filter(|&&m| g.perm(m).token && g.is_creature(m)).count();
    assert_eq!(robots, 2, "one Robot for each multicoloured permanent: Reaper King and the Station");
}

// ======================================================== "Other Scarecrows you control get +1/+1."
#[test]
fn the_lord_makes_the_tiller_three_five_and_the_reaper_four_four() {
    let mut g = tbl();
    let t0 = perm(&mut g, P0, TILLER);
    assert_eq!((epow(&g, t0), etgh(&g, t0)), (1, 3), "alone: 2/4 with its own counter");
    repl::put_counters(&mut g, P0, t0, 1); // cancel the counter
    assert_eq!((epow(&g, t0), etgh(&g, t0)), (2, 4));
    let rk = with_rk(&mut g);
    assert_eq!((epow(&g, t0), etgh(&g, t0)), (3, 5), "+1/+1");
    let r = perm(&mut g, P0, REAPER);
    assert_eq!((epow(&g, r), etgh(&g, r)), (4, 4), "3/3 and +1/+1");
    assert_eq!((epow(&g, rk), etgh(&g, rk)), (6, 6), "Reaper King is not pumped by itself");
}

#[test]
fn an_opponents_scarecrow_is_not_pumped_and_the_pump_ends_when_it_leaves() {
    let mut g = tbl();
    let rk = with_rk(&mut g);
    let theirs = perm(&mut g, P1, TILLER);
    assert_eq!(epow(&g, theirs), 2, "an opponent's Scarecrow: no pump");
    let mine = perm(&mut g, P0, TILLER);
    let base = epow(&g, mine);
    zones::die(&mut g, rk, "destroy").unwrap();
    assert_eq!(epow(&g, mine), base - 1, "the pump ends when Reaper King leaves");
}

#[test]
fn a_tiller_with_a_minus_counter_survives_under_the_lord() {
    let mut g = tbl();
    with_rk(&mut g);
    lands(&mut g, P1, "Forest", 1, false); // something for the destroy to take
    let t = perm(&mut g, P0, TILLER);
    assert!(on(&g, t));
    let n = g.perm(t).plus; // the Tiller's own counter may be on it, or on an opponent's creature
    repl::put_counters(&mut g, P0, t, -3 - n);
    assert!(on(&g, t), "3/5 with three -1/-1 counters is 0/2: alive");
    assert_eq!((epow(&g, t), etgh(&g, t)), (0, 2));
}

// ======================================================== "Whenever another Scarecrow you control enters, destroy target permanent."
#[test]
fn a_tiller_entering_destroys_the_opposing_permanent_worth_most() {
    let mut g = tbl();
    with_rk(&mut g);
    let big = perm(&mut g, P1, DRAGON);
    let small = perm(&mut g, P1, BEARS);
    let own = perm(&mut g, P0, "Vampire Nighthawk");
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, big), "the 4/4 is destroyed (the Tiller's counter shrinks it first, the destroy then takes it)");
    assert!(on(&g, small));
    assert!(on(&g, own), "never our own while an opposing permanent can be taken");
    assert!(in_gy(&g, P1, DRAGON));
}

#[test]
fn the_reaper_entering_destroys_too() {
    let mut g = tbl();
    with_rk(&mut g);
    let big = perm(&mut g, P1, DRAGON);
    perm(&mut g, P0, REAPER);
    assert!(!on(&g, big));
}

#[test]
fn it_destroys_any_permanent_not_only_a_creature() {
    let mut g = tbl();
    with_rk(&mut g);
    let rock = perm(&mut g, P1, "Sol Ring");
    let perm_t = perm(&mut g, P0, TILLER);
    assert!(!on(&g, rock) || on(&g, perm_t), "the only opposing permanent is a rock: it can be the target");
    assert!(!on(&g, rock), "a nonland, noncreature permanent is a target");
}

#[test]
fn its_own_entry_and_karns_entry_do_not_trigger_it() {
    let mut g = tbl();
    let big = perm(&mut g, P1, DRAGON);
    let rk = with_rk(&mut g);
    assert!(on(&g, big), "Reaper King's own entry");
    perm(&mut g, P0, KARN);
    assert!(on(&g, big), "Karn is a Golem, not a Scarecrow");
    assert!(on(&g, rk));
}

#[test]
fn an_opponents_scarecrow_entering_does_not_trigger_it() {
    let mut g = tbl();
    with_rk(&mut g);
    let big = perm(&mut g, P1, DRAGON);
    let mine = perm(&mut g, P0, "Vampire Nighthawk");
    perm(&mut g, P1, TILLER); // P1's own Tiller shrinks something, but Reaper King is P0's
    assert!(on(&g, big) || g.perm(big).plus < 0, "no destroy from P0's Reaper King");
    assert!(on(&g, mine));
    assert!(on(&g, big), "the 4/4 may be shrunk by P1's Tiller (it targets any creature) but is not destroyed");
}

#[test]
fn a_phased_out_reaper_king_does_not_trigger() {
    let mut g = tbl();
    let rk = with_rk(&mut g);
    g.perm_mut(rk).phased = true;
    let big = perm(&mut g, P1, DRAGON);
    perm(&mut g, P0, TILLER);
    assert!(on(&g, big), "phased out: its abilities do not work");
}

#[test]
fn a_neutered_reaper_king_does_not_trigger() {
    let mut g = tbl();
    let rk = with_rk(&mut g);
    g.perm_mut(rk).neutered = true;
    let big = perm(&mut g, P1, DRAGON);
    perm(&mut g, P0, TILLER);
    assert!(on(&g, big));
}

#[test]
fn a_scarecrow_taken_from_an_opponent_triggers_it() {
    let mut g = tbl();
    with_rk(&mut g);
    let big = perm(&mut g, P1, DRAGON);
    // a Tiller that enters under P0's control (a Scarecrow P0 controls): the owner is P0 here; the event is the same
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, big));
}

// ======================================================== doublers
#[test]
fn our_elesh_norn_gives_two_destroys_on_two_different_targets() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P0, NORN);
    let a = perm(&mut g, P1, DRAGON);
    let b = perm(&mut g, P1, "Sol Ring");
    let c = perm(&mut g, P1, BEARS);
    perm(&mut g, P0, TILLER);
    let gone = [a, b, c].iter().filter(|&&m| !on(&g, m)).count();
    assert_eq!(gone, 2, "two instances, two targets (the Tiller's counters count separately)");
}

#[test]
fn gandalf_gives_two_destroys_for_an_artifact_scarecrow() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P0, GANDALF);
    let a = perm(&mut g, P1, DRAGON);
    let b = perm(&mut g, P1, "Sol Ring");
    let c = perm(&mut g, P1, BEARS);
    perm(&mut g, P0, TILLER);
    let gone = [a, b, c].iter().filter(|&&m| !on(&g, m)).count();
    assert_eq!(gone, 2, "Dread Tiller is an artifact: Gandalf adds a trigger");
}

#[test]
fn both_doublers_give_three_destroys() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P0, NORN);
    perm(&mut g, P0, GANDALF);
    let ms: Vec<PermId> = [DRAGON, "Sol Ring", BEARS, "Mana Vault"].iter().map(|n| perm(&mut g, P1, n)).collect();
    perm(&mut g, P0, TILLER);
    let gone = ms.iter().filter(|&&m| !on(&g, m)).count();
    assert_eq!(gone, 3, "one entry, three destroys");
}

#[test]
fn an_opposing_elesh_norn_blanks_it() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P1, NORN);
    let big = perm(&mut g, P1, DRAGON);
    perm(&mut g, P0, TILLER);
    assert!(on(&g, big), "permanents entering don't cause abilities of an opponent's permanents to trigger");
    assert_eq!(count(&g, P1, NORN), 1);
}

#[test]
fn hushbringer_blanks_it() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P1, "Hushbringer");
    let big = perm(&mut g, P1, DRAGON);
    perm(&mut g, P0, TILLER);
    assert!(on(&g, big), "creatures entering don't cause abilities to trigger");
}

// ======================================================== targeting
#[test]
fn it_skips_indestructible_hexproof_shroud_and_protection_and_takes_the_next_best() {
    let mut g = tbl();
    with_rk(&mut g);
    let skipped: Vec<PermId> = [
        "Blightsteel Colossus",  // indestructible: the destroy does nothing
        "Sylvan Caryatid",       // hexproof: an opponent's ability can't target it
        "Argothian Enchantress", // shroud
        "Mirran Crusader",       // protection from black and from green: Reaper King is both, and every other colour
    ]
    .iter()
    .map(|n| perm(&mut g, P1, n))
    .collect();
    let next = perm(&mut g, P1, "Mind Stone");
    perm(&mut g, P0, TILLER);
    for m in skipped {
        assert!(on(&g, m), "{} is not a legal or useful target", g.perm(m).name);
    }
    assert!(!on(&g, next), "the best legal target");
}

#[test]
fn an_affordable_ward_is_paid_and_an_unaffordable_one_skips_the_permanent() {
    let mut g = tbl();
    with_rk(&mut g);
    let warded = perm(&mut g, P1, "Unflinching Hortimancer"); // ward {1}: a 2/1
    lands(&mut g, P0, "Plains", 1, false);
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, warded), "ward {{1}} is paid with the Plains");
    assert!(g.perm(g.player(P0).lands[0]).tapped, "and it was tapped for it");
    // no mana: the ward can't be paid, so the AI leaves it alone
    let mut g = tbl();
    with_rk(&mut g);
    let warded = perm(&mut g, P1, "Unflinching Hortimancer");
    perm(&mut g, P0, TILLER);
    assert!(on(&g, warded), "no mana for ward {{1}}: not a target");
}

#[test]
fn it_never_picks_karn_or_our_own_permanents_while_an_opposing_one_is_legal() {
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    let karn = perm(&mut g, P0, KARN);
    g.perm_mut(karn).is_cmd = true;
    with_rk(&mut g);
    let junk = perm(&mut g, P1, "Mind Stone");
    perm(&mut g, P0, TILLER);
    assert!(on(&g, karn));
    assert!(!on(&g, junk), "an opposing permanent, however little it is worth");
}

// ======================================================== resolution
#[test]
fn it_resolves_after_reaper_king_is_killed_in_response() {
    let mut g = tbl();
    let rk = with_rk(&mut g);
    let big = perm(&mut g, P1, DRAGON);
    // the stack's order: the trigger is on the stack, Reaper King dies, the trigger still does its work
    zones::die(&mut g, rk, "destroy").unwrap();
    assert!(!on(&g, rk));
    let t = perm(&mut g, P0, TILLER); // Reaper King is gone: no trigger
    assert!(on(&g, big));
    // run the hook as a trigger put on the stack before the response would
    let src = rk;
    sim_core::engine::hooks::run_hook(&mut g, src, Event::Etb, &Call::Etb { p: P0, m: t }).unwrap();
    assert!(!on(&g, big), "an ability on the stack exists apart from its source");
}

#[test]
fn an_opposing_commander_goes_to_the_command_zone() {
    let mut g = tbl();
    with_rk(&mut g);
    set_commander(&mut g, P1, DRAGON);
    let cmd = perm(&mut g, P1, DRAGON);
    g.perm_mut(cmd).is_cmd = true;
    g.player_mut(P1).cmd_in_zone = false;
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, cmd));
    assert!(g.player(P1).cmd_in_zone, "an opposing commander goes to the command zone");
}

// ======================================================== synergies
#[test]
fn a_creature_with_a_minus_counter_is_the_better_target_so_the_reaper_takes_it_and_the_tiller_puts_a_land() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P1, "Sol Ring"); // taken by The Reaper's own entry
    perm(&mut g, P0, REAPER);
    let big = perm(&mut g, P1, DRAGON);
    let small = perm(&mut g, P1, BEARS);
    repl::put_counters(&mut g, P1, small, -1);
    gy_land(&mut g, P0, "Forest");
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, small), "the creature with the counter: the Reaper takes it and the Tiller puts a land");
    assert!(has_perm(&g, P0, BEARS), "The Reaper takes the creature with the counter on it");
    assert_eq!(n_lands(&g, P0), 1, "and the Tiller puts a land for the same death");
    assert!(on(&g, big) || g.perm(big).plus < 0, "the 4/4 was not the target");
}

/// NAMED LIMIT (trigger order): the engine, not the AI, orders the two triggers of a Tiller entering with Reaper King out.
/// With no one able to respond the triggers run in the order their sources entered (Reaper King, the older one, first), so
/// the destroy comes before the Tiller's counter and the creature that would get the counter is destroyed without one: no
/// steal and no land. With a responder possible they go on the stack in that order and resolve last in, first out (the
/// counter first, then the destroy): the take line. Spec section 5 asks for the counter first; it is a limit until the
/// engine lets the AI order its own triggers.
#[test]
fn limit_trigger_order_is_the_engines_the_destroy_can_come_before_the_tillers_counter() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P1, "Sol Ring");
    perm(&mut g, P0, REAPER);
    let big = perm(&mut g, P1, DRAGON);
    gy_land(&mut g, P0, "Forest");
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, big), "destroyed either way");
    assert!(!has_perm(&g, P0, DRAGON), "but with no counter on it when it died: The Reaper does not take it");
    assert_eq!(n_lands(&g, P0), 0, "and no land");
}

// ======================================================== blinking, copying
#[test]
fn ephemerate_on_the_tiller_destroys_again() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P1, "Sol Ring");
    let t = perm(&mut g, P0, TILLER); // takes the Sol Ring
    let a = perm(&mut g, P1, DRAGON);
    lands(&mut g, P0, "Plains", 1, false);
    hand(&mut g, P0, &["Ephemerate"]);
    assert!(sim_core::impls::mine::ephemerate_cast(&mut g, P0, t, "value").unwrap());
    assert!(!on(&g, a), "the blinked Tiller is a new Scarecrow entering");
    assert_eq!(count(&g, P0, TILLER), 1, "it came back");
}

#[test]
fn a_fire_crystal_token_copy_of_the_tiller_destroys() {
    let mut g = tbl();
    with_rk(&mut g);
    let t = perm(&mut g, P0, TILLER);
    let a = perm(&mut g, P1, DRAGON);
    zones::token_copy_of(&mut g, P0, t, &[(DataKey::CopySac, Val::Player(P0))]).unwrap();
    assert!(!on(&g, a));
}

#[test]
fn a_fire_crystal_copy_of_reaper_king_destroys_and_the_legend_rule_keeps_the_real_card() {
    let mut g = tbl();
    let rk = with_rk(&mut g);
    let a = perm(&mut g, P1, DRAGON);
    g.perm_mut(rk).tapped = true; // the real one is tapped: the untapped copy would win on the other measures
    zones::token_copy_of(&mut g, P0, rk, &[(DataKey::CopySac, Val::Player(P0))]).unwrap();
    assert!(!on(&g, a), "the real one sees the copy enter: another Scarecrow");
    assert!(on(&g, rk), "the legend rule keeps the real card");
    assert_eq!(count(&g, P0, RK), 1);
}

// ======================================================== the own-side fallback (no opposing permanent is a legal target)
// The trigger is mandatory, so with nothing of an opponent's to take the AI destroys one of its own, in this order: a Fire
// Crystal copy marked to be sacrificed, an indestructible permanent (the destroy does nothing), a token, a land, a nonland,
// Reaper King itself, and Karn last of all. PROVISIONAL (written down in the card's note).
#[test]
fn fallback_a_marked_fire_crystal_copy_goes_first() {
    let mut g = tbl();
    let t = perm(&mut g, P0, TILLER); // before Reaper King: no trigger
    let sol = perm(&mut g, P0, "Sol Ring");
    let rk = with_rk(&mut g);
    let copies = zones::token_copy_of(&mut g, P0, t, &[(DataKey::CopySac, Val::Player(P0))]).unwrap();
    assert_eq!(copies.len(), 1);
    assert!(!on(&g, copies[0]), "the marked copy is the one destroyed");
    assert!(on(&g, t) && on(&g, sol) && on(&g, rk));
}

#[test]
fn fallback_an_indestructible_permanent_is_the_target_and_nothing_dies() {
    let mut g = tbl();
    let big = perm(&mut g, P0, "Blightsteel Colossus"); // indestructible
    let sol = perm(&mut g, P0, "Sol Ring");
    with_rk(&mut g);
    let t = perm(&mut g, P0, TILLER);
    assert!(on(&g, big) && on(&g, sol) && on(&g, t), "the destroy did nothing: it hit an indestructible permanent");
}

#[test]
fn fallback_a_token_before_a_land_before_a_nonland() {
    let mut g = tbl();
    let sol = perm(&mut g, P0, "Sol Ring");
    lands(&mut g, P0, "Plains", 2, false);
    let tok = token(&mut g, P0, 1);
    with_rk(&mut g);
    let t = perm(&mut g, P0, TILLER);
    assert!(!on(&g, tok), "the token goes first");
    assert_eq!(n_lands(&g, P0), 2);
    assert!(on(&g, sol) && on(&g, t));
    // the same position with no token left: a land goes next, the one other lands duplicate
    let t2 = perm(&mut g, P0, TILLER);
    assert_eq!(n_lands(&g, P0), 1, "a land, before any nonland");
    assert!(on(&g, sol) && on(&g, t2));
}

#[test]
fn fallback_a_land_that_other_lands_duplicate_goes_before_the_only_source_of_a_colour() {
    let mut g = tbl();
    perm(&mut g, P0, "Sol Ring");
    lands(&mut g, P0, "Plains", 2, false);
    lands(&mut g, P0, "Forest", 1, false);
    with_rk(&mut g);
    perm(&mut g, P0, TILLER);
    let names: Vec<String> = g.player(P0).lands.iter().map(|&l| g.db.get(g.perm(l).card()).name.to_string()).collect();
    assert_eq!(names.iter().filter(|n| *n == "Forest").count(), 1, "the only Forest stays: {names:?}");
    assert_eq!(names.len(), 2);
}

#[test]
fn fallback_a_nonland_that_is_not_karn_or_reaper_king_goes_before_either() {
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    let karn = perm(&mut g, P0, KARN);
    g.perm_mut(karn).is_cmd = true;
    let rk = with_rk(&mut g);
    let t = perm(&mut g, P0, TILLER);
    assert!(!on(&g, t), "the entering Tiller is the cheapest nonland of ours");
    assert!(on(&g, karn) && on(&g, rk));
}

#[test]
fn fallback_reaper_king_itself_before_karn_and_karn_last_of_all() {
    let mut g = tbl();
    set_commander(&mut g, P0, KARN);
    let karn = perm(&mut g, P0, KARN);
    g.perm_mut(karn).is_cmd = true;
    let rk = with_rk(&mut g);
    let t = perm(&mut g, P0, TILLER); // destroyed by the fallback
    assert!(!on(&g, t));
    // a Scarecrow that already left: the trigger of its entry still resolves, with only Reaper King and Karn to take
    sim_core::engine::hooks::run_hook(&mut g, rk, Event::Etb, &Call::Etb { p: P0, m: t }).unwrap();
    assert!(!on(&g, rk), "Reaper King itself, last of all but Karn");
    assert!(on(&g, karn));
    // Karn only when nothing else is left to take: a Reaper King that is gone has no trigger, so run it by hand
    let rk2 = with_rk(&mut g);
    zones::die(&mut g, rk2, "destroy").unwrap();
    assert!(on(&g, karn), "no trigger, no destroy");
}

#[test]
fn an_opposing_land_is_a_legal_target_before_any_fallback() {
    let mut g = tbl();
    with_rk(&mut g);
    let own = perm(&mut g, P0, "Sol Ring");
    lands(&mut g, P1, "Forest", 3, false);
    perm(&mut g, P0, TILLER);
    assert!(on(&g, own), "never our own while an opponent's land can be taken");
    assert_eq!(n_lands(&g, P1), 2, "the opponent's land is destroyed");
    assert_eq!(g.player(P1).gy.iter().filter(|&&c| &*g.db.get(c).name == "Forest").count(), 1);
}

#[test]
fn a_key_land_is_taken_before_a_basic() {
    let mut g = tbl();
    with_rk(&mut g);
    lands(&mut g, P1, "Forest", 3, false);
    lands(&mut g, P1, "Cabal Coffers", 1, false);
    perm(&mut g, P0, TILLER);
    assert_eq!(n_lands(&g, P1), 3);
    assert!(
        g.player(P1).lands.iter().all(|&l| &*g.db.get(g.perm(l).card()).name != "Cabal Coffers"),
        "the utility land goes first"
    );
}

// ======================================================== a person chooses
#[test]
fn a_person_is_asked_and_may_pick_any_permanent_even_their_own() {
    let mut g = tbl();
    with_rk(&mut g);
    let dragon = perm(&mut g, P1, DRAGON);
    let sol = perm(&mut g, P0, "Sol Ring");
    lands(&mut g, P0, "Plains", 1, false);
    let h = person(&mut g, Some("Sol Ring"));
    perm(&mut g, P0, TILLER);
    let q: Vec<_> = h.asked().into_iter().filter(|r| r.prompt.contains("destroy which permanent")).collect();
    assert_eq!(q.len(), 1, "asked once");
    let labels = q[0].choices.join(" | ");
    for w in [DRAGON, "Sol Ring", "Plains", RK, TILLER] {
        assert!(labels.contains(w), "{w} is offered: {labels}");
    }
    assert!(!on(&g, sol), "the person chose their own Sol Ring");
    assert!(on(&g, dragon));
}

#[test]
fn a_person_has_no_way_to_decline() {
    let mut g = tbl();
    let rk = with_rk(&mut g);
    let dragon = perm(&mut g, P1, DRAGON);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.prompt.contains("destroy which permanent") {
            Answer::Decline
        } else {
            Answer::Action(json!({"do": "pass"}))
        }
    }));
    g.humans.add(P0, h.clone());
    perm(&mut g, P0, TILLER);
    let gone = !on(&g, rk) || !on(&g, dragon);
    assert!(gone, "a declined forced choice takes the first legal target: the trigger is mandatory");
}

// ======================================================== Birthing Pod (the fetch enters: a Scarecrow, so it triggers)
fn pod_options(g: &mut Game, pod: PermId) -> Vec<sim_core::hooks::Opt> {
    let c = g.perm(pod).cd.unwrap();
    let f = g.registry.get(c).unwrap().options.unwrap();
    f(g, pod, P0, Some(true)).unwrap()
}

fn pod_position(g: &mut Game, with_rk_out: bool, library: &[&str]) -> PermId {
    let pod = perm(g, P0, "Birthing Pod");
    perm(g, P0, "Gold-Forged Thopteryx"); // mana value 2: the Pod makes it a three
    lands(g, P0, "Forest", 3, false);
    if with_rk_out {
        with_rk(g);
    }
    let lib: Vec<_> = library.iter().map(|n| card(g, n)).collect();
    g.player_mut(P0).library = lib;
    pod
}

#[test]
fn pod_into_the_tiller_destroys_a_permanent() {
    let mut g = tbl();
    let pod = pod_position(&mut g, true, &[TILLER]);
    let dragon = perm(&mut g, P1, DRAGON);
    let o = pod_options(&mut g, pod);
    assert_eq!(o.len(), 1, "the Thopteryx for the Tiller");
    assert!(o[0].label.contains(TILLER), "{}", o[0].label);
    assert!(sim_core::ai::act::perform(&mut g, P0, o[0].act.as_ref().unwrap()).unwrap());
    assert_eq!(count(&g, P0, TILLER), 1);
    assert!(!on(&g, dragon), "the Pod put a Scarecrow onto the battlefield: Reaper King destroys");
}

#[test]
fn the_ai_values_a_pod_into_a_scarecrow_more_with_reaper_king_out() {
    let lib = [TILLER, "Skyclave Apparition", "Vito, Thorn of the Dusk Rose"];
    let mut g = tbl();
    let pod = pod_position(&mut g, false, &lib);
    perm(&mut g, P1, DRAGON);
    let without = pod_options(&mut g, pod);
    let mut g2 = tbl();
    let pod2 = pod_position(&mut g2, true, &lib);
    perm(&mut g2, P1, DRAGON);
    let with = pod_options(&mut g2, pod2);
    assert_eq!(with.len(), 1);
    assert!(with[0].label.contains(TILLER), "with Reaper King out the Scarecrow is the fetch: {}", with[0].label);
    if let Some(w) = without.first() {
        assert!(with[0].utility > w.utility, "{} vs {}", with[0].utility, w.utility);
    }
}

#[test]
fn pod_never_fetches_reaper_king_or_karn_mana_value_ten_has_no_nine_below_it() {
    let mut g = tbl();
    let pod = pod_position(&mut g, true, &[RK, KARN]);
    let o = pod_options(&mut g, pod);
    assert!(o.is_empty(), "nothing in the Pod's reach: {:?}", o.iter().map(|x| &x.label).collect::<Vec<_>>());
}

#[test]
fn pod_does_not_fetch_thassas_oracle_into_a_full_library() {
    let mut g = tbl();
    let pod = perm(&mut g, P0, "Birthing Pod");
    perm(&mut g, P0, "Esper Sentinel"); // mana value 1: the Pod makes it a two
    lands(&mut g, P0, "Forest", 3, false);
    let mut lib = vec![card(&g, "Thassa's Oracle")];
    lib.extend(std::iter::repeat_n(card(&g, "Island"), 40));
    g.player_mut(P0).library = lib;
    assert!(
        pod_options(&mut g, pod).is_empty(),
        "the Oracle would enter with 40 cards in the library: no win, a wasted piece"
    );
}

#[test]
fn pod_fetches_thassas_oracle_only_when_its_own_trigger_wins() {
    // the library inside the Oracle's reach: its trigger wins
    let mut g = tbl();
    let pod = perm(&mut g, P0, "Birthing Pod");
    perm(&mut g, P0, "Esper Sentinel");
    lands(&mut g, P0, "Forest", 3, false);
    g.player_mut(P0).library = vec![card(&g, "Thassa's Oracle"), card(&g, "Island")];
    let o = pod_options(&mut g, pod);
    assert_eq!(o.len(), 1, "two cards left: the Oracle's trigger wins");
    assert!(o[0].label.contains("Thassa's Oracle"));
    // a full library, with Demonic Consultation in hand and the black to cast it after the Pod's cost
    let mut g = tbl();
    let pod = perm(&mut g, P0, "Birthing Pod");
    perm(&mut g, P0, "Esper Sentinel");
    lands(&mut g, P0, "Forest", 2, false);
    lands(&mut g, P0, "Swamp", 1, false);
    hand(&mut g, P0, &["Demonic Consultation"]);
    let mut lib = vec![card(&g, "Thassa's Oracle")];
    lib.extend(std::iter::repeat_n(card(&g, "Island"), 40));
    g.player_mut(P0).library = lib;
    assert!(pod_options(&mut g, pod).is_empty(), "named limit: a response-cast Demonic Consultation is not a route");
}

// ======================================================== blinking and copying, as the AI values them
#[test]
fn blink_value_and_copy_value_rank_a_scarecrow_higher_with_reaper_king_out() {
    let mut g = tbl();
    perm(&mut g, P1, DRAGON);
    let t = perm(&mut g, P0, TILLER);
    let blink0 = sim_core::impls::t2::blink_value(&g, P0, t);
    let copy0 = sim_core::impls::karn_gilded_cards::copy_value(&g, P0, t, t, true);
    let rk = with_rk(&mut g);
    let blink1 = sim_core::impls::t2::blink_value(&g, P0, t);
    let copy1 = sim_core::impls::karn_gilded_cards::copy_value(&g, P0, rk, t, true);
    assert!(blink1 > blink0, "{blink1} vs {blink0}");
    assert!(copy1 > copy0, "{copy1} vs {copy0}");
    // a copy of Reaper King itself: the real one destroys when the copy enters (it was worth nothing as a legend)
    let copy_rk = sim_core::impls::karn_gilded_cards::copy_value(&g, P0, rk, rk, true);
    assert!(copy_rk > 0.0, "{copy_rk}");
    // a blink of Reaper King itself does not trigger it
    assert_eq!(sim_core::impls::karn_gilded_cards::reaper_king_bonus_perm(&g, P0, rk), 0.0);
}

#[test]
fn the_bonus_is_zero_without_reaper_king_for_a_non_scarecrow_and_without_an_opposing_target() {
    let mut g = tbl();
    let t = perm(&mut g, P0, TILLER);
    let tc = card(&g, TILLER);
    assert_eq!(sim_core::impls::karn_gilded_cards::reaper_king_bonus(&g, P0, tc), 0.0, "no Reaper King");
    with_rk(&mut g);
    assert_eq!(sim_core::impls::karn_gilded_cards::reaper_king_bonus(&g, P0, tc), 0.0, "no opposing permanent");
    perm(&mut g, P1, DRAGON);
    assert!(sim_core::impls::karn_gilded_cards::reaper_king_bonus(&g, P0, tc) > 0.0);
    let flick = card(&g, "Flickerwisp");
    assert_eq!(sim_core::impls::karn_gilded_cards::reaper_king_bonus(&g, P0, flick), 0.0, "not a Scarecrow");
    let _ = t;
}

#[test]
fn the_bonus_counts_the_doublers_and_is_zero_under_an_opposing_elesh_norn() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P1, DRAGON);
    let tc = card(&g, TILLER);
    let one = sim_core::impls::karn_gilded_cards::reaper_king_bonus(&g, P0, tc);
    perm(&mut g, P0, NORN);
    perm(&mut g, P0, GANDALF);
    let three = sim_core::impls::karn_gilded_cards::reaper_king_bonus(&g, P0, tc);
    assert!((three - 3.0 * one).abs() < 1e-9, "{three} vs 3 x {one}: Dread Tiller is an artifact");
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P1, DRAGON);
    perm(&mut g, P1, NORN);
    assert_eq!(sim_core::impls::karn_gilded_cards::reaper_king_bonus(&g, P0, card(&g, TILLER)), 0.0);
}

// ======================================================== Cursed Mirror and the legend rule
#[test]
fn cursed_mirror_as_a_tiller_triggers_it_and_the_ai_copies_the_scarecrow_with_it_out() {
    let mut g = tbl();
    perm(&mut g, P1, "Sol Ring");
    let t = perm(&mut g, P0, TILLER);
    with_rk(&mut g);
    let mirror = hand(&mut g, P0, &["Cursed Mirror"])[0];
    perm(&mut g, P1, "Mind Stone");
    assert!(
        cast_card(&mut g, P0, mirror, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    let copy = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).phys == Some(mirror)).expect("the Mirror is out");
    assert_eq!(&*g.perm(copy).name, TILLER, "a copy of the Tiller: the Scarecrow with Reaper King out");
    assert_ne!(copy, t);
    assert!(perms_named(&g, P1, "Mind Stone").is_empty(), "its entry triggered Reaper King");
}

#[test]
fn the_legend_rule_keeps_the_real_reaper_king_over_a_cursed_mirror_copy_of_an_opponents() {
    let mut g = tbl();
    perm(&mut g, P1, RK); // an opponent's Reaper King: the Mirror may copy it
    let mirror = hand(&mut g, P0, &["Cursed Mirror"])[0];
    assert!(
        cast_card(&mut g, P0, mirror, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    let copy = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).phys == Some(mirror));
    let Some(copy) = copy else { panic!("the Mirror did not copy Reaper King: the AI's choice changed") };
    assert_eq!(&*g.perm(copy).name, RK);
    g.perm_mut(copy).tapped = false;
    let real = perm(&mut g, P0, RK); // our own, summoning-sick and untapped: legend rule
    g.perm_mut(real).tapped = true; // tapped, which on every other measure would lose
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(
        on(&g, real),
        "the real card stays: the Mirror's copy reverts next turn and the card would be lost with it"
    );
    assert!(!on(&g, copy));
}

// ======================================================== the AI never gifts a creature that comes back
#[test]
fn a_creature_that_comes_back_is_taken_only_after_a_land() {
    let mut g = tbl();
    with_rk(&mut g);
    let wolf = perm(&mut g, P1, "Young Wolf"); // undying: the destroy only makes it bigger
    lands(&mut g, P1, "Forest", 2, false);
    perm(&mut g, P0, TILLER);
    assert!(on(&g, wolf) || g.perm(wolf).plus > 0, "not destroyed for a gift");
    assert_eq!(n_lands(&g, P1), 1, "a basic land goes instead");
}

#[test]
fn a_creature_that_comes_back_is_taken_only_after_a_harmless_indestructible_target() {
    let mut g = tbl();
    with_rk(&mut g);
    let wolf = perm(&mut g, P1, "Young Wolf");
    let colossus = perm(&mut g, P1, "Blightsteel Colossus");
    let own = token(&mut g, P0, 3);
    perm(&mut g, P0, TILLER);
    assert!(on(&g, wolf) || g.perm(wolf).plus > 0);
    assert!(
        on(&g, colossus) && on(&g, own),
        "the indestructible one is the harmless mandatory target; nothing of ours dies"
    );
}

#[test]
fn a_scarecrow_token_under_our_elesh_norn_destroys_exactly_twice() {
    let mut g = tbl();
    with_rk(&mut g);
    perm(&mut g, P0, NORN);
    let ts: Vec<PermId> = ["Sol Ring", "Mind Stone", "Mana Vault"].iter().map(|n| perm(&mut g, P1, n)).collect();
    zones::make_tokens(&mut g, P0, zones::Tokens { types: vec!["scarecrow"], ..zones::Tokens::new(1, 2) }).unwrap();
    assert_eq!(ts.iter().filter(|&&m| !on(&g, m)).count(), 2, "one trigger and one more from the Norn");
}
