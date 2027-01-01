//! PR3, "engine correctness": the dies look-back (a dying permanent's own "this creature or another dies" trigger),
//! surveil heard in the graveyard, the one LandFace rule, the tapped state passed into the land play and the shared
//! pay-3-life question, Gamble and Mardu Charm discarding through the discard path, Tinybones' end step and the crew
//! taps of Captain America, Living Legend.
//!
//! A `CardId` is a card DEFINITION: two Swamps are the same id.

mod play_common;
use play_common::*;
use sim_core::cards::{Colors, Types};
use sim_core::engine::chars;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::turn;
use sim_core::engine::zones;
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src};
use sim_core::ids::CardId;
use sim_core::state::{DataKey, Step};
use std::cell::RefCell;
use std::sync::Arc;

const PROBE: &str = "Sol Ring";
/// a second probe card (no rules of its own either), so that a trigger sits on each side of another
const PROBE2: &str = "Arcane Signet";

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

fn probe_batch(g: &mut Game, _s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    let names: Vec<String> = cards.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    log(format!("batch {} p{}", names.join(","), q.0));
    Ok(())
}

/// the probe's land-play event: whether the newest land of the player's was tapped when the event ran
fn probe_land_play(g: &mut Game, _s: Src, p: PlayerId, c: CardId) -> Res {
    let tapped = g.player(p).lands.last().is_some_and(|&l| g.perm(l).tapped);
    log(format!("land_play {} tapped={tapped}", g.db.get(c).name));
    Ok(())
}

