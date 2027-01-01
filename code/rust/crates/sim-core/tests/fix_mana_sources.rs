//! Mana sources that did not follow their Oracle text (2026-12-22 engine audit): shock and check lands put onto the
//! battlefield by the AI, Starting Town, Tarnished Citadel, Basalt Monolith, Paradise Mantle, Mox Amber, Wild Growth
//! and the other land Auras, Cryptolith Rite, City of Shadows and Eye of Ugin. For the AI and for a person.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::mana::{can_pay, cost_of, pay, total_mana};
use sim_core::engine::turn::{crack_fetch, play_land_card, step_start};
use sim_core::human::mana::{self, SourceInfo};
use sim_core::state::{DataKey, Step};

/// a game at P0's first main phase, hands empty, P0's identity all five colours
fn tbl() -> Game {
    let mut g = table(&["kefka", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    g.player_mut(P0).ident = Colors::from_letters("WUBRG");
    g
}

/// the same with a person at P0
fn person() -> Game {
    let mut g = tbl();
    seat(&mut g, P0, vec![]);
    g
}

fn life(g: &Game) -> i32 {
    g.player(P0).life
}

fn source(g: &Game, what: &str) -> Option<SourceInfo> {
    mana::sources(g, P0).into_iter().find(|x| x.name.contains(what))
}

fn tap(g: &mut Game, what: &str, colour: char) {
    let s = source(g, what).unwrap_or_else(|| panic!("no source {what:?} in {:?}", mana::sources(g, P0)));
    assert_eq!(mana::tap(g, P0, s.id as i64, Some(colour)).unwrap(), None, "{what}");
}

fn gy_has(g: &Game, name: &str) -> bool {
    g.player(P0).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

// ================================================================== 1. shock and check lands the AI fetches
/// the AI cracks a fetch land for the only card in its library
fn ai_fetches(g: &mut Game, fetch: &str, land: &str) -> PermId {
    let c = take(g, P0, land);
    g.player_mut(P0).library = vec![c];
    let f = lands(g, P0, fetch, 1, false)[0];
    crack_fetch(g, P0, f).unwrap();
    *g.player(P0).lands.iter().find(|&&l| g.perm(l).name == land).expect("the fetched land")
}

fn late(g: &mut Game) {
    g.player_mut(P0).turns = 10;
}

#[test]
fn a_fetched_shock_land_enters_tapped_when_the_ai_has_no_use_for_the_mana() {
    let mut g = tbl();
    late(&mut g);
    let l = ai_fetches(&mut g, "Polluted Delta", "Watery Grave");
    assert!(g.perm(l).tapped, "not paid for: it enters tapped");
    assert_eq!(life(&g), 39, "the fetch's 1 life only");
}

#[test]
fn a_fetched_shock_land_is_paid_for_when_the_ai_wants_the_mana() {
    // (a one-mana card the fetched land's own colours cast: a shock land is paid for when it buys a cast,
    // `engine::shock`, not for any card of mana value 1)
    for (name, spell) in [("Watery Grave", "Stitcher's Supplier"), ("Breeding Pool", "Llanowar Elves")] {
        let mut g = tbl();
        late(&mut g);
        hand(&mut g, P0, &[spell]);
        let l = ai_fetches(&mut g, "Polluted Delta", name);
        assert!(!g.perm(l).tapped, "{name}: paid for");
        assert_eq!(life(&g), 37, "{name}: 1 for the fetch, 2 for the land");
    }
}

#[test]
fn a_fetched_shock_land_is_not_paid_for_at_low_life() {
    let mut g = tbl();
    g.player_mut(P0).life = 8;
    hand(&mut g, P0, &["Stitcher's Supplier"]);
    let l = ai_fetches(&mut g, "Polluted Delta", "Watery Grave");
    assert!(g.perm(l).tapped);
    assert_eq!(life(&g), 7);
}

#[test]
fn a_fetched_check_land_needs_its_two_basics() {
    let mut g = tbl();
    let l = ai_fetches(&mut g, "Polluted Delta", "Sunken Hollow");
    assert!(g.perm(l).tapped, "no basic lands");
    let mut g = tbl();
    lands(&mut g, P0, "Island", 1, false);
    lands(&mut g, P0, "Swamp", 1, false);
    let l = ai_fetches(&mut g, "Polluted Delta", "Sunken Hollow");
    assert!(!g.perm(l).tapped, "two basic lands");
}

#[test]
fn a_person_fetching_a_check_land_gets_its_rule() {
    let mut g = person();
    let c = take(&mut g, P0, "Sunken Hollow");
    g.player_mut(P0).library = vec![c];
    let f = lands(&mut g, P0, "Polluted Delta", 1, false)[0];
    let i = g.player(P0).lands.iter().position(|&l| l == f).unwrap();
    main(&mut g, P0, vec![act(json!({"do": "use", "land": i})), by_text("search"), by_text("Sunken Hollow")]);
    let l = *g.player(P0).lands.iter().find(|&&l| g.perm(l).name == "Sunken Hollow").expect("fetched");
    assert!(g.perm(l).tapped);
}

/// a land put onto the battlefield by another card (Planar Bridge's path), not played and not fetched
#[test]
fn a_shock_land_put_onto_the_battlefield_enters_by_its_text() {
    let mut g = tbl();
    late(&mut g);
    let c = take(&mut g, P0, "Watery Grave");
    let l = sim_core::impls::kr_bridge::put_onto_battlefield(&mut g, P0, c).unwrap().unwrap();
    assert!(g.perm(l).tapped, "no use for the mana: not paid for");
    assert_eq!(life(&g), 40);
    for (answer, tapped, left) in [(true, false, 38), (false, true, 40)] {
        let mut g = tbl();
        seat(&mut g, P0, vec![pick(if answer { 0 } else { 1 })]); // "yes" / "no"
        let c = take(&mut g, P0, "Watery Grave");
        let l = sim_core::impls::kr_bridge::put_onto_battlefield(&mut g, P0, c).unwrap().unwrap();
        assert_eq!((g.perm(l).tapped, life(&g)), (tapped, left), "the person is asked");
    }
}

// ================================================================== 2. Starting Town
#[test]
fn starting_town_is_untapped_on_turns_one_to_three() {
    for (turn, tapped) in [(1, false), (3, false), (4, true), (9, true)] {
        let mut g = tbl();
        g.player_mut(P0).turns = turn;
        let c = take(&mut g, P0, "Starting Town");
        play_land_card(&mut g, P0, c, "plays").unwrap();
        assert_eq!(g.perm(g.player(P0).lands[0]).tapped, tapped, "turn {turn}");
    }
}

#[test]
fn starting_towns_coloured_mana_costs_the_ai_a_life_and_c_does_not() {
    let mut g = tbl();
    lands(&mut g, P0, "Starting Town", 1, false);
    assert!(pay(&mut g, P0, 1, "", false).unwrap().ok());
    assert_eq!(life(&g), 40, "{{C}} is free");
    let mut g = tbl();
    lands(&mut g, P0, "Starting Town", 1, false);
    assert!(pay(&mut g, P0, 0, "U", false).unwrap().ok());
    assert_eq!(life(&g), 39);
}

#[test]
fn starting_towns_coloured_mana_costs_a_person_a_life_and_c_does_not() {
    for (colour, left) in [('C', 40), ('W', 39)] {
        let mut g = person();
        lands(&mut g, P0, "Starting Town", 1, false);
        tap(&mut g, "Starting Town", colour);
        assert_eq!(life(&g), left, "{colour}");
    }
}

// ================================================================== 3. Tarnished Citadel
#[test]
fn tarnished_citadel_deals_three_for_a_colour_and_none_for_c() {
    let mut g = tbl();
    lands(&mut g, P0, "Tarnished Citadel", 1, false);
    assert!(pay(&mut g, P0, 1, "", false).unwrap().ok());
    assert_eq!(life(&g), 40, "{{C}}");
    let mut g = tbl();
    lands(&mut g, P0, "Tarnished Citadel", 1, false);
    assert!(pay(&mut g, P0, 0, "U", false).unwrap().ok());
    assert_eq!(life(&g), 37);
    let mut g = tbl();
    lands(&mut g, P0, "Tarnished Citadel", 1, false);
    assert!(pay(&mut g, P0, 0, "C", false).unwrap().ok(), "it pays a {{C}} pip");
    assert_eq!(life(&g), 40);
}

#[test]
fn the_ai_at_three_life_takes_only_c_from_the_citadel() {
    let mut g = tbl();
    g.player_mut(P0).life = 3;
    lands(&mut g, P0, "Tarnished Citadel", 1, false);
    assert!(!can_pay(&g, P0, 0, "U", false), "it would kill itself");
    assert!(can_pay(&g, P0, 1, "", false));
}

#[test]
fn a_persons_citadel_damage() {
    for (colour, left) in [('C', 40), ('B', 37)] {
        let mut g = person();
        lands(&mut g, P0, "Tarnished Citadel", 1, false);
        tap(&mut g, "Tarnished Citadel", colour);
        assert_eq!(life(&g), left, "{colour}");
    }
}

// ================================================================== 4. Basalt Monolith
#[test]
fn a_tapped_basalt_monolith_stays_tapped_in_the_untap_step() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Basalt Monolith");
    g.perm_mut(m).tapped = true;
    step_start(&mut g, P0).unwrap();
    assert!(g.perm(m).tapped);
}

#[test]
fn the_ai_pays_three_to_untap_basalt_monolith() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Basalt Monolith");
    g.perm_mut(m).tapped = true;
    let l = lands(&mut g, P0, "Island", 3, false);
    let mut o = sim_core::dsl::ability_options(&mut g, P0, false).unwrap();
    o.retain(|o| o.label.contains("Basalt Monolith"));
    assert_eq!(o.len(), 1, "one untap offered");
    let a = o[0].act.clone().unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P0, &a).unwrap());
    assert!(!g.perm(m).tapped);
    assert!(l.iter().all(|&x| g.perm(x).tapped), "{{3}}");
    let o = sim_core::dsl::ability_options(&mut g, P0, false).unwrap();
    assert!(o.iter().all(|o| !o.label.contains("Basalt Monolith")), "nothing to untap: not offered");
}

