//! Adversarial tests for the repairs of the mana review's defects (commit a3c9a557b): the lethal-attacker
//! reservation, the ability-option penalty, the life budget of a payment, the one-mana `Shape::Alt` units, the
//! Faeburrow Elder unit and floating mana.
//! A test marked `#[ignore = "adv: ..., open"]` fails today and shows a defect; the others are attacks that held.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::life::check_state;
use sim_core::engine::mana::{can_pay, mana_units, pay, total_mana};
use sim_core::human::mana;
use sim_core::state::Step;

/// three seats, P0 at the first main phase on a late turn, hands empty, P0's identity all five colours
fn tbl() -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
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

fn tapped_land(g: &mut Game, name: &str) -> PermId {
    lands(g, P0, name, 1, true)[0]
}

// ================================================================== 1. the lethal-attacker reservation

/// Library empty, Thassa's Oracle in hand, {U}{U} from an Island and a token under Cryptolith Rite. `p1_life`: the
/// life of the first opponent; the second is at 40. Plays P0's turn from main 1; true if P0 beat the whole table.
fn oracle_turn(p1_life: i32) -> (bool, i32, i32) {
    let mut g = tbl();
    g.player_mut(P0).library.clear();
    land(&mut g, "Island");
    perm(&mut g, P0, "Cryptolith Rite");
    token(&mut g, P0, 1);
    hand(&mut g, P0, &["Thassa's Oracle"]);
    g.player_mut(P1).life = p1_life;
    g.player_mut(P0).land_turn = g.player(P0).turns as i32;
    sim_core::engine::turn::continue_turn(&mut g, P0, Step::Main1).unwrap();
    let won = !g.player(P1).alive && !g.player(P2).alive && g.player(P0).alive;
    (won, g.player(P1).life, g.player(P2).life)
}

#[test]
fn control_the_ai_wins_with_thassas_oracle_when_nobody_is_low() {
    let (won, ..) = oracle_turn(40);
    assert!(won);
}

#[test]
#[ignore = "adv: one opponent at 1 life: the AI attacks them instead of winning against the table, open"]
fn one_low_opponent_does_not_cost_the_ai_the_table_win() {
    let (won, l1, l2) = oracle_turn(1);
    assert!(won, "the opponents are at {l1} and {l2}");
}

#[test]
#[ignore = "adv: the Rings and Basalt loop is not seen when an attack could kill one opponent, open"]
fn rings_and_basalt_are_still_infinite_with_one_low_opponent() {
    for p1 in [40, 2] {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        perm(&mut g, P0, "Basalt Monolith");
        perm(&mut g, P0, "Rings of Brighthearth");
        token(&mut g, P0, 1);
        token(&mut g, P0, 1);
        g.player_mut(P1).life = p1;
        assert!(sim_core::impls::karn_engines::infinite_mana(&g, P0), "opponent at {p1}: {} mana", total(&g));
    }
}

#[test]
#[ignore = "adv: the Intruder Alarm + Chulane loop is dropped when an attack could kill one opponent, open"]
fn the_alarm_loop_stays_ready_with_one_low_opponent() {
    // Chulane is tapped, so the 5/5 token (lent mana by the Rite) is the only creature that pays Shrieking Drake
    for p1 in [40, 1] {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        let ch = perm(&mut g, P0, "Chulane, Teller of Tales");
        g.perm_mut(ch).tapped = true;
        perm(&mut g, P0, "Intruder Alarm");
        token(&mut g, P0, 5);
        hand(&mut g, P0, &["Shrieking Drake"]);
        g.player_mut(P1).life = p1;
        let ready = sim_core::impls::combos::ready_lines(&g, P0);
        assert!(
            ready.iter().any(|x| x.1.contains(&sim_core::testkit::card(&g, "Shrieking Drake"))),
            "opponent at {p1}: {} ready lines",
            ready.len()
        );
    }
}