/// the probe's end-step trigger, with a window of its own: it logs how many lands its controller had when it resolved
fn probe_end(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    if sim_core::engine::stack::trigger_window(g, o, Some(src), "probe end step", None)? {
        log(format!("probe end step: lands={}", g.player(o).lands.len()));
    }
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
    c.discard_batch = Some(probe_batch);
    c.end_step = Some(probe_end);
    c.land_play = Some(probe_land_play);
    let c = r.card(&g.db, PROBE2).unwrap();
    c.end_step = Some(probe_end);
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

fn questions(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().filter(|r| r.kind != "priority").map(|r| r.prompt.clone()).collect()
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
    let mut g = table_with(&["gix", "emet_selch_retired"], 7, 40);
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
    let mut g = table_with(&["gix", "emet_selch_retired"], 7, 40);
    g.player_mut(P0).hand.clear();
    let (nh, sw) = set_top(&mut g, P0, "Vampire Nighthawk", "Swamp");
    let _h = bins_the_nighthawk(&mut g);
    sim_core::human::choices::scry(&mut g, P0, 2, true).unwrap();
    assert!(g.t12_gy.contains(&nh), "the binned creature is in Twilight Diviner's record");
    assert!(!g.t12_gy.contains(&sw), "a land is not recorded");
}

#[test]
fn surveil_keeping_every_card_fires_nothing() {
    let mut g = table_probe(&["gix", "emet_selch_retired"], 7);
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
    let mut g = table_probe(&["gix", "emet_selch_retired"], 7);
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
fn kefka_surveil_is_heard_in_the_graveyard_and_exiled_under_rest_in_peace() {
    // the second surveil routine (Corroding Dragonstorm, Grave Researcher): the same event as the other two surveils
    let (mut g, sw) = ai_surveil_table();
    let (lib, gy) = (g.player(P0).library.len(), g.player(P0).gy.len());
    sim_core::impls::kefka::surveil(&mut g, P0, 3).unwrap();
    let togy: Vec<String> = logged().into_iter().filter(|s| s.starts_with("togy")).collect();
    assert_eq!(g.player(P0).gy.len(), gy + 2, "both Swamps binned");
    assert_eq!(togy, [format!("togy Swamp,Swamp p0 library={}", lib - 2)], "one event, the library whole");
    // Rest in Peace: the cards are exiled, they never reach the graveyard, so nothing is heard (CR 614.6)
    let (mut g, _) = ai_surveil_table();
    LOG.with(|l| l.borrow_mut().clear());
    perm(&mut g, P1, "Rest in Peace");
    let (gy, ex) = (g.player(P0).gy.len(), g.player(P0).exile.cards().len());
    sim_core::impls::kefka::surveil(&mut g, P0, 3).unwrap();
    assert_eq!(g.player(P0).gy.len(), gy, "nothing reaches the graveyard under Rest in Peace");
    assert_eq!(g.player(P0).exile.cards().len(), ex + 2, "both Swamps are exiled");
    assert!(g.player(P0).exile.cards().contains(&sw));
    assert!(logged().iter().all(|s| !s.starts_with("togy")), "nothing heard: {:?}", logged());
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

// ================================================================== MDFC: one LandFace rule in `cardcode::land_etb`
/// the land faces by card name: every card the registry gives `land_cols` whose printed data is not a land
const LAND_FACES: [&str; 14] = [
    "Aclazotz, Deepest Betrayal // Temple of the Dead",
    "Agadeem's Awakening // Agadeem, the Undercrypt",
    "Fell the Profane // Fell Mire",
    "Hydroelectric Specimen // Hydroelectric Laboratory",
    "Malakir Rebirth // Malakir Mire",
    "Pinnacle Monk // Mystic Peak", // the Vivi Ornitier list, 2026-12-23
    "Ojer Taq, Deepest Foundation // Temple of Civilization",
    "Razorgrass Ambush // Razorgrass Field",
    "Sea Gate Restoration // Sea Gate, Reborn",
    "Shatterskull Smashing",
    "Shatterskull Smashing // Shatterskull, the Hammer Pass",
    "Strength of the Harvest // Haven of the Harvest",
    "Sundering Eruption // Volcanic Fissure",
    "Witch Enchanter // Witch-Blessed Meadow",
];

/// the two land faces that enter through their own card code, not the land play (Journey to Eternity's Atzal, Growing
/// Rites of Itlimoc's Itlimoc): their code calls `land_etb` itself (the tests below run it, the census runs the rule)
const SELF_ENTERING: [&str; 2] =
    ["Journey to Eternity // Atzal, Cave of Eternity", "Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun"];

fn land_face_cards(g: &Game) -> Vec<String> {
    let mut v: Vec<String> =
        g.db.iter()
            .filter(|d| !d.land && g.registry.get(d.id).is_some_and(|i| i.land_cols.is_some()))
            .map(|d| d.name.to_string())
            .collect();
    v.sort();
    v
}

/// c enters as P0's land (the engine's `add_land` then `land_etb`): the permanent
fn enter_as_land(g: &mut Game, c: CardId) -> PermId {
    let l = g.add_land_entering(P0, c, false);
    sim_core::cardcode::land_etb(g, P0, l).unwrap();
    l
}

fn assert_is_only_a_land(g: &Game, l: PermId, name: &str) {
    assert!(g.perm(l).data.truthy(DataKey::LandFace), "{name}: LandFace");
    assert!(!g.is_creature(l), "{name} is not a creature");
    assert_eq!(chars::card_types(g, l), Types::LAND, "{name}: its types are LAND");
    assert_eq!(chars::colors(g, l), Colors::NONE, "{name}: a land has no colour");
    assert!(chars::subtypes(g, l).is_empty(), "{name}: no creature types");
    assert!(!sim_core::dsl::land_sources(g, P0).any(|x| x == l), "{name}: the front face's abilities are off");
}

#[test]
fn land_face_census_every_nonland_card_with_land_cols_enters_as_its_land_face() {
    let mut g = gix_table();
    let mut want: Vec<String> = LAND_FACES.iter().chain(&SELF_ENTERING).map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(land_face_cards(&g), want, "a new land face: add it here, and to the PR3 drift list");
    for name in LAND_FACES.iter().chain(&SELF_ENTERING) {
        let c = card(&g, name);
        let l = enter_as_land(&mut g, c);
        assert_is_only_a_land(&g, l, name);
    }
}

#[test]
fn land_face_census_under_blood_moon() {
    let mut g = gix_table();
    perm(&mut g, P1, "Blood Moon");
    for name in LAND_FACES.iter().chain(&SELF_ENTERING) {
        let c = card(&g, name);
        let l = enter_as_land(&mut g, c);
        assert_is_only_a_land(&g, l, name);
    }
}

#[test]
fn a_land_card_never_gets_the_land_face() {
    let mut g = gix_table();
    for name in ["Swamp", "Bloodsoaked Insight // Sanguine Morass", "Dryad Arbor"] {
        let Some(c) = g.db.id(name) else { continue };
        let l = enter_as_land(&mut g, c);
        assert!(!g.perm(l).data.truthy(DataKey::LandFace), "{name} is a land card: no land face");
        if name == "Dryad Arbor" {
            assert!(g.is_creature(l), "Dryad Arbor stays a creature");
        }
    }
}

#[test]
fn hydroelectric_laboratory_played_by_yuriko_is_not_a_creature() {
    let mut g = table_with(&["yuriko-dimir-ninjas", "sheoldred"], 7, 40);
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
    }
    g.active = Some(P0);
    g.step = Step::Main1;
    let c = hand(&mut g, P0, &["Hydroelectric Specimen // Hydroelectric Laboratory"])[0];
    let hook = g.registry.get(c).and_then(|i| i.hand_options).expect("the land face is offered");
    let o = hook(&mut g, c, P0, Some(false)).unwrap();
    assert_eq!(o.len(), 1, "the AI plays it as a land when short of lands");
    assert!(sim_core::ai::act::perform(&mut g, P0, o[0].act.as_ref().unwrap()).unwrap());
    let l = *g.player(P0).lands.iter().find(|&&l| g.perm(l).card() == c).expect("it is on the battlefield as a land");
    assert_is_only_a_land(&g, l, "Hydroelectric Laboratory");
}

const JOURNEY: &str = SELF_ENTERING[0];
const RITES: &str = SELF_ENTERING[1];

#[test]
fn journey_to_eternity_atzal_is_only_a_land() {
    let mut g = table(&["meren-golgari-recursion", "seph", "sauron"]);
    let host = perm(&mut g, P0, "Elvish Mystic");
    perm(&mut g, P0, JOURNEY);
    zones::die(&mut g, host, "destroy").unwrap();
    let jc = card(&g, JOURNEY);
    let atzal = g.player(P0).lands.iter().copied().find(|&l| g.perm(l).card() == jc).expect("Atzal is a land now");
    assert_is_only_a_land(&g, atzal, "Atzal, Cave of Eternity");
}

fn rites_table() -> Game {
    let mut g = table_probe(&["gix", "sheoldred"], 7);
    for _ in 0..4 {
        token(&mut g, P0, 1);
    }
    g
}

#[test]
fn growing_rites_itlimoc_is_only_a_land() {
    let mut g = rites_table();
    perm(&mut g, P0, RITES);
    turn::end_step(&mut g, P0).unwrap();
    let rc = card(&g, RITES);
    let itlimoc = g.player(P0).lands.iter().copied().find(|&l| g.perm(l).card() == rc).expect("Itlimoc is a land now");
    assert_is_only_a_land(&g, itlimoc, "Itlimoc, Cradle of the Sun");
}

#[test]
fn growing_rites_transform_waits_for_its_place_among_the_end_step_triggers() {
    // a person at the table makes the engine probe the end-step triggers first. Rites sits between two other triggers:
    // it must not transform while the batch is only being probed (the first trigger to resolve still sees no land), and
    // it transforms once, at its own place (the last one to resolve sees the land)
    let mut g = rites_table();
    let _h = person(&mut g, P1, |_, _| Some(0));
    perm(&mut g, P0, PROBE);
    perm(&mut g, P0, RITES);
    perm(&mut g, P0, PROBE2);
    sim_core::engine::hooks::fire_trigger(&mut g, Event::EndStep, Call::Player { p: P0 }).unwrap();
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert_eq!(logged(), ["probe end step: lands=0", "probe end step: lands=1"], "{:?}", g.log);
    assert_eq!(g.player(P0).lands.len(), 1, "it transformed once: {:?}", g.log);
    assert!(perms_named(&g, P0, RITES).is_empty(), "the enchantment is gone");
}

// ================================================================== the tapped state passed into the land play
const FELL: &str = "Fell the Profane // Fell Mire";
const MEADOW: &str = "Witch Enchanter // Witch-Blessed Meadow";
const RAZORGRASS: &str = "Razorgrass Ambush // Razorgrass Field";
const HAVEN: &str = "Strength of the Harvest // Haven of the Harvest";
const MIRE: &str = "Malakir Rebirth // Malakir Mire";

/// the AI at P0 (with the probe's land-play hook live) plays modal card `name` as its land: the option its hand hook
/// offers, performed
fn ai_plays_as_land(g: &mut Game, name: &str) -> CardId {
    let c = hand(g, P0, &[name])[0];
    let hook = g.registry.get(c).and_then(|i| i.hand_options).expect("a hand_options hook");
    let o = hook(g, c, P0, Some(false)).unwrap();
    assert_eq!(o.len(), 1, "{name}: offered as a land");
    assert!(sim_core::ai::act::perform(g, P0, o[0].act.as_ref().unwrap()).unwrap(), "{name}: played");
    c
}

/// the AI at P0 with `life`: 12 is too low for it to pay 3 life for a land, 40 is not
fn land_table_at(life: i32) -> Game {
    let mut g = table_probe(&["gix", "sheoldred"], 7);
    perm(&mut g, P1, PROBE); // the probe's hooks are live while a Sol Ring is on the battlefield
    g.player_mut(P0).life = life;
    g
}

fn land_table() -> Game {
    land_table_at(12)
}

#[test]
fn modal_lands_unpaid_are_tapped_when_land_play_observers_see_them() {
    for name in [FELL, MEADOW, RAZORGRASS, HAVEN, MIRE] {
        let mut g = land_table();
        let c = ai_plays_as_land(&mut g, name);
        let l = *g.player(P0).lands.iter().find(|&&l| g.perm(l).card() == c).unwrap();
        assert!(g.perm(l).tapped, "{name}: it enters tapped");
        let plays: Vec<String> = logged().into_iter().filter(|s| s.starts_with("land_play")).collect();
        assert_eq!(plays.len(), 1, "{name}: one land-play event: {plays:?}");
        assert!(plays[0].ends_with("tapped=true"), "{name}: the land-play event saw it tapped: {plays:?}");
    }
}

#[test]
fn haven_of_the_harvest_under_spelunking_enters_untapped() {
    let mut g = land_table();
    perm(&mut g, P0, "Spelunking");
    let c = ai_plays_as_land(&mut g, HAVEN);
    let l = *g.player(P0).lands.iter().find(|&&l| g.perm(l).card() == c).unwrap();
    assert!(!g.perm(l).tapped, "Spelunking: lands you control enter untapped: {:?}", g.log);
}

// ================================================================== the t6 modal lands use the shared pay-3-life rule
/// P0, the AI at 40 life, plays Razorgrass Ambush as its land after `setup`: (its life, whether the land is tapped)
fn razorgrass_played(setup: impl Fn(&mut Game)) -> (i32, bool) {
    let mut g = land_table_at(40);
    setup(&mut g);
    hand(&mut g, P0, &["Mother of Runes"]); // something the untapped land lets P0 cast
    let c = ai_plays_as_land(&mut g, RAZORGRASS);
    let l = *g.player(P0).lands.iter().find(|&&l| g.perm(l).card() == c).unwrap();
    (g.player(P0).life, g.perm(l).tapped)
}

#[test]
fn t6_modal_land_pays_three_life_for_an_untapped_land_when_nothing_stops_it() {
    // the control for the tests below: at 40 life the AI pays
    assert_eq!(razorgrass_played(|_| {}), (37, false));
}

#[test]
fn t6_modal_land_under_blood_moon_pays_nothing_and_enters_untapped() {
    assert_eq!(razorgrass_played(|g| _ = perm(g, P1, "Blood Moon")), (40, false));
}

#[test]
fn t6_modal_land_under_spelunking_pays_nothing() {
    assert_eq!(razorgrass_played(|g| _ = perm(g, P0, "Spelunking")), (40, false));
}

#[test]
fn t6_modal_land_under_an_opposing_thalia_pays_nothing_and_enters_tapped() {
    assert_eq!(razorgrass_played(|g| _ = perm(g, P1, "Thalia, Heretic Cathar")), (40, true));
}

#[test]
fn t6_modal_land_with_life_locked_pays_nothing() {
    assert_eq!(razorgrass_played(|g| g.player_mut(P0).life_locked = true), (40, true));
}

#[test]
fn agadeem_a_person_is_asked_to_pay_3_life_and_pays() {
    let mut g = table_with(&["yuriko-dimir-ninjas", "sheoldred"], 7, 40);
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
    }
    g.active = Some(P0);
    g.step = Step::Main1;
    let c = hand(&mut g, P0, &["Agadeem's Awakening // Agadeem, the Undercrypt"])[0];
    let h = person(&mut g, P0, |r, _| if r.contains("pay 3 life") { Some(0) } else { None });
    let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    let (_, o) = ways.into_iter().find(|(l, _)| l.contains("as a land")).expect("a person can play it as a land");
    sim_core::human::alt::run(&mut g, P0, c, &o).unwrap();
    assert_eq!(questions(&h), ["Agadeem, the Undercrypt: pay 3 life so it enters untapped?"]);
    let l = *g.player(P0).lands.iter().find(|&&l| g.perm(l).card() == c).expect("the land is on the battlefield");
    assert_eq!(g.player(P0).life, 37, "paid 3 life: {:?}", g.log);
    assert!(!g.perm(l).tapped, "paid, so untapped");
}

// ================================================================== Gamble discards through the discard path
const TERGRID: &str = "Tergrid, God of Fright // Tergrid's Lantern";

/// the discard of Gamble before this change (PR2's body), kept as the reference: no `hand_proper`, the card moved by
/// hand, the event numbered and its entry queued, the Discard hook fired, nothing else
fn old_gamble_discard(g: &mut Game, p: PlayerId, c: CardId) {
    let rest: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&x| x != c).collect();
    if let Some(&x) = g.rng.choice(&rest) {
        let pl = g.player_mut(p);
        if let Some(i) = pl.hand.iter().position(|&y| y == x) {
            pl.hand.remove(i);
        }
        pl.gy.push(x);
        g.discard_events += 1;
        let ev = g.discard_events;
        g.player_mut(p).discard_pending.push((x, ev));
        sim_core::glog!(g, "    Gamble discards {}", g.db.get(x).name);
        if !g.hooks.is_empty() {
            fire_trigger(g, Event::Discard, Call::Discard { p, c: x, ev }).unwrap();
        }
    }
}