#[test]
fn a_person_untaps_basalt_monolith_for_three() {
    let mut g = person();
    let m = perm(&mut g, P0, "Basalt Monolith");
    g.perm_mut(m).tapped = true;
    pool(&mut g, P0, &[('C', 3)]);
    let i = g.player(P0).perms.iter().position(|&x| x == m).unwrap();
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": i})), by_text("untap")]);
    assert!(!g.perm(m).tapped);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn rings_and_a_tapped_basalt_need_five_mana_to_start_the_loop() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Basalt Monolith");
    perm(&mut g, P0, "Rings of Brighthearth");
    lands(&mut g, P0, "Island", 2, false);
    assert!(sim_core::impls::karn_engines::infinite_mana(&g, P0), "untapped: two more mana");
    g.perm_mut(m).tapped = true;
    assert!(!sim_core::impls::karn_engines::infinite_mana(&g, P0), "tapped: the {{3}} untap first");
    lands(&mut g, P0, "Island", 3, false);
    assert!(sim_core::impls::karn_engines::infinite_mana(&g, P0));
}

// ================================================================== 5. Paradise Mantle
#[test]
fn paradise_mantle_is_no_mana_source_by_itself() {
    let mut g = tbl();
    perm(&mut g, P0, "Paradise Mantle");
    assert_eq!(total_mana(&g, P0, false), 0);
    let mut g = person();
    perm(&mut g, P0, "Paradise Mantle");
    assert!(source(&g, "Paradise Mantle").is_none());
}