#[test]
fn sisays_and_thrasios_activations_paid_by_creatures_are_held_back_too() {
    // Sisay ({W}{U}{B}{R}{G}) and Thrasios ({4}) with only lent creature mana: offered at 40, not once every creature
    // that could pay is part of a lethal attack. Documented behaviour, part of the reservation
    let offered = |p1: i32| {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        perm(&mut g, P0, "Sisay, Weatherlight Captain");
        perm(&mut g, P0, "Thrasios, Triton Hero");
        for _ in 0..3 {
            token(&mut g, P0, 1);
        }
        g.player_mut(P1).life = p1;
        sim_core::ai::brain::main_options(&mut g, P0, false)
            .unwrap()
            .into_iter()
            .map(|o| o.label)
            .filter(|l| l.contains("Sisay") || l.contains("Thrasios"))
            .collect::<Vec<_>>()
    };
    let (high, low) = (offered(40), offered(8));
    println!("offered at 40: {high:?}; at 8: {low:?}");
    assert!(high.len() > low.len(), "at 40: {high:?}; at 8: {low:?}");
}

/// the board the reservation is read on: Cryptolith Rite and one 1/1 token, the first opponent at 1 life
fn one_token_one_low_opponent() -> (Game, PermId) {
    let mut g = tbl();
    perm(&mut g, P0, "Cryptolith Rite");
    let t = token(&mut g, P0, 1);
    g.player_mut(P1).life = 1;
    (g, t)
}

#[test]
fn the_reservation_takes_the_lethal_token_out_of_the_sources() {
    let (g, _) = one_token_one_low_opponent();
    assert_eq!(total(&g), 0);
}

#[test]
#[ignore = "adv: creatures are reserved for an attack although attacks are locked (kicked Orim's Chant), open"]
fn no_creature_is_reserved_when_creatures_cannot_attack_this_turn() {
    let (mut g, _) = one_token_one_low_opponent();
    let st = g.turn_stamp();
    g.player_mut(P1).flag_turn.insert(sim_core::sym::intern("stax_no_attack"), st);
    assert!(sim_core::impls::t6_stax::attack_lock(&g));
    assert!(can(&g, 0, "G"));
}

#[test]
#[ignore = "adv: a flier is reserved for an opponent whose Sandwurm Convergence bars it, open"]
fn no_flier_is_reserved_against_sandwurm_convergence() {
    let (mut g, t) = one_token_one_low_opponent();
    g.perm_mut(t).fly = true;
    perm(&mut g, P1, "Sandwurm Convergence");
    assert!(sim_core::impls::t0_anikthea::flyer_barred(&g, t, P1));
    assert!(can(&g, 0, "G"));
}

#[test]
#[ignore = "adv: creatures are reserved to attack an opponent who cannot lose (Platinum Angel), open"]
fn no_creature_is_reserved_against_an_opponent_who_cannot_lose() {
    let (mut g, _) = one_token_one_low_opponent();
    let angel = perm(&mut g, P1, "Platinum Angel");
    g.perm_mut(angel).tapped = true; // no blocker
    assert!(can(&g, 0, "G"));
}

#[test]
fn the_reservation_also_takes_a_creatures_own_mana_ability() {
    // point 1(b): not only lent mana. Faeburrow Elder's own {T} is gone while its 2 power is lethal
    let mut g = tbl();
    perm(&mut g, P0, "Faeburrow Elder");
    assert_eq!(total(&g), 2);
    g.player_mut(P1).life = 2;
    assert_eq!(total(&g), 0);
}

#[test]
fn a_mana_creature_that_would_not_attack_is_not_reserved() {
    let mut g = tbl();
    perm(&mut g, P0, "Llanowar Elves");
    g.player_mut(P1).life = 1;
    assert!(can(&g, 0, "G"));
}

#[test]
fn total_mana_and_the_payment_agree_in_one_state_and_move_with_the_opponents_life() {
    // point 1(c): one state, one answer. Across two calls it can change only with the board or a life total
    let (mut g, _) = one_token_one_low_opponent();
    assert_eq!((total(&g), can(&g, 1, "")), (0, false));
    g.player_mut(P1).life = 40;
    assert_eq!((total(&g), can(&g, 1, "")), (1, true));
    assert!(pays(&mut g, 1, ""));
    assert_eq!(total(&g), 0);
}

// ================================================================== 2. ability options in main_options

