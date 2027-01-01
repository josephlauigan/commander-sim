//! The Mikaeus deck's non-combat cards, AI and rules side (impls/mikaeus_cards.rs, engine/mana.rs): Volrath's Stronghold,
//! Dread Presence and Priest of Yawgmoth. Every expectation follows the card's Oracle text, not what the engine printed.
//! The person's side (the activation, the mode and target questions, tapping the Priest) is in
//! `practice_mikaeus_cards.rs`.
//!
//! - Volrath's Stronghold (legendary land): "{T}: Add {C}. {1}{B}, {T}: Put target creature card from your graveyard on
//!   top of your library."
//! - Dread Presence {3}{B} 3/3: "Whenever a Swamp you control enters, choose one: You draw a card and you lose 1 life;
//!   or this creature deals 2 damage to any target and you gain 2 life."
//! - Priest of Yawgmoth {1}{B} 1/2: "{T}, Sacrifice an artifact: Add an amount of {B} equal to the sacrificed
//!   artifact's mana value."

mod play_common;
use play_common::*;
use sim_core::engine::mana::{self, Source};
use sim_core::engine::{stack, turn};
use sim_core::hooks::Opt;
use sim_core::state::Step;
use sim_core::testkit::parts;

const STRONGHOLD: &str = "Volrath's Stronghold";
const DREAD: &str = "Dread Presence";
const PRIEST: &str = "Priest of Yawgmoth";