#[test]
fn the_ai_equips_paradise_mantle_and_taps_the_creature() {
    let mut g = tbl();
    let e = perm(&mut g, P0, "Paradise Mantle");
    let t = token(&mut g, P0, 1);
    lands(&mut g, P0, "Island", 1, false);
    let o = sim_core::dsl::equip_options(&g, P0);
    assert_eq!(o.len(), 1, "equip offered");
    let a = o[0].act.clone().unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P0, &a).unwrap());
    assert_eq!(g.perm(e).attached, Some(t));
    assert!(can_pay(&g, P0, 0, "B", false), "any colour from the creature");
    assert!(pay(&mut g, P0, 0, "B", false).unwrap().ok());
    assert!(g.perm(t).tapped && !g.perm(e).tapped);
}

#[test]
fn a_summoning_sick_creature_with_the_mantle_makes_no_mana() {
    let mut g = tbl();
    let e = perm(&mut g, P0, "Paradise Mantle");
    let t = token(&mut g, P0, 1);
    g.perm_mut(t).sick = true;
    g.perm_mut(e).attached = Some(t);
    assert_eq!(total_mana(&g, P0, false), 0);
}

#[test]
fn a_person_equips_paradise_mantle_and_taps_the_creature() {
    let mut g = person();
    let e = perm(&mut g, P0, "Paradise Mantle");
    let t = token(&mut g, P0, 1);
    pool(&mut g, P0, &[('C', 1)]);
    let i = g.player(P0).perms.iter().position(|&x| x == e).unwrap();
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": i})), by_text("quip"), pick(0)]);
    assert_eq!(g.perm(e).attached, Some(t));
    pool(&mut g, P0, &[]);
    let s = mana::sources(&g, P0);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].colours, "WUBRG");
    assert_eq!(mana::tap(&mut g, P0, s[0].id as i64, Some('R')).unwrap(), None);
    assert_eq!(pool_text(&g, P0), "{R}");
    assert!(g.perm(t).tapped && !g.perm(e).tapped);
}

