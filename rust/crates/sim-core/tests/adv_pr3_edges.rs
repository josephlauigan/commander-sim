//! Independent PR3 adversarial review. Oracle sources: /tmp/handoff/pr3adv/oracle.log.
//! Tests deliberately assert rules, including existing limitations; confirmed findings are ignored only after a failing run.
mod play_common;
use play_common::*;
use sim_core::cards::{Colors, Types};
use sim_core::engine::{
    chars,
    control::{Duration, gain_control},
    hooks::fire_trigger,
    removal, stack, turn, zones,
};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src};
use sim_core::ids::CardId;
use sim_core::state::{CopyExc, Ctx, DataKey, Step, Val};
use std::{cell::RefCell, sync::Arc};

const NOBLE: &str = "Falkenrath Noble";
const TINY: &str = "Tinybones, Trinket Thief";
const TERGRID: &str = "Tergrid, God of Fright // Tergrid's Lantern";
const FELL: &str = "Fell the Profane // Fell Mire";
const MEADOW: &str = "Witch Enchanter // Witch-Blessed Meadow";
const RAZOR: &str = "Razorgrass Ambush // Razorgrass Field";
const HAVEN: &str = "Strength of the Harvest // Haven of the Harvest";
const MIRE: &str = "Malakir Rebirth // Malakir Mire";
const TEMPLE: &str = "Aclazotz, Deepest Betrayal // Temple of the Dead";
const RITES: &str = "Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun";
const JOURNEY: &str = "Journey to Eternity // Atzal, Cave of Eternity";
const LEGEND: &str = "Captain America, Living Legend";
const VEHICLES: [&str; 4] = ["Esika's Chariot", "Strixhaven Skycoach", "Ribskiff", "Smoldering Stagecoach"];

fn game() -> Game {
    let mut g = table_with(&["gix", "sheoldred", "marchesa"], 19, 40);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g.active = Some(P0);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    g
}
fn lives(g: &Game) -> (i32, i32, i32) {
    (g.player(P0).life, g.player(P1).life, g.player(P2).life)
}
fn end(g: &mut Game, p: PlayerId) {
    fire_trigger(g, Event::EndStep, Call::Player { p }).unwrap();
    stack::flush_triggers(g).unwrap();
}
fn person(g: &mut Game, p: PlayerId, f: impl Fn(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(f));
    g.humans.add(p, h.clone());
    h
}
fn pass_person(g: &mut Game, p: PlayerId) -> Arc<ScriptHuman> {
    person(g, p, |r| if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) })
}
fn land_play(g: &mut Game, name: &str) -> PermId {
    let c = hand(g, P0, &[name])[0];
    let f = g.registry.get(c).unwrap().hand_options.unwrap();
    let opts = f(g, c, P0, Some(false)).unwrap();
    let o = opts.iter().find(|o| o.label.contains("land")).expect("land option");
    assert!(sim_core::ai::act::perform(g, P0, o.act.as_ref().unwrap()).unwrap());
    *g.player(P0).lands.iter().find(|&&m| g.perm(m).card() == c).expect("land entered")
}
fn as_land(g: &mut Game, name: &str) -> PermId {
    let c = card(g, name);
    let l = g.add_land_entering(P0, c, false);
    sim_core::cardcode::land_etb(g, P0, l).unwrap();
    l
}
fn resolve(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) {
    let c = card(g, name);
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(g, p, c, &ctx).unwrap();
}
fn gamble(g: &mut Game, p: PlayerId) {
    // Empty library isolates the discard instruction without introducing tutor/shuffle RNG.
    g.player_mut(p).library.clear();
    resolve(g, p, "Gamble", Ctx::default());
}
fn mardu(g: &mut Game, p: PlayerId) {
    resolve(g, p, "Mardu Charm", Ctx { mode: Some("discard"), ..Default::default() });
}

thread_local! { static SEEN: RefCell<Vec<(String, Vec<CardId>, usize, u32)>> = const { RefCell::new(vec![]) }; }
fn clear_seen() {
    SEEN.with(|s| s.borrow_mut().clear());
}
fn seen() -> Vec<(String, Vec<CardId>, usize, u32)> {
    SEEN.with(|s| s.borrow().clone())
}
fn arrival(g: &mut Game, _src: Src, p: PlayerId, cs: &[CardId]) -> Res {
    SEEN.with(|s| s.borrow_mut().push(("arrival".into(), cs.to_vec(), g.player(p).library.len(), g.discard_ev)));
    Ok(())
}
fn discarded(g: &mut Game, _src: Src, p: PlayerId, c: CardId) -> Res {
    // The discard trigger must resolve after the move and event bookkeeping, never midway through the instruction.
    assert!(!g.player(p).hand.contains(&c));
    assert_eq!(g.player(p).discarded_turn, Some(g.turn_stamp()));
    SEEN.with(|s| s.borrow_mut().push(("discard".into(), vec![c], g.player(p).hand.len(), g.discard_ev)));
    Ok(())
}
fn batch(g: &mut Game, _src: Src, p: PlayerId, cs: &[CardId]) -> Res {
    SEEN.with(|s| s.borrow_mut().push(("batch".into(), cs.to_vec(), g.player(p).hand.len(), 0)));
    Ok(())
}
fn probe(g: &mut Game) {
    clear_seen();
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let i = r.card(&g.db, "Sol Ring").unwrap();
    i.cards_to_gy = Some(arrival);
    i.discard = Some(discarded);
    i.discard_batch = Some(batch);
    g.registry = Arc::new(r);
    perm(g, P0, "Sol Ring");
}

