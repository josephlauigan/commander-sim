//! Independent adversarial review of 8726213bd..1d2f1c3b1. Open defects remain executable with --ignored.
use sim_core::ai::{guards, search};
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
    let mut g = table(&["mikaeus", "cloud", "yshtola"]);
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
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn probe_with_trinisphere_paying_mana_costs_three_mana() {
    // Oracle: a spell that would cost less than three mana costs three mana.
    let mut g = board();
    perm(&mut g, Q, "Trinisphere");
    let c = card(&g, "Gitaxian Probe");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec!["{U}"]);
    g.player_mut(P).mana.add(Kind::C, 2);
    g.player_mut(P).mana.add(Kind::U, 1);
    assert_eq!(legal::base_cost(&g, P, c), (2, "U".into()));
    assert!(legal::check_cast(&mut g, P, c, "hand").is_none());
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
    assert_eq!(g.player(P).mana.total() + g.player(P).pool.total(), 0);
    assert_eq!(g.player(P).life, 40);
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn dismember_with_trinisphere_paying_life_still_costs_three_mana() {
    // Choosing life for both symbols leaves one mana before Trinisphere sets the minimum to three.
    let mut g = board();
    perm(&mut g, Q, "Trinisphere");
    body(&mut g, Q, 8, 8);
    let c = card(&g, "Dismember");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec!["4 life"]);
    g.player_mut(P).mana.add(Kind::C, 3);
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
    assert_eq!(g.player(P).life, 36);
    assert_eq!(
        g.player(P).mana.total() + g.player(P).pool.total(),
        0,
        "Trinisphere's minimum counts mana actually paid"
    );
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn defiler_with_trinisphere_discount_leaves_three_mana_due() {
    // Defiler is a reduction before Trinisphere, not a Phyrexian symbol in the fixed total.
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, Q, "Trinisphere");
    let c = card(&g, "Thassa's Oracle");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec!["2 life"]);
    g.player_mut(P).mana.add(Kind::C, 2);
    g.player_mut(P).mana.add(Kind::U, 1);
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
    assert_eq!(g.player(P).life, 38);
    assert_eq!(g.player(P).mana.total() + g.player(P).pool.total(), 0);
}
#[test]
fn cancel_phyrexian_payment_preserves_game_and_rng() {
    let mut g = board();
    body(&mut g, Q, 8, 8);
    let c = card(&g, "Dismember");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec!["cancel"]);
    g.player_mut(P).mana.add(Kind::C, 1);
    let before = g.clone();
    human::cast(&mut g, P, c, "hand").unwrap();
    assert_eq!(g.log, before.log);
    assert_eq!(g.player(P).hand, before.player(P).hand);
    assert_eq!(g.player(P).life, before.player(P).life);
    assert_eq!(g.player(P).mana.total(), before.player(P).mana.total());
    assert_eq!(format!("{:?}", g.rng), format!("{:?}", before.rng));
    assert!(g.stack.is_empty());
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn locked_life_total_forbids_defiler_discount_for_ai() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    g.player_mut(P).life_locked = true;
    let c = card(&g, "Thassa's Oracle");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::U, 1);
    assert!(!sim_core::impls::blue_cards::defiler_discount(&g, P, c));
}