fn tbl() -> Game {
    let mut g = table(&["mikaeus_retired", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

/// p plays a land from the library (the land-enters sweep runs, so Dread Presence sees it), then the stack settles
fn play_land(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let c = take(g, p, name);
    turn::play_land_card(g, p, c, "plays").unwrap();
    stack::settle_stack(g).unwrap();
    *g.player(p).lands.last().unwrap()
}

fn land_opts(g: &mut Game, l: PermId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(g.perm(l).card()).unwrap().land_options.expect("a land_options hook");
    f(g, l, P0, post).unwrap()
}

fn run(g: &mut Game, o: &Opt) -> bool {
    sim_core::ai::act::perform(g, P0, o.act.as_ref().unwrap()).unwrap()
}

fn to_gy(g: &mut Game, p: PlayerId, name: &str) -> sim_core::ids::CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

fn untapped(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&l| !g.perm(l).tapped).count()
}

// ================================================================== Volrath's Stronghold
#[test]
fn the_ai_puts_its_best_creature_card_on_top_at_the_end_of_turn() {
    let mut g = tbl();
    let l = lands(&mut g, P0, STRONGHOLD, 1, false)[0];
    lands(&mut g, P0, "Swamp", 3, false);
    to_gy(&mut g, P0, "Llanowar Elves"); // mana value 1: not worth a guaranteed draw
    to_gy(&mut g, P0, "Grave Titan"); // mana value 6: more than the 3 lands it will have next turn
    let best = to_gy(&mut g, P0, "Sheoldred, the Apocalypse"); // mana value 4
    assert!(land_opts(&mut g, l, Some(false)).is_empty(), "only in the end-of-turn window");
    let o = land_opts(&mut g, l, None);
    assert_eq!(o.len(), 1, "one use");
    assert!(run(&mut g, &o[0]));
    assert_eq!(g.player(P0).library.last(), Some(&best), "the creature card goes on top: it is the next draw");
    assert!(!g.player(P0).gy.contains(&best), "and leaves the graveyard");
    assert_eq!(untapped(&g, P0), 1, "{{1}}{{B}} paid from two of the three Swamps, the Stronghold tapped");
    assert!(g.perm(l).tapped);
    assert!(land_opts(&mut g, l, None).is_empty(), "tapped: no second use");
}

#[test]
fn the_ai_needs_a_creature_card_worth_it_and_mana_from_other_lands() {
    // no creature card in the graveyard (a noncreature card is no target)
    let mut g = tbl();
    let l = lands(&mut g, P0, STRONGHOLD, 1, false)[0];
    lands(&mut g, P0, "Swamp", 2, false);
    to_gy(&mut g, P0, "Dark Ritual");
    assert!(land_opts(&mut g, l, None).is_empty(), "Dark Ritual is no creature card");
    // the Stronghold can't pay for its own ability: {1}{B} needs two other untapped sources
    let mut g = tbl();
    let l = lands(&mut g, P0, STRONGHOLD, 1, false)[0];
    lands(&mut g, P0, "Swamp", 1, false);
    let mountains = lands(&mut g, P0, "Mountain", 2, true);
    to_gy(&mut g, P0, "Sheoldred, the Apocalypse");
    assert!(land_opts(&mut g, l, None).is_empty(), "the Stronghold's own {{C}} can't pay its {{1}}{{B}}");
    // a Swamp for {B} and a Mountain for {1} is enough
    g.perm_mut(mountains[0]).tapped = false;
    assert_eq!(land_opts(&mut g, l, None).len(), 1);
}

#[test]
fn the_ai_leaves_a_creature_card_it_could_not_cast_or_that_costs_too_little() {
    let mut g = tbl();
    let l = lands(&mut g, P0, STRONGHOLD, 1, false)[0];
    lands(&mut g, P0, "Swamp", 2, false);
    to_gy(&mut g, P0, "Llanowar Elves"); // mana value 1
    to_gy(&mut g, P0, "Grave Titan"); // mana value 6: three lands and a drop make four
    assert!(land_opts(&mut g, l, None).is_empty());
}

#[test]
fn blood_moon_takes_the_ability_and_the_ai_does_not_use_it() {
    let mut g = tbl();
    let l = lands(&mut g, P0, STRONGHOLD, 1, false)[0];
    lands(&mut g, P0, "Swamp", 2, false);
    to_gy(&mut g, P0, "Sheoldred, the Apocalypse");
    perm(&mut g, P1, "Blood Moon");
    assert!(land_opts(&mut g, l, None).is_empty(), "Blood Moon: a plain Mountain, no abilities");
}

#[test]
fn the_stronghold_does_nothing_when_its_target_has_left_the_graveyard() {
    let mut g = tbl();
    let c = to_gy(&mut g, P0, "Sheoldred, the Apocalypse");
    let top = g.player(P0).library.last().copied();
    g.player_mut(P0).gy.retain(|&x| x != c); // exiled in response
    assert!(!sim_core::impls::mikaeus_cards::stronghold_put(&mut g, P0, c));
    assert_eq!(g.player(P0).library.last().copied(), top, "nothing went on top");
}

// ================================================================== Dread Presence
#[test]
fn a_swamp_entering_draws_and_costs_a_life_when_the_ai_has_no_use_for_damage() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let (hand, life, opp) = (g.player(P0).hand.len(), g.player(P0).life, g.player(P1).life);
    play_land(&mut g, P0, "Swamp");
    assert_eq!(g.player(P0).hand.len(), hand + 1, "drew a card");
    assert_eq!(g.player(P0).life, life - 1, "lost 1 life");
    assert_eq!(g.player(P1).life, opp, "no damage");
}

#[test]
fn at_low_life_the_ai_chooses_the_damage_and_the_two_life() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    g.player_mut(P0).life = 5;
    let hand = g.player(P0).hand.len();
    let opp = g.player(P1).life;
    play_land(&mut g, P0, "Swamp");
    assert_eq!(g.player(P0).hand.len(), hand, "no card");
    assert_eq!(g.player(P0).life, 7, "gained 2");
    assert_eq!(g.player(P1).life, opp - 2, "2 damage to the opponent");
}

#[test]
fn only_a_swamp_you_control_triggers_it() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let hand = g.player(P0).hand.len();
    play_land(&mut g, P0, "Mountain");
    assert_eq!(g.player(P0).hand.len(), hand, "a Mountain is no Swamp");
    play_land(&mut g, P1, "Swamp");
    assert_eq!(g.player(P0).hand.len(), hand, "an opponent's Swamp is not yours");
    assert_eq!(g.player(P0).life, 40);
    // a dual land with the Swamp type is a Swamp
    play_land(&mut g, P0, "Watery Grave");
    assert_eq!(g.player(P0).hand.len(), hand + 1, "Watery Grave is a Swamp");
}

