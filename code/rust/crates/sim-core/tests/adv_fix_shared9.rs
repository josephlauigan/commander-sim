//! Independent regressions for 288b5160a..052dabb55. Ignored tests assert the rules for open defects.
use sim_core::ai::act;
use sim_core::control::Answer;
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::{cast, combat, damage, life, stack, turn, values};
use sim_core::hooks::{Call, Event};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

fn game() -> Game {
    let mut g = table(&["arzakon", "krenko-mono-red-goblins", "captain_sisay"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    g.round = 6;
    g.active = Some(P);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
        g.player_mut(q).turns = 6;
        let cmds: Vec<_> = g.player(q).cmds_in_zone().collect();
        for c in cmds {
            g.player_mut(q).set_cmd_zone(c, false);
        }
    }
    g
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

fn resolve(g: &mut Game, name: &str, ctx: Ctx) {
    for c in "WUBRG".chars() {
        g.player_mut(P).pool.add(c, 20);
    }
    let c = hand(g, P, &[name])[0];
    cast::cast_card(g, P, c, "hand", ctx).unwrap();
    settle(g);
}

fn person(g: &mut Game, p: PlayerId, wants: &'static [&'static str]) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        let i = wants.iter().find_map(|w| r.choices.iter().position(|c| c.contains(w))).unwrap_or(0);
        Answer::Pick(i)
    }));
    g.humans.add(p, h.clone());
    h
}

fn body(g: &mut Game, p: PlayerId, toughness: i32) -> PermId {
    let m = token(g, p, 1);
    g.perm_mut(m).tgh = toughness;
    m
}

fn field(g: &Game, p: PlayerId, name: &str) -> PermId {
    g.player(p)
        .perms
        .iter()
        .chain(g.player(p).lands.iter())
        .copied()
        .find(|&m| g.perm(m).on_bf && g.perm(m).cd == g.db.id(name))
        .unwrap_or_else(|| panic!("no {name}: {:?}", g.log))
}

