//! Adversarial tests for the mana-source fixes of 2026-12-22 (fix-mana-sources): how lands enter, land Auras, lent mana
//! abilities, pain lands, Basalt Monolith, Mox Amber, City of Shadows and Eye of Ugin, for the AI and for a person.
//! A test marked `#[ignore = "adv: ..., open"]` fails today and shows a defect; the others are attacks that held.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::life::check_state;
use sim_core::engine::mana::{can_pay, cost_of, mana_units, next_turn_mana, pay, total_mana, units_after_cast};
use sim_core::engine::turn::{crack_fetch, enter_token_land_copy, remove_land};
use sim_core::engine::zones::Zone;
use sim_core::human::mana::{self, SourceInfo};
use sim_core::state::{DataKey, Step, Val};

/// a game at P0's first main phase on a late turn, hands empty, P0's identity all five colours
fn tbl() -> Game {
    let mut g = table(&["kefka", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters("WUBRG");
    g.player_mut(P0).turns = 10;
    g
}

fn person() -> Game {
    let mut g = tbl();
    seat(&mut g, P0, vec![]);
    g
}

fn life(g: &Game) -> i32 {
    g.player(P0).life
}

fn total(g: &Game) -> u32 {
    total_mana(g, P0, false)
}

fn can(g: &Game, generic: u32, pips: &str) -> bool {
    can_pay(g, P0, generic, pips, false)
}

fn pays(g: &mut Game, generic: u32, pips: &str) -> bool {
    pay(g, P0, generic, pips, false).unwrap()
}

fn land(g: &mut Game, name: &str) -> PermId {
    lands(g, P0, name, 1, false)[0]
}

fn source(g: &Game, what: &str) -> Option<SourceInfo> {
    mana::sources(g, P0).into_iter().find(|x| x.name.contains(what))
}

fn tap(g: &mut Game, what: &str, colour: char) {
    let s = source(g, what).unwrap_or_else(|| panic!("no source {what:?} in {:?}", mana::sources(g, P0)));
    assert_eq!(mana::tap(g, P0, s.id as i64, Some(colour)).unwrap(), None, "{what}");
}

/// Aura `name` of p's put on land (or artifact) l
fn aura_of(g: &mut Game, p: PlayerId, name: &str, l: PermId) -> PermId {
    // a throwaway Forest and Sol Ring give the Aura a host to enter on, whatever its real one is
    let spare = lands(g, p, "Forest", 1, true)[0];
    let ring = perm(g, p, "Sol Ring");
    let a = perm(g, p, name);
    assert!(g.perm(a).on_bf, "{name} entered");
    g.perm_mut(a).attached = Some(l);
    remove_land(g, p, spare, None);
    g.player_mut(p).perms.retain(|&m| m != ring);
    g.perm_mut(ring).on_bf = false;
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    a
}

fn aura(g: &mut Game, name: &str, l: PermId) -> PermId {
    aura_of(g, P0, name, l)
}

fn on_lands(g: &Game, name: &str) -> PermId {
    *g.player(P0).lands.iter().rev().find(|&&l| g.perm(l).name == name).unwrap_or_else(|| panic!("{name} entered"))
}

fn ai_fetches(g: &mut Game, land_name: &str) -> PermId {
    let c = take(g, P0, land_name);
    g.player_mut(P0).library = vec![c];
    let f = land(g, "Polluted Delta");
    crack_fetch(g, P0, f).unwrap();
    on_lands(g, land_name)
}

// ================================================================== 1. lands entering
/// The AI has no use for the mana (empty hand, late turn): a shock land it does not pay for must be tapped
fn entered_by_its_text(g: &Game, name: &str) -> Result<(), String> {
    let l = on_lands(g, name);
    match (g.perm(l).tapped, life(g)) {
        (true, 40) | (false, 38) => Ok(()),
        (t, n) => Err(format!("{name}: tapped {t}, life {n}")),
    }
}

#[test]
#[ignore = "adv: Knight of the White Orchid's land enters untapped for free, open"]
fn knight_of_the_white_orchids_shock_land_enters_by_its_text() {
    let mut g = tbl();
    lands(&mut g, P1, "Island", 3, false);
    let c = take(&mut g, P0, "Hallowed Fountain");
    g.player_mut(P0).library = vec![c];
    perm(&mut g, P0, "Knight of the White Orchid");
    entered_by_its_text(&g, "Hallowed Fountain").unwrap();
}

#[test]
#[ignore = "adv: Coiling Oracle's land enters untapped for free, open"]
fn coiling_oracles_shock_land_enters_by_its_text() {
    let mut g = tbl();
    let c = take(&mut g, P0, "Watery Grave");
    g.player_mut(P0).library.push(c);
    perm(&mut g, P0, "Coiling Oracle");
    entered_by_its_text(&g, "Watery Grave").unwrap();
}

#[test]
#[ignore = "adv: Titania's land enters untapped for free, open"]
fn titanias_shock_land_enters_by_its_text() {
    let mut g = tbl();
    g.player_mut(P0).key = "titania"; // the deck's own code (impls/titania.rs)
    let c = take(&mut g, P0, "Watery Grave");
    g.player_mut(P0).gy = vec![c];
    perm(&mut g, P0, "Titania, Protector of Argoth");
    entered_by_its_text(&g, "Watery Grave").unwrap();
}

#[test]
#[ignore = "adv: Titania's land enters untapped whatever it says, open"]
fn titanias_check_land_enters_by_its_text() {
    let mut g = tbl();
    g.player_mut(P0).key = "titania";
    let c = take(&mut g, P0, "Sunken Hollow");
    g.player_mut(P0).gy = vec![c];
    perm(&mut g, P0, "Titania, Protector of Argoth");
    let l = on_lands(&g, "Sunken Hollow");
    assert!(g.perm(l).tapped, "no two basic lands");
}

/// Astral Dragon's token copy of a shock land: "as this land enters, you may pay 2 life"
#[test]
#[ignore = "adv: a token copy of a shock land enters untapped for free, open"]
fn a_token_copy_of_a_shock_land_enters_by_its_text() {
    let mut g = tbl();
    g.player_mut(P0).turns = 1; // the AI pays on early turns
    let c = card(&g, "Watery Grave");
    enter_token_land_copy(&mut g, P0, c, Default::default()).unwrap();
    entered_by_its_text(&g, "Watery Grave").unwrap();
}

#[test]
fn an_opposing_thalia_taps_a_fetched_shock_land_and_nothing_is_paid() {
    for human in [false, true] {
        let mut g = tbl();
        g.player_mut(P0).turns = 1;
        perm(&mut g, P1, "Thalia, Heretic Cathar");
        let c = take(&mut g, P0, "Watery Grave");
        if human {
            seat(&mut g, P0, vec![]); // no question is expected
        }
        let l = sim_core::impls::kr_bridge::put_onto_battlefield(&mut g, P0, c).unwrap().unwrap();
        assert_eq!((g.perm(l).tapped, life(&g)), (true, 40), "human {human}");
    }
}

#[test]
fn under_blood_moon_shock_and_check_lands_enter_untapped_for_nothing() {
    for name in ["Watery Grave", "Sunken Hollow", "Starting Town"] {
        let mut g = tbl();
        perm(&mut g, P1, "Blood Moon");
        let c = take(&mut g, P0, name);
        let l = sim_core::impls::kr_bridge::put_onto_battlefield(&mut g, P0, c).unwrap().unwrap();
        assert_eq!((g.perm(l).tapped, life(&g)), (false, 40), "{name}");
        assert!(can(&g, 0, "R") && !can(&g, 0, "U"), "{name} is a Mountain");
    }
}

#[test]
fn spelunking_makes_a_fetched_shock_land_free() {
    let mut g = tbl();
    g.player_mut(P0).turns = 1;
    perm(&mut g, P0, "Spelunking");
    let l = ai_fetches(&mut g, "Watery Grave");
    assert_eq!((g.perm(l).tapped, life(&g)), (false, 39), "the fetch's 1 life only");
}

#[test]
fn locked_life_pays_for_no_shock_land() {
    for human in [false, true] {
        let mut g = tbl();
        g.player_mut(P0).turns = 1;
        g.player_mut(P0).life_locked = true;
        if human {
            seat(&mut g, P0, vec![]);
        }
        let c = take(&mut g, P0, "Watery Grave");
        let l = sim_core::impls::kr_bridge::put_onto_battlefield(&mut g, P0, c).unwrap().unwrap();
        assert_eq!((g.perm(l).tapped, life(&g)), (true, 40), "human {human}");
    }
}

#[test]
fn a_person_at_one_life_is_not_offered_the_shock_payment() {
    let mut g = tbl();
    g.player_mut(P0).life = 1;
    seat(&mut g, P0, vec![]);
    let c = take(&mut g, P0, "Watery Grave");
    let l = sim_core::impls::kr_bridge::put_onto_battlefield(&mut g, P0, c).unwrap().unwrap();
    assert_eq!((g.perm(l).tapped, life(&g)), (true, 1));
}

#[test]
fn a_check_land_sees_urborg_and_yavimaya_only_as_types_not_basics() {
    // Sunken Hollow wants two basic lands: Urborg makes no land basic
    let mut g = tbl();
    lands(&mut g, P0, "Urborg, Tomb of Yawgmoth", 1, false);
    lands(&mut g, P0, "Command Tower", 1, false);
    let l = ai_fetches(&mut g, "Sunken Hollow");
    assert!(g.perm(l).tapped);
}

#[test]
fn starting_town_put_in_on_an_opponents_turn_is_tapped() {
    let mut g = tbl();
    g.player_mut(P0).turns = 2;
    g.active = Some(P1);
    let c = take(&mut g, P0, "Starting Town");
    let l = sim_core::impls::kr_bridge::put_onto_battlefield(&mut g, P0, c).unwrap().unwrap();
    assert!(g.perm(l).tapped, "it is not your turn");
}

// ================================================================== 2. pain lands
#[test]
#[ignore = "adv: the AI kills itself with two pain lands in one payment, open"]
fn two_citadels_do_not_kill_the_ai_at_four_life() {
    let mut g = tbl();
    g.player_mut(P0).life = 4;
    lands(&mut g, P0, "Tarnished Citadel", 2, false);
    let ok = pays(&mut g, 0, "UU");
    assert!(life(&g) > 0, "paid {ok}, life {}", life(&g));
}

#[test]
#[ignore = "adv: the AI pays its last life with two Starting Towns, open"]
fn two_starting_towns_do_not_kill_the_ai_at_two_life() {
    let mut g = tbl();
    g.player_mut(P0).life = 2;
    lands(&mut g, P0, "Starting Town", 2, false);
    let ok = pays(&mut g, 0, "UU");
    assert!(life(&g) > 0, "paid {ok}, life {}", life(&g));
}

/// Urborg gives the Citadel "{T}: Add {B}", which deals no damage
#[test]
#[ignore = "adv: the AI at 3 life dies to Urborg's {B} from Tarnished Citadel, open"]
fn urborgs_black_from_the_citadel_is_painless() {
    let mut g = tbl();
    g.player_mut(P0).life = 3;
    land(&mut g, "Tarnished Citadel");
    let u = land(&mut g, "Urborg, Tomb of Yawgmoth");
    g.perm_mut(u).tapped = true;
    assert!(can(&g, 0, "B"), "the granted ability");
    assert!(pays(&mut g, 0, "B"));
    assert_eq!(life(&g), 3, "no damage from Urborg's ability");
}

#[test]
#[ignore = "adv: a person pays the pain for Urborg's {B}, open"]
fn a_persons_urborg_black_from_the_citadel_is_painless() {
    let mut g = person();
    land(&mut g, "Tarnished Citadel");
    let u = land(&mut g, "Urborg, Tomb of Yawgmoth");
    g.perm_mut(u).tapped = true;
    tap(&mut g, "Tarnished Citadel", 'B');
    assert_eq!(life(&g), 40);
}

#[test]
#[ignore = "adv: a pain land's lent any-colour ability is lost at low life and hurts, open"]
fn a_lantern_or_abundant_growth_makes_the_citadels_colours_painless() {
    for name in ["Chromatic Lantern", "Abundant Growth"] {
        let mut g = tbl();
        let l = land(&mut g, "Tarnished Citadel");
        if name == "Abundant Growth" {
            aura(&mut g, name, l);
        } else {
            let m = perm(&mut g, P0, name);
            g.perm_mut(m).tapped = true;
        }
        g.player_mut(P0).life = 3;
        assert!(can(&g, 0, "U"), "{name}: the lent ability at 3 life");
        assert!(pays(&mut g, 0, "U"));
        assert_eq!(life(&g), 3, "{name}: no damage");
    }
}

#[test]
fn locked_life_takes_no_colour_from_starting_town_but_takes_the_citadels() {
    let mut g = person();
    g.player_mut(P0).life_locked = true;
    land(&mut g, "Starting Town");
    land(&mut g, "Tarnished Citadel");
    assert_eq!(source(&g, "Starting Town").unwrap().colours, "C", "life that can't change can't be paid");
    tap(&mut g, "Tarnished Citadel", 'U');
    assert_eq!(life(&g), 40, "damage happens, the life does not change");
    let mut g = tbl();
    g.player_mut(P0).life_locked = true;
    land(&mut g, "Starting Town");
    assert!(!can(&g, 0, "U") && can(&g, 1, "") && can(&g, 0, "C"));
}

#[test]
fn a_person_may_take_the_citadels_last_three_damage() {
    let mut g = person();
    g.player_mut(P0).life = 3;
    land(&mut g, "Tarnished Citadel");
    assert!(source(&g, "Tarnished Citadel").unwrap().colours.contains('U'));
}

#[test]
#[ignore = "adv: a pain land's {C} is recorded as coloured mana, open"]
fn a_c_pip_from_the_citadel_is_colourless_mana() {
    let mut g = tbl();
    land(&mut g, "Tarnished Citadel");
    assert!(pays(&mut g, 0, "C"));
    assert!(!g.mana_colored, "{{C}} is no coloured mana (Void Mirror reads this)");
}

// ================================================================== 3. land Auras
#[test]
fn three_auras_on_one_land_all_come_with_one_tap() {
    let mut g = tbl();
    let l = land(&mut g, "Island");
    for n in ["Wild Growth", "Wild Growth", "Overgrowth"] {
        aura(&mut g, n, l);
    }
    assert_eq!(total(&g), 5);
    assert!(can(&g, 0, "UGGGG") && !can(&g, 0, "UU") && !can(&g, 1, "UGGGG"));
    assert!(pays(&mut g, 0, "G"));
    assert!(g.perm(l).tapped);
    assert_eq!(total(&g), 4, "the rest floats");
    assert!(can(&g, 0, "UGGG"));
    assert!(pays(&mut g, 0, "UGGG"));
    assert_eq!(total(&g), 0);
}

/// Shivan Reef with Wild Growth pays {G} with the Aura's mana: the Reef made a mana too. A coloured one hurts
#[test]
#[ignore = "adv: a pain land tapped for its Aura floats coloured mana for free, open"]
fn a_pain_lands_floating_colour_still_hurts() {
    for (name, hurt) in [("Shivan Reef", 1), ("Tarnished Citadel", 3)] {
        let mut g = tbl();
        let l = land(&mut g, name);
        aura(&mut g, "Wild Growth", l);
        assert!(pays(&mut g, 0, "G"));
        if can(&g, 0, "U") {
            assert!(pays(&mut g, 0, "U"));
            assert_eq!(life(&g), 40 - hurt, "{name}: the {{U}} was free");
        }
    }
}

/// Steam Vents makes {U} or {R}, whatever the rest of the payment
#[test]
#[ignore = "adv: a dual land tapped for its Aura floats mana of any colour, open"]
fn a_dual_lands_floating_mana_is_one_of_its_colours() {
    let mut g = tbl();
    let l = land(&mut g, "Steam Vents");
    aura(&mut g, "Wild Growth", l);
    assert!(!can(&g, 0, "GW"), "planned: no {{W}}");
    assert!(pays(&mut g, 0, "G"));
    assert!(can(&g, 0, "U") || can(&g, 0, "R"));
    assert!(!can(&g, 0, "W"), "Steam Vents made {{W}}");
}

#[test]
fn an_aura_goes_with_a_bounced_land() {
    let mut g = tbl();
    let l = land(&mut g, "Island");
    let a = aura(&mut g, "Wild Growth", l);
    remove_land(&mut g, P0, l, Some(Zone::Hand));
    check_state(&mut g).unwrap();
    assert!(!g.perm(a).on_bf);
    assert_eq!(total(&g), 0);
}

#[test]
#[ignore = "adv: a land Aura goes to the graveyard when its land is animated, open"]
fn an_aura_stays_on_a_land_that_is_animated() {
    let mut g = tbl();
    let l = land(&mut g, "Mutavault");
    let a = aura(&mut g, "Wild Growth", l);
    sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    check_state(&mut g).unwrap();
    assert!(g.perm(a).on_bf, "Mutavault is still a land: Wild Growth stays on it");
}

#[test]
fn a_stolen_land_brings_its_auras_mana_to_the_thief() {
    let mut g = tbl();
    let l = land(&mut g, "Island");
    let a = aura(&mut g, "Wild Growth", l);
    assert!(gain_control(&mut g, P1, l, Duration::Permanent));
    check_state(&mut g).unwrap();
    assert!(g.perm(a).on_bf);
    assert_eq!((total(&g), total_mana(&g, P1, false)), (0, 2), "\"its controller adds\"");
}

#[test]
fn an_aura_on_an_opponents_land_pays_the_opponent() {
    let mut g = tbl();
    let l = lands(&mut g, P1, "Island", 1, false)[0];
    aura(&mut g, "Wild Growth", l);
    assert_eq!((total(&g), total_mana(&g, P1, false)), (0, 2));
}

#[test]
fn a_phased_or_blanked_aura_adds_nothing() {
    let mut g = tbl();
    let l = land(&mut g, "Island");
    let a = aura(&mut g, "Wild Growth", l);
    g.perm_mut(a).phased = true;
    assert_eq!(total(&g), 1);
    g.perm_mut(a).phased = false;
    g.perm_mut(a).neutered = true;
    assert_eq!(total(&g), 1);
}

#[test]
#[ignore = "adv: an Abundant Growth without its abilities still gives colours, open"]
fn a_blanked_abundant_growth_gives_no_colour() {
    let mut g = tbl();
    let l = land(&mut g, "Island");
    let a = aura(&mut g, "Abundant Growth", l);
    g.perm_mut(a).neutered = true;
    assert!(!can(&g, 0, "R"));
}

/// Enchant Forest: under Blood Moon a Breeding Pool is a Mountain, so Utopia Sprawl goes to the graveyard (704.5m)
#[test]
#[ignore = "adv: Utopia Sprawl stays on a land that is no Forest, open"]
fn utopia_sprawl_falls_off_a_land_that_is_no_forest_any_more() {
    let mut g = tbl();
    let l = land(&mut g, "Breeding Pool");
    let a = aura(&mut g, "Utopia Sprawl", l);
    g.perm_mut(a).data.set(DataKey::ChosenColor, Val::Str("R"));
    check_state(&mut g).unwrap();
    assert!(g.perm(a).on_bf);
    perm(&mut g, P1, "Blood Moon");
    check_state(&mut g).unwrap();
    assert!(!g.perm(a).on_bf);
}

#[test]
fn elvish_guidance_counts_every_elf_on_the_battlefield() {
    let mut g = tbl();
    let l = land(&mut g, "Island");
    aura(&mut g, "Elvish Guidance", l);
    assert_eq!(total(&g), 1, "no Elf: no extra mana");
    perm(&mut g, P1, "Llanowar Elves");
    perm(&mut g, P1, "Elvish Mystic");
    assert_eq!(total(&g), 3, "the opponent's Elves count");
}

/// Wild Growth paid for and cast by the AI: what `units_after_cast` planned must be what is left
fn planned_and_left(lands_there: &[&str]) -> (u32, u32) {
    let mut g = tbl();
    for l in lands_there {
        land(&mut g, l);
    }
    let c = hand(&mut g, P0, &["Wild Growth"])[0];
    let u = mana_units(&g, P0, false);
    let planned = units_after_cast(&g, P0, c, &u).unwrap().iter().map(|w| w.amt).sum();
    let act = sim_core::hooks::Action::Cast { card: c, zone: None };
    assert!(sim_core::ai::act::perform(&mut g, P0, &act).unwrap());
    assert_eq!(perms_named(&g, P0, "Wild Growth").len(), 1);
    (planned, total(&g))
}

#[test]
#[ignore = "adv: planning counts Wild Growth's mana on a tapped land, open"]
fn the_plan_for_wild_growth_on_the_land_that_paid_for_it() {
    let (planned, left) = planned_and_left(&["Forest"]);
    assert_eq!((planned, left), (0, 0), "(planned, left): the only land is tapped");
}

/// the host is aimed before the payment: the land that pays {G} must not be the one the Aura goes on
#[test]
#[ignore = "adv: the AI taps the land it puts Wild Growth on, open"]
fn the_ai_puts_wild_growth_on_the_land_that_stays_untapped() {
    for board in [["Island", "Forest"], ["Forest", "Island"]] {
        assert_eq!(planned_and_left(&board), (2, 2), "{board:?}: (planned, left)");
    }
}

#[test]
fn next_turns_mana_counts_a_wild_growth_on_your_land_once() {
    let mut g = tbl();
    let l = land(&mut g, "Island");
    aura(&mut g, "Wild Growth", l);
    assert_eq!(next_turn_mana(&g, P0), 2);
}

#[test]
#[ignore = "adv: next turn's mana counts Paradise Mantle with no creature, open"]
fn next_turns_mana_leaves_out_a_mantle_with_no_creature() {
    let mut g = tbl();
    perm(&mut g, P0, "Paradise Mantle");
    assert_eq!(next_turn_mana(&g, P0), 0);
}

#[test]
#[ignore = "adv: next turn's mana counts an Aura on an opponent's land, open"]
fn next_turns_mana_leaves_out_an_aura_on_an_opponents_land() {
    let mut g = tbl();
    let l = lands(&mut g, P1, "Island", 1, false)[0];
    aura(&mut g, "Wild Growth", l);
    assert_eq!(next_turn_mana(&g, P0), 0);
}

#[test]
#[ignore = "adv: Abundant Growth takes a colourless land's {C}, open"]
fn abundant_growth_keeps_wastes_colourless_mana() {
    let mut g = tbl();
    let l = land(&mut g, "Wastes");
    aura(&mut g, "Abundant Growth", l);
    assert!(can(&g, 0, "R"));
    assert!(can(&g, 0, "C"), "Wastes still has {{T}}: Add {{C}}");
}

#[test]
#[ignore = "adv: Abundant Growth does nothing on a land that makes no mana, open"]
fn abundant_growth_works_on_a_land_without_a_mana_ability() {
    let mut g = tbl();
    let l = land(&mut g, "Eye of Ugin");
    aura(&mut g, "Abundant Growth", l);
    assert!(can(&g, 0, "R"));
}

#[test]
fn wild_growth_on_eye_of_ugin_alone_makes_nothing() {
    let mut g = tbl();
    let l = land(&mut g, "Eye of Ugin");
    aura(&mut g, "Wild Growth", l);
    assert_eq!(total(&g), 0, "Eye can't be tapped for mana");
}

#[test]
fn a_person_taps_two_auras_and_chooses_fertile_grounds_colour() {
    let mut g = tbl();
    let l = land(&mut g, "Island");
    aura(&mut g, "Wild Growth", l);
    aura(&mut g, "Fertile Ground", l);
    seat(&mut g, P0, vec![]);
    assert_eq!(source(&g, "Island").unwrap().amount, 3);
    seat(&mut g, P0, vec![by_text("{R}")]);
    tap(&mut g, "Island", 'U');
    assert_eq!(pool_total(&g, P0), 3);
    assert_eq!(pool_text(&g, P0), "{U}{R}{G}");
}

#[test]
#[ignore = "adv: the automatic payment does not see an Aura's colour and taps another land, open"]
fn a_persons_automatic_payment_takes_the_land_that_makes_the_colour() {
    let mut g = tbl();
    let m = land(&mut g, "Mountain");
    let l = land(&mut g, "Island");
    aura(&mut g, "Wild Growth", l);
    seat(&mut g, P0, vec![]);
    assert!(mana::can_tap_to_pay(&g, P0, 0, "G"));
    assert!(mana::tap_to_pay(&mut g, P0, 0, "G").unwrap());
    assert!(g.perm(l).tapped);
    assert!(!g.perm(m).tapped, "the Mountain was tapped for nothing");
}

#[test]
#[ignore = "adv: a person with one colour is not asked Utopia Sprawl's colour, open"]
fn a_person_with_one_colour_still_chooses_utopia_sprawls_colour() {
    let mut g = person();
    g.player_mut(P0).ident = Colors::from_letters("G");
    land(&mut g, "Forest");
    hand(&mut g, P0, &["Utopia Sprawl"]);
    pool(&mut g, P0, &[('G', 1)]);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("Forest"), by_text("red")]);
    let a = perms_named(&g, P0, "Utopia Sprawl")[0];
    assert!(matches!(g.perm(a).data.get(DataKey::ChosenColor), Some(Val::Str("R"))));
}