// ================================================================== 6. Mox Amber
#[test]
fn mox_amber_makes_only_the_colours_of_your_legends() {
    let mut g = tbl();
    perm(&mut g, P0, "Mox Amber");
    assert_eq!(total_mana(&g, P0, false), 0, "no legend");
    perm(&mut g, P0, "Ragavan, Nimble Pilferer");
    assert!(can_pay(&g, P0, 0, "R", false));
    assert!(!can_pay(&g, P0, 0, "U", false), "Ragavan is red only");
}

#[test]
fn mox_amber_with_a_colorless_legend_makes_nothing() {
    let mut g = tbl();
    perm(&mut g, P0, "Mox Amber");
    perm(&mut g, P0, "Kozilek, Butcher of Truth");
    assert_eq!(total_mana(&g, P0, false), 0);
}

#[test]
fn a_persons_mox_amber_colours() {
    let mut g = person();
    perm(&mut g, P0, "Mox Amber");
    assert!(source(&g, "Mox Amber").is_none(), "no legend");
    perm(&mut g, P0, "Ragavan, Nimble Pilferer");
    assert_eq!(source(&g, "Mox Amber").expect("on with Ragavan").colours, "R");
}

// ================================================================== 7. Wild Growth and the other land Auras
/// cast an Aura the AI's way; the land it went on
fn ai_enchants(g: &mut Game, name: &str) -> (PermId, PermId) {
    let c = hand(g, P0, &[name])[0];
    sim_core::engine::cast::cast_card(g, P0, c, "hand", sim_core::state::Ctx::default()).unwrap();
    let a = perms_named(g, P0, name)[0];
    (a, g.perm(a).attached.expect("attached"))
}

#[test]
fn wild_growth_goes_on_a_land_that_then_makes_one_more_green() {
    let mut g = tbl();
    let l = lands(&mut g, P0, "Island", 1, false)[0];
    let (_a, host) = ai_enchants(&mut g, "Wild Growth");
    assert_eq!(host, l);
    step_start(&mut g, P0).unwrap();
    assert_eq!(total_mana(&g, P0, false), 2, "one land, two mana");
    assert!(can_pay(&g, P0, 0, "UG", false));
    assert!(pay(&mut g, P0, 0, "G", false).unwrap().ok());
    assert!(g.perm(l).tapped, "the Aura's mana comes from tapping the land");
    assert_eq!(total_mana(&g, P0, false), 1, "the {{U}} floats");
}

#[test]
fn a_tapped_land_makes_no_aura_mana() {
    let mut g = tbl();
    let l = lands(&mut g, P0, "Island", 1, false)[0];
    ai_enchants(&mut g, "Wild Growth");
    g.player_mut(P0).mana.clear();
    g.perm_mut(l).tapped = true;
    assert_eq!(total_mana(&g, P0, false), 0);
}

#[test]
fn wild_growth_leaves_with_its_land() {
    let mut g = tbl();
    let l = lands(&mut g, P0, "Forest", 1, false)[0];
    ai_enchants(&mut g, "Wild Growth");
    sim_core::engine::turn::remove_land(&mut g, P0, l, Some(sim_core::engine::zones::Zone::Gy));
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(perms_named(&g, P0, "Wild Growth").is_empty());
    assert!(gy_has(&g, "Wild Growth"));
}

#[test]
fn wild_growth_needs_a_land() {
    let mut g = tbl();
    let c = hand(&mut g, P0, &["Wild Growth"])[0];
    assert!(!sim_core::impls::common::cast_host_available(&g, P0, c));
}

