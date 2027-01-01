//! Regression tests for the ninth repair round.
use sim_core::ai::guards;
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{combat, life, turn, zones};
use sim_core::human::{human, legal};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
fn board() -> Game {
    let mut g = table(&["mikaeus_retired", "cloud", "yshtola"]);
    g.round = 6;
    (g.active, g.step) = (Some(P), Step::Main1);
    g.log = Some(vec![]);
    let w = card(&g, "Wastes");
    for p in [P, Q, R] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).library = vec![w; 100];
    }
    g
}
#[derive(Default)]
struct Pick {
    words: Vec<&'static str>,
    seen: Mutex<Vec<(String, Vec<String>)>>,
}
impl Human for Pick {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        let labels: Vec<_> = r.choices.iter().map(ToString::to_string).collect();
        self.seen.lock().unwrap().push((r.prompt.clone(), labels.clone()));
        if labels.is_empty() {
            return Answer::No;
        }
        Answer::Pick(self.words.iter().find_map(|w| labels.iter().position(|s| s.contains(w))).unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}
fn person(g: &mut Game, words: Vec<&'static str>) -> Arc<Pick> {
    let h = Arc::new(Pick { words, ..Default::default() });
    g.humans.add(P, h.clone());
    h
}
fn body(g: &mut Game, p: PlayerId, pow: i32, tgh: i32) -> PermId {
    let m = token(g, p, 1);
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (pow, tgh, false);
    m
}
#[test]
fn ai_and_person_life_symbols_obey_the_mana_floor() {
    for human_seat in [false, true] {
        for name in ["Dismember", "Gitaxian Probe", "Thassa's Oracle"] {
            let mut g = board();
            perm(&mut g, Q, "Trinisphere");
            body(&mut g, Q, 8, 8);
            if name == "Thassa's Oracle" {
                perm(&mut g, P, "Defiler of Dreams");
            }
            let c = card(&g, name);
            g.player_mut(P).hand.push(c);
            g.player_mut(P).mana.add(Kind::C, 3);
            let expected = if name == "Dismember" { 4 } else { 2 };
            if name == "Thassa's Oracle" {
                g.player_mut(P).mana.add(Kind::U, 1);
            }
            if human_seat {
                person(&mut g, vec![if expected == 4 { "4 life" } else { "2 life" }]);
                assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
            } else {
                assert!(sim_core::ai::brain::pay_x(&mut g, P, c, 0, 1, false).unwrap(), "{name}");
            }
            assert_eq!(g.player(P).life, 40 - expected, "{name}, person={human_seat}");
            assert_eq!(
                g.player(P).mana.total() + g.player(P).pool.total(),
                if name == "Thassa's Oracle" { 1 } else { 0 },
                "{name}, person={human_seat}"
            );
        }
    }
}

#[test]
fn mixed_symbols_have_every_distinct_payment_and_accurate_labels() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Baleful Strix");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::U, 1);
    g.player_mut(P).mana.add(Kind::B, 1);
    let h = person(&mut g, vec!["{U} and 2 life"]);
    let (gn, pips) = legal::base_cost(&g, P, c);
    let ways = legal::payment_ways(&g, P, c, gn, &pips, 0);
    for way in [(0, "UB"), (2, "U"), (2, "B"), (4, "")] {
        assert!(ways.iter().any(|w| w.0 == way.0 && w.1 == way.1), "{ways:?} lacks {way:?}");
    }
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
    assert_eq!(g.player(P).life, 38, "{:?}", h.seen.lock().unwrap());
    assert_eq!(g.player(P).pool.total() + g.player(P).mana.total(), 1);
}

#[test]
fn all_symbol_life_and_other_life_are_checked_together() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Baleful Strix");
    person(&mut g, vec![]);
    g.player_mut(P).life = 4;
    let (gn, pips) = legal::base_cost(&g, P, c);
    assert!(legal::payment_ways(&g, P, c, gn, &pips, 1).is_empty());
    assert_eq!(legal::payment_ways(&g, P, c, gn, &pips, 0), vec![(4, String::new())]);
    g.player_mut(P).life_locked = true;
    assert!(legal::payment_ways(&g, P, c, gn, &pips, 0).is_empty());
}

#[test]
fn reminder_keyword_draws_are_flagged() {
    let g = board();
    let c = card(&g, "The Queen of Dale");
    assert!(g.db.get(c).takes_own, "recruit's draw is in reminder text");
}