// F1: CR 603.10a looks back; Noble's "this creature or another creature dies" triggers once per death.
#[test]
fn f1_two_nobles_do_not_double_insert_the_dying_source() {
    let mut g = game();
    let a = perm(&mut g, P0, NOBLE);
    perm(&mut g, P0, NOBLE);
    zones::die(&mut g, a, "destroy").unwrap();
    assert_eq!(g.player(P0).life, 42, "one trigger from each Noble");
    assert_eq!(g.player(P1).life + g.player(P2).life, 78);
}
// Teysa: "that ability triggers an additional time", exactly two, not three or four.
#[test]
fn f1_teysa_copies_own_death_exactly_once() {
    let mut g = game();
    let a = perm(&mut g, P0, NOBLE);
    perm(&mut g, P0, "Teysa Karlov");
    zones::die(&mut g, a, "sac").unwrap();
    assert_eq!(g.player(P0).life, 42);
    assert_eq!(g.player(P1).life + g.player(P2).life, 78);
}
// CR 603.3a: the controller immediately before death controls the trigger, even for a donated creature.
#[test]
fn f1_donated_noble_drains_for_last_controller_not_card_owner() {
    let mut g = game();
    let a = perm(&mut g, P0, NOBLE);
    assert!(gain_control(&mut g, P1, a, Duration::Permanent));
    zones::die(&mut g, a, "sac").unwrap();
    assert_eq!(g.player(P1).life, 41);
    assert_eq!(g.player(P0).life + g.player(P2).life, 79);
    assert!(g.player(P0).gy.contains(&card(&g, NOBLE)));
}
// CR 707.2: token copies have the copied triggered ability; token death still triggers it (CR 603.10a).
#[test]
fn f1_token_copy_own_death_triggers_once_without_putting_a_card_in_graveyard() {
    let mut g = game();
    let c = card(&g, NOBLE);
    let m = zones::enter_token_copy(&mut g, P0, c).unwrap().unwrap();
    assert!(g.perm(m).token);
    zones::die(&mut g, m, "destroy").unwrap();
    assert_eq!(g.player(P0).life, 41);
    assert!(!g.player(P0).gy.contains(&c));
}
// A vanilla token has no card/abilities; Noble still sees that token's death (Oracle "another creature").
#[test]
fn f1_cardless_token_death_is_heard_once_by_noble() {
    let mut g = game();
    perm(&mut g, P0, NOBLE);
    let t = token(&mut g, P1, 1);
    assert!(g.perm(t).cd.is_none());
    zones::die(&mut g, t, "sac").unwrap();
    assert_eq!(g.player(P0).life, 41);
}
// Mikaeus grants undying: the original Noble's death triggers once even though the creature returns before flush.
#[test]
fn f1_undying_noble_returns_without_doubling_its_death() {
    let mut g = game();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let a = perm(&mut g, P0, NOBLE);
    zones::die(&mut g, a, "sac").unwrap();
    let back = perms_named(&g, P0, NOBLE);
    assert_eq!(back.len(), 1);
    assert_eq!(g.perm(back[0]).plus, 1);
    assert_eq!(g.player(P0).life, 41);
}
// Persist (Kitchen Finks Oracle) returns once with a -1/-1 counter; each of its two deaths triggers Noble once.
#[test]
fn f1_persist_two_deaths_are_two_events_not_return_events() {
    let mut g = game();
    perm(&mut g, P0, NOBLE);
    let f = perm(&mut g, P1, "Kitchen Finks");
    zones::die(&mut g, f, "sac").unwrap();
    let back = perms_named(&g, P1, "Kitchen Finks")[0];
    assert_eq!(g.perm(back).plus, -1);
    zones::die(&mut g, back, "sac").unwrap();
    assert_eq!(g.player(P0).life, 42);
}
// CR 903.9a and 603.10a: moving the dying commander to the command zone must not erase its dies trigger.
#[test]
fn f1_commander_noble_dies_trigger_survives_command_zone_move() {
    let mut g = game();
    set_commander(&mut g, P0, NOBLE);
    let a = perm(&mut g, P0, NOBLE);
    g.player_mut(P0).cmd_in_zone = false;
    zones::die(&mut g, a, "destroy").unwrap();
    assert!(g.player(P0).cmd_zone_of(card(&g, NOBLE)));
    assert_eq!(g.player(P0).life, 41);
}
// Viscera Seer: "Sacrifice a creature: Scry 1"; Butcher's own death as that cost still forces the opponent sacrifices.
#[test]
fn f1_butcher_sacrificed_as_seer_cost_makes_each_opponent_sacrifice_once() {
    let mut g = game();
    let seer = perm(&mut g, P0, "Viscera Seer");
    let b = perm(&mut g, P0, "Butcher of Malakir");
    let (a, z) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    sim_core::impls::common::sac_through(&mut g, P0, seer, b).unwrap();
    assert!(!g.perm(a).on_bf && !g.perm(z).on_bf);
}
// Hushbringer: "Creatures entering or dying don't cause abilities to trigger."
#[test]
fn f1_hushbringer_stops_own_death_lookback() {
    let mut g = game();
    perm(&mut g, P1, "Hushbringer");
    let a = perm(&mut g, P0, NOBLE);
    zones::die(&mut g, a, "destroy").unwrap();
    assert_eq!(lives(&g), (40, 40, 40));
}
// Rest in Peace exiles instead; CR 700.4: dies means battlefield to graveyard, so no Noble death trigger.
#[test]
fn f1_rest_in_peace_exiles_without_dies_trigger() {
    let mut g = game();
    perm(&mut g, P1, "Rest in Peace");
    let a = perm(&mut g, P0, NOBLE);
    zones::die(&mut g, a, "destroy").unwrap();
    assert_eq!(lives(&g), (40, 40, 40));
    assert!(g.player(P0).gy.is_empty());
}
// Damnation destroys all creatures together; CR 603.10a: Noble sees its own death AND creatures dying with it.
#[test]
#[ignore = "ADV3-005: sequential wipe misses simultaneous deaths after Noble leaves"]
fn f1_wipe_noble_sees_later_listed_creatures_too() {
    let mut g = game();
    perm(&mut g, P0, NOBLE);
    token(&mut g, P0, 1);
    token(&mut g, P1, 1);
    removal::apply_wipe(&mut g, P2, "destroy", None, &Ctx::default()).unwrap();
    assert_eq!(g.player(P0).life, 43, "three simultaneous deaths, including Noble itself");
}
// Grave Pact: "Whenever a creature you control dies" includes itself when animated (CR 603.10a).
#[test]
fn f1_animated_noncreature_census_card_sees_its_own_death() {
    let mut g = game();
    let pact = perm(&mut g, P0, "Grave Pact");
    g.perm_mut(pact).data.set(DataKey::Anim, Val::Bool(true));
    let (a, b) = (token(&mut g, P1, 1), token(&mut g, P2, 1));
    assert!(g.is_creature(pact));
    zones::die(&mut g, pact, "destroy").unwrap();
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf);
}