#[test]
fn a_person_chooses_the_land_for_wild_growth_and_taps_it_for_both() {
    let mut g = person();
    let a = lands(&mut g, P0, "Island", 1, false)[0];
    let b = lands(&mut g, P0, "Swamp", 1, false)[0];
    hand(&mut g, P0, &["Wild Growth"]);
    pool(&mut g, P0, &[('G', 1)]);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("Swamp")]);
    let wg = perms_named(&g, P0, "Wild Growth")[0];
    assert_eq!(g.perm(wg).attached, Some(b));
    g.player_mut(P0).pool = Default::default();
    let s = source(&g, "Swamp").expect("the Swamp");
    assert_eq!(s.amount, 2, "{s:?}");
    assert!(s.name.contains("Wild Growth"), "{}", s.name);
    tap(&mut g, "Swamp", 'B');
    assert_eq!(pool_text(&g, P0), "{B}{G}");
    assert!(g.perm(b).tapped && !g.perm(a).tapped);
}

#[test]
fn utopia_sprawl_goes_on_a_forest_only() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 1, false);
    let c = hand(&mut g, P0, &["Utopia Sprawl"])[0];
    assert!(!sim_core::impls::common::cast_host_available(&g, P0, c), "no Forest");
    let f = lands(&mut g, P0, "Forest", 1, false)[0];
    sim_core::engine::cast::cast_card(&mut g, P0, c, "hand", sim_core::state::Ctx::default()).unwrap();
    let a = perms_named(&g, P0, "Utopia Sprawl")[0];
    assert_eq!(g.perm(a).attached, Some(f));
    step_start(&mut g, P0).unwrap();
    assert_eq!(total_mana(&g, P0, false), 3, "Island 1, the Forest 2");
}

#[test]
fn a_person_chooses_utopia_sprawls_colour() {
    let mut g = person();
    let f = lands(&mut g, P0, "Forest", 1, false)[0];
    hand(&mut g, P0, &["Utopia Sprawl"]);
    pool(&mut g, P0, &[('G', 1)]);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("Forest"), by_text("red")]);
    let a = perms_named(&g, P0, "Utopia Sprawl")[0];
    assert_eq!(g.perm(a).attached, Some(f));
    g.player_mut(P0).pool = Default::default();
    tap(&mut g, "Forest", 'G');
    assert_eq!(pool_text(&g, P0), "{R}{G}");
}

#[test]
fn fertile_ground_overgrowth_and_elvish_guidance_add_to_their_land() {
    for (name, extra) in [("Fertile Ground", 1), ("Overgrowth", 2), ("Elvish Guidance", 2)] {
        let mut g = tbl();
        lands(&mut g, P0, "Island", 1, false);
        if name == "Elvish Guidance" {
            perm(&mut g, P0, "Llanowar Elves");
            perm(&mut g, P0, "Elvish Mystic");
        }
        let before = total_mana(&g, P0, false);
        ai_enchants(&mut g, name);
        step_start(&mut g, P0).unwrap();
        assert_eq!(total_mana(&g, P0, false), before + extra, "{name}");
    }
}

#[test]
fn abundant_growth_gives_its_land_any_colour_and_no_more_mana() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 1, false);
    ai_enchants(&mut g, "Abundant Growth");
    assert_eq!(g.player(P0).hand.len(), 1, "and it draws a card");
    step_start(&mut g, P0).unwrap();
    assert_eq!(total_mana(&g, P0, false), 1);
    assert!(can_pay(&g, P0, 0, "R", false));
}

// ================================================================== 8. Cryptolith Rite
#[test]
fn with_cryptolith_rite_an_attacker_taps_for_mana() {
    let mut g = tbl();
    perm(&mut g, P0, "Cryptolith Rite");
    let t = token(&mut g, P0, 3);
    assert_eq!(total_mana(&g, P0, false), 1);
    assert!(pay(&mut g, P0, 0, "B", false).unwrap().ok());
    assert!(g.perm(t).tapped);
}

#[test]
fn cryptolith_rite_respects_summoning_sickness() {
    let mut g = tbl();
    perm(&mut g, P0, "Cryptolith Rite");
    let t = token(&mut g, P0, 3);
    g.perm_mut(t).sick = true;
    assert_eq!(total_mana(&g, P0, false), 0);
}

#[test]
fn the_ai_taps_lands_before_an_attacker_and_the_smallest_attacker_first() {
    let mut g = tbl();
    perm(&mut g, P0, "Cryptolith Rite");
    let big = token(&mut g, P0, 5);
    let small = token(&mut g, P0, 1);
    let l = lands(&mut g, P0, "Forest", 1, false)[0];
    assert!(pay(&mut g, P0, 0, "G", false).unwrap().ok());
    assert!(g.perm(l).tapped && !g.perm(big).tapped && !g.perm(small).tapped);
    assert!(pay(&mut g, P0, 1, "", false).unwrap().ok());
    assert!(g.perm(small).tapped && !g.perm(big).tapped);
}