// ================================================================== 4. Basalt Monolith
#[test]
#[ignore = "adv: Rings and an untapped Basalt count as infinite mana with no other mana, open"]
fn rings_and_an_untapped_basalt_need_two_more_mana() {
    // tap for {C}{C}{C}, {3}: untap, {2}: copy it. Basalt's own three are part of `total_mana`
    for (others, ready) in [(0, false), (1, false), (2, true)] {
        let mut g = tbl();
        perm(&mut g, P0, "Basalt Monolith");
        perm(&mut g, P0, "Rings of Brighthearth");
        lands(&mut g, P0, "Island", others, false);
        assert_eq!(sim_core::impls::karn_engines::infinite_mana(&g, P0), ready, "{others} other mana");
    }
}

#[test]
fn rings_and_a_tapped_basalt_one_short() {
    for (others, ready) in [(3, false), (4, false), (5, true)] {
        let mut g = tbl();
        let m = perm(&mut g, P0, "Basalt Monolith");
        g.perm_mut(m).tapped = true;
        perm(&mut g, P0, "Rings of Brighthearth");
        lands(&mut g, P0, "Island", others, false);
        assert_eq!(sim_core::impls::karn_engines::infinite_mana(&g, P0), ready, "{others} other mana");
    }
}

fn combo_ready(g: &Game, name: &str) -> bool {
    let c = sim_core::impls::combos::all().iter().find(|c| c.name == name).expect("the combo");
    (c.ready)(g, P0).0
}