#[test]
fn a_copys_granted_death_draw_survives_its_creators_departure() {
    use sim_core::state::{DataKey, Val};
    let mut g = board();
    for _ in 0..24 {
        let m = perm(&mut g, P, "Vault Skirge");
        g.perm_mut(m).token = true;
        g.perm_mut(m).data.set(DataKey::JaxisCopy, Val::Bool(true));
        g.perm_mut(m).data.set(DataKey::CopySac, Val::Player(P));
    }
    // Jaxis has left; the delayed sacrifice and granted dies ability belong to each copy.
    let w = card(&g, "Wastes");
    g.player_mut(P).library = vec![w; 25];
    assert_eq!(guards::library_reserve(&g, P), 25);
    assert!(!guards::may_draw(&g, P, 1));
    g.step = Step::End;
    turn::end_step(&mut g, P).unwrap();
    assert_eq!(g.player(P).library.len(), 1);
    assert!(g.player(P).perms.is_empty());
}

#[test]
fn granted_draw_is_on_death_and_not_on_exile() {
    use sim_core::state::{DataKey, Val};
    for die in [true, false] {
        let mut g = board();
        let m = perm(&mut g, P, "Vault Skirge");
        g.perm_mut(m).token = true;
        g.perm_mut(m).data.set(DataKey::JaxisCopy, Val::Bool(true));
        g.perm_mut(m).data.set(DataKey::CopySac, Val::Player(P));
        if die {
            zones::die(&mut g, m, "sac").unwrap();
        } else {
            zones::exile_perm(&mut g, m).unwrap();
        }
        assert_eq!(g.player(P).library.len(), if die { 99 } else { 100 });
    }
}

#[test]
fn optional_empty_library_draws_can_win() {
    for name in ["Laboratory Maniac", "Jace, Wielder of Mysteries"] {
        let mut g = board();
        perm(&mut g, P, name);
        g.player_mut(P).library.clear();
        assert!(guards::may_draw_keeping(&g, P, 1, 7), "{name}");
        zones::draw(&mut g, P, 1, false).unwrap();
        assert_eq!(g.winner, Some(P));
    }
}

#[test]
fn fog_kill_claims_follow_actual_damage_including_unpreventable_damage() {
    for unpreventable in [false, true] {
        let mut g = board();
        g.step = Step::Combat;
        g.player_mut(Q).life = 3;
        let a = body(&mut g, P, 8, 8);
        g.perm_mut(a).eot_kw.push("trample");
        let b = body(&mut g, Q, 1, 1);
        g.fog = Some(g.turn_stamp());
        if unpreventable {
            g.no_prevent = Some(g.turn_stamp());
        }
        let claim = sim_core::ai::lethal::finishes_through(&g, P, Q, &[a], None);
        assert_eq!(claim, unpreventable);
        combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
        life::check_state(&mut g).unwrap();
        assert_eq!(g.player(Q).alive, !unpreventable);
    }
}

#[test]
fn losing_abilities_removes_static_and_discount_text() {
    let mut g = board();
    let medallion = perm(&mut g, P, "Jet Medallion");
    let c = card(&g, "Demonic Tutor");
    assert_eq!(sim_core::engine::mana::cost_of(&g, P, c).generic(), 0);
    g.perm_mut(medallion).neutered = true;
    assert_eq!(sim_core::engine::mana::cost_of(&g, P, c).generic(), 1);
}

#[test]
fn abilityless_sources_have_no_compiled_triggers_or_printed_death_triggers() {
    for name in ["Chromatic Star", "Wurmcoil Engine", "Kitchen Finks"] {
        let mut g = board();
        let m = perm(&mut g, P, name);
        g.perm_mut(m).neutered = true;
        zones::die(&mut g, m, "sac").unwrap();
        sim_core::engine::stack::flush_triggers(&mut g).unwrap();
        assert_eq!(g.player(P).library.len(), 100, "{name}");
        assert!(g.player(P).perms.is_empty(), "{name}");
    }
    let mut g = board();
    let m = perm(&mut g, P, "Grim Haruspex");
    g.perm_mut(m).neutered = true;
    let other = perm(&mut g, P, "Vault Skirge");
    zones::die(&mut g, other, "sac").unwrap();
    assert_eq!(g.player(P).library.len(), 100);
}

#[test]
fn abilityless_end_step_sources_do_not_fire() {
    let mut g = board();
    let m = perm(&mut g, P, "Underworld Breach");
    g.perm_mut(m).neutered = true;
    turn::end_step(&mut g, P).unwrap();
    assert!(g.perm(m).on_bf);
}