#[test]
fn jaxis_blitz_and_its_copies_have_a_forced_draw_flag() {
    let g = board();
    let d = g.db.get(card(&g, "Jaxis, the Troublemaker"));
    assert!(d.takes_own, "Blitz grants a mandatory dies draw; copies draw when sacrificed at the end step");
}
#[test]
fn jaxis_copies_cannot_bypass_the_draw_reserve_shortcut() {
    use sim_core::state::{DataKey, Val};
    let mut g = board();
    let j = perm(&mut g, P, "Jaxis, the Troublemaker");
    g.perm_mut(j).data.set(DataKey::Blitz, Val::Bool(true));
    for _ in 0..20 {
        let m = body(&mut g, P, 1, 1);
        g.perm_mut(m).data.set(DataKey::JaxisCopy, Val::Bool(true));
    }
    let w = card(&g, "Wastes");
    g.player_mut(P).library = vec![w; 22];
    assert_eq!(guards::library_reserve(&g, P), 22, "twenty copies, Jaxis, next draw step");
    assert!(!guards::may_draw(&g, P, 1), "taking one more decks the player");
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn defiler_discount_is_off_when_defiler_loses_abilities() {
    let mut g = board();
    let m = perm(&mut g, P, "Defiler of Dreams");
    g.perm_mut(m).neutered = true;
    let c = card(&g, "Thassa's Oracle");
    assert!(!sim_core::impls::blue_cards::defiler_discount(&g, P, c));
    person(&mut g, vec![]);
    assert_eq!(legal::life_symbols(&g, P, c, "UU"), "");
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn a_neutered_breach_has_no_end_step_sacrifice_trigger() {
    let mut g = board();
    let m = perm(&mut g, P, "Underworld Breach");
    g.perm_mut(m).neutered = true;
    g.step = Step::End;
    turn::end_step(&mut g, P).unwrap();
    assert!(g.perm(m).on_bf);
}
#[test]
fn lost_deathtouch_does_not_kill_but_a_later_grant_does() {
    for granted in [false, true] {
        let mut g = board();
        let a = body(&mut g, P, 5, 5);
        let b = perm(&mut g, Q, "Vampire Nighthawk");
        let x = g.perm_mut(b);
        x.neutered = true;
        x.dt = false;
        x.lifelink = false;
        x.pow = 1;
        x.tgh = 3;
        if granted {
            g.perm_mut(b).eot_kw.push("deathtouch");
        }
        g.step = Step::Combat;
        combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
        life::check_state(&mut g).unwrap();
        assert_eq!(g.perm(a).on_bf, !granted);
    }
}
#[test]
fn reserve_lookahead_changes_no_real_game_state() {
    let mut g = board();
    perm(&mut g, P, "Phyrexian Arena");
    perm(&mut g, Q, "Tombstone Stairwell");
    perm(&mut g, P, "Liliana, Dreadhorde General");
    let c = card(&g, "Vampire Nighthawk");
    g.player_mut(P).gy = vec![c; 4];
    lands(&mut g, Q, "Swamp", 10, false);
    let before = search::copy_of(&g);
    let logs = g.log.clone();
    let rng = g.rng.clone();
    guards::library_reserve(&g, P);
    guards::library_reserve(&g, P);
    assert_eq!(g.players, before.players);
    assert_eq!(g.perms, before.perms);
    assert_eq!((g.active, g.step, g.round, g.work), (before.active, before.step, before.round, before.work));
    assert_eq!(g.log, logs);
    assert_eq!(g.rng, rng);
}

#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn abilityless_chromatic_star_has_no_self_dies_trigger() {
    let mut g = board();
    let m = perm(&mut g, P, "Chromatic Star");
    g.perm_mut(m).neutered = true;
    let before = g.player(P).library.len();
    zones::die(&mut g, m, "sac").unwrap();
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(P).library.len(), before);
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn cancelling_after_choosing_x_preserves_previous_mana_spent() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Torment of Hailfire");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::C, 3);
    g.mana_spent = 7;
    g.mana_colored = true;
    person(&mut g, vec!["X = 2", "cancel"]);
    human::cast(&mut g, P, c, "hand").unwrap();
    assert_eq!((g.mana_spent, g.mana_colored), (7, true));
    assert!(g.player(P).hand.contains(&c));
}