// Surveil (Doom Whisperer Oracle) completes the chosen order before any resulting trigger resolves (CR 603.3).
#[test]
fn f5_human_library_is_whole_and_ordered_before_arrival_trigger() {
    let mut g = game();
    probe(&mut g);
    let cs = [card(&g, "Grave Titan"), card(&g, "Swamp"), card(&g, NOBLE)];
    g.player_mut(P0).library = cs.to_vec();
    person(&mut g, P0, |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do":"pass"}));
        }
        Answer::Pick(usize::from(r.prompt.contains("Falkenrath Noble")))
    });
    sim_core::cardcode::scry(&mut g, P0, 3, true).unwrap();
    assert_eq!(g.player(P0).library, cs[..2]);
    assert_eq!(seen().iter().map(|x| (x.1.clone(), x.2)).collect::<Vec<_>>(), [(vec![cs[2]], 2)]);
}
// Surveil fewer than n cards when the library is short; empty library/empty bin generates no arrival event.
#[test]
fn f5_short_and_empty_libraries_have_no_phantom_arrivals_on_either_path() {
    for human in [false, true] {
        let mut g = game();
        probe(&mut g);
        lands(&mut g, P0, "Swamp", 8, false);
        let sw = card(&g, "Swamp");
        g.player_mut(P0).library = vec![sw];
        if human {
            person(&mut g, P0, |r| {
                if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(1) }
            });
        }
        sim_core::cardcode::scry(&mut g, P0, 9, true).unwrap();
        assert!(g.player(P0).library.is_empty());
        assert_eq!(seen().len(), 1);
        assert_eq!(seen()[0].1, [sw]);
        sim_core::cardcode::scry(&mut g, P0, 9, true).unwrap();
        assert_eq!(seen().len(), 1, "empty library adds no event");
    }
}
// Surveil may keep all cards; Viscera Seer's scry moves only to library, never to the graveyard.
#[test]
fn f5_empty_bin_and_scry_do_not_fire_graveyard_events() {
    for surveil in [false, true] {
        let mut g = game();
        probe(&mut g);
        pass_person(&mut g, P0);
        let c = card(&g, NOBLE);
        g.player_mut(P0).library = vec![c];
        sim_core::cardcode::scry(&mut g, P0, 4, surveil).unwrap();
        assert!(seen().is_empty());
        assert_eq!(g.player(P0).library, [c]);
    }
}
// Necropotence exiles only discarded cards; surveilling a creature still causes Syr Konrad's graveyard-arrival damage.
#[test]
fn f5_surveil_is_not_discard_under_necropotence_and_can_end_the_game() {
    let mut g = game();
    perm(&mut g, P0, "Necropotence");
    perm(&mut g, P1, "Syr Konrad, the Grim");
    let c = card(&g, NOBLE);
    g.player_mut(P0).library = vec![c];
    g.player_mut(P0).life = 1;
    g.player_mut(P2).alive = false;
    person(&mut g, P0, |r| if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(1) });
    sim_core::human::choices::scry(&mut g, P0, 2, true).unwrap();
    assert!(g.player(P0).gy.contains(&c));
    assert_eq!(g.discard_events, 0);
    assert_eq!(g.player(P0).life, 0);
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(!g.player(P0).alive);
    assert!(g.over);
}