#[test]
fn a_persons_creatures_under_cryptolith_rite() {
    let mut g = person();
    perm(&mut g, P0, "Cryptolith Rite");
    let t = token(&mut g, P0, 3);
    let s = mana::sources(&g, P0);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].colours, "WUBRG");
    assert_eq!(mana::tap(&mut g, P0, s[0].id as i64, Some('U')).unwrap(), None);
    assert!(g.perm(t).tapped);
}

// ================================================================== 9. City of Shadows and Eye of Ugin
fn counters(g: &Game, l: PermId) -> i64 {
    g.perm(l).data.int(DataKey::Counters)
}

#[test]
fn city_of_shadows_makes_c_only_for_its_storage_counters() {
    let mut g = tbl();
    let l = lands(&mut g, P0, "City of Shadows", 1, false)[0];
    assert_eq!(total_mana(&g, P0, false), 0, "no counters");
    g.perm_mut(l).data.set(DataKey::Counters, sim_core::state::Val::Int(3));
    assert_eq!(total_mana(&g, P0, false), 3);
    assert!(can_pay(&g, P0, 1, "CC", false));
}

#[test]
fn the_ai_exiles_a_creature_for_a_storage_counter() {
    let mut g = tbl();
    let l = lands(&mut g, P0, "City of Shadows", 1, false)[0];
    let t = token(&mut g, P0, 1);
    let o = sim_core::cardcode::land_options(&mut g, P0, Some(true)).unwrap();
    let o = o.iter().find(|o| o.label.contains("storage counter")).expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(t).on_bf);
    assert_eq!(counters(&g, l), 1);
    assert!(g.perm(l).tapped, "{{T}} is part of the cost");
}

#[test]
fn a_person_exiles_a_creature_for_a_storage_counter() {
    let mut g = person();
    let l = lands(&mut g, P0, "City of Shadows", 1, false)[0];
    let t = token(&mut g, P0, 1);
    main(&mut g, P0, vec![act(json!({"do": "use", "land": 0})), by_text("storage"), pick(0)]);
    assert!(!g.perm(t).on_bf);
    assert_eq!(counters(&g, l), 1);
}

#[test]
fn eye_of_ugin_makes_no_mana() {
    let mut g = tbl();
    lands(&mut g, P0, "Eye of Ugin", 1, false);
    assert_eq!(total_mana(&g, P0, false), 0);
    let mut g = person();
    lands(&mut g, P0, "Eye of Ugin", 1, false);
    assert!(source(&g, "Eye of Ugin").is_none());
}

#[test]
fn eye_of_ugin_makes_colorless_eldrazi_spells_cheaper() {
    let mut g = tbl();
    let seer = card(&g, "Thought-Knot Seer");
    let ragavan = card(&g, "Ragavan, Nimble Pilferer");
    let ring = card(&g, "Sol Ring");
    assert_eq!(cost_of(&g, P0, seer), (3, "C".to_string()));
    lands(&mut g, P0, "Eye of Ugin", 1, false);
    assert_eq!(cost_of(&g, P0, seer), (1, "C".to_string()));
    assert_eq!(cost_of(&g, P0, ragavan), (0, "R".to_string()));
    assert_eq!(cost_of(&g, P0, ring), (1, String::new()), "not an Eldrazi");
}

/// Eye of Ugin, seven other lands and a library of a coloured creature and a colorless one
fn eye() -> (Game, PermId) {
    let mut g = tbl();
    let e = lands(&mut g, P0, "Eye of Ugin", 1, false)[0];
    lands(&mut g, P0, "Wastes", 7, false);
    let a = take(&mut g, P0, "Llanowar Elves");
    let b = take(&mut g, P0, "Thought-Knot Seer");
    g.player_mut(P0).library = vec![a, b];
    (g, e)
}

fn in_hand(g: &Game, name: &str) -> bool {
    g.player(P0).hand.iter().any(|&c| &*g.db.get(c).name == name)
}