/// P0 holds Gamble and `others` (the library emptied: nothing for Gamble's tutor to find)
fn gamble_hand(g: &mut Game, others: &[&str]) -> (CardId, Vec<CardId>) {
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).library.clear();
    let gamble = hand(g, P0, &["Gamble"])[0];
    (gamble, hand(g, P0, others))
}

#[test]
fn gamble_discard_draws_the_same_card_as_the_old_code_with_no_exiled_cards() {
    for seed in 0..32u64 {
        let mut g = table_with(&["gix", "sheoldred"], seed, 40);
        g.log = Some(vec![]);
        let (gamble, _) = gamble_hand(&mut g, &["Swamp", "Dark Ritual", "Sol Ring", "Lightning Bolt", "Counterspell"]);
        let (mut a, mut b) = (g.clone(), g.clone());
        sim_core::impls::fixes::gamble_discard(&mut a, P0, gamble).unwrap();
        old_gamble_discard(&mut b, P0, gamble);
        let (pa, pb) = (a.player(P0), b.player(P0));
        assert_eq!(pa.hand, pb.hand, "seed {seed}: the same card is discarded");
        assert_eq!(pa.gy, pb.gy, "seed {seed}");
        assert_eq!(pa.library, pb.library, "seed {seed}");
        assert_eq!(format!("{:?}", pa.exile), format!("{:?}", pb.exile), "seed {seed}");
        assert_eq!(pa.discard_pending, pb.discard_pending, "seed {seed}: the same entry, the same event number");
        assert_eq!(a.discard_events, b.discard_events, "seed {seed}: one event, counted once");
        assert_eq!(a.log, b.log, "seed {seed}");
        assert_eq!(a.rng.clone().next_u64(), b.rng.clone().next_u64(), "seed {seed}: no extra random draw");
        assert_eq!((g.player(P1).life, a.player(P1).life, b.player(P1).life), (40, 40, 40));
        assert!(pa.discarded_turn.is_some() && pb.discarded_turn.is_none(), "seed {seed}: the discard is recorded now");
    }
}