#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn mixed_defiler_krrik_symbols_offer_each_independent_payment() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Baleful Strix");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).mana.add(Kind::U, 1);
    let h = person(&mut g, vec!["2 life"]);
    let (gn, pips) = legal::base_cost(&g, P, c);
    let ways = legal::payment_ways(&g, P, c, gn, &pips, 0);
    assert!(ways.contains(&(2, "U".into())), "pay U and 2 life for B; got {ways:?}");
    assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none(), "{:?}", h.seen.lock().unwrap());
    assert_eq!(g.player(P).life, 38);
}
#[test]
#[ignore = "a8 adversarial: open defect, see vivi-cards-a8-adv.md"]
fn defiler_pay_life_options_use_the_same_floor_as_trinisphere() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    perm(&mut g, Q, "Trinisphere");
    let c = card(&g, "Thassa's Oracle");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec![]);
    g.player_mut(P).mana.add(Kind::C, 1);
    g.player_mut(P).mana.add(Kind::U, 1);
    let (gn, pips) = legal::base_cost(&g, P, c);
    assert!(
        legal::payment_ways(&g, P, c, gn, &pips, 0).is_empty(),
        "two mana cannot pay Trinisphere even with Defiler"
    );
}

fn floating(g: &Game) -> u32 {
    g.player(P).mana.total() + g.player(P).pool.total()
}
#[test]
fn payments_from_every_zone_charge_the_actual_pool_once() {
    use sim_core::state::{DataKey, Val};
    // The increase and reduction cancel before the entire price, including optional symbols, is paid.
    for way in ["hand", "impulse", "will", "emry", "escape", "muldrotha", "retrace", "lurrus", "noctis", "flashback"] {
        for life_answer in [false, true] {
            for cancel in [false, true] {
                let mut g = board();
                let artifact = matches!(way, "emry" | "muldrotha" | "lurrus" | "noctis");
                let name = if artifact { "Vault Skirge" } else { "Dismember" };
                let c = card(&g, name);
                let w = card(&g, "Wastes");
                let zone = if matches!(way, "hand" | "impulse") { "hand" } else { "gy" };
                if zone == "hand" {
                    g.player_mut(P).hand.push(c);
                } else {
                    zones::put_in_gy(&mut g, P, c);
                }
                match way {
                    "impulse" => g.player_mut(P).impulse.push(c),
                    "will" => {
                        g.player_mut(P).yawg = true;
                        g.player_mut(P).yawg_gy.push(c);
                    }
                    "emry" => {
                        let m = perm(&mut g, P, "Emry, Lurker of the Loch");
                        let st = g.turn_stamp();
                        g.perm_mut(m).data.set(DataKey::Emry, Val::List(vec![Val::Stamp(st), Val::Card(c)]));
                    }
                    "escape" => {
                        perm(&mut g, P, "Underworld Breach");
                        g.player_mut(P).gy.extend([w; 3]);
                    }
                    "muldrotha" => {
                        perm(&mut g, P, "Muldrotha, the Gravetide");
                    }
                    "retrace" => {
                        g.player_mut(P).emblems.push(sim_core::impls::t12_windgrace::WRENN_EMBLEM);
                        g.player_mut(P).hand.push(w);
                    }
                    "lurrus" => {
                        perm(&mut g, P, "Lurrus of the Dream-Den");
                    }
                    "noctis" => {
                        perm(&mut g, P, "Noctis, Prince of Lucis");
                    }
                    "flashback" => {
                        g.player_mut(P).fb_grant = Some((g.turn_stamp(), vec![c]));
                    }
                    _ => {}
                }
                perm(&mut g, Q, "Sphere of Resistance");
                perm(&mut g, P, "Jet Medallion");
                body(&mut g, Q, 8, 8);
                let symbols = if artifact { 1 } else { 2 };
                g.player_mut(P).mana.add(Kind::C, 2);
                g.player_mut(P).mana.add(Kind::B, symbols);
                let word = if cancel {
                    "cancel"
                } else if life_answer && artifact {
                    "2 life"
                } else if life_answer {
                    "4 life"
                } else {
                    "{B}"
                };
                // A zone/type question is separate from the one payment question.
                let h = person(&mut g, vec![word]);
                let before = g.clone();
                let why = human::cast(&mut g, P, c, zone).unwrap();
                let seen = h.seen.lock().unwrap();
                assert!(why.is_none(), "{way} {life_answer} {cancel}: {why:?} {seen:?}");
                if cancel {
                    assert_eq!(g.players, before.players, "{way} {seen:?}");
                    assert_eq!(g.perms, before.perms, "{way} {seen:?}");
                    assert_eq!(g.log, before.log);
                    assert_eq!(g.rng, before.rng);
                } else {
                    let extra = if way == "noctis" { 3 } else { 0 };
                    let phy = if life_answer { 2 * symbols as i32 } else { 0 };
                    assert_eq!(g.player(P).life, 40 - extra - phy, "{way} {seen:?}");
                    let spent = 1 + if life_answer { 0 } else { symbols };
                    assert_eq!(floating(&g), 2 + symbols - spent, "{way} {seen:?}");
                    let prompts =
                        seen.iter().filter(|(p, _)| p.contains("mana or life") || p.contains("without life")).count();
                    assert_eq!(prompts, 1, "{way} {seen:?}");
                }
            }
        }
    }
}
#[test]
fn commander_tax_and_krrik_life_are_paid_from_one_quote() {
    for life_answer in [false, true] {
        let mut g = board();
        perm(&mut g, P, "K'rrik, Son of Yawgmoth");
        let c = g.player(P).cmd;
        g.player_mut(P).tax = 6;
        g.player_mut(P).cmd_in_zone = true;
        person(&mut g, vec![if life_answer { "6 life" } else { "{B}{B}{B}" }]);
        let (gn, ps) = legal::base_cost(&g, P, c);
        assert_eq!((gn, ps), (9, "BBB".into()));
        g.player_mut(P).mana.add(Kind::C, 10);
        g.player_mut(P).mana.add(Kind::B, 3);
        assert!(human::cast(&mut g, P, c, "cmd").unwrap().is_none());
        assert_eq!(g.player(P).life, if life_answer { 34 } else { 40 });
        assert_eq!(floating(&g), if life_answer { 4 } else { 1 });
    }
}
#[test]
fn generated_kill_claims_match_real_combat_with_prevention_and_first_strike() {
    use sim_core::ai::lethal;
    let mut errors = vec![];
    let mut claims = 0;
    for i in 0u32..4096 {
        let mut g = board();
        g.log = None;
        g.step = Step::Combat;
        g.player_mut(Q).life = 1 + (i % 9) as i32;
        let a = body(&mut g, P, 1 + ((i / 7) % 12) as i32, 1 + ((i / 13) % 8) as i32);
        let b = body(&mut g, Q, ((i / 3) % 7) as i32, 1 + ((i / 17) % 7) as i32);
        g.perm_mut(a).eot_kw.push("trample");
        for (m, n) in [(a, i), (b, i / 8)] {
            for (bit, k) in [
                (1, "first strike"),
                (2, "double strike"),
                (4, "deathtouch"),
                (8, "lifelink"),
                (16, "indestructible"),
                (32, "infect"),
                (64, "wither"),
            ] {
                if n & bit != 0 {
                    g.perm_mut(m).eot_kw.push(k);
                }
            }
        }
        if i % 19 == 0 {
            let m = perm(&mut g, Q, "Gisela, Blade of Goldnight");
            g.perm_mut(m).tapped = true;
        }
        if i % 23 == 0 {
            let m = perm(&mut g, Q, "Rhox Faithmender");
            g.perm_mut(m).tapped = true;
        }
        let claim = lethal::finishes_through(&g, P, Q, &[a], None);
        claims += usize::from(claim);
        if claim {
            combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
            life::check_state(&mut g).unwrap();
            if g.player(Q).alive && errors.len() < 20 {
                errors.push(format!("case {i}: life {} poison {}", g.player(Q).life, g.player(Q).poison));
            }
        }
    }
    assert!(claims > 100, "too few claims: {claims}");
    assert!(errors.is_empty(), "false kill claims: {errors:?}");
}
#[test]
fn draw_reserve_handles_skips_elimination_and_empty_library_wins() {
    for skipped in [false, true] {
        for gone in [false, true] {
            let mut g = board();
            perm(&mut g, P, "The Theorist, Jace Beleren");
            perm(&mut g, P, "Phyrexian Arena");
            if skipped {
                perm(&mut g, Q, "Necropotence");
            }
            if gone {
                life::eliminate(&mut g, R);
            }
            let reserve = guards::library_reserve(&g, P);
            let mut h = search::copy_of(&g);
            h.step = Step::End;
            turn::end_step(&mut h, P).unwrap();
            for q in [Q, R, P] {
                if !h.player(q).alive {
                    continue;
                }
                turn::step_start(&mut h, q).unwrap();
                if q != P {
                    h.step = Step::End;
                    turn::end_step(&mut h, q).unwrap();
                }
            }
            assert_eq!(reserve, 100 - h.player(P).library.len(), "skipped={skipped}, gone={gone}");
        }
    }
    for winner in ["Laboratory Maniac", "Jace, Wielder of Mysteries"] {
        let mut g = board();
        perm(&mut g, P, winner);
        g.player_mut(P).library.clear();
        assert!(!guards::empty_is_loss(&g, P));
        assert_eq!(guards::library_reserve(&g, P), 0);
        turn::draw_step(&mut g, P).unwrap();
        assert_eq!(g.winner, Some(P));
    }
}