#[test]
fn main_options_leaves_the_random_stream_and_the_board_alone() {
    let mut g = tbl();
    perm(&mut g, P0, "Cryptolith Rite");
    let s = perm(&mut g, P0, "Sisay, Weatherlight Captain");
    for _ in 0..6 {
        token(&mut g, P0, 2);
    }
    let mut h = g.clone();
    sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    assert_eq!(g.rng.next_u64(), h.rng.next_u64());
    assert!(g.keep_untapped.is_empty());
    assert!(!g.perm(s).tapped);
    assert!(g.player(P0).perms.iter().all(|&m| !g.perm(m).tapped));
}

/// the utility of the option labelled `label` in P0's main phase
fn utilities(g: &mut Game, label: &str) -> Vec<f64> {
    let opts = sim_core::ai::brain::main_options(g, P0, false).unwrap();
    opts.iter().filter(|o| o.label.contains(label)).map(|o| o.utility).collect()
}

#[test]
#[ignore = "adv: two ability options with one label share one attacker penalty, open"]
fn two_abilities_with_one_label_are_penalised_each_for_its_own_cost() {
    // two tapped Retrofitter Foundries: the one with Power Artifact untaps for {1} and wants 3 mana to hand (three
    // Islands), the other costs {3} and wants 5, so two of the tokens
    let mut g = tbl();
    perm(&mut g, P0, "Cryptolith Rite");
    let a = perm(&mut g, P0, "Retrofitter Foundry");
    let c = sim_core::testkit::card(&g, "Retrofitter Foundry");
    let b = sim_core::engine::zones::enter(
        &mut g,
        P0,
        c,
        sim_core::engine::zones::Enter { sick: false, ..Default::default() },
    )
    .unwrap();
    let pa = perm(&mut g, P0, "Power Artifact");
    g.perm_mut(pa).attached = Some(a);
    if !g.auras.contains(&pa) {
        g.auras.push(pa);
    }
    g.perm_mut(a).tapped = true;
    g.perm_mut(b).tapped = true;
    for _ in 0..5 {
        token(&mut g, P0, 3);
    }
    lands(&mut g, P0, "Island", 3, false);
    let u = utilities(&mut g, "Retrofitter Foundry untap");
    assert_eq!(u.len(), 2, "both untaps are offered: {u:?}");
    assert!((u[0] - u[1]).abs() > 0.1, "one taps no attacker, the other taps two: {u:?}");
}

// ================================================================== 3. the life budget of a payment

#[test]
#[ignore = "adv: the greedy choice spends the life budget on a pip a painless land could pay, open"]
fn a_payable_cost_is_not_refused_because_the_pain_land_was_picked_first() {
    let mut g = tbl();
    for n in ["Battlefield Forge", "Plateau", "Adarkar Wastes", "Underground River"] {
        land(&mut g, n);
    }
    g.player_mut(P0).life = 2;
    // {R} from Plateau, {U} from Adarkar Wastes: one damage in all
    assert!(can(&g, 0, "RU"));
}

#[test]
#[ignore = "adv: Ancient Tomb's damage is outside the life budget: the AI kills itself, open"]
fn ancient_tomb_and_a_pain_land_do_not_kill_the_ai_together() {
    let mut g = tbl();
    land(&mut g, "Ancient Tomb");
    land(&mut g, "Adarkar Wastes");
    g.player_mut(P0).life = 3;
    pays(&mut g, 2, "W");
    check_state(&mut g).unwrap();
    assert!(life(&g) > 0 && g.player(P0).alive, "life {}", life(&g));
}

#[test]
#[ignore = "adv: City of Brass and Mana Confluence are outside the life budget: the AI kills itself, open"]
fn city_of_brass_and_mana_confluence_do_not_kill_the_ai() {
    for n in ["City of Brass", "Mana Confluence"] {
        let mut g = tbl();
        lands(&mut g, P0, n, 1, false);
        g.player_mut(P0).life = 1;
        pays(&mut g, 0, "U");
        check_state(&mut g).unwrap();
        assert!(life(&g) > 0 && g.player(P0).alive, "{n}: life {}", life(&g));
    }
}