#[test]
fn cancelling_a_cast_keeps_previous_payment_record() {
    let mut g = board();
    person(&mut g, vec!["cancel"]);
    let c = card(&g, "Dismember");
    g.player_mut(P).hand.push(c);
    body(&mut g, Q, 8, 8);
    g.player_mut(P).mana.add(Kind::C, 1);
    (g.mana_spent, g.mana_colored) = (7, true);
    human::cast(&mut g, P, c, "hand").unwrap();
    assert_eq!((g.mana_spent, g.mana_colored), (7, true));
}

#[test]
fn vault_never_pays_a_locked_life_total_and_a_person_can_stop() {
    for human_seat in [false, true] {
        let mut g = board();
        g.player_mut(P).life_locked = true;
        if human_seat {
            person(&mut g, vec!["no"]);
        }
        let c = card(&g, "Lim-Dûl's Vault");
        let f = g.registry.get(c).unwrap().resolve.unwrap();
        f(&mut g, P, c, &Default::default()).unwrap();
        assert_eq!(g.player(P).life, 40, "person={human_seat}");
    }
    let mut g = board();
    let h = person(&mut g, vec!["no"]);
    let c = card(&g, "Lim-Dûl's Vault");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(&mut g, P, c, &Default::default()).unwrap();
    assert_eq!(g.player(P).life, 40);
    assert!(h.seen.lock().unwrap().iter().any(|(p, _)| p.contains("pay 1 life")));
}

#[test]
fn chasm_and_redirect_cannot_buy_effects_with_locked_life() {
    let mut g = board();
    let c = card(&g, "Redirect Lightning");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::R, 1);
    g.player_mut(P).life_locked = true;
    assert_eq!(sim_core::impls::t6_redirects::redirect_lightning_life(&g, P), None);
    for human_seat in [false, true] {
        let mut g = board();
        lands(&mut g, P, "Glacial Chasm", 1, false);
        lands(&mut g, P, "Wastes", 1, false);
        body(&mut g, Q, 30, 30);
        g.player_mut(P).life_locked = true;
        g.player_mut(P).life_lock_eot = true;
        if human_seat {
            person(&mut g, vec!["yes"]);
        }
        turn::upkeep(&mut g, P).unwrap();
        assert_eq!(g.player(P).life, 40);
        assert!(!sim_core::engine::values::chasm(&g, P), "person={human_seat}");
    }
}

#[test]
fn combat_draws_wait_until_damage_state_actions() {
    let mut g = table(&["mikaeus_retired", "cloud"]);
    g.round = 6;
    (g.active, g.step) = (Some(P), Step::Combat);
    for p in [P, Q] {
        g.player_mut(p).hand.clear();
    }
    g.player_mut(P).library.clear();
    g.player_mut(Q).life = 1;
    let a = body(&mut g, P, 3, 3);
    g.player_mut(P).insight = Some((g.turn_stamp(), a));
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert_eq!(g.winner, Some(P), "the defender loses before the draw trigger resolves");
    assert!(!g.player(P).decked);
}

#[test]
fn krrik_pays_ability_symbols_and_a_person_can_cancel() {
    use sim_core::engine::mana;
    for human_seat in [false, true] {
        for locked in [false, true] {
            let mut g = board();
            perm(&mut g, P, "K'rrik, Son of Yawgmoth");
            g.player_mut(P).mana.add(Kind::C, 1);
            g.player_mut(P).life_locked = locked;
            if human_seat {
                person(&mut g, vec!["2 life"]);
            }
            assert_eq!(mana::can_pay(&g, P, 1, "B", false), !locked);
            assert_eq!(mana::pay(&mut g, P, 1, "B", false).unwrap().ok(), !locked);
            assert_eq!(g.player(P).life, if locked { 40 } else { 38 });
        }
    }
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    person(&mut g, vec!["cancel"]);
    g.player_mut(P).mana.add(Kind::C, 1);
    assert!(!mana::pay(&mut g, P, 1, "B", false).unwrap().ok());
    assert_eq!(g.player(P).life, 40);
    assert_eq!(g.player(P).mana.total(), 1);
}