#[test]
fn gamble_never_discards_an_exiled_card_held_in_hand() {
    for seed in 0..32u64 {
        let mut g = table_with(&["gix", "sheoldred"], seed, 40);
        let (gamble, others) = gamble_hand(&mut g, &["Swamp", "Lightning Bolt"]);
        let (real, exiled) = (others[0], others[1]);
        g.player_mut(P0).impulse.push(exiled); // exiled with "you may play it this turn": held in the hand list
        sim_core::impls::fixes::gamble_discard(&mut g, P0, gamble).unwrap();
        assert!(g.player(P0).gy.contains(&real) && !g.player(P0).gy.contains(&exiled), "seed {seed}");
        assert!(g.player(P0).hand.contains(&exiled), "seed {seed}: the exiled card stays");
    }
}

#[test]
fn gamble_discard_is_one_discard_event() {
    let mut g = table_probe(&["gix", "sheoldred"], 7);
    perm(&mut g, P1, PROBE);
    let (gamble, others) = gamble_hand(&mut g, &["Swamp"]);
    sim_core::impls::fixes::gamble_discard(&mut g, P0, gamble).unwrap();
    assert_eq!(logged(), ["discard Swamp p0", "togy Swamp p0 library=0", "batch Swamp p0"]);
    assert_eq!(g.player(P0).discarded_turn, Some(g.turn_stamp()));
    assert_eq!(g.player(P0).gy, [others[0]]);
}