#[test]
fn every_land_is_a_swamp_under_urborg_and_none_under_blood_moon() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, false);
    let hand = g.player(P0).hand.len();
    play_land(&mut g, P0, "Mountain");
    assert_eq!(g.player(P0).hand.len(), hand + 1, "Urborg makes the Mountain a Swamp");
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    perm(&mut g, P1, "Blood Moon");
    let hand = g.player(P0).hand.len();
    play_land(&mut g, P0, "Watery Grave");
    assert_eq!(g.player(P0).hand.len(), hand, "under Blood Moon a nonbasic Swamp is a Mountain");
    play_land(&mut g, P0, "Swamp");
    assert_eq!(g.player(P0).hand.len(), hand + 1, "a basic Swamp is still a Swamp");
}

#[test]
fn a_swamp_that_was_there_before_dread_presence_is_not_counted() {
    let mut g = tbl();
    play_land(&mut g, P0, "Swamp");
    perm(&mut g, P0, DREAD);
    let hand = g.player(P0).hand.len();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), hand, "entering is not retroactive");
    play_land(&mut g, P0, "Swamp");
    assert_eq!(g.player(P0).hand.len(), hand + 1, "the second one is");
}

#[test]
fn two_swamps_are_two_triggers_and_a_second_dread_presence_doubles_each() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let hand = g.player(P0).hand.len();
    play_land(&mut g, P0, "Swamp");
    play_land(&mut g, P0, "Swamp");
    assert_eq!(g.player(P0).hand.len(), hand + 2, "one trigger each");
    // a second Dread Presence on the battlefield: each of the two triggers for the next Swamp, exactly once
    let c = take(&mut g, P0, DREAD);
    sim_core::engine::zones::enter(&mut g, P0, c, sim_core::engine::zones::Enter { sick: false, ..Default::default() })
        .unwrap();
    let (before, life) = (g.player(P0).hand.len(), g.player(P0).life);
    play_land(&mut g, P0, "Swamp");
    assert_eq!(g.player(P0).hand.len(), before + 2, "two Dread Presences, two draws");
    assert_eq!(g.player(P0).life, life - 2, "and two life lost");
}

// ================================================================== Priest of Yawgmoth
fn priest_units(g: &Game, p: PlayerId) -> Vec<(PermId, PermId, u32)> {
    use sim_core::impls::mikaeus_cards::Sac;
    mana::mana_units(g, p, false)
        .into_iter()
        .filter_map(|u| match u.src {
            Source::Priest(m, Sac::Perm(a)) => Some((m, a, u.amt)),
            _ => None,
        })
        .collect()
}

#[test]
fn it_is_not_a_free_black_mana_dork_any_more() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    assert_eq!(mana::total_mana(&g, P0, false), 0, "no artifact to sacrifice: no mana");
    assert!(!g.db.get(card(&g, PRIEST)).tag(sim_core::tag::Tag::Dork), "the dork tag is gone");
}

#[test]
fn the_ai_sacrifices_the_cheapest_artifact_it_can_spare_for_black_mana_equal_to_its_mana_value() {
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRIEST);
    let cheap = perm(&mut g, P0, "Lightning Greaves"); // mana value 2
    let _dear = perm(&mut g, P0, "Sword of Feast and Famine"); // mana value 3
    let u = priest_units(&g, P0);
    assert_eq!(u, vec![(pr, cheap, 2)], "one unit, for the cheapest spare artifact");
    // paying {B} with it: the Priest is tapped, the artifact sacrificed, the second {B} floats
    assert!(parts::pay(&mut g, P0, 0, "B", false).unwrap());
    assert!(g.perm(pr).tapped, "{{T}}");
    assert!(!g.perm(cheap).on_bf, "sacrificed");
    assert!(g.player(P0).gy.contains(&card(&g, "Lightning Greaves")), "into the graveyard");
    assert_eq!(mana::total_mana(&g, P0, false), 1, "the other {{B}} of the two is floating");
    assert!(priest_units(&g, P0).is_empty(), "tapped: no second use this turn");
}

#[test]
fn the_ai_keeps_mana_rocks_outlets_and_engine_pieces_and_cheap_artifacts() {
    for keep in ["Sol Ring", "Mana Vault", "Phyrexian Altar", "Ashnod's Altar", "Skullclamp", "Jet Medallion"] {
        let mut g = tbl();
        perm(&mut g, P0, PRIEST);
        perm(&mut g, P0, keep);
        assert!(priest_units(&g, P0).is_empty(), "the AI keeps {keep}");
    }
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Wayfarer's Bauble"); // mana value 1: below the AI's floor
    assert!(priest_units(&g, P0).is_empty(), "a mana value 1 artifact is not worth it to the AI");
}