#[test]
#[ignore = "adv: a Talisman's damage is outside the life budget: the AI kills itself, open"]
fn a_talisman_does_not_kill_the_ai() {
    let mut g = tbl();
    perm(&mut g, P0, "Talisman of Progress");
    g.player_mut(P0).life = 1;
    pays(&mut g, 0, "U");
    check_state(&mut g).unwrap();
    assert!(life(&g) > 0 && g.player(P0).alive, "life {}", life(&g));
}

#[test]
fn citadel_and_town_are_budgeted_together() {
    for (at, payable) in [(1, false), (3, false), (4, false), (5, true)] {
        let mut g = tbl();
        land(&mut g, "Tarnished Citadel");
        land(&mut g, "Starting Town");
        g.player_mut(P0).life = at;
        assert_eq!(can(&g, 0, "UB"), payable, "life {at}");
        // one coloured pip: from the Town at 2 or 3 life, from either above that
        assert_eq!(can(&g, 1, "U"), at >= 2, "life {at}");
    }
}

#[test]
fn a_person_and_locked_life_are_not_budgeted() {
    let mut g = person();
    lands(&mut g, P0, "Tarnished Citadel", 1, false);
    g.player_mut(P0).life = 1;
    assert_eq!(mana::sources(&g, P0).len(), 1);
    assert!(mana::sources(&g, P0)[0].colours.contains('U'), "a person may take the last damage");
    let mut g = tbl();
    lands(&mut g, P0, "Battlefield Forge", 1, false);
    lands(&mut g, P0, "Adarkar Wastes", 1, false);
    g.player_mut(P0).life = 1;
    g.player_mut(P0).life_locked = true;
    assert!(can(&g, 0, "RU"));
}

#[test]
fn one_tap_of_a_pain_land_for_two_pips_is_charged_once() {
    let mut g = tbl();
    lands(&mut g, P0, "Tarnished Citadel", 1, false);
    perm(&mut g, P0, "Nyxbloom Ancient");
    g.player_mut(P0).life = 4;
    g.player_mut(P1).life = 40;
    let got = can(&g, 0, "U");
    assert!(got, "one tap, 3 damage, 1 life left");
}

// ================================================================== 4. one-mana and alternative units

/// Gaea's Cradle with three creatures beside Urborg (tapped): the Cradle is also a Swamp
fn cradle_under_urborg() -> Game {
    let mut g = tbl();
    land(&mut g, "Gaea's Cradle");
    tapped_land(&mut g, "Urborg, Tomb of Yawgmoth");
    for _ in 0..3 {
        token(&mut g, P0, 1);
    }
    g
}

#[test]
#[ignore = "adv: under Urborg, Gaea's Cradle with 2+ creatures cannot make {G} any more, open"]
fn the_ai_taps_gaeas_cradle_for_green_under_urborg() {
    let g = cradle_under_urborg();
    assert!(can(&g, 0, "GGG"), "its own ability: {:?}", mana_units(&g, P0, false));
    assert!(can(&g, 0, "B"), "the Swamp ability");
}

#[test]
#[ignore = "adv: under Urborg a person cannot tap Gaea's Cradle for {G}, open"]
fn a_person_taps_gaeas_cradle_for_green_under_urborg() {
    let mut g = cradle_under_urborg();
    seat(&mut g, P0, vec![]);
    let s = mana::sources(&g, P0).into_iter().find(|s| s.name.contains("Cradle")).unwrap();
    assert!(s.colours.contains('G'), "offered {{{}}} x{}", s.colours, s.amount);
    assert_eq!(mana::tap(&mut g, P0, s.id as i64, Some('G')).unwrap(), None);
    assert_eq!(pool_total(&g, P0), 3);
}