// Land-face characteristics are land, colorless, no front-face creature subtypes/compiled enters ability.
#[test]
fn land_face_readers_and_leyline_skip_front_face_color_and_types() {
    let mut g = game();
    g.leyline_deck = true;
    perm(&mut g, P0, "Leyline of the Guildpact");
    for name in [FELL, MEADOW, "Hydroelectric Specimen // Hydroelectric Laboratory", RITES, JOURNEY] {
        let l = as_land(&mut g, name);
        assert_eq!(chars::card_types(&g, l), Types::LAND, "{name}");
        assert_eq!(chars::colors(&g, l), Colors::NONE, "Leyline only colors nonlands: {name}");
        assert!(chars::subtypes(&g, l).is_empty(), "no front-face subtypes: {name}");
        assert!(!g.is_creature(l));
        assert!(!sim_core::dsl::land_sources(&g, P0).any(|m| m == l));
    }
    let units = sim_core::engine::mana::mana_units(&g, P0, false);
    assert!(units.len() >= 5, "Leyline still supplies all colors for land faces");
}
// Astral Dragon: copies are 3/3 flying Dragon creatures IN ADDITION to the land's other types (CR 707.9b).
#[test]
fn land_token_copy_keeps_land_face_and_astral_dragon_exceptions() {
    let mut g = game();
    let c = card(&g, FELL);
    let exc = CopyExc {
        add_types: Types::CREATURE,
        add_subtype: Some("dragon"),
        pt: Some((3, 3)),
        fly: true,
        ..Default::default()
    };
    let l = turn::enter_token_land_copy(&mut g, P0, c, exc).unwrap().unwrap();
    assert!(g.perm(l).token && g.perm(l).sick && g.perm(l).fly);
    assert!(chars::card_types(&g, l).has(Types::LAND));
    assert!(chars::card_types(&g, l).has(Types::CREATURE));
    assert!(g.is_creature(l));
    assert_eq!(chars::subtypes(&g, l), ["dragon"]);
    assert_eq!(chars::colors(&g, l), Colors::NONE);
    assert!(g.player(P0).lands.contains(&l) && g.player(P0).perms.contains(&l));
    zones::die(&mut g, l, "destroy").unwrap();
    assert!(!g.player(P0).lands.contains(&l) && !g.player(P0).perms.contains(&l));
    assert!(!g.player(P0).gy.contains(&c));
}
// Blood Moon removes the Temple's abilities, not its face. Once Moon leaves, {2}{B},{T} transforms the SAME permanent.
#[test]
fn land_temple_under_moon_then_transform_back_restores_creature_characteristics() {
    let mut g = game();
    let moon = perm(&mut g, P1, "Blood Moon");
    let l = as_land(&mut g, TEMPLE);
    assert!(!g.is_creature(l));
    assert_eq!(chars::colors(&g, l), Colors::NONE);
    zones::exile_perm(&mut g, moon).unwrap();
    lands(&mut g, P0, "Swamp", 3, false);
    let f = g.registry.get(card(&g, TEMPLE)).unwrap().land_options.unwrap();
    let opts = f(&mut g, l, P0, Some(false)).unwrap();
    assert_eq!(opts.len(), 1);
    assert!(sim_core::ai::act::perform(&mut g, P0, opts[0].act.as_ref().unwrap()).unwrap());
    assert!(g.is_creature(l));
    assert_eq!(chars::colors(&g, l), Colors::from_letters("B"));
    assert!(!g.player(P0).lands.contains(&l));
    assert!(g.player(P0).perms.contains(&l));
    assert!(!g.perm(l).data.truthy(DataKey::LandFace));
}
// Spelunking's "lands you control enter untapped" may apply after Thalia's replacement (CR 616.1).
#[test]
fn land_spelunking_wins_over_tapped_faces_and_thalia() {
    for name in [HAVEN, MIRE, RAZOR] {
        let mut g = game();
        perm(&mut g, P0, "Spelunking");
        perm(&mut g, P1, "Thalia, Heretic Cathar");
        g.player_mut(P0).hand.clear();
        let before = g.player(P0).life;
        let l = land_play(&mut g, name);
        assert!(!g.perm(l).tapped, "{name}");
        assert_eq!(g.player(P0).life, before, "no pointless life payment: {name}");
    }
}
// CR 119.4: three life can be paid at three life; the new modal prompt belongs to the person, then CR 704.5a eliminates them.
#[test]
fn land_new_person_prompt_at_three_life_pays_to_zero_and_eliminates() {
    let mut g = game();
    g.player_mut(P0).life = 3;
    let h = pass_person(&mut g, P0);
    let l = land_play(&mut g, RAZOR);
    assert_eq!(g.player(P0).life, 0);
    assert!(!g.player(P0).alive);
    assert!(h.asked().iter().any(|r| r.prompt == "Razorgrass Field: pay 3 life so it enters untapped?"));
    assert!(!g.perm(l).tapped);
}
// Same pay-3 Oracle on all three: AI policy boundary is >=14; 13 keeps the life, 14 pays exactly three.
#[test]
fn land_ai_life_thirteen_fourteen_boundary_is_shared() {
    for name in [FELL, MEADOW, RAZOR] {
        for life in [13, 14] {
            let mut g = game();
            g.player_mut(P0).life = life;
            hand(&mut g, P0, &["Dark Ritual"]); // the new land enables a one-mana play
            let l = land_play(&mut g, name);
            assert_eq!(g.player(P0).life, if life == 14 { 11 } else { 13 }, "{name}, {life}");
            assert_eq!(g.perm(l).tapped, life == 13, "{name}, {life}");
        }
    }
}
// City of Traitors: "When you play another land, sacrifice this land"; duplicate checks cannot sacrifice the NEW land.
#[test]
fn land_city_of_traitors_double_check_only_sacrifices_city_once() {
    let mut g = game();
    let city = lands(&mut g, P0, "City of Traitors", 1, false)[0];
    let l = land_play(&mut g, FELL);
    assert!(!g.perm(city).on_bf);
    assert!(g.perm(l).on_bf);
    assert_eq!(g.player(P0).lands, [l]);
    let city_c = card(&g, "City of Traitors");
    assert_eq!(g.player(P0).gy.iter().filter(|&&c| c == city_c).count(), 1);
}
fn landfall_payment(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == g.perm(src).owner {
        let paid = sim_core::engine::mana::pay(g, p, 1, "", false)?;
        SEEN.with(|s| s.borrow_mut().push((format!("paid={paid}"), vec![], 0, 0)));
    }
    Ok(())
}
// CR 614.12 / "enters tapped": no landfall mana payment can use the unpaid land before a later tap-after operation.
#[test]
fn landfall_payment_cannot_tap_momentarily_untapped_modal_land() {
    for name in [FELL, MEADOW, RAZOR, HAVEN, MIRE] {
        let mut g = game();
        clear_seen();
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Arcane Signet").unwrap().landfall = Some(landfall_payment);
        g.registry = Arc::new(r);
        let src = perm(&mut g, P0, "Arcane Signet");
        g.perm_mut(src).tapped = true; // no mana source except the newly played land
        g.player_mut(P0).life = 13;
        land_play(&mut g, name);
        assert_eq!(seen().iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["paid=false"], "{name}");
    }
}
// Blood Moon: nonbasic lands are Mountains with no own enters-tapped ability (CR 305.7 / 614.12).
#[test]
#[ignore = "ADV3-004: Blood Moon does not suppress the modal enters-tapped override"]
fn land_moon_removes_haven_enters_tapped_ability() {
    let mut g = game();
    perm(&mut g, P1, "Blood Moon");
    let l = land_play(&mut g, HAVEN);
    assert!(!g.perm(l).tapped);
}
// Same Moon rule for Malakir Mire (CR 305.7 / 614.12).
#[test]
#[ignore = "ADV3-004: Blood Moon does not suppress the modal enters-tapped override"]
fn land_moon_removes_mire_enters_tapped_ability() {
    let mut g = game();
    perm(&mut g, P1, "Blood Moon");
    let l = land_play(&mut g, MIRE);
    assert!(!g.perm(l).tapped);
}