fn ability(g: &mut Game, m: PermId) {
    use sim_core::human::human::{AbilityKind, abilities_of};
    let a = abilities_of(g, P, m)
        .unwrap()
        .into_iter()
        .find_map(|(_, k)| if let AbilityKind::Hook(a) = k { Some(a) } else { None })
        .expect("ability offered");
    assert!(act::perform(g, P, &a).unwrap());
    settle(g);
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn two_arriving_shocks_can_together_cast_a_two_mana_spell() {
    let mut g = game();
    hand(&mut g, P, &["Arcane Signet"]);
    let cs = [card(&g, "Watery Grave"), card(&g, "Steam Vents")];
    turn::lands_put_in(&mut g, P, &cs, Default::default()).unwrap();
    assert!(g.player(P).lands.iter().all(|&l| !g.perm(l).tapped), "{:?}", g.log);
    assert_eq!(g.player(P).life, 36);
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn shock_estimate_does_not_spend_mana_from_a_diamond_entering_tapped() {
    let mut g = game();
    lands(&mut g, P, "Island", 2, false);
    hand(&mut g, P, &["Moss Diamond", "Sylvan Library"]);
    assert!(!turn::pays_for_land(&g, P, card(&g, "Watery Grave"), 2));
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn victim_can_prevent_one_damage_before_emancipation_triples_it() {
    let mut g = game();
    perm(&mut g, P, "Fiery Emancipation");
    perm(&mut g, Q, "Gisela, Blade of Goldnight");
    let m = body(&mut g, Q, 20);
    // CR 616.1: the affected permanent's controller orders these effects; prevent 1 first, leaving 0.
    assert_eq!(life::damage_creatures(&mut g, P, None, &[(m, 1)]).unwrap(), 0);
    assert_eq!(life::marked(&g, m), 0);
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn a_creatures_noncombat_infect_damage_to_a_player_is_poison() {
    let mut g = game();
    let src = perm(&mut g, P, "Blightsteel Colossus");
    g.damage_src = Some(src);
    life::lose_life_dealt(&mut g, Q, 3, Some(P), "burn", None).unwrap();
    assert_eq!((g.player(Q).life, g.player(Q).poison), (40, 3));
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn grasp_cannot_fail_to_find_a_card_in_a_nonempty_library() {
    let mut g = game();
    let h = person(&mut g, P, &["find nothing"]);
    let ring = card(&g, "Sol Ring");
    g.player_mut(Q).library = vec![ring];
    resolve(&mut g, "Praetor's Grasp", Ctx { face: Some(Q), ..Default::default() });
    assert!(!h.asked_kind("search").iter().any(|r| r.choices.iter().any(|x| x == "find nothing")));
    assert!(g.player(P).hand.contains(&ring));
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn architect_of_restoration_has_its_printed_fox_type() {
    let mut g = game();
    person(&mut g, P, &["don't discard"]);
    resolve(&mut g, "The Restoration of Eiganjo // Architect of Restoration", Ctx::default());
    for _ in 0..2 {
        turn::step_start(&mut g, P).unwrap();
        g.step = Step::Main1;
        fire_trigger(&mut g, Event::Main1, Call::Player { p: P }).unwrap();
        settle(&mut g);
    }
    let m = field(&g, P, "The Restoration of Eiganjo // Architect of Restoration");
    assert!(g.is_creature(m));
    assert!(combat::kw(&g, m, "vigilance"), "Architect has vigilance: {:?}", g.log);
    assert!(values::has_type(&g, m, "fox"));
}

#[test]
fn corrected_extra_turn_first_draw_is_a_new_first_draw() {
    let mut g = game();
    perm(&mut g, P, "Molecule Man");
    let vault = card(&g, "Mana Vault");
    g.player_mut(P).library.push(vault);
    turn::step_start(&mut g, P).unwrap();
    assert_eq!(g.perm(field(&g, P, "Mana Vault")).cd, Some(vault));
    let before = g.turn_stamp();
    let monolith = card(&g, "Basalt Monolith");
    g.player_mut(P).library.push(monolith);
    turn::step_start(&mut g, P).unwrap();
    assert_ne!(before, g.turn_stamp());
    assert_eq!(before.round, g.turn_stamp().round);
    assert_eq!(before.active, g.turn_stamp().active);
    assert_eq!(g.perm(field(&g, P, "Basalt Monolith")).cd, Some(monolith));
    assert!(!g.player(P).hand.contains(&monolith));
}

#[test]
fn generated_damage_kill_claims_match_resolution() {
    for life_total in [1, 2, 4, 9] {
        for amount in [1, 3, 8] {
            for mask in 0..16 {
                let mut g = game();
                g.player_mut(Q).life = life_total;
                if mask & 1 != 0 {
                    perm(&mut g, P, "Fiery Emancipation");
                }
                if mask & 2 != 0 {
                    perm(&mut g, Q, "Gisela, Blade of Goldnight");
                }
                if mask & 4 != 0 {
                    perm(&mut g, Q, "Phyrexian Unlife");
                }
                if mask & 8 != 0 {
                    g.player_mut(Q).life_locked = true;
                }
                let predicted = life::damage_kills(&g, Some(P), None, Q, amount);
                life::lose_life(&mut g, Q, amount, Some(P), "burn", None).unwrap();
                life::check_state(&mut g).unwrap();
                assert_eq!(predicted, !g.player(Q).alive, "life={life_total} damage={amount} mask={mask}");
            }
        }
    }
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn shock_life_payment_is_impossible_under_a_life_lock() {
    for human in [false, true] {
        let mut g = game();
        hand(&mut g, P, &["Brainstorm"]);
        g.player_mut(P).life_locked = true;
        if human {
            person(&mut g, P, &["yes"]);
        }
        let c = card(&g, "Watery Grave");
        assert!(turn::entering_tapped(&mut g, P, c).unwrap(), "human={human}: {:?}", g.log);
        assert_eq!(g.player(P).life, 40);
    }
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn sanctum_counts_x_in_the_colorless_spells_mana_value() {
    let mut g = game();
    let l = lands(&mut g, P, "Sanctum of Ugin", 1, false)[0];
    let find = card(&g, "Blightsteel Colossus");
    g.player_mut(P).library = vec![find];
    resolve(&mut g, "Walking Ballista", Ctx { x: 4, ..Default::default() });
    assert!(!g.perm(l).on_bf, "X=4 gives mana value 8: {:?}", g.log);
    assert!(g.player(P).hand.contains(&find));
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn boseijus_unpaid_ward_counters_the_search_too() {
    let mut g = game();
    person(&mut g, P, &["Kappa Cannoneer", "channel"]);
    let target = perm(&mut g, Q, "Kappa Cannoneer");
    let land = card(&g, "Forest");
    g.player_mut(Q).library = vec![land];
    let c = hand(&mut g, P, &["Boseiju, Who Endures"])[0];
    g.player_mut(P).pool.add('G', 2);
    let options = g.registry.get(c).unwrap().hand_options.unwrap()(&mut g, c, P, Some(false)).unwrap();
    let a = options.into_iter().find(|o| o.label.contains("channel")).unwrap().act.unwrap();
    assert!(act::perform(&mut g, P, &a).unwrap());
    settle(&mut g);
    assert!(g.perm(target).on_bf);
    assert_eq!(g.player(Q).library, vec![land], "ward counters the whole ability: {:?}", g.log);
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn a_bounce_land_put_in_by_an_effect_returns_a_land_once() {
    let mut g = game();
    let old = lands(&mut g, P, "Forest", 1, false)[0];
    let c = card(&g, "Simic Growth Chamber");
    turn::land_put_in(&mut g, P, c, Default::default()).unwrap();
    settle(&mut g);
    assert!(!g.perm(old).on_bf, "{:?}", g.log);
    assert_eq!(g.player(P).lands.len(), 1);
    assert!(g.player(P).hand.contains(&card(&g, "Forest")));
}

#[test]
fn hideout_and_its_basic_each_trigger_landfall() {
    let mut g = game();
    perm(&mut g, P, "Tatyova, Benthic Druid");
    let forest = card(&g, "Forest");
    g.player_mut(P).library = vec![forest; 10];
    let before = g.player(P).hand.len();
    let c = card(&g, "Brokers Hideout");
    turn::land_put_in(&mut g, P, c, Default::default()).unwrap();
    settle(&mut g);
    assert_eq!(g.player(P).hand.len() - before, 2, "{:?}", g.log);
    assert_eq!(g.player(P).life, 43);
}

#[test]
#[ignore = "shared9 review: open defect; see /tmp/handoff/fix-shared9-adv.md"]
fn source_prevention_also_stops_noncombat_damage_to_a_player() {
    let mut g = game();
    let src = body(&mut g, P, 4);
    let saga = perm(&mut g, Q, "Old Fat Spider Can't See Me");
    g.perm_mut(saga).data.set(DataKey::Prevent, Val::Perm(src));
    assert_eq!(life::creature_damage(&g, P, Some(src), saga, 3), 0);
    g.damage_src = Some(src);
    assert_eq!(life::lose_life_dealt(&mut g, Q, 3, Some(P), "burn", None).unwrap(), 0);
    assert_eq!(g.player(Q).life, 40);
}

#[test]
fn estimate_leaves_the_game_log_rng_and_humans_untouched() {
    let mut g = game();
    let h = person(&mut g, Q, &["yes"]);
    perm(&mut g, Q, "Rhystic Study");
    lands(&mut g, P, "Island", 1, false);
    hand(&mut g, P, &["Mana Vault", "Trinket Mage"]);
    let log = g.log.clone();
    let mut expected_rng = g.rng.clone();
    let before = (g.perms.len(), g.player(P).hand.clone(), g.player(P).life);
    let shock = card(&g, "Watery Grave");
    for _ in 0..3 {
        assert!(turn::pays_for_land(&g, P, shock, 2));
    }
    assert_eq!(g.log, log);
    assert_eq!(g.rng.next_u64(), expected_rng.next_u64());
    assert_eq!((g.perms.len(), g.player(P).hand.clone(), g.player(P).life), before);
    assert!(h.asked().is_empty());
}

#[test]
fn stiltzkin_can_give_a_land_and_cancel_before_paying() {
    let mut g = game();
    person(&mut g, P, &["cancel"]);
    let m = perm(&mut g, P, "Stiltzkin, Moogle Merchant");
    lands(&mut g, P, "Forest", 1, false);
    g.player_mut(P).pool.add('C', 2);
    use sim_core::human::human::{AbilityKind, abilities_of};
    let a = abilities_of(&mut g, P, m)
        .unwrap()
        .into_iter()
        .find_map(|(_, k)| if let AbilityKind::Hook(a) = k { Some(a) } else { None })
        .expect("gift offered");
    assert!(!act::perform(&mut g, P, &a).unwrap());
    assert!(!g.perm(m).tapped);
    assert_eq!(g.player(P).lands.len(), 1);
    person(&mut g, P, &["Forest"]);
    ability(&mut g, m);
    assert!(g.player(P).lands.is_empty());
    assert!(g.player(Q).lands.len() + g.player(R).lands.len() == 1);
}

#[test]
fn one_spell_lock_includes_the_mana_rock_cast_first() {
    let mut g = game();
    perm(&mut g, Q, "Rule of Law");
    lands(&mut g, P, "Island", 1, false);
    hand(&mut g, P, &["Sol Ring", "Trinket Mage"]);
    assert!(!turn::pays_for_land(&g, P, card(&g, "Watery Grave"), 2));
}

#[test]
fn two_consecutive_extra_turns_refresh_permanent_and_player_flags() {
    let mut g = game();
    let m = body(&mut g, P, 5);
    for _ in 0..3 {
        turn::step_start(&mut g, P).unwrap();
        assert!(values::once_for(&mut g, m, DataKey::Once));
        assert!(!values::once_for(&mut g, m, DataKey::Once));
        assert!(values::once_per_turn(&mut g, P, "adv_shared9"));
        assert!(!values::once_per_turn(&mut g, P, "adv_shared9"));
    }
}

#[test]
fn damage_to_a_phased_walker_does_nothing() {
    let mut g = game();
    let w = perm(&mut g, Q, "Teferi, Time Raveler");
    g.perm_mut(w).phased = true;
    let before = g.perm(w).loyalty;
    assert_eq!(damage::planeswalker(&mut g, P, None, w, 100, None).unwrap(), 0);
    assert_eq!(g.perm(w).loyalty, before);
}