#[test]
#[ignore = "a8 adversarial: lethal estimate ignores an active fog"]
fn a_kill_claim_accounts_for_an_existing_fog() {
    let mut g = board();
    g.step = Step::Combat;
    g.player_mut(Q).life = 3;
    let a = body(&mut g, P, 8, 8);
    g.perm_mut(a).eot_kw.push("trample");
    let b = body(&mut g, Q, 1, 1);
    g.fog = Some(g.turn_stamp());
    let claim = sim_core::ai::lethal::finishes_through(&g, P, Q, &[a], None);
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!claim || !g.player(Q).alive, "claim={claim}, actual life={}", g.player(Q).life);
}
#[test]
fn regeneration_between_double_strike_steps_removes_the_blocker_from_combat() {
    let mut g = board();
    g.step = Step::Combat;
    let a = body(&mut g, P, 6, 6);
    g.perm_mut(a).eot_kw.extend(["double strike", "trample"]);
    let b = perm(&mut g, Q, "Skithiryx, the Blight Dragon");
    g.player_mut(Q).mana.add(Kind::B, 2);
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.perm(b).on_bf, "Skithiryx regenerates in the first damage step");
    assert!(g.perm(a).on_bf);
    assert_eq!(g.player(Q).life, 32, "2 trample first, 6 after regeneration removed the blocker");
    assert_eq!(g.perm(a).plus, 0, "the regenerated blocker deals no infect damage");
}

