//! PR3, "engine correctness": the dies look-back (a dying permanent's own "this creature or another dies" trigger),
//! surveil heard in the graveyard, the one LandFace rule, the tapped state passed into the land play and the shared
//! pay-3-life question, Gamble and Mardu Charm discarding through the discard path, Tinybones' end step and the crew
//! taps of Captain America, Living Legend.
//!
//! A `CardId` is a card DEFINITION: two Swamps are the same id.

mod play_common;
use play_common::*;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::zones;
use sim_core::state::Step;

fn gix_table() -> Game {
    let mut g = table_with(&["gix", "sheoldred"], 7, 40);
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
    }
    g.active = Some(P0);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    g
}

fn creatures_of(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.is_creature(m)).count()
}

// ================================================================== F1: the dies look-back
/// every card whose compiled "dies" trigger is not its own ("self") and not "another" only: its own death now fires it
fn dies_census(g: &Game) -> (Vec<String>, Vec<String>) {
    use sim_core::dsl::model::Ability;
    let (mut creatures, mut noncreatures) = (vec![], vec![]);
    for d in g.db.iter() {
        let hit = d.abilities.iter().any(|a| {
            matches!(a, Ability::Triggered { event, source, other, .. }
                if event == "dies"
                    && matches!(source.as_deref(), Some("you_creature" | "any_creature"))
                    && *other != Some(true))
        });
        if hit {
            if d.creature { creatures.push(d.name.to_string()) } else { noncreatures.push(d.name.to_string()) }
        }
    }
    creatures.sort();
    noncreatures.sort();
    (creatures, noncreatures)
}

#[test]
fn dies_lookback_census_creatures_whose_own_death_triggers_pins_five_cards() {
    let g = gix_table();
    let (creatures, noncreatures) = dies_census(&g);
    // a new card's own death now fires its non-self dies trigger: check its Oracle says "this creature or another", then
    // add it here and to the PR3 drift list
    assert_eq!(
        creatures,
        ["Butcher of Malakir", "Cordial Vampire", "Falkenrath Noble", "Rundvelt Hordemaster", "Vengeful Bloodwitch"],
        "a new card's own death now fires its non-self dies trigger: check its Oracle says 'this creature or another', \
         then add it here and to the PR3 drift list"
    );
    // these die as creatures only when animated
    assert_eq!(
        noncreatures,
        [
            "Bastion of Remembrance",
            "Cauldron of Essence",
            "Dictate of Erebos",
            "Elderfang Venom",
            "Grave Pact",
            "Moldervine Reclamation",
            "The Meathook Massacre"
        ],
        "a new noncreature with a non-self dies trigger: check it, then add it here and to the PR3 drift list"
    );
}

#[test]
fn cordial_vampire_its_own_death_puts_a_counter_on_each_other_vampire() {
    let mut g = gix_table();
    let cv = perm(&mut g, P0, "Cordial Vampire");
    let nh = perm(&mut g, P0, "Vampire Nighthawk");
    zones::die(&mut g, cv, "destroy").unwrap();
    assert_eq!(g.perm(nh).plus, 1, "{:?}", g.log);
}

#[test]
fn vengeful_bloodwitch_its_own_death_drains_one() {
    let mut g = gix_table();
    let vb = perm(&mut g, P0, "Vengeful Bloodwitch");
    zones::die(&mut g, vb, "destroy").unwrap();
    assert_eq!((g.player(P0).life, g.player(P1).life), (41, 39), "{:?}", g.log);
}

#[test]
fn rundvelt_hordemaster_its_own_death_fires_its_goblin_dies_trigger() {
    // the compiled trigger is "another Goblin you control dies: draw a card" (the data's own approximation of the
    // exile-the-top-card Oracle text, not PR3's concern): its own death now fires it, so the library shrinks by one
    // and the hand grows by one
    let mut g = gix_table();
    let rh = perm(&mut g, P0, "Rundvelt Hordemaster");
    let (lib, hand) = (g.player(P0).library.len(), g.player(P0).hand.len());
    zones::die(&mut g, rh, "destroy").unwrap();
    assert_eq!(g.player(P0).library.len(), lib - 1, "{:?}", g.log);
    assert_eq!(g.player(P0).hand.len(), hand + 1, "{:?}", g.log);
}

#[test]
fn butcher_of_malakir_its_own_death_makes_each_opponent_sacrifice() {
    let mut g = gix_table();
    let b = perm(&mut g, P0, "Butcher of Malakir");
    token(&mut g, P1, 1);
    assert_eq!(creatures_of(&g, P1), 1);
    zones::die(&mut g, b, "destroy").unwrap();
    assert_eq!(creatures_of(&g, P1), 0, "{:?}", g.log);
}

#[test]
fn butcher_of_malakir_its_own_death_with_teysa_karlov_triggers_twice() {
    let mut g = gix_table();
    let b = perm(&mut g, P0, "Butcher of Malakir");
    perm(&mut g, P0, "Teysa Karlov");
    token(&mut g, P1, 1);
    token(&mut g, P1, 1);
    zones::die(&mut g, b, "destroy").unwrap();
    assert_eq!(creatures_of(&g, P1), 0, "Teysa: the trigger happens twice, so both are sacrificed: {:?}", g.log);
}

#[test]
fn pitiless_plunderer_its_own_death_makes_no_treasure() {
    // "another creature you control dies" (`other: true`): the look-back must not match its own death
    let mut g = gix_table();
    let pp = perm(&mut g, P0, "Pitiless Plunderer");
    zones::die(&mut g, pp, "destroy").unwrap();
    assert_eq!(g.player(P0).treasures, 0, "{:?}", g.log);
}

#[test]
fn sangromancer_its_own_death_gains_nothing() {
    // "a creature an opponent controls dies": never its controller's own creature
    let mut g = gix_table();
    let s = perm(&mut g, P0, "Sangromancer");
    zones::die(&mut g, s, "destroy").unwrap();
    assert_eq!(g.player(P0).life, 40, "{:?}", g.log);
}

#[test]
fn a_stolen_falkenrath_noble_drains_for_its_last_controller() {
    let mut g = gix_table();
    let f = perm(&mut g, P0, "Falkenrath Noble");
    assert!(gain_control(&mut g, P1, f, Duration::Permanent));
    zones::die(&mut g, f, "destroy").unwrap();
    assert_eq!((g.player(P0).life, g.player(P1).life), (39, 41), "{:?}", g.log);
}