#[test]
fn kinnan_starts_a_tapped_basalt_with_exactly_three() {
    for (tapped, others, ready) in [(false, 0, true), (true, 2, false), (true, 3, true)] {
        let mut g = tbl();
        perm(&mut g, P0, "Kinnan, Bonder Prodigy");
        let m = perm(&mut g, P0, "Basalt Monolith");
        g.perm_mut(m).tapped = tapped;
        lands(&mut g, P0, "Island", others, false);
        hand(&mut g, P0, &["Walking Ballista"]);
        assert_eq!(combo_ready(&g, "Kinnan + Basalt Monolith"), ready, "tapped {tapped}, {others} other mana");
    }
}

#[test]
fn power_artifact_starts_a_tapped_basalt_with_one() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Basalt Monolith");
    let a = aura(&mut g, "Power Artifact", m);
    assert_eq!(sim_core::impls::power_artifact::loop_valid(&g, P0, a, m), Some(0));
    g.perm_mut(m).tapped = true;
    assert_eq!(sim_core::impls::power_artifact::loop_valid(&g, P0, a, m), Some(1));
}

#[test]
fn forsaken_monument_pays_basalts_untap_with_one_over() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Basalt Monolith");
    perm(&mut g, P0, "Forsaken Monument");
    assert_eq!(total(&g), 4);
    assert!(pays(&mut g, 3, ""));
    assert!(g.perm(m).tapped);
    assert_eq!(total(&g), 1, "{{C}} floats");
}