#[test]
fn a_summoning_sick_priest_cannot_tap_and_the_ai_uses_it_last() {
    let mut g = tbl();
    let c = take(&mut g, P0, PRIEST);
    sim_core::engine::zones::enter(&mut g, P0, c, sim_core::engine::zones::Enter { sick: true, ..Default::default() })
        .unwrap();
    perm(&mut g, P0, "Lightning Greaves");
    assert!(priest_units(&g, P0).is_empty(), "{{T}} needs the Priest to have been under control since the turn began");
    // not sick, and a Swamp to pay with: the planner leaves the Priest (and the artifact) alone
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRIEST);
    let art = perm(&mut g, P0, "Lightning Greaves");
    let sw = lands(&mut g, P0, "Swamp", 1, false)[0];
    assert!(parts::pay(&mut g, P0, 0, "B", false).unwrap());
    assert!(g.perm(sw).tapped, "the Swamp paid");
    assert!(!g.perm(pr).tapped && g.perm(art).on_bf, "the sacrifice is the last resort");
}

#[test]
fn the_sacrifice_is_a_sacrifice_and_a_gone_artifact_does_not_stop_the_payment() {
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRIEST);
    let art = perm(&mut g, P0, "Lightning Greaves");
    let other = perm(&mut g, P0, "Sword of Feast and Famine");
    let u: Vec<_> = mana::mana_units(&g, P0, false);
    assert_eq!(u.len(), 1, "one unit: the cheapest spare artifact");
    // a trigger during the payment took the artifact first: the mana is made all the same, nothing more is sacrificed
    sim_core::engine::zones::die(&mut g, art, "destroy").unwrap();
    g.mana_spent = 0;
    mana::spend_unit(&mut g, P0, u[0], 2, "B").unwrap();
    assert!(g.perm(pr).tapped);
    assert!(!g.perm(art).on_bf);
    assert_eq!(g.mana_spent, 2, "the two {{B}} were made and spent");
    assert!(g.perm(other).on_bf, "no other artifact was sacrificed in its place");
}

#[test]
fn cursed_totem_stops_the_priest_like_any_creature_ability() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Lightning Greaves");
    perm(&mut g, P1, "Cursed Totem");
    assert!(priest_units(&g, P0).is_empty(), "Cursed Totem: activated abilities of creatures can't be activated");
}

#[test]
fn dread_presence_ignores_other_permanents_entering_and_a_token_swamp_triggers_once() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let (hand, life) = (g.player(P0).hand.len(), g.player(P0).life);
    perm(&mut g, P0, "Llanowar Elves"); // a permanent that is no land entering
    sim_core::engine::stack::settle_stack(&mut g).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (hand, life), "no trigger for a creature entering");
    // a token copy of a Swamp fires the enters event itself as well as the land-enters event
    let c = card(&g, "Swamp");
    sim_core::engine::turn::enter_token_land_copy(&mut g, P0, c, Default::default()).unwrap().unwrap();
    sim_core::engine::stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), hand + 1, "one trigger for one Swamp");
    assert_eq!(g.player(P0).life, life - 1);
}

#[test]
fn a_summoning_sick_creature_stronghold_cannot_be_started_by_a_stale_plan() {
    use sim_core::cards::Types;
    use sim_core::state::CopyExc;
    let mut g = tbl();
    let c = card(&g, STRONGHOLD);
    let l = sim_core::engine::turn::enter_token_land_copy(
        &mut g,
        P0,
        c,
        CopyExc { add_types: Types::CREATURE, pt: Some((3, 3)), ..Default::default() },
    )
    .unwrap()
    .unwrap();
    lands(&mut g, P0, "Swamp", 2, false);
    let t = to_gy(&mut g, P0, "Sheoldred, the Apocalypse");
    assert!(sim_core::engine::combat::tap_sick(&g, l));
    // the planner's closure was made when it was fine; the land is sick now
    let go = |g: &mut Game| {
        let arg = l.0 as i64 | (t.0 as i64) << 32;
        sim_core::impls::mikaeus_cards::stronghold_go(g, P0, arg).unwrap()
    };
    assert!(!go(&mut g));
    assert!(!g.perm(l).tapped);
}