#[test]
fn several_life_lands_are_budgeted_as_one_payment() {
    use sim_core::engine::mana;
    for shelter in [false, true] {
        let mut g = board();
        if shelter {
            perm(&mut g, P, "Platinum Angel");
        }
        lands(&mut g, P, "Mana Confluence", 1, false);
        lands(&mut g, P, "Horizon Canopy", 1, false);
        g.player_mut(P).life = 2;
        assert_eq!(mana::can_pay(&g, P, 2, "", false), shelter);
        assert_eq!(mana::pay(&mut g, P, 2, "", false).unwrap().ok(), shelter);
        assert_eq!(g.player(P).life, if shelter { 0 } else { 2 });
        assert!(shelter || g.player(P).lands.iter().all(|&l| !g.perm(l).tapped));
    }
}

#[test]
fn a_persons_handwritten_ability_offers_krrik_life_and_cancellation() {
    for cancel in [false, true] {
        let mut g = board();
        perm(&mut g, P, "K'rrik, Son of Yawgmoth");
        let m = perm(&mut g, P, "Syr Konrad, the Grim");
        g.player_mut(P).mana.add(Kind::C, 1);
        person(&mut g, vec![if cancel { "cancel" } else { "2 life" }]);
        let acts = sim_core::human::model_gaps_a4::abilities(&g, P, m, "Syr Konrad, the Grim").unwrap();
        let why = (acts[0].act)(&mut g, P, m).unwrap();
        if cancel {
            assert_eq!(g.player(P).life, 40);
            assert_eq!(g.player(P).library.len(), 100);
            assert_eq!(g.player(P).mana.total() + g.player(P).pool.total(), 1);
        } else {
            assert!(why.is_none(), "{why:?}");
            assert_eq!(g.player(P).life, 38);
            assert_eq!(g.player(P).library.len(), 99);
        }
    }
}

#[test]
fn mana_source_life_and_symbol_life_share_a_single_budget() {
    let mut g = board();
    let c = card(&g, "Dismember");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).life = 14;
    lands(&mut g, P, "Horizon Canopy", 11, false);
    for _ in 0..10 {
        perm(&mut g, Q, "Sphere of Resistance");
    }
    let before = g.clone();
    assert!(!sim_core::ai::brain::pay_x(&mut g, P, c, 0, 1, false).unwrap());
    assert_eq!(g.player(P).life, before.player(P).life);
    assert_eq!(g.player(P).lands, before.player(P).lands);
    assert!(g.player(P).lands.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
fn a_coloured_reduction_is_not_charged_as_life() {
    use sim_core::state::{DataKey, Val};
    let mut g = board();
    let m = perm(&mut g, P, "Morophon, the Boundless");
    g.perm_mut(m).data.set(DataKey::Ctype, Val::Str("bird"));
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Baleful Strix");
    g.player_mut(P).hand.push(c);
    assert!(sim_core::ai::brain::pay_x(&mut g, P, c, 0, 1, false).unwrap());
    assert_eq!(g.player(P).life, 40);
}

#[test]
fn krrik_can_pay_black_symbols_of_an_alternative_cost() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Lingering Souls");
    zones::put_in_gy(&mut g, P, c);
    g.player_mut(P).mana.add(Kind::C, 1);
    assert!(sim_core::ai::brain::do_cast(&mut g, P, c, Some("gy")).unwrap());
    assert_eq!(g.player(P).life, 38);
    assert!(g.player(P).exile.contains(&c));
}

struct Digs(Mutex<usize>);
impl Human for Digs {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.prompt.contains("pay 1 life") {
            let mut n = self.0.lock().unwrap();
            let k = usize::from(*n >= 2);
            *n += 1;
            return Answer::Pick(k);
        }
        Answer::Pick(0)
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}
#[test]
fn vault_asks_again_for_each_repeat() {
    let mut g = board();
    let h = Arc::new(Digs(Mutex::new(0)));
    g.humans.add(P, h.clone());
    let c = card(&g, "Lim-Dûl's Vault");
    g.registry.get(c).unwrap().resolve.unwrap()(&mut g, P, c, &Default::default()).unwrap();
    assert_eq!(*h.0.lock().unwrap(), 3);
    assert_eq!(g.player(P).life, 38);
    assert_eq!(g.player(P).library.len(), 100);
}

#[test]
fn mana_only_spell_helpers_do_not_invent_a_life_cost_for_taxes() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    g.player_mut(P).life_locked = true;
    g.player_mut(P).mana.add(Kind::C, 1);
    let c = card(&g, "Demonic Tutor");
    // A caller may be paying only the mana tax of an alternative/free cost, with no black symbol due.
    assert!(sim_core::testkit::parts::can_pay_spell(&g, P, c, 1, "", false));
    assert!(sim_core::testkit::parts::pay_spell(&mut g, P, c, 1, "", false).unwrap());
    assert_eq!(g.player(P).life, 40);
}