#[test]
fn the_basalt_untap_is_offered_with_three_and_not_with_two() {
    for (n, offered) in [(2, false), (3, true)] {
        let mut g = tbl();
        let m = perm(&mut g, P0, "Basalt Monolith");
        g.perm_mut(m).tapped = true;
        lands(&mut g, P0, "Island", n, false);
        let o = sim_core::dsl::ability_options(&mut g, P0, false).unwrap();
        assert_eq!(o.iter().any(|o| o.label.contains("Basalt")), offered, "{n} mana");
    }
}

// ================================================================== 5. Paradise Mantle
#[test]
fn the_mantles_mana_moves_and_ends_with_its_creature() {
    let mut g = tbl();
    let e = perm(&mut g, P0, "Paradise Mantle");
    let (a, b) = (token(&mut g, P0, 1), token(&mut g, P0, 1));
    g.perm_mut(e).attached = Some(a);
    assert!(pays(&mut g, 1, ""));
    assert!(g.perm(a).tapped && !g.perm(b).tapped);
    g.perm_mut(e).attached = Some(b);
    assert_eq!(total(&g), 1);
    sim_core::engine::zones::die(&mut g, b, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert_eq!(total(&g), 0);
    assert!(g.perm(e).on_bf);
}

/// "Equipped creature has ...": a creature that changes hands keeps the Mantle and its ability
#[test]
#[ignore = "adv: a stolen creature wearing Paradise Mantle makes no mana, open"]
fn a_stolen_creature_taps_for_its_new_controller() {
    let mut g = tbl();
    let e = perm(&mut g, P0, "Paradise Mantle");
    let t = token(&mut g, P0, 1);
    g.perm_mut(e).attached = Some(t);
    gain_control(&mut g, P1, t, Duration::EndOfTurn);
    assert_eq!(g.perm(e).attached, Some(t));
    assert_eq!((total(&g), total_mana(&g, P1, false)), (0, 1));
}

#[test]
fn haste_lets_a_new_creature_use_lent_mana() {
    for lender in ["Paradise Mantle", "Cryptolith Rite"] {
        let mut g = tbl();
        let e = perm(&mut g, P0, lender);
        let t = token(&mut g, P0, 1);
        if lender == "Paradise Mantle" {
            g.perm_mut(e).attached = Some(t);
        }
        g.perm_mut(t).sick = true;
        assert_eq!(total(&g), 0, "{lender}");
        g.perm_mut(t).eot_kw.push("haste");
        assert_eq!(total(&g), 1, "{lender}");
    }
}

// ================================================================== 6. Mox Amber
#[test]
fn mox_amber_reads_every_live_legend_you_control() {
    let mut g = tbl();
    perm(&mut g, P0, "Mox Amber");
    perm(&mut g, P0, "Kozilek, Butcher of Truth");
    perm(&mut g, P1, "Ragavan, Nimble Pilferer");
    assert_eq!(total(&g), 0, "a colorless legend, and an opponent's");
    let t = perm(&mut g, P0, "Teferi, Time Raveler");
    assert!(can(&g, 0, "W") && can(&g, 0, "U") && !can(&g, 0, "R") && !can(&g, 0, "WU"));
    assert!(!can(&g, 0, "C"), "Mox Amber makes no {{C}}");
    g.perm_mut(t).phased = true;
    assert_eq!(total(&g), 0, "phased out");
}

/// Rograkh's cost is {0} and his colour indicator is red
#[test]
#[ignore = "adv: Mox Amber makes nothing with Rograkh (his colour indicator is not read), open"]
fn mox_amber_makes_red_with_rograkh() {
    let mut g = tbl();
    perm(&mut g, P0, "Mox Amber");
    perm(&mut g, P0, "Rograkh, Son of Rohgahh");
    assert!(can(&g, 0, "R"));
    assert!(!can(&g, 0, "U"));
    seat(&mut g, P0, vec![]);
    assert_eq!(source(&g, "Mox Amber").expect("a source for the person").colours, "R");
}

// ================================================================== 7. Cryptolith Rite
/// Faeburrow Elder taps once: for its own mana or for one of any colour
#[test]
#[ignore = "adv: Faeburrow Elder under Cryptolith Rite is counted twice, open"]
fn faeburrow_elder_under_rite_taps_once() {
    let mut g = tbl();
    perm(&mut g, P0, "Faeburrow Elder");
    let own = total(&g);
    perm(&mut g, P0, "Cryptolith Rite"); // green already counted: nothing more for the Elder
    assert_eq!(total(&g), own, "{:?}", mana_units(&g, P0, false));
}

#[test]
fn a_mana_creature_under_rite_taps_once() {
    for name in ["Llanowar Elves", "Birds of Paradise", "Priest of Titania", "Boreal Druid", "Rishkar, Peema Renegade"]
    {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        let m = perm(&mut g, P0, name);
        let n = total(&g);
        assert!(can(&g, 0, "R"), "{name}");
        assert!(pays(&mut g, 0, "R"));
        assert!(g.perm(m).tapped);
        assert_eq!(total(&g), n - 1, "{name}");
        assert!(n <= 2, "{name}: {n}");
    }
}

#[test]
#[ignore = "adv: a {C} mana creature loses its {C} under Cryptolith Rite, open"]
fn a_colourless_mana_creature_keeps_its_c_under_rite() {
    let mut g = tbl();
    perm(&mut g, P0, "Boreal Druid");
    assert!(can(&g, 0, "C"));
    perm(&mut g, P0, "Cryptolith Rite");
    assert!(can(&g, 0, "C"), "Boreal Druid still has {{T}}: Add {{C}}");
}

#[test]
fn an_animated_land_under_rite_is_one_source() {
    let mut g = tbl();
    perm(&mut g, P0, "Cryptolith Rite");
    let l = land(&mut g, "Mutavault");
    assert_eq!(total(&g), 1);
    sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    assert_eq!(total(&g), 1);
    assert!(can(&g, 0, "R"));
}

#[test]
fn cursed_totem_stops_lent_mana() {
    let mut g = tbl();
    perm(&mut g, P0, "Cryptolith Rite");
    token(&mut g, P0, 1);
    perm(&mut g, P1, "Cursed Totem");
    assert_eq!(total(&g), 0);
}

/// a lethal attack on the board, and a mana creature only the attacker can pay for: the AI attacks and wins
#[test]
#[ignore = "adv: the AI taps a lethal attacker for a mana creature under Cryptolith Rite, open"]
fn the_ai_with_rite_and_a_lethal_attacker_wins_this_turn() {
    for elf in [false, true] {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        token(&mut g, P0, 5);
        g.player_mut(P1).life = 5;
        if elf {
            hand(&mut g, P0, &["Llanowar Elves"]);
        }
        g.player_mut(P0).land_turn = g.player(P0).turns as i32;
        sim_core::engine::turn::continue_turn(&mut g, P0, Step::Main1).unwrap();
        assert!(
            !g.player(P1).alive || g.over,
            "Llanowar Elves in hand: {elf}; the opponent is at {}",
            g.player(P1).life
        );
    }
}

/// ... nor taps its attackers before combat to untap Basalt Monolith
#[test]
#[ignore = "adv: the AI taps lethal attackers to untap Basalt Monolith, open"]
fn the_ai_with_rite_and_lethal_attackers_does_not_untap_basalt_first() {
    for basalt in [false, true] {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        for _ in 0..3 {
            token(&mut g, P0, 5);
        }
        g.player_mut(P1).life = 15;
        if basalt {
            let m = perm(&mut g, P0, "Basalt Monolith");
            g.perm_mut(m).tapped = true;
        }
        g.player_mut(P0).land_turn = g.player(P0).turns as i32;
        sim_core::engine::turn::continue_turn(&mut g, P0, Step::Main1).unwrap();
        assert!(!g.player(P1).alive || g.over, "tapped Basalt: {basalt}; the opponent is at {}", g.player(P1).life);
    }
}

// ================================================================== 8. City of Shadows and Eye of Ugin
#[test]
#[ignore = "adv: Eye of Ugin under Urborg or Yavimaya makes no mana, open"]
fn eye_of_ugin_under_urborg_or_yavimaya_taps_for_that_colour() {
    for (name, c) in [("Urborg, Tomb of Yawgmoth", 'B'), ("Yavimaya, Cradle of Growth", 'G')] {
        let mut g = tbl();
        land(&mut g, "Eye of Ugin");
        let u = land(&mut g, name);
        g.perm_mut(u).tapped = true;
        assert!(can(&g, 0, &c.to_string()), "{name}: the AI");
        seat(&mut g, P0, vec![]);
        assert!(source(&g, "Eye of Ugin").is_some_and(|s| s.colours.contains(c)), "{name}: the person");
    }
}

#[test]
#[ignore = "adv: City of Shadows under Urborg makes no {B}, open"]
fn city_of_shadows_under_urborg_taps_for_b_or_its_counters() {
    for n in [0, 3] {
        let mut g = tbl();
        let l = land(&mut g, "City of Shadows");
        g.perm_mut(l).data.set(DataKey::Counters, Val::Int(n));
        let u = land(&mut g, "Urborg, Tomb of Yawgmoth");
        g.perm_mut(u).tapped = true;
        assert!(can(&g, 0, "B"), "{n} counters");
        assert!(!can(&g, 0, "BB"), "{n} counters");
    }
}

#[test]
fn blood_moon_makes_the_eye_and_the_city_plain_mountains() {
    for name in ["Eye of Ugin", "City of Shadows"] {
        let mut g = tbl();
        let l = land(&mut g, name);
        g.perm_mut(l).data.set(DataKey::Counters, Val::Int(3));
        token(&mut g, P0, 1);
        perm(&mut g, P1, "Blood Moon");
        assert_eq!(total(&g), 1, "{name}");
        assert!(can(&g, 0, "R"), "{name}");
        let seer = card(&g, "Thought-Knot Seer");
        assert_eq!(cost_of(&g, P0, seer), (3, "C".to_string()), "no reduction");
        let o = sim_core::cardcode::land_options(&mut g, P0, Some(true)).unwrap();
        assert!(o.is_empty(), "{name}");
    }
}

/// what the page's land button reads (practice/src/view.rs `land_has_ability`)
fn page_offers(g: &Game, l: PermId) -> bool {
    !sim_core::human::abilities::land_abilities(g, P0, l).is_empty() || sim_core::human::alt::land_hook(g, l)
}

#[test]
fn the_page_offers_city_of_shadows_counter() {
    let mut g = person();
    let c = land(&mut g, "City of Shadows");
    assert!(page_offers(&g, c));
}

#[test]
#[ignore = "adv: the page has no button for Eye of Ugin's search, open"]
fn the_page_offers_eye_of_ugins_search() {
    let mut g = person();
    let e = land(&mut g, "Eye of Ugin");
    assert!(page_offers(&g, e), "the page shows no ability button");
}

/// use land 0 and cancel: the abilities the menu listed ("": no menu)
fn land_menu(g: &mut Game) -> String {
    use std::sync::{Arc, Mutex};
    let seen = Arc::new(Mutex::new(String::new()));
    let s = seen.clone();
    let look: F = Box::new(move |r| {
        if &*r.kind != "priority" {
            *s.lock().unwrap() = r.choices.join(" / ");
            return Answer::Decline;
        }
        Answer::Action(json!({"do": "pass"}))
    });
    main(g, P0, vec![act(json!({"do": "use", "land": 0})), look]);
    let out = seen.lock().unwrap().clone();
    out
}

/// Channel is "discard this card": never an ability of the land on the battlefield
#[test]
#[ignore = "adv: the land menu offers a channel ability from the battlefield, open"]
fn a_channel_land_on_the_battlefield_offers_no_channel() {
    for name in ["Boseiju, Who Endures", "Otawara, Soaring City", "Takenuma, Abandoned Mire"] {
        let mut g = person();
        land(&mut g, name);
        hand(&mut g, P0, &["Sol Ring"]);
        perm(&mut g, P1, "Sol Ring");
        assert_eq!(land_menu(&mut g), "", "{name}");
    }
}

#[test]
#[ignore = "adv: the land menu offers abilities Blood Moon took away, open"]
fn blood_moon_takes_a_lands_abilities_from_the_persons_menu() {
    for name in ["Eye of Ugin", "Polluted Delta", "City of Shadows"] {
        let mut g = person();
        land(&mut g, name);
        token(&mut g, P0, 1);
        perm(&mut g, P1, "Blood Moon");
        assert_eq!(land_menu(&mut g), "", "{name} is a plain Mountain");
    }
}

// ================================================================== 9. planning against paying, and speed
/// over many boards and costs: what can be paid is paid, no mana appears, and none is lost without a reason
#[test]
fn a_payment_never_makes_more_mana_than_was_there() {
    let boards: &[&[(&str, &[&str])]] = &[
        &[("Island", &["Wild Growth"]), ("Swamp", &[])],
        &[("Island", &["Wild Growth", "Overgrowth"]), ("Mountain", &["Fertile Ground"])],
        &[("Steam Vents", &["Fertile Ground"]), ("Boros Garrison", &["Wild Growth"])],
        &[("Ancient Tomb", &["Overgrowth"]), ("Forest", &["Abundant Growth"])],
        &[("Ancient Tomb", &["Abundant Growth"]), ("Shivan Reef", &["Wild Growth"])],
        &[("Tarnished Citadel", &["Overgrowth"]), ("Starting Town", &[])],
    ];
    for (b, board) in boards.iter().enumerate() {
        for rite in [false, true] {
            for generic in 0..5 {
                for pips in ["", "G", "U", "UG", "GG", "R", "C", "GGU"] {
                    let mut g = tbl();
                    for (l, auras) in *board {
                        let l = land(&mut g, l);
                        for a in *auras {
                            aura(&mut g, a, l);
                        }
                    }
                    if rite {
                        perm(&mut g, P0, "Cryptolith Rite");
                        token(&mut g, P0, 2);
                        perm(&mut g, P0, "Llanowar Elves");
                    }
                    let (before, ok) = (total(&g), can(&g, generic, pips));
                    let what = format!("board {b}, rite {rite}, {generic} {pips:?}");
                    assert_eq!(pays(&mut g, generic, pips), ok, "{what}");
                    let cost = if ok { generic + pips.len() as u32 } else { 0 };
                    assert!(total(&g) + cost <= before, "{what}: {before} before, {} after", total(&g));
                }
            }
        }
    }
}

#[test]
fn planning_on_a_crowded_board_stays_quick() {
    let time = |rite: bool| {
        let mut g = tbl();
        lands(&mut g, P0, "Forest", 10, false);
        if rite {
            perm(&mut g, P0, "Cryptolith Rite");
        }
        for _ in 0..200 {
            token(&mut g, P0, 2);
        }
        hand(&mut g, P0, &["Llanowar Elves", "Elvish Mystic", "Thought-Knot Seer", "Sol Ring", "Birds of Paradise"]);
        let t = std::time::Instant::now();
        for _ in 0..5 {
            sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
        }
        t.elapsed() / 5
    };
    let (plain, rite) = (time(false), time(true));
    println!("main_options with 200 creatures: {plain:?} without Cryptolith Rite, {rite:?} with it");
    assert!(rite < std::time::Duration::from_millis(500), "{rite:?} against {plain:?}");
}