#[test]
#[ignore = "adv: under Yavimaya, Cabal Coffers with 2+ Swamps cannot make {B} any more, open"]
fn cabal_coffers_keeps_its_black_under_yavimaya() {
    // Cabal Coffers ({2}, {T}: {B} for each Swamp) beside Yavimaya, four tapped Swamps and two Forests to pay with
    let mut g = tbl();
    land(&mut g, "Cabal Coffers");
    tapped_land(&mut g, "Yavimaya, Cradle of Growth");
    lands(&mut g, P0, "Swamp", 4, true);
    lands(&mut g, P0, "Forest", 2, false);
    assert!(can(&g, 0, "BB"), "Cabal Coffers: {:?}", mana_units(&g, P0, false));
    assert!(can(&g, 0, "GGG"), "the Forests and the Coffers' Forest ability");
}

#[test]
#[ignore = "adv: under Damping Sphere and Urborg the Cradle's one mana cannot be {C}, open"]
fn a_damped_cradle_under_urborg_still_makes_colourless() {
    let mut g = cradle_under_urborg();
    assert!(!g.player(P0).lands.is_empty());
    perm(&mut g, P1, "Damping Sphere");
    assert!(can(&g, 0, "C"), "{:?}", mana_units(&g, P0, false));
    assert!(can(&g, 0, "B"), "the Swamp ability");
}

#[test]
#[ignore = "adv: under Dryad of the Ilysian Grove a Karoo cannot make a colour outside its pair, open"]
fn a_karoo_under_the_dryad_makes_any_colour() {
    let mut g = tbl();
    land(&mut g, "Azorius Chancery");
    perm(&mut g, P0, "Dryad of the Ilysian Grove");
    for &m in &g.player(P0).perms.clone() {
        g.perm_mut(m).tapped = true;
    }
    assert!(can(&g, 0, "WU"), "its own ability");
    assert!(can(&g, 0, "B"), "the Swamp ability: {:?}", mana_units(&g, P0, false));
}

#[test]
fn colourless_lands_with_a_lent_colour_keep_their_c() {
    for grant in
        ["Urborg, Tomb of Yawgmoth", "Yavimaya, Cradle of Growth", "Chromatic Lantern", "Dryad of the Ilysian Grove"]
    {
        let mut g = tbl();
        land(&mut g, "Wastes");
        if grant.contains(',') {
            tapped_land(&mut g, grant);
        } else {
            let m = perm(&mut g, P0, grant);
            g.perm_mut(m).tapped = true;
        }
        let c = if grant.starts_with("Yavimaya") { "G" } else { "B" };
        assert!(can(&g, 0, "C"), "{grant}");
        assert!(can(&g, 0, c), "{grant}");
        assert!(!can(&g, 1, "C"), "{grant}: one tap");
    }
}

#[test]
fn a_person_tapping_one_entry_of_a_colourless_land_removes_both() {
    for colour in ['C', 'B'] {
        let mut g = person();
        land(&mut g, "Wastes");
        tapped_land(&mut g, "Urborg, Tomb of Yawgmoth");
        let s = mana::sources(&g, P0);
        assert_eq!(s.len(), 2, "{s:?}");
        assert_eq!((s[0].colours.as_str(), s[1].colours.as_str()), ("C", "B"));
        assert_eq!(mana::available(&g, P0), 1);
        let id = s.iter().find(|x| x.colours.contains(colour)).unwrap().id;
        assert_eq!(mana::tap(&mut g, P0, id as i64, Some(colour)).unwrap(), None);
        assert_eq!((mana::sources(&g, P0).len(), pool_total(&g, P0)), (0, 1));
    }
}

/// a person's colourless mana creature that Cryptolith Rite also lends any colour to
fn druid_under_rite() -> Game {
    let mut g = person();
    perm(&mut g, P0, "Cryptolith Rite");
    perm(&mut g, P0, "Boreal Druid");
    g
}

#[test]
#[ignore = "adv: a colourless mana creature under Rite counts as two mana for a person, open"]
fn a_persons_boreal_druid_under_rite_is_one_mana() {
    let g = druid_under_rite();
    assert_eq!(mana::available(&g, P0), 1, "{:?}", mana::sources(&g, P0));
}

#[test]
#[ignore = "adv: the automatic tapping counts that creature twice and says a {2} cost is payable, open"]
fn a_persons_boreal_druid_under_rite_cannot_pay_two() {
    let g = druid_under_rite();
    assert!(!mana::can_tap_to_pay(&g, P0, 2, ""));
}