// Gamble's random discard: duplicate definition IDs are multiple physical candidates; Gamble still resolving is excluded.
#[test]
fn discard_gamble_rng_equivalence_with_duplicate_ids_and_spell_still_in_hand() {
    for seed in 0..64 {
        let mut g = game();
        g.rng = sim_core::rng::Rng::from_u64(seed);
        let cs = hand(&mut g, P0, &["Gamble", "Swamp", "Swamp", "Sol Ring", "Dark Ritual"]);
        let rest = cs[1..].to_vec();
        let mut rng = g.rng.clone();
        let expected = *rng.choice(&rest).unwrap();
        gamble(&mut g, P0);
        assert_eq!(g.player(P0).gy, [expected], "seed {seed}");
        assert_eq!(g.player(P0).hand.len(), 4);
        assert!(g.player(P0).hand.contains(&cs[0]));
        assert_eq!(g.rng.next_u64(), rng.next_u64(), "seed {seed}: one choice draw");
    }
}
// Mardu Charm chooses a noncreature/nonland; duplicate IDs, no valid candidates and ties consume no RNG.
#[test]
fn discard_mardu_rng_matches_value_reference_with_duplicates_and_no_valid_card() {
    use sim_core::engine::{tutors::card_worth, zones::max_by};
    for names in [&["Sol Ring", "Sol Ring", "Dark Ritual"][..], &["Swamp", "Kitchen Imp"][..]] {
        let mut g = game();
        // A two-seat live game makes the target deterministic without relying on threat ties.
        g.player_mut(P2).alive = false;
        let cs = hand(&mut g, P1, names);
        let valid: Vec<_> = cs.iter().copied().filter(|&c| !g.db.get(c).creature && !g.db.get(c).land).collect();
        let expected = max_by(&valid, |c| card_worth(&g, P1, c, false));
        let next = g.rng.clone().next_u64();
        mardu(&mut g, P0);
        assert_eq!(g.player(P1).gy, expected.into_iter().collect::<Vec<_>>());
        assert_eq!(g.rng.next_u64(), next);
        assert_eq!(g.discard_events, u32::from(expected.is_some()));
    }
}
// CR 603.3: discard triggers are held until all discard bookkeeping is complete; each mode produces one event.
#[test]
fn discard_gamble_and_mardu_held_queue_has_one_event_in_order() {
    for charm in [false, true] {
        let mut g = game();
        probe(&mut g);
        g.player_mut(P2).alive = false;
        let p = if charm { P1 } else { P0 };
        hand(&mut g, p, &["Dark Ritual"]);
        g.resolving += 1; // containing spell holds the triggers, like the actual cast path
        if charm {
            mardu(&mut g, P0);
        } else {
            gamble(&mut g, P0);
        }
        assert!(seen().is_empty());
        assert_eq!(g.discard_events, 1);
        assert!(!g.trig_queue.is_empty());
        g.resolving -= 1;
        stack::flush_triggers(&mut g).unwrap();
        let s = seen();
        assert_eq!(s.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["discard", "arrival", "batch"]);
        assert_eq!(s[0].3, 1);
    }
}
// Kitchen Imp's madness exiles the discard, then lets its controller cast it; Necropotence/Tergrid cannot steal that exile.
#[test]
fn discard_gamble_madness_casts_imp_instead_of_tergrid_or_necropotence_taking_it() {
    let mut g = game();
    perm(&mut g, P0, "Necropotence");
    perm(&mut g, P1, TERGRID);
    lands(&mut g, P0, "Swamp", 1, false);
    hand(&mut g, P0, &["Kitchen Imp"]);
    gamble(&mut g, P0);
    assert_eq!(perms_named(&g, P0, "Kitchen Imp").len(), 1);
    assert!(perms_named(&g, P1, "Kitchen Imp").is_empty());
    assert!(g.player(P0).discard_pending.is_empty());
    assert_eq!(g.discard_events, 1);
}
// Necropotence exiles "that card", identified by the discard event, not an unrelated same-ID pending entry.
#[test]
fn discard_necropotence_consumes_only_current_event_for_both_modes() {
    for charm in [false, true] {
        let mut g = game();
        g.player_mut(P2).alive = false;
        let p = if charm { P1 } else { P0 };
        perm(&mut g, p, "Necropotence");
        let c = hand(&mut g, p, &["Dark Ritual"])[0];
        g.player_mut(p).gy.push(c);
        g.player_mut(p).discard_pending.push((c, 7));
        g.discard_events = 10;
        if charm {
            mardu(&mut g, P0);
        } else {
            gamble(&mut g, P0);
        }
        assert_eq!(g.discard_events, 11);
        assert_eq!(g.player(p).gy, [c], "only the newly discarded copy is exiled");
        assert_eq!(g.player(p).discard_pending, [(c, 7)]);
        assert_eq!(g.player(p).exile.iter().filter(|&&x| x == c).count(), 1);
    }
}
// Gamble searching an empty library then finding no discardable card must consume neither RNG nor discard events.
#[test]
fn discard_empty_hand_after_failed_tutor_has_no_event_or_rng_draw() {
    let mut g = game();
    let next = g.rng.clone().next_u64();
    gamble(&mut g, P0);
    assert_eq!(g.discard_events, 0);
    assert_eq!(g.rng.next_u64(), next);
}
// Tergrid says "an opponent ... discards": a discarder's own Tergrid never takes their card (both spell paths).
#[test]
fn discard_tergrid_never_takes_its_controllers_own_discard() {
    for charm in [false, true] {
        let mut g = game();
        g.player_mut(P2).alive = false;
        let p = if charm { P1 } else { P0 };
        perm(&mut g, p, TERGRID);
        let c = hand(&mut g, p, &["Sol Ring"])[0];
        if charm {
            mardu(&mut g, P0);
        } else {
            gamble(&mut g, P0);
        }
        assert_eq!(g.player(p).gy, [c]);
        assert!(perms_named(&g, p, "Sol Ring").is_empty());
    }
}