#[test]
fn the_ais_eye_of_ugin_finds_a_colorless_creature() {
    let (mut g, e) = eye();
    let o = sim_core::dsl::ability_options(&mut g, P0, true).unwrap();
    assert_eq!(o.len(), 1, "the {{7}} search");
    assert!(sim_core::ai::act::perform(&mut g, P0, o[0].act.as_ref().unwrap()).unwrap());
    assert!(in_hand(&g, "Thought-Knot Seer"));
    assert!(!in_hand(&g, "Llanowar Elves"));
    assert!(g.perm(e).tapped);
}

#[test]
fn a_person_uses_eye_of_ugins_search() {
    let (mut g, e) = eye();
    seat(&mut g, P0, vec![]);
    pool(&mut g, P0, &[('C', 7)]);
    main(&mut g, P0, vec![act(json!({"do": "use", "land": 0})), by_text("search"), by_text("Thought-Knot")]);
    assert!(in_hand(&g, "Thought-Knot Seer"));
    assert!(g.perm(e).tapped);
}

// ================================================================== 2. the planner, bonus mana, life and attacks
use sim_core::engine::turn::continue_turn;

/// Kinnan: one more mana of a type the nonland permanent produced; the pips it can pay
#[test]
fn kinnans_extra_is_of_a_type_the_permanent_produced() {
    let mut g = tbl();
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    perm(&mut g, P0, "Birds of Paradise");
    assert!(can_pay(&g, P0, 0, "UU", false), "the same colour twice");
    assert!(!can_pay(&g, P0, 0, "UB", false), "not two colours");
    let mut g = tbl();
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    perm(&mut g, P0, "Sol Ring");
    assert!(can_pay(&g, P0, 0, "CCC", false), "Sol Ring makes three colourless");
    assert!(!can_pay(&g, P0, 0, "G", false));
}

/// Badgermole Cub: {G} more for a creature tapped for mana, whatever colour the creature made
#[test]
fn badgermole_cubs_extra_is_green() {
    let mut g = tbl();
    perm(&mut g, P0, "Badgermole Cub");
    perm(&mut g, P0, "Birds of Paradise");
    assert!(can_pay(&g, P0, 0, "UG", false));
    assert!(!can_pay(&g, P0, 0, "UU", false), "the extra is green");
    assert_eq!(total_mana(&g, P0, false), 2);
}

/// Nyxbloom Ancient triples what the permanent makes; Crypt Ghast's {B} is added as it was
#[test]
fn nyxbloom_triples_the_land_and_not_crypt_ghasts_extra() {
    let mut g = tbl();
    lands(&mut g, P0, "Swamp", 1, false);
    perm(&mut g, P0, "Crypt Ghast");
    perm(&mut g, P0, "Nyxbloom Ancient");
    assert_eq!(total_mana(&g, P0, false), 4);
}

/// the colour-sources of a Talisman, a pain land and Voldaren Estate: their {C} is free and pays a {C} pip
#[test]
fn painless_colourless_of_a_source_that_can_also_hurt() {
    for name in ["Talisman of Dominance", "Underground River", "Voldaren Estate"] {
        for person_seat in [false, true] {
            let mut g = tbl();
            g.player_mut(P0).life = 1;
            if name.starts_with("Talisman") {
                perm(&mut g, P0, name);
            } else {
                lands(&mut g, P0, name, 1, false);
            }
            if person_seat {
                seat(&mut g, P0, vec![]);
                assert!(mana::tap_to_pay(&mut g, P0, 0, "C").unwrap(), "{name}: person");
            } else {
                assert!(pay(&mut g, P0, 0, "C", false).unwrap().ok(), "{name}: AI");
            }
            assert_eq!(life(&g), 1, "{name}");
        }
    }
}

/// under Blood Moon a land with a {C} of its own is a Mountain: no {C}, no pain
#[test]
fn a_nonbasic_land_under_blood_moon_has_no_colourless() {
    for name in ["Underground River", "Grand Coliseum"] {
        let mut g = tbl();
        lands(&mut g, P0, name, 1, false);
        perm(&mut g, P1, "Blood Moon");
        assert!(!can_pay(&g, P0, 0, "C", false), "{name}: AI");
        seat(&mut g, P0, vec![]);
        assert!(!source(&g, name).unwrap().colours.contains('C'), "{name}: person");
        assert!(mana::tap_to_pay(&mut g, P0, 0, "R").unwrap(), "{name}");
        assert_eq!(g.player(P0).life, 40, "{name}");
    }
}