#[test]
fn gamble_discarding_the_commander_sends_it_to_the_command_zone() {
    let mut g = table_with(&["gix", "sheoldred"], 7, 40);
    set_commander(&mut g, P0, "Shivan Dragon");
    let (gamble, _) = gamble_hand(&mut g, &[]);
    let dragon = card(&g, "Shivan Dragon");
    g.player_mut(P0).hand.push(dragon);
    g.player_mut(P0).cmd_in_zone = false; // the commander is in the hand
    sim_core::impls::fixes::gamble_discard(&mut g, P0, gamble).unwrap();
    assert!(g.player(P0).cmd_zone_of(dragon), "the commander goes to the command zone");
    assert!(!g.player(P0).gy.contains(&dragon) && !g.player(P0).hand.contains(&dragon));
}

#[test]
fn gamble_discarding_a_permanent_card_lets_an_opposing_tergrid_take_it() {
    let mut g = table_with(&["gix", "sheoldred"], 7, 40);
    perm(&mut g, P1, TERGRID);
    let (gamble, others) = gamble_hand(&mut g, &["Sol Ring"]);
    sim_core::impls::fixes::gamble_discard(&mut g, P0, gamble).unwrap();
    assert!(!g.player(P0).gy.contains(&others[0]), "Tergrid took it: {:?}", g.log);
    assert_eq!(perms_named(&g, P1, "Sol Ring").len(), 1, "it is on the battlefield under Tergrid's controller");
}