// Tinybones: "each end step" and "an opponent" refer to its current controller, not the card's owner.
#[test]
fn tinybones_stolen_before_end_step_draws_for_controller_on_each_players_turn() {
    for active in [P0, P1, P2] {
        let mut g = game();
        let t = perm(&mut g, P0, TINY);
        assert!(gain_control(&mut g, P1, t, Duration::Permanent));
        g.active = Some(active);
        g.player_mut(P0).discarded_turn = Some(g.turn_stamp());
        end(&mut g, active);
        assert_eq!(g.player(P1).hand.len(), 1);
        assert_eq!(lives(&g), (40, 39, 40));
        assert!(g.player(P0).hand.is_empty());
    }
}
fn control_change_end(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let p = g.perm(src).owner;
    if stack::trigger_window(g, p, Some(src), "test control-change trigger", None)? {
        let t = g.players.iter().flat_map(|p| p.perms.iter()).copied().find(|&m| g.perm(m).name == TINY).unwrap();
        assert!(gain_control(g, P1, t, Duration::Permanent));
    }
    Ok(())
}
// CR 603.3a: once Tinybones' trigger is on the stack, another trigger stealing the source cannot transfer its reward.
#[test]
#[ignore = "ADV3-002: a stacked Tinybones trigger follows a later controller"]
fn tinybones_control_change_after_trigger_does_not_transfer_draw_and_life_loss() {
    let mut g = game();
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Arcane Signet").unwrap().end_step = Some(control_change_end);
    g.registry = Arc::new(r);
    let t = perm(&mut g, P0, TINY);
    // The fixture supplies a second, real windowed trigger, stacked above Tinybones, that changes its controller.
    perm(&mut g, P0, "Arcane Signet");
    g.player_mut(P2).discarded_turn = Some(g.turn_stamp());
    pass_person(&mut g, P2); // both hooks are probed and put on the stack before either resolves
    end(&mut g, P0);
    assert_eq!(g.perm(t).owner, P1);
    assert_eq!(
        (g.player(P0).hand.len(), g.player(P0).life, g.player(P1).hand.len(), g.player(P1).life),
        (1, 39, 0, 40),
        "the trigger belongs to its original controller"
    );
}
// Tinybones Oracle: only this turn's opponent discards count; Gamble and Mardu Charm both generate that discard.
#[test]
fn tinybones_sees_both_spell_discards_but_not_previous_turn() {
    for charm in [false, true] {
        let mut g = game();
        perm(&mut g, P0, TINY);
        g.player_mut(P2).alive = false;
        hand(&mut g, P1, &["Dark Ritual"]);
        if charm {
            mardu(&mut g, P0);
        } else {
            gamble(&mut g, P1);
        }
        end(&mut g, P0);
        assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (1, 39));
        g.active = Some(P1);
        end(&mut g, P1);
        assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (1, 39), "previous turn doesn't count");
    }
}
// Two controllers' Tinybones each trigger once if their opponent discarded; legend rule does not remove opponents' legends.
#[test]
fn tinybones_two_controllers_each_get_one_trigger() {
    let mut g = game();
    perm(&mut g, P0, TINY);
    perm(&mut g, P1, TINY);
    g.player_mut(P2).discarded_turn = Some(g.turn_stamp());
    end(&mut g, P2);
    assert_eq!((g.player(P0).hand.len(), g.player(P1).hand.len()), (1, 1));
    assert_eq!(lives(&g), (39, 39, 40));
}

fn crew(g: &mut Game, vehicle: &str, p: PlayerId) -> (PermId, Vec<PermId>) {
    // Keep enters effects harmless; one large token is the whole available crew.
    g.player_mut(p).hand.clear();
    if vehicle == "Smoldering Stagecoach" {
        let cs = [card(g, "Lightning Bolt"), card(g, "Brainstorm")];
        g.player_mut(p).gy.extend(cs);
    }
    let v = perm(g, p, vehicle);
    let others = g.player(p).perms.clone();
    // Entered Cats and Living Legend are unavailable; only our summoning-sick 8-power token can crew.
    for m in others {
        if m != v {
            g.perm_mut(m).tapped = true;
        }
    }
    let t = token(g, p, 8);
    g.perm_mut(t).sick = true;
    let f = g.registry.get(card(g, vehicle)).unwrap().crew.unwrap();
    f(g, v, p).unwrap();
    assert!(g.perm(v).data.truthy(DataKey::Anim), "{vehicle} crewed");
    (v, vec![t])
}
// Living Legend: "during your turn"; on an opponent's turn, crew costs remain tapped, across all four call sites.
#[test]
fn crew_on_opponents_turn_never_gets_living_legend_untap() {
    for v in VEHICLES {
        let mut g = game();
        perm(&mut g, P0, LEGEND);
        g.active = Some(P1);
        let (_, ts) = crew(&mut g, v, P0);
        assert!(ts.iter().all(|&t| g.perm(t).tapped), "{v}");
    }
}
// Living Legend controls only its own creatures, not another player's crew, even when that player is active.
#[test]
fn crew_other_players_legend_does_not_untap_active_players_creatures() {
    for v in VEHICLES {
        let mut g = game();
        perm(&mut g, P1, LEGEND);
        let (_, ts) = crew(&mut g, v, P0);
        assert!(ts.iter().all(|&t| g.perm(t).tapped), "{v}");
    }
}
// Living Legend: only "the first time that creature has become tapped this turn"; a second crew tap must stick.
#[test]
fn crew_same_creature_twice_only_first_tap_untaps_and_bystanders_stay_tapped() {
    for v in VEHICLES {
        let mut g = game();
        let legend = perm(&mut g, P0, LEGEND);
        let (vehicle, ts) = crew(&mut g, v, P0);
        assert!(!g.perm(ts[0]).tapped, "{v}: first tap untapped");
        assert!(g.perm(legend).tapped, "an already tapped bystander was not untapped");
        // These crew hooks omit an already-crewed vehicle (AI policy). Remove only that policy marker to invoke the cost again.
        g.perm_mut(vehicle).data.remove(DataKey::Crewed);
        g.perm_mut(vehicle).data.set(DataKey::Anim, Val::Bool(false));
        let f = g.registry.get(card(&g, v)).unwrap().crew.unwrap();
        f(&mut g, vehicle, P0).unwrap();
        assert!(g.perm(vehicle).data.truthy(DataKey::Anim), "{v}: crewed twice");
        assert!(g.perm(ts[0]).tapped, "{v}: second tap stays tapped");
    }
}