#[test]
#[ignore = "a8 adversarial: AI Krrik spell discount ignores locked life"]
fn krrik_cannot_pay_a_spells_black_symbol_with_locked_life() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = card(&g, "Demonic Tutor");
    g.player_mut(P).hand.push(c);
    g.player_mut(P).life_locked = true;
    g.player_mut(P).mana.add(Kind::C, 1);
    assert!(
        !sim_core::ai::brain::pay_x(&mut g, P, c, 0, 1, false).unwrap(),
        "a locked total cannot pay the black symbol"
    );
    assert_eq!(g.player(P).mana.total(), 1, "failed payment consumes nothing");
}

#[test]
fn defilers_life_discount_is_a_choice_for_the_person() {
    for (copies, life_paid, blue_spent) in [(1, 0, 2), (1, 2, 1), (2, 4, 0)] {
        let mut g = board();
        // The second Defiler is a token copy; Defiler is not legendary.
        for _ in 0..copies {
            perm(&mut g, P, "Defiler of Dreams");
        }
        let c = card(&g, "Thassa's Oracle");
        g.player_mut(P).hand.push(c);
        g.player_mut(P).mana.add(Kind::U, 3);
        person(
            &mut g,
            vec![match life_paid {
                0 => "{U}{U}",
                2 => "2 life",
                _ => "4 life",
            }],
        );
        assert!(human::cast(&mut g, P, c, "hand").unwrap().is_none());
        assert_eq!(g.player(P).life, 40 - life_paid);
        assert_eq!(floating(&g), 3 - blue_spent);
    }
}