// ================================================================== Mardu Charm discards through the discard path
/// Mardu Charm's discard mode before this change: the raw hand, the card moved by hand, nothing else
fn old_mardu_discard(g: &mut Game, p: PlayerId) {
    use sim_core::engine::tutors::card_worth;
    use sim_core::engine::values::threat;
    use sim_core::engine::zones::max_by;
    let os: Vec<PlayerId> = g.opps(p).collect();
    let q = max_by(&os, |q| threat(g, p, q)).unwrap();
    let cs: Vec<CardId> =
        g.player(q).hand.iter().copied().filter(|&x| !g.db.get(x).creature && !g.db.get(x).land).collect();
    if let Some(x) = max_by(&cs, |x| card_worth(g, q, x, false)) {
        let pl = g.player_mut(q);
        if let Some(i) = pl.hand.iter().position(|&y| y == x) {
            pl.hand.remove(i);
        }
        pl.gy.push(x);
        sim_core::glog!(g, "    {} discards {}", g.player(q).name, g.db.get(x).name);
    }
}

const MARDU_HANDS: [&[&str]; 4] = [
    &["Counterspell", "Grave Titan", "Island", "Demonic Tutor", "Swamp"],
    &["Lightning Bolt", "Sol Ring", "Swamp", "Dark Ritual", "Vampire Nighthawk", "Brainstorm"],
    &["Swamp", "Island", "Grave Titan"],
    &["Counterspell", "Counterspell", "Demonic Tutor", "Sol Ring"],
];

#[test]
fn mardu_charm_discard_picks_the_same_card_as_the_old_code_with_no_exiled_cards() {
    for (n, cards) in MARDU_HANDS.iter().enumerate() {
        for seed in 0..4u64 {
            let mut g = table_with(&["gix", "sheoldred"], seed, 40);
            g.log = Some(vec![]);
            g.player_mut(P1).hand.clear();
            hand(&mut g, P1, cards);
            let (mut a, mut b) = (g.clone(), g.clone());
            sim_core::impls::partials::mardu_discard(&mut a, P0).unwrap();
            old_mardu_discard(&mut b, P0);
            let (pa, pb) = (a.player(P1), b.player(P1));
            let why = format!("hand {n}, seed {seed}");
            assert_eq!(pa.hand, pb.hand, "{why}: the same card is discarded");
            assert_eq!(pa.gy, pb.gy, "{why}");
            assert_eq!(pa.library, pb.library, "{why}");
            assert_eq!(a.log, b.log, "{why}");
            assert_eq!(a.rng.clone().next_u64(), b.rng.clone().next_u64(), "{why}: Mardu Charm draws no random number");
            // (a hand with no noncreature, nonland card loses nothing)
            let discarded = !pa.gy.is_empty();
            assert_eq!(pa.discarded_turn.is_some(), discarded, "{why}: the discard is recorded now");
            assert!(pb.discarded_turn.is_none(), "{why}");
        }
    }
}