// Rites: "At the beginning of your end step, if ... four or more creatures" rechecks after its response window (CR 603.4).
#[test]
fn rites_person_can_respond_and_drop_creature_count_below_four_before_resolution() {
    let mut g = game();
    let r = perm(&mut g, P0, RITES);
    for _ in 0..4 {
        token(&mut g, P0, 1);
    }
    hand(&mut g, P1, &["Lightning Bolt"]);
    pool(&mut g, P1, &[('R', 1)]);
    use std::sync::atomic::{AtomicBool, Ordering};
    let cast = Arc::new(AtomicBool::new(false));
    let cast2 = cast.clone();
    let h = person(&mut g, P1, move |req| {
        if req.kind == "priority" {
            if !cast2.swap(true, Ordering::SeqCst) {
                return Answer::Action(json!({"do":"cast","card":0}));
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        let i = req.choices.iter().position(|s| s.contains("Token") || s.contains("token")).unwrap_or(0);
        Answer::Pick(i)
    });
    end(&mut g, P0);
    assert!(cast.load(Ordering::SeqCst), "Rites gave priority");
    let n = g.player(P0).perms.iter().filter(|&&m| g.is_creature(m)).count();
    assert_eq!(n, 3, "Bolt must actually kill a creature; requests: {:?}; log: {:?}", h.asked(), g.log);
    assert!(g.perm(r).on_bf, "the intervening-if failed, so Rites must stay on its front face");
    assert!(g.player(P0).lands.is_empty());
}
// Rites/Atzal back faces are LAND, colorless, not enchantments; Leyline must not make them green/BG or all colors.
#[test]
fn rites_and_atzal_real_transforms_produce_only_lands() {
    for rites in [true, false] {
        let mut g = game();
        g.leyline_deck = true;
        perm(&mut g, P0, "Leyline of the Guildpact");
        let name = if rites { RITES } else { JOURNEY };
        if rites {
            perm(&mut g, P0, RITES);
            for _ in 0..4 {
                token(&mut g, P0, 1);
            }
            pass_person(&mut g, P2);
            end(&mut g, P0);
        } else {
            let host = perm(&mut g, P0, "Elvish Mystic");
            perm(&mut g, P0, JOURNEY);
            zones::die(&mut g, host, "destroy").unwrap();
        }
        let c = card(&g, name);
        let l = *g.player(P0).lands.iter().find(|&&l| g.perm(l).card() == c).unwrap();
        assert_eq!(chars::card_types(&g, l), Types::LAND);
        assert_eq!(chars::colors(&g, l), Colors::NONE);
        assert!(!g.is_creature(l));
    }
}

// Doomsday's selected pile order survives a scry: the specialized pile_scry branch is scry-only, never a gy arrival.
#[test]
fn f5_doomsday_pile_scry_preserves_selected_order_and_is_silent() {
    let mut g = table_with(&["thrasios", "yshtola"], 3, 40);
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    lands(&mut g, P0, "Underground Sea", 8, false);
    let cs = [card(&g, "Thassa's Oracle"), card(&g, "Demonic Consultation"), card(&g, "Preordain")];
    g.player_mut(P0).library = cs.to_vec();
    g.player_mut(P0).stats.insert("doomsday", 1);
    probe(&mut g);
    let (keep, bottom) = sim_core::impls::doomsday::pile_scry(&g, P0, 2).expect("winning pile has a scry plan");
    let mut expected = cs[..1].to_vec();
    expected.splice(0..0, bottom);
    expected.extend(keep.iter().rev().copied());
    sim_core::cardcode::scry(&mut g, P0, 2, false).unwrap();
    assert_eq!(g.player(P0).library, expected);
    assert!(seen().is_empty());
    assert!(g.player(P0).gy.is_empty());
}
// Ordinary EnterRule::Pay lands (Steam Vents: pay 2 life or tapped) must still use play_land_card's None arm.
#[test]
fn land_ordinary_pay_land_still_uses_original_none_arm() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Steam Vents"])[0];
    g.player_mut(P0).hand.clear();
    turn::play_land_card(&mut g, P0, c, "plays").unwrap();
    let l = g.player(P0).lands[0];
    assert!(!g.perm(l).tapped);
    assert_eq!(g.player(P0).life, 38);
}
// Both topdeck paths finish arranging the kept cards before emitting one arrival event (CR 603.3 / surveil).
#[test]
fn f5_ai_arrival_follows_rearrangement_and_tiny_empty_bin_has_no_event() {
    let mut g = game();
    probe(&mut g);
    lands(&mut g, P0, "Swamp", 8, false);
    let (titan, sw) = (card(&g, "Grave Titan"), card(&g, "Swamp"));
    g.player_mut(P0).library = vec![sw, titan, sw];
    sim_core::cardcode::scry(&mut g, P0, 9, true).unwrap();
    assert_eq!(g.player(P0).library, [titan]);
    assert_eq!(seen().len(), 1);
    assert_eq!((seen()[0].1.clone(), seen()[0].2), (vec![sw, sw], 1));
    clear_seen();
    sim_core::cardcode::scry(&mut g, P0, 1, true).unwrap();
    assert_eq!(g.player(P0).library, [titan]);
    assert!(seen().is_empty());
}
// Land types and produced colors reflect the back face and continuous effects, never the front-face spell types.
#[test]
fn land_type_and_mana_color_readers_obey_leyline_and_blood_moon() {
    let mut g = game();
    g.leyline_deck = true;
    let ley = perm(&mut g, P0, "Leyline of the Guildpact");
    let l = as_land(&mut g, "Hydroelectric Specimen // Hydroelectric Laboratory");
    assert_eq!(chars::land_types(&g, l), Colors::from_letters("WUBRG"));
    assert_eq!(sim_core::engine::mana::land_colors_now(&g, P0, l), Colors::from_letters("WUBRG"));
    zones::exile_perm(&mut g, ley).unwrap();
    assert_eq!(sim_core::engine::mana::land_colors_now(&g, P0, l), Colors::from_letters("U"));
    perm(&mut g, P1, "Blood Moon");
    assert_eq!(chars::land_types(&g, l), Colors::from_letters("R"));
    assert_eq!(sim_core::engine::mana::land_colors_now(&g, P0, l), Colors::from_letters("R"));
}

// Tinybones says "lose 1 life", not damage (CR 119.3 / 120.3); Solitary Confinement prevents damage only.
#[test]
fn tinybones_life_loss_is_not_prevented_by_solitary_confinement() {
    let mut g = game();
    perm(&mut g, P0, TINY);
    perm(&mut g, P0, "Solitary Confinement");
    g.player_mut(P1).discarded_turn = Some(g.turn_stamp());
    end(&mut g, P0);
    assert_eq!(g.player(P0).hand.len(), 1);
    assert_eq!(g.player(P0).life, 39, "losing life is not preventable damage");
}
// Phyrexian Unlife changes damage at <=0 to poison; Tinybones' direct loss of life must still reduce life, with no poison.
#[test]
#[ignore = "ADV3-001: Tinybones direct life loss is handled as damage"]
fn tinybones_life_loss_at_zero_is_not_poison_under_phyrexian_unlife() {
    let mut g = game();
    perm(&mut g, P0, TINY);
    perm(&mut g, P0, "Phyrexian Unlife");
    g.player_mut(P0).life = 0;
    g.player_mut(P1).discarded_turn = Some(g.turn_stamp());
    end(&mut g, P0);
    assert_eq!((g.player(P0).life, g.player(P0).poison), (-1, 0));
}
// Rest in Peace replaces library->graveyard too: a surveilled creature is exiled and never triggers Konrad (CR 614.6).
#[test]
#[ignore = "ADV3-003: surveil bypasses graveyard replacement and causes false Konrad damage"]
fn f5_rest_in_peace_surveil_exiles_and_does_not_generate_false_konrad_arrival() {
    let mut results = vec![];
    for human in [false, true] {
        let mut g = game();
        perm(&mut g, P0, "Rest in Peace");
        perm(&mut g, P1, "Syr Konrad, the Grim");
        lands(&mut g, P0, "Swamp", 8, false);
        // Dryad Arbor is both a creature card (Konrad) and an unwanted ninth land (AI).
        let c = card(&g, "Dryad Arbor");
        g.player_mut(P0).library = vec![c];
        if human {
            person(&mut g, P0, |r| {
                if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(1) }
            });
        } else {
            assert!(sim_core::ai::topdeck::desire(&g, P0, c) < sim_core::ai::topdeck::KEEP, "AI bins the test card");
        }
        sim_core::cardcode::scry(&mut g, P0, 1, true).unwrap();
        results.push((human, lives(&g), g.player(P0).gy.contains(&c), g.player(P0).exile.contains(&c)));
    }
    assert_eq!(results, [(false, (40, 40, 40), false, true), (true, (40, 40, 40), false, true)]);
}

