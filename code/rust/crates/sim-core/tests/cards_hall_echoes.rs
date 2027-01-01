//! Hall's physical identity, target restrictions, turn-boundary legend safety and mana-aware AI.
use sim_core::testkit::parts;
use sim_core::testkit::parts::pay;
use sim_core::{
    engine::{
        life::check_state,
        mana::*,
        turn,
        values::{epow, etgh, indestructible},
        zones::{self, Enter},
    },
    hooks::Opt,
    ids::{PermId, PlayerId},
    impls::hall_echoes::{self as hall, HALL},
    state::Game,
    testkit::*,
};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
fn tbl() -> Game {
    table(&["jin_gitaxias_retired", "scion_dragons_retired", "miirym-temur-dragons"])
}
fn land(g: &mut Game) -> PermId {
    lands(g, P, HALL, 1, false)[0]
}
fn options(g: &mut Game, l: PermId, post: Option<bool>) -> Vec<Opt> {
    g.registry.get(g.perm(l).card()).unwrap().land_options.unwrap()(g, l, P, post).unwrap()
}
#[test]
fn h1_hall_taps_for_colorless() {
    let mut g = tbl();
    let l = land(&mut g);
    assert!(can_pay(&g, P, 0, "C", false), "the mana is specifically colorless");
    assert!(can_pay(&g, P, 1, "", false));
    assert!(pay(&mut g, P, 1, "", false).unwrap());
    assert!(g.perm(l).tapped);
}
#[test]
fn h2_copy_keeps_physical_identity_keywords_and_sickness() {
    for new in [false, true] {
        let mut g = tbl();
        let l = land(&mut g);
        let b = perm(&mut g, P, "Blightsteel Colossus");
        if new {
            g.player_mut(P).land_turn = g.player(P).turns as i32;
        }
        g.player_mut(P).mana.add_art(5);
        assert!(hall::activate(&mut g, P, l, b).unwrap());
        assert!(g.player(P).perms.contains(&l));
        assert!(!g.player(P).lands.contains(&l));
        assert_eq!(g.perm(l).name, "Blightsteel Colossus");
        assert_eq!((epow(&g, l), etgh(&g, l)), (11, 11));
        assert!(sim_core::dsl::has_kw(&g, l, "infect"));
        assert!(indestructible(&g, l));
        assert_eq!(g.perm(l).phys, Some(card(&g, HALL)));
        assert_eq!(g.perm(l).sick, new);
        assert!(!g.perm(l).tapped);
        assert!(!g.perm(l).is_cmd);
    }
}
#[test]
fn h3_reverts_to_land_keeps_tap_state_and_unattaches_equipment() {
    let mut g = tbl();
    let l = land(&mut g);
    let b = perm(&mut g, P, "Wurmcoil Engine");
    assert!(hall::hall_become(&mut g, P, l, b));
    let sword = perm(&mut g, P, "Sword of Fire and Ice");
    g.perm_mut(sword).attached = Some(l);
    g.perm_mut(l).tapped = true;
    turn::step_start(&mut g, Q).unwrap();
    assert_eq!(g.perm(l).cd, Some(card(&g, HALL)));
    assert!(g.player(P).lands.contains(&l));
    assert!(!g.player(P).perms.contains(&l));
    assert_eq!(g.perm(sword).attached, None);
    assert!(g.perm(l).tapped);
    assert!(!g.perm(l).sick);
    assert_eq!(g.perm(l).phys, None);
    g.perm_mut(l).tapped = false;
    assert!(can_pay(&g, P, 1, "", false));
}
#[test]
fn h4_karn_survives_turn_boundary_with_real_commander_tapped_and_copy_untapped() {
    let mut g = tbl();
    let l = land(&mut g);
    let k = perm(&mut g, P, "Karn, Legacy Reforged");
    g.perm_mut(k).is_cmd = true;
    g.player_mut(P).cmd_in_zone = false;
    g.perm_mut(k).tapped = true;
    assert!(hall::hall_become(&mut g, P, l, k));
    check_state(&mut g).unwrap();
    assert!(g.perm(k).on_bf && g.perm(l).on_bf);
    assert_eq!((epow(&g, l), etgh(&g, l)), (5, 5));
    assert!(!g.perm(l).is_cmd);
    turn::step_start(&mut g, Q).unwrap();
    assert!(g.perm(k).on_bf && g.perm(k).is_cmd);
    assert!(!g.player(P).cmd_in_zone);
    assert_eq!(g.perm(l).name, HALL);
    assert!(g.player(P).gy.is_empty());
    // Consecutive extra turn has the same round and active player: the flag must still end.
    turn::step_start(&mut g, P).unwrap();
    assert!(hall::hall_become(&mut g, P, l, k));
    let stamp = g.turn_stamp();
    turn::step_start(&mut g, P).unwrap();
    let now = g.turn_stamp();
    assert_eq!((now.round, now.active), (stamp.round, stamp.active), "an extra turn: the same round and player");
    assert_ne!(now, stamp, "and a new turn all the same");
    assert!(!g.player(P).flag_turn.contains_key("hall_no_legend"));
}
#[test]
fn h4_physical_copy_penalty_protects_the_real_commander_if_a_flag_expires_early() {
    let mut g = tbl();
    let l = land(&mut g);
    let k = perm(&mut g, P, "Karn, Legacy Reforged");
    g.perm_mut(k).tapped = true;
    assert!(hall::hall_become(&mut g, P, l, k));
    g.player_mut(P).flag_turn.shift_remove("hall_no_legend");
    check_state(&mut g).unwrap();
    assert!(g.perm(k).on_bf);
    assert!(!g.perm(l).on_bf);
    assert!(g.player(P).gy.contains(&card(&g, HALL)));
}
#[test]
fn h5_legend_rule_is_disabled_for_all_your_permanents_only() {
    let mut g = tbl();
    let l = land(&mut g);
    let k = perm(&mut g, P, "Karn, Legacy Reforged");
    assert!(hall::hall_become(&mut g, P, l, k));
    let extra = perm(&mut g, P, "Karn, Legacy Reforged");
    check_state(&mut g).unwrap();
    assert!(g.perm(extra).on_bf && g.perm(k).on_bf && g.perm(l).on_bf);
    let a = perm(&mut g, Q, "Karn, Legacy Reforged");
    let b = perm(&mut g, Q, "Karn, Legacy Reforged");
    check_state(&mut g).unwrap();
    assert_ne!(g.perm(a).on_bf, g.perm(b).on_bf);
}
#[test]
fn h6_destroyed_wurmcoil_copy_is_the_hall_card_and_still_makes_wurms() {
    let mut g = tbl();
    let l = land(&mut g);
    let w = perm(&mut g, P, "Wurmcoil Engine");
    assert!(hall::hall_become(&mut g, P, l, w));
    zones::die(&mut g, l, "destroy").unwrap();
    assert!(g.player(P).gy.contains(&card(&g, HALL)));
    assert!(!g.player(P).gy.contains(&card(&g, "Wurmcoil Engine")));
    assert!(g.perm(w).on_bf);
    assert_eq!(g.player(P).perms.iter().filter(|&&m| g.perm(m).token && g.perm(m).on_bf).count(), 2);
    turn::step_start(&mut g, Q).unwrap();
    assert!(!g.perm(l).on_bf);
    assert!(!g.player(P).lands.contains(&l));
}
#[test]
fn h7_refuses_no_card_tokens_animations_opponents_and_counter_bodies() {
    let mut g = tbl();
    let l = land(&mut g);
    let tok = token(&mut g, P, 4);
    let opp = perm(&mut g, Q, "Wurmcoil Engine");
    let mutavault = lands(&mut g, P, "Mutavault", 1, false)[0];
    let anim = sim_core::impls::lands::animate(&mut g, P, mutavault, 2, 2, &[], false);
    let walker = card(&g, "Hangarback Walker");
    let h = zones::enter(&mut g, P, walker, Enter { was_cast: true, x: 4, ..Default::default() }).unwrap();
    assert!(g.perm(h).on_bf);
    for t in [tok, opp, anim, h] {
        assert!(!hall::targets(&g, P).contains(&t));
        assert!(!hall::hall_become(&mut g, P, l, t));
    }
    let own = perm(&mut g, P, "Wurmcoil Engine");
    let boots = perm(&mut g, P, "Lightning Greaves");
    g.perm_mut(boots).attached = Some(own);
    assert!(!hall::targets(&g, P).contains(&own), "shroud is not a legal own target");
}
#[test]
fn h8_ai_uses_spare_artifact_mana_in_main_one_and_picks_blightsteel() {
    let mut g = tbl();
    let l = land(&mut g);
    perm(&mut g, P, "Wurmcoil Engine");
    perm(&mut g, P, "Blightsteel Colossus");
    g.player_mut(P).mana.add_art(5);
    let cmd = g.player(P).cmd;
    g.player_mut(P).set_cmd_zone(cmd, false);
    let o = options(&mut g, l, Some(false));
    assert_eq!(o.len(), 1);
    assert!(o[0].label.contains("Blightsteel"));
    assert!(options(&mut g, l, Some(true)).is_empty());
    assert!(options(&mut g, l, None).is_empty());
    g.perm_mut(l).tapped = true;
    assert!(options(&mut g, l, Some(false)).is_empty());
    g.perm_mut(l).tapped = false;
    g.perm_mut(l).sick = true;
    assert!(options(&mut g, l, Some(false)).is_empty());
    g.perm_mut(l).sick = false;
    assert!(sim_core::ai::act::perform(&mut g, P, o[0].act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(l).tapped);
    assert_eq!(g.player(P).mana.total(), 0);
}
#[test]
fn h8_ai_keeps_halls_mana_when_a_spell_needs_it_and_does_not_activate_defensively() {
    let mut g = tbl();
    let l = land(&mut g);
    perm(&mut g, P, "Wurmcoil Engine");
    g.player_mut(P).mana.add_art(5);
    hand(&mut g, P, &["Wurmcoil Engine"]);
    assert!(options(&mut g, l, Some(false)).is_empty(), "Hall's mana is needed for the six-mana spell");
    g.player_mut(P).hand.clear();
    g.active = Some(Q);
    assert!(options(&mut g, l, Some(false)).is_empty());
}

#[test]
fn h6_destroying_a_commander_copy_leaves_the_real_commander_and_command_zone_untouched() {
    let mut g = tbl();
    let l = land(&mut g);
    let k = perm(&mut g, P, "Karn, Legacy Reforged");
    g.perm_mut(k).is_cmd = true;
    g.player_mut(P).cmd_in_zone = false;
    assert!(hall::hall_become(&mut g, P, l, k));
    zones::die(&mut g, l, "destroy").unwrap();
    assert!(g.perm(k).on_bf && g.perm(k).is_cmd);
    assert!(!g.player(P).cmd_in_zone);
    assert!(g.player(P).gy.contains(&card(&g, HALL)));
    assert!(!g.player(P).gy.contains(&card(&g, "Karn, Legacy Reforged")));
}

#[test]
fn h2_golem_copy_registers_a_second_affinity_instance_until_revert() {
    let mut g = tbl();
    let l = land(&mut g);
    let m = perm(&mut g, P, "Mycosynth Golem");
    let wurm = card(&g, "Wurmcoil Engine");
    assert_eq!(parts::cost_of(&g, P, wurm).0, 5);
    assert!(hall::hall_become(&mut g, P, l, m));
    assert_eq!(parts::cost_of(&g, P, wurm).0, 2);
    sim_core::impls::t6_green2::woodland_revert(&mut g);
    assert_eq!(parts::cost_of(&g, P, wurm).0, 5);
}