#[test]
fn mardu_charm_never_takes_an_exiled_card_held_in_hand() {
    use sim_core::engine::tutors::card_worth;
    let mut g = table_with(&["gix", "sheoldred"], 7, 40);
    g.player_mut(P1).hand.clear();
    let cards = hand(&mut g, P1, &["Lightning Bolt", "Demonic Tutor"]);
    let (real, exiled) = (cards[0], cards[1]);
    assert!(card_worth(&g, P1, exiled, false) > card_worth(&g, P1, real, false), "the exiled card is the better one");
    g.player_mut(P1).impulse.push(exiled); // exiled with "you may play it this turn": held in the hand list
    sim_core::impls::partials::mardu_discard(&mut g, P0).unwrap();
    assert!(g.player(P1).gy.contains(&real) && !g.player(P1).gy.contains(&exiled), "{:?}", g.log);
    assert!(g.player(P1).hand.contains(&exiled));
}

#[test]
fn mardu_charm_discard_is_one_discard_event() {
    let mut g = table_probe(&["gix", "sheoldred"], 7);
    perm(&mut g, P0, PROBE);
    hand(&mut g, P1, &["Lightning Bolt"]);
    sim_core::impls::partials::mardu_discard(&mut g, P0).unwrap();
    let l = logged();
    assert_eq!(l.len(), 3, "{l:?}");
    assert_eq!(l[0], "discard Lightning Bolt p1");
    assert!(l[1].starts_with("togy Lightning Bolt p1"), "{l:?}");
    assert_eq!(l[2], "batch Lightning Bolt p1");
    assert_eq!(g.player(P1).discarded_turn, Some(g.turn_stamp()));
}

#[test]
fn mardu_charm_discarding_a_permanent_card_lets_tergrid_take_it() {
    let mut g = table_with(&["gix", "sheoldred"], 7, 40);
    perm(&mut g, P0, TERGRID);
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &["Sol Ring"]);
    sim_core::impls::partials::mardu_discard(&mut g, P0).unwrap();
    assert!(g.player(P1).gy.is_empty(), "Tergrid took it: {:?}", g.log);
    assert_eq!(perms_named(&g, P0, "Sol Ring").len(), 1, "it is on the battlefield under Tergrid's controller");
}

// ================================================================== Tinybones, Trinket Thief: its end-step draw
const TINYBONES: &str = "Tinybones, Trinket Thief";

/// P0's Tinybones with the end step of `active` fired through the engine's own dispatch: (hand size, life) of P0 after
fn tinybones_end_step(g: &mut Game, active: PlayerId) -> (usize, i32) {
    fire_trigger(g, Event::EndStep, Call::Player { p: active }).unwrap();
    sim_core::engine::stack::flush_triggers(g).unwrap();
    (g.player(P0).hand.len(), g.player(P0).life)
}

fn tinybones_table(keys: &[&str]) -> Game {
    let mut g = table_with(keys, 7, 40);
    for p in 0..keys.len() {
        g.player_mut(PlayerId(p as u8)).hand.clear();
    }
    g.active = Some(P0);
    perm(&mut g, P0, TINYBONES);
    g
}

#[test]
fn tinybones_draws_and_loses_1_life_at_its_controllers_end_step_after_an_opponents_discard() {
    let mut g = tinybones_table(&["gix", "sheoldred"]);
    g.player_mut(P1).discarded_turn = Some(g.turn_stamp());
    assert_eq!(tinybones_end_step(&mut g, P0), (1, 39), "{:?}", g.log);
}