#[test]
#[ignore = "adv: Eye of Ugin under Urborg with Crypt Ghast makes one mana, not two, open"]
fn crypt_ghast_adds_to_the_eyes_lent_black() {
    let mut g = tbl();
    land(&mut g, "Eye of Ugin");
    tapped_land(&mut g, "Urborg, Tomb of Yawgmoth");
    let m = perm(&mut g, P0, "Crypt Ghast");
    g.perm_mut(m).tapped = true;
    assert!(can(&g, 0, "BB"), "{:?}", mana_units(&g, P0, false));
}

#[test]
fn blood_moon_leaves_one_red_under_urborg_and_a_lantern() {
    let mut g = tbl();
    land(&mut g, "Eye of Ugin");
    tapped_land(&mut g, "Urborg, Tomb of Yawgmoth");
    perm(&mut g, P1, "Blood Moon");
    assert!(can(&g, 0, "R"));
    assert!(!can(&g, 0, "B"));
    assert!(!can(&g, 1, "R"));
}

// ================================================================== 5. granted units, Faeburrow Elder, leftovers

#[test]
#[ignore = "adv: a Faeburrow Elder that has lost its abilities still taps for mana, open"]
fn a_blanked_faeburrow_elder_makes_nothing() {
    let mut g = tbl();
    let e = perm(&mut g, P0, "Faeburrow Elder");
    assert_eq!(total(&g), 2);
    g.perm_mut(e).neutered = true;
    assert_eq!(total(&g), 0);
}

#[test]
#[ignore = "adv: Faeburrow Elder under Rite can no longer tap for a colour its permanents lack, open"]
fn faeburrow_elder_under_rite_can_still_tap_for_blue() {
    let mut g = tbl();
    perm(&mut g, P0, "Faeburrow Elder");
    perm(&mut g, P0, "Cryptolith Rite"); // green: the Elder's own colours are G and W
    assert!(can(&g, 0, "GW"));
    assert!(can(&g, 0, "U"), "Rite: one mana of any colour; {:?}", mana_units(&g, P0, false));
}

#[test]
fn faeburrow_elder_takes_kinnans_bonus_once_and_obeys_cursed_totem() {
    let mut g = tbl();
    perm(&mut g, P0, "Faeburrow Elder");
    perm(&mut g, P0, "Kinnan, Bonder Prodigy"); // G and U: the Elder then makes W, U, G and Kinnan one more
    g.player_mut(P1).life = 40;
    assert_eq!(total(&g), 4);
    perm(&mut g, P1, "Cursed Totem");
    assert_eq!(total(&g), 0);
}

#[test]
#[ignore = "adv: leftover 'any combination' mana floats as one colour, open"]
fn selvalas_leftover_mana_stays_any_combination() {
    let mut g = tbl();
    perm(&mut g, P0, "Selvala, Heart of the Wilds");
    let t = token(&mut g, P0, 5);
    g.perm_mut(t).tapped = true;
    assert_eq!(total(&g), 4);
    assert!(pays(&mut g, 1, ""));
    assert!(can(&g, 0, "UB"), "three mana in any combination are floating");
}

#[test]
fn next_turns_mana_counts_a_land_aura_on_your_own_land_only() {
    let mut g = tbl();
    let base = sim_core::engine::mana::next_turn_mana(&g, P0);
    let f = land(&mut g, "Forest");
    let with_land = sim_core::engine::mana::next_turn_mana(&g, P0);
    assert!(with_land >= base);
    let a = perm(&mut g, P0, "Wild Growth");
    g.perm_mut(a).attached = Some(f);
    assert_eq!(sim_core::engine::mana::next_turn_mana(&g, P0), with_land + 1);
}

#[test]
fn a_person_with_a_colourless_identity_is_asked_the_colour_of_any_one_colour_mana() {
    let mut g = tbl();
    g.player_mut(P0).ident = Colors::NONE;
    seat(&mut g, P0, vec![pick(1)]);
    let k = sim_core::engine::mana::pick_one_colour(&mut g, P0, 2).unwrap();
    assert_eq!(format!("{k:?}"), "U");
}
