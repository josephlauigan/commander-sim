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
use sim_core::flow::Res;
use sim_core::hooks::Src;
use sim_core::ids::CardId;
use sim_core::state::Step;
use std::cell::RefCell;
use std::sync::Arc;

const PROBE: &str = "Sol Ring";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn probe_discard(g: &mut Game, _s: Src, q: PlayerId, c: CardId) -> Res {
    log(format!("discard {} p{}", g.db.get(c).name, q.0));
    Ok(())
}

fn probe_togy(g: &mut Game, _s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    let names: Vec<String> = cards.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    log(format!("togy {} p{} library={}", names.join(","), q.0, g.player(q).library.len()));
    Ok(())
}

/// a table whose Sol Ring carries probe hooks (live while a Sol Ring is on the battlefield) and with every hand empty
fn table_probe(keys: &[&str], seed: u64) -> Game {
    LOG.with(|l| l.borrow_mut().clear());
    let mut g = table_with(keys, seed, 40);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let c = r.card(&g.db, PROBE).unwrap();
    c.discard = Some(probe_discard);
    c.cards_to_gy = Some(probe_togy);
    g.registry = Arc::new(r);
    for p in 0..keys.len() {
        g.player_mut(PlayerId(p as u8)).hand.clear();
    }
    g.active = Some(P0);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    g
}

/// a person at seat p: `f(prompt, choices)` picks a choice, None declines; priority is always passed
fn person(
    g: &mut Game,
    p: PlayerId,
    f: impl Fn(&str, &[String]) -> Option<usize> + Send + 'static,
) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match f(&r.prompt, &r.choices) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    h.set_autopass("all");
    g.humans.add(p, h.clone());
    h
}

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

// ================================================================== F5: a surveilled card is heard in the graveyard
/// P0's library top two cards (the top last): `top` is the card on top, `second` under it
fn set_top(g: &mut Game, p: PlayerId, top: &str, second: &str) -> (CardId, CardId) {
    let (t, s) = (card(g, top), card(g, second));
    let lib = &mut g.player_mut(p).library;
    lib.push(s);
    lib.push(t);
    (t, s)
}

/// a person at P0 binning only the creature card ("Vampire Nighthawk"), keeping the rest
fn bins_the_nighthawk(g: &mut Game) -> Arc<ScriptHuman> {
    person(g, P0, |r, _| if r.starts_with("Surveil") && r.contains("Vampire Nighthawk") { Some(1) } else { Some(0) })
}

#[test]
fn syr_konrad_pings_for_a_creature_card_surveilled_into_a_graveyard() {
    let mut g = table_with(&["gix", "marchesa"], 7, 40);
    g.player_mut(P0).hand.clear();
    perm(&mut g, P1, "Syr Konrad, the Grim");
    let (nh, _) = set_top(&mut g, P0, "Vampire Nighthawk", "Swamp");
    let _h = bins_the_nighthawk(&mut g);
    sim_core::human::choices::scry(&mut g, P0, 2, true).unwrap();
    assert!(g.player(P0).gy.contains(&nh), "{:?}", g.log);
    assert_eq!(g.player(P0).life, 39, "Konrad deals 1 for the creature card surveilled: {:?}", g.log);
}

#[test]
fn person_surveil_records_a_binned_creature_for_twilight_diviner() {
    let mut g = table_with(&["gix", "marchesa"], 7, 40);
    g.player_mut(P0).hand.clear();
    let (nh, sw) = set_top(&mut g, P0, "Vampire Nighthawk", "Swamp");
    let _h = bins_the_nighthawk(&mut g);
    sim_core::human::choices::scry(&mut g, P0, 2, true).unwrap();
    assert!(g.t12_gy.contains(&nh), "the binned creature is in Twilight Diviner's record");
    assert!(!g.t12_gy.contains(&sw), "a land is not recorded");
}

#[test]
fn surveil_keeping_every_card_fires_nothing() {
    let mut g = table_probe(&["gix", "marchesa"], 7);
    perm(&mut g, P1, PROBE);
    set_top(&mut g, P0, "Vampire Nighthawk", "Swamp");
    let _h = person(&mut g, P0, |_, _| Some(0));
    let gy = g.player(P0).gy.len();
    sim_core::human::choices::scry(&mut g, P0, 2, true).unwrap();
    assert_eq!(g.player(P0).gy.len(), gy, "nothing binned");
    assert!(logged().is_empty(), "no empty CardsToGy event: {:?}", logged());
}

/// the AI at P0 has plenty of lands, so it wants no land on top but keeps a good card: a surveil of three (a Grave Titan
/// on top, two Swamps under it) keeps the Titan and bins both Swamps
fn ai_surveil_table() -> (Game, CardId) {
    let mut g = table_probe(&["gix", "marchesa"], 7);
    perm(&mut g, P1, PROBE);
    lands(&mut g, P0, "Swamp", 8, false);
    let (titan, sw) = (card(&g, "Grave Titan"), card(&g, "Swamp"));
    g.player_mut(P0).library.extend([sw, sw, titan]);
    let (low, high) = (sim_core::ai::topdeck::desire(&g, P0, sw), sim_core::ai::topdeck::desire(&g, P0, titan));
    assert!(low < sim_core::ai::topdeck::KEEP, "the AI does not keep a land with eight lands out");
    assert!(high >= sim_core::ai::topdeck::KEEP, "the AI keeps a Grave Titan: {high}");
    (g, sw)
}

#[test]
fn ai_surveil_is_heard_once_for_the_binned_cards_with_the_library_whole() {
    let (mut g, sw) = ai_surveil_table();
    let (lib, gy) = (g.player(P0).library.len(), g.player(P0).gy.len());
    let titan = card(&g, "Grave Titan");
    sim_core::cardcode::scry(&mut g, P0, 3, true).unwrap();
    let togy: Vec<String> = logged().into_iter().filter(|s| s.starts_with("togy")).collect();
    assert_eq!(g.player(P0).gy.len(), gy + 2, "both Swamps binned");
    assert!(g.player(P0).gy.ends_with(&[sw, sw]));
    assert_eq!(g.player(P0).library.last(), Some(&titan), "the Titan stays on top");
    assert_eq!(togy, [format!("togy Swamp,Swamp p0 library={}", lib - 2)], "one event, the library whole");
}

#[test]
fn ai_scry_to_the_bottom_is_not_heard_in_the_graveyard() {
    let (mut g, sw) = ai_surveil_table();
    let (lib, gy) = (g.player(P0).library.len(), g.player(P0).gy.len());
    sim_core::cardcode::scry(&mut g, P0, 3, false).unwrap();
    assert_eq!(g.player(P0).gy.len(), gy, "a scry bins nothing");
    assert_eq!(g.player(P0).library.len(), lib);
    assert_eq!(&g.player(P0).library[..2], &[sw, sw], "the two Swamps are on the bottom");
    assert!(logged().is_empty(), "{:?}", logged());
}