#[test]
fn tinybones_triggers_at_each_end_step_an_opponents_too() {
    let mut g = tinybones_table(&["gix", "sheoldred"]);
    g.active = Some(P1);
    g.player_mut(P1).discarded_turn = Some(g.turn_stamp());
    assert_eq!(tinybones_end_step(&mut g, P1), (1, 39), "{:?}", g.log);
}

#[test]
fn tinybones_does_nothing_when_nobody_discarded() {
    let mut g = tinybones_table(&["gix", "sheoldred"]);
    assert_eq!(tinybones_end_step(&mut g, P0), (0, 40));
}

#[test]
fn tinybones_does_nothing_for_its_controllers_own_discard() {
    let mut g = tinybones_table(&["gix", "sheoldred"]);
    g.player_mut(P0).discarded_turn = Some(g.turn_stamp());
    assert_eq!(tinybones_end_step(&mut g, P0), (0, 40));
}

#[test]
fn tinybones_does_nothing_for_a_discard_on_an_earlier_turn() {
    let mut g = tinybones_table(&["gix", "sheoldred"]);
    let before = g.turn_stamp();
    g.player_mut(P1).discarded_turn = Some(before);
    g.round += 1;
    assert_ne!(before, g.turn_stamp(), "a new turn");
    assert_eq!(tinybones_end_step(&mut g, P0), (0, 40));
}

#[test]
fn tinybones_counts_any_opponents_discard_at_a_larger_table() {
    let mut g = tinybones_table(&["gix", "sheoldred", "emet_selch_retired"]);
    g.player_mut(P2).discarded_turn = Some(g.turn_stamp());
    assert_eq!(tinybones_end_step(&mut g, P0), (1, 39));
}

#[test]
fn tinybones_sees_an_opponents_gamble_discard() {
    let mut g = tinybones_table(&["gix", "sheoldred"]);
    g.player_mut(P1).library.clear();
    let cards = hand(&mut g, P1, &["Gamble", "Swamp"]);
    sim_core::impls::fixes::gamble_discard(&mut g, P1, cards[0]).unwrap();
    assert_eq!(tinybones_end_step(&mut g, P0), (1, 39), "Gamble's discard sets `discarded_turn`: {:?}", g.log);
}

// ================================================================== Captain America, Living Legend: crew taps
const LEGEND: &str = "Captain America, Living Legend";

/// P0 crews `vehicle` (its own crew hook, with summoning-sick 2-power tokens to tap) on its own turn, with or without
/// Captain America, Living Legend: (the vehicle is a creature now, some creature of P0's other than it is still tapped)
fn crew_taps(vehicle: &str, with_legend: bool) -> (bool, bool) {
    let mut g = gix_table();
    g.player_mut(P0).library.clear(); // (an enters draw finds nothing)
    for _ in 0..3 {
        token(&mut g, P0, 2);
    }
    for m in g.player(P0).perms.clone() {
        g.perm_mut(m).sick = true;
    }
    if with_legend {
        perm(&mut g, P0, LEGEND);
    }
    let v = perm(&mut g, P0, vehicle);
    if vehicle == "Smoldering Stagecoach" {
        let gy = g.player_mut(P0);
        gy.gy.extend(["Lightning Bolt", "Brainstorm"].map(|n| sim_core::testkit::db().id(n).unwrap()));
    }
    let f = g.registry.get(card(&g, vehicle)).unwrap().crew.expect("a crew hook");
    f(&mut g, v, P0).unwrap();
    let others_tapped = g.player(P0).perms.iter().any(|&m| m != v && g.is_creature(m) && g.perm(m).tapped);
    (g.perm(v).data.truthy(DataKey::Anim), others_tapped)
}

fn crew_check(vehicle: &str) {
    assert_eq!(crew_taps(vehicle, false), (true, true), "{vehicle}: crewed, the crew is tapped");
    assert_eq!(crew_taps(vehicle, true), (true, false), "{vehicle}: Living Legend untaps each creature that crewed");
}

#[test]
fn living_legend_untaps_the_creatures_that_crew_esikas_chariot() {
    crew_check("Esika's Chariot");
}

#[test]
fn living_legend_untaps_the_creatures_that_crew_strixhaven_skycoach() {
    crew_check("Strixhaven Skycoach");
}

#[test]
fn living_legend_untaps_the_creatures_that_crew_ribskiff() {
    crew_check("Ribskiff");
}

#[test]
fn living_legend_untaps_the_creatures_that_crew_smoldering_stagecoach() {
    crew_check("Smoldering Stagecoach");
}