#[test]
fn life_payment_legality_is_independent_of_survival_shelters() {
    for shelter in ["", "Platinum Angel", "Phyrexian Unlife"] {
        for grace in [false, true] {
            for locked in [false, true] {
                for life_total in [-1, 0, 1, 2, 3, 4, 40] {
                    let mut g = board();
                    if !shelter.is_empty() {
                        perm(&mut g, P, shelter);
                    }
                    if grace {
                        let c = card(&g, "Angel's Grace");
                        g.registry.get(c).unwrap().resolve.unwrap()(&mut g, P, c, &sim_core::state::Ctx::default())
                            .unwrap();
                    }
                    g.player_mut(P).life = life_total;
                    g.player_mut(P).life_locked = locked;
                    for cost in [0, 1, 2, 4] {
                        assert_eq!(
                            sim_core::engine::mana::can_pay_life(&g, P, cost),
                            cost == 0 || !locked && life_total >= cost,
                            "{shelter}, grace={grace}, locked={locked}, life={life_total}, cost={cost}"
                        );
                    }
                    person(&mut g, vec![]);
                    g.player_mut(P).mana.add(Kind::C, 1);
                    let c = card(&g, "Dismember");
                    let ways = legal::payment_ways(&g, P, c, 1, "BB", 0);
                    assert_eq!(!ways.is_empty(), !locked && life_total >= 4);
                    let ways = legal::payment_ways(&g, P, c, 1, "BB", 3);
                    assert_eq!(!ways.is_empty(), !locked && life_total >= 7, "two costs in one payment");
                }
            }
        }
    }
}
#[test]
#[ignore = "a8 adversarial: Queen of Dale recruit reminder loses its forced-draw flag"]
fn all_oracle_forced_draw_clauses_have_a_conservative_flag() {
    // Include reminder text and keyword descriptions, in addition to the author's trigger-only scan.
    let cache: serde_json::Value = serde_json::from_str(include_str!("../../../../data/scryfall_cache.json")).unwrap();
    let g = board();
    let mut misses = vec![];
    let mut checked = 0;
    for d in g.db.iter().filter(|d| d.perm || d.land) {
        let key = d.name.to_lowercase();
        let Some(r) = cache.get(&key) else {
            continue;
        };
        let mut texts = vec![r["oracle_text"].as_str().unwrap_or("")];
        for f in r["card_faces"].as_array().into_iter().flatten() {
            texts.push(f["oracle_text"].as_str().unwrap_or(""));
        }
        for text in texts {
            for line in text.lines() {
                let l = line.to_lowercase();
                // Activated choices and explicit optional draws are not a forced draw.
                if l.starts_with("dredge ")
                    || l.starts_with("if you would draw ")
                    || l.contains(':')
                    || l.contains("may draw")
                    || l.contains("can't draw")
                    || l.contains("cannot draw")
                {
                    continue;
                }
                let forced = ["draw a card", "draw two cards", "draw three cards", "draws a card", "draws two cards"]
                    .iter()
                    .any(|x| l.contains(x));
                if forced {
                    checked += 1;
                    if !d.takes_own && !d.takes_others {
                        misses.push(format!("{}: {line}", d.name));
                    }
                }
            }
        }
    }
    assert!(checked > 50, "{checked}");
    assert!(misses.is_empty(), "{misses:#?}");
}