/// a restricted land that is lent any colour gives it unrestricted, to the AI and to a person
#[test]
fn a_restricted_lands_lent_colour_has_no_restriction() {
    for name in ["Eldrazi Temple", "Mishra's Workshop", "Shrine of the Forsaken Gods"] {
        let mut g = tbl();
        lands(&mut g, P0, name, 1, false);
        perm(&mut g, P0, "Chromatic Lantern");
        assert!(can_pay(&g, P0, 1, "U", false), "{name}: AI, the Lantern's one beside the land's");
        seat(&mut g, P0, vec![]);
        assert!(mana::tap_to_pay(&mut g, P0, 0, "U").unwrap(), "{name}: person");
        assert!(mana::pool_can_pay(&g, P0, 0, "U"), "{name}");
    }
}

/// an animated land is one of the lands its controller controls (Temple of the False God's five)
#[test]
fn an_animated_land_counts_as_a_land_controlled() {
    let mut g = tbl();
    lands(&mut g, P0, "Temple of the False God", 1, false);
    let m = lands(&mut g, P0, "Mutavault", 1, false)[0];
    lands(&mut g, P0, "Swamp", 3, false);
    let before = total_mana(&g, P0, false);
    sim_core::impls::lands::animate(&mut g, P0, m, 2, 2, &[], false);
    assert_eq!(total_mana(&g, P0, false), before);
}

/// life paid is doubled by an opponent's Bloodletter of Aclazotz on its controller's turn: the AI does not pay itself to
/// death, and takes the painless source when there is one
#[test]
fn a_doubled_life_cost_is_counted() {
    let mut g = tbl();
    g.active = Some(P1);
    lands(&mut g, P0, "Mana Confluence", 1, false);
    perm(&mut g, P1, "Bloodletter of Aclazotz");
    g.player_mut(P0).life = 2;
    assert!(!can_pay(&g, P0, 0, "U", false), "1 paid is 2 lost");
    lands(&mut g, P0, "Island", 1, false);
    assert!(pay(&mut g, P0, 0, "U", false).unwrap().ok());
    assert_eq!(life(&g), 2);
}

/// Arcane Omens pays life for more colours only while the AI lives, and the colours paid are the X
#[test]
fn arcane_omens_pays_the_most_colours_it_can_live_through() {
    let mut g = tbl();
    lands(&mut g, P0, "Swamp", 4, false);
    lands(&mut g, P0, "Mana Confluence", 1, false);
    lands(&mut g, P0, "Forest", 1, false);
    let c = hand(&mut g, P0, &["Arcane Omens"])[0];
    hand(&mut g, P1, &["Island", "Island", "Sol Ring", "Brainstorm"]);
    let o = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    let omens = o.iter().find(|o| o.label.contains("Arcane Omens")).expect("offered");
    assert_eq!(omens.label, "Arcane Omens (X=3)", "black, green and one paid for");
    assert!(sim_core::ai::act::perform(&mut g, P0, omens.act.as_ref().unwrap()).unwrap());
    assert!(!g.player(P0).hand.contains(&c));
    assert_eq!(life(&g), 39);
}

/// P0's turn from its first main phase on, no land drop left: is P1 alive at the end?
fn p1_lives(g: &mut Game) -> bool {
    g.player_mut(P0).land_turn = g.player(P0).turns as i32;
    continue_turn(g, P0, Step::Main1).unwrap();
    g.player(P1).alive
}

/// an attack that kills by poison counters already there, or past blockers, is not tapped away for another play
#[test]
fn a_lethal_attack_by_poison_or_past_two_blockers_is_kept() {
    // Ichorclaw-style: a toxic creature and seven poison counters
    let mut g = tbl();
    late(&mut g);
    perm(&mut g, P0, "Cryptolith Rite");
    perm(&mut g, P0, "Blighted Agent");
    g.player_mut(P1).poison = 9;
    hand(&mut g, P0, &["Llanowar Elves"]);
    assert!(!p1_lives(&mut g), "one infect damage kills");
    // five 2/2s, two 1/1 blockers, 6 life: all of the three that get through are needed
    let mut g = tbl();
    late(&mut g);
    perm(&mut g, P0, "Cryptolith Rite");
    for _ in 0..5 {
        token(&mut g, P0, 2);
    }
    token(&mut g, P1, 1);
    token(&mut g, P1, 1);
    g.player_mut(P1).life = 6;
    hand(&mut g, P0, &["Archon of Emeria"]);
    assert!(!p1_lives(&mut g), "three unblocked attackers kill");
}