#[test]
fn the_ai_counter_executor_uses_the_shared_symbol_price() {
    let mut g = board();
    perm(&mut g, Q, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Undermine");
    let target = card(&g, "Sol Ring");
    g.player_mut(Q).hand.push(c);
    g.player_mut(Q).mana.add(Kind::C, 1);
    g.player_mut(Q).mana.add(Kind::U, 2);
    assert!(sim_core::engine::stack::pay_counter(&mut g, Q, c, Some(target)).unwrap());
    assert_eq!(g.player(Q).life, 38);
}

#[test]
fn a_persons_delve_payment_is_not_charged_the_mana_minimum_twice() {
    for name in ["Treasure Cruise", "Dig Through Time"] {
        let mut g = board();
        perm(&mut g, Q, "Trinisphere");
        let c = card(&g, name);
        let w = card(&g, "Wastes");
        g.player_mut(P).hand.push(c);
        g.player_mut(P).gy = vec![w; 7];
        person(&mut g, vec![]);
        let (gn, ps) = legal::base_cost(&g, P, c);
        assert_eq!(gn, 0);
        g.player_mut(P).mana.add(Kind::U, ps.len() as u32);
        assert!(!legal::payment_ways(&g, P, c, gn, &ps, 0).is_empty(), "{name}: payable quote");
        assert!(legal::check_cast(&mut g, P, c, "hand").is_none(), "{name}");
    }
}

#[test]
fn a_locked_total_uses_mana_for_a_counters_printed_phyrexian_symbol() {
    for blue_mana in [false, true] {
        let mut g = board();
        let c = card(&g, "Mental Misstep");
        let target = card(&g, "Sol Ring");
        g.player_mut(Q).hand.push(c);
        g.player_mut(Q).life_locked = true;
        if blue_mana {
            g.player_mut(Q).mana.add(Kind::U, 1);
        }
        assert_eq!(sim_core::engine::stack::pay_counter(&mut g, Q, c, Some(target)).unwrap(), blue_mana);
        assert_eq!(g.player(Q).life, 40);
        assert_eq!(g.player(Q).mana.total(), 0);
    }
}

#[test]
fn a_blitz_delayed_sacrifice_survives_ability_loss() {
    let mut g = board();
    let c = card(&g, "Jaxis, the Troublemaker");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::C, 1);
    g.player_mut(P).mana.add(Kind::R, 1);
    assert!(sim_core::impls::partials::jaxis_blitz_go(&mut g, P, c.0 as i64).unwrap());
    let m = *g.player(P).perms.last().unwrap();
    g.perm_mut(m).neutered = true;
    turn::end_step(&mut g, P).unwrap();
    assert!(!g.perm(m).on_bf, "the independent delayed sacrifice still happens");
    assert_eq!(g.player(P).library.len(), 100, "the granted draw ability was lost");
}

#[test]
fn an_escape_executor_pays_life_for_each_black_symbol_it_drops() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Woe Strider");
    let w = card(&g, "Wastes");
    zones::put_in_gy(&mut g, P, c);
    g.player_mut(P).gy.extend([w; 4]);
    lands(&mut g, P, "Swamp", 4, false);
    let situation = sim_core::ai::brain::Situation::new(&g, P);
    let options = sim_core::ai::brain::hook_options(&mut g, P, &situation, Some(false)).unwrap();
    let action = options.iter().find(|o| o.label == "escape Woe Strider").unwrap().act.as_ref().unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P, action).unwrap());
    assert_eq!(g.player(P).life, 38);
}

#[test]
fn madness_pays_the_actual_alternative_symbols_for_ai_and_person() {
    for human_seat in [false, true] {
        let mut g = board();
        perm(&mut g, P, "K'rrik, Son of Yawgmoth");
        let c = card(&g, "Kitchen Imp");
        if human_seat {
            person(&mut g, vec!["2 life"]);
        }
        sim_core::impls::madness::exile_discarded(&mut g, P, c);
        sim_core::impls::madness::resolve(&mut g, P, c).unwrap();
        assert_eq!(g.player(P).life, 38, "person={human_seat}");
        assert!(g.player(P).perms.iter().any(|&m| g.perm(m).cd == Some(c)), "person={human_seat}");
    }
}