#[test]
fn krrik_with_x_kicker_flashback_and_rivaz_pays_the_combined_price() {
    for (name, zone, generic, symbols, answer) in [
        ("Torment of Hailfire", "hand", 3, 2, "X = 3"),
        ("Bloodchief's Thirst", "hand", 2, 2, "Ancient Silver Dragon"),
        ("Lingering Souls", "gy", 1, 1, ""),
        ("Skithiryx, the Blight Dragon", "gy", 3, 2, ""),
    ] {
        let mut g = board();
        perm(&mut g, P, "K'rrik, Son of Yawgmoth");
        perm(&mut g, P, if name == "Lingering Souls" { "Pearl Medallion" } else { "Jet Medallion" });
        perm(&mut g, Q, "Sphere of Resistance");
        if name == "Skithiryx, the Blight Dragon" {
            perm(&mut g, P, "Rivaz of the Claw");
        }
        if name == "Bloodchief's Thirst" {
            perm(&mut g, Q, "Ancient Silver Dragon");
        } else {
            body(&mut g, Q, 6, 6);
        }
        let c = card(&g, name);
        if zone == "hand" {
            g.player_mut(P).hand.push(c);
        } else {
            zones::put_in_gy(&mut g, P, c);
        }
        g.player_mut(P).mana.add(Kind::C, generic + 1);
        g.player_mut(P).mana.add(Kind::B, symbols);
        let life_word = if symbols == 1 { "2 life" } else { "4 life" };
        let h = person(&mut g, if answer.is_empty() { vec![life_word] } else { vec![answer, life_word] });
        let why = human::cast(&mut g, P, c, zone).unwrap();
        assert!(why.is_none(), "{name}: {why:?} {:?}", h.seen.lock().unwrap());
        assert_eq!(g.player(P).life, 40 - 2 * symbols as i32, "{name}: {:?}", h.seen.lock().unwrap());
        assert_eq!(floating(&g), 1 + symbols, "{name}: {:?}", h.seen.lock().unwrap());
    }
}

#[test]
#[ignore = "a8 adversarial: abilityless Krrik still substitutes life for black mana"]
fn abilityless_krrik_does_not_substitute_life_for_a_black_symbol() {
    let mut g = board();
    let m = perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    g.perm_mut(m).neutered = true;
    let c = card(&g, "Demonic Tutor");
    g.player_mut(P).hand.push(c);
    person(&mut g, vec![]);
    g.player_mut(P).mana.add(Kind::C, 1);
    let (gn, pips) = legal::base_cost(&g, P, c);
    assert!(
        legal::payment_ways(&g, P, c, gn, &pips, 0).is_empty(),
        "no black mana and no ability granting the substitution"
    );
}

#[test]
#[ignore = "a8 adversarial: draw guard refuses a winning draw from an empty library"]
fn an_optional_draw_that_wins_on_empty_is_allowed() {
    for name in ["Laboratory Maniac", "Jace, Wielder of Mysteries"] {
        let mut g = board();
        perm(&mut g, P, name);
        g.player_mut(P).library.clear();
        assert!(guards::may_draw(&g, P, 1), "{name}: drawing from empty wins rather than loses");
        zones::draw(&mut g, P, 1, false).unwrap();
        life::check_state(&mut g).unwrap();
        assert_eq!(g.winner, Some(P));
    }
}

#[test]
#[ignore = "a8 adversarial: missing recruit flag bypasses an exactly-sized reserve"]
fn recruit_copies_cannot_bypass_the_draw_reserve_shortcut() {
    let mut g = board();
    // Twenty-four nonlegendary Helm-of-the-Host copies, with the original Queen still present.
    for i in 0..25 {
        let m = perm(&mut g, P, "The Queen of Dale");
        if i < 24 {
            g.perm_mut(m).token = true;
            g.perm_mut(m).exc.not_legendary = true;
        }
    }
    let mirror = perm(&mut g, Q, "Panoptic Mirror");
    let c = card(&g, "Demonic Tutor");
    g.player_mut(Q).exile.push(c);
    g.imprint.push((mirror, c));
    let w = card(&g, "Wastes");
    g.player_mut(P).library = vec![w; 26];
    assert_eq!(guards::library_reserve(&g, P), 26, "25 forced recruits at Q's upkeep, then P's draw step");
    assert!(!guards::may_draw(&g, P, 1), "the missing recruit flag must not declare 26 cards safe for 27 draws");
}