// Glacial Chasm prevents damage, not Tinybones' "lose 1 life" (CR 119.3 / 120.3).
#[test]
#[ignore = "ADV3-001: Tinybones direct life loss is handled as damage"]
fn tinybones_direct_life_loss_ignores_glacial_chasm_damage_prevention() {
    let mut g = game();
    perm(&mut g, P0, TINY);
    lands(&mut g, P0, "Glacial Chasm", 1, false);
    g.player_mut(P1).discarded_turn = Some(g.turn_stamp());
    end(&mut g, P0);
    assert_eq!(g.player(P0).hand.len(), 1);
    assert_eq!(g.player(P0).life, 39);
}

fn arrival_ends_game(g: &mut Game, _src: Src, p: PlayerId, cs: &[CardId]) -> Res {
    assert_eq!(g.player(p).library.len(), 1, "kept card is back before the trigger can end the game");
    assert_eq!(cs.len(), 1);
    g.over = true;
    Ok(())
}
// Surveil finishes arranging the library before any resulting trigger can end the game (Doom Whisperer Oracle; CR 603.3).
#[test]
fn f5_game_ending_arrival_trigger_sees_whole_library_on_both_paths() {
    for human in [false, true] {
        let mut g = game();
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().cards_to_gy = Some(arrival_ends_game);
        g.registry = Arc::new(r);
        perm(&mut g, P1, "Sol Ring");
        lands(&mut g, P0, "Swamp", 8, false);
        let (keep, bin) = (card(&g, "Grave Titan"), card(&g, "Swamp"));
        g.player_mut(P0).library = vec![keep, bin];
        if human {
            person(&mut g, P0, |r| {
                if r.kind == "priority" {
                    Answer::Action(json!({"do":"pass"}))
                } else {
                    Answer::Pick(usize::from(r.prompt.contains("Swamp")))
                }
            });
        }
        sim_core::cardcode::scry(&mut g, P0, 2, true).unwrap();
        assert!(g.over);
        assert_eq!(g.player(P0).library, [keep]);
        assert_eq!(g.player(P0).gy, [bin]);
    }
}
