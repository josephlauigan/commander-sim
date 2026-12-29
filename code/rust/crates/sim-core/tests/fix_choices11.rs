//! Repairs from the eleventh choices brief. Oracle source: code/data/scryfall_cache.json.
use sim_core::engine::reserve::{self, Later};
use sim_core::ids::PlayerId;
use sim_core::testkit::*;

const P: PlayerId = PlayerId(0);

#[test]
fn a_long_sequence_of_zero_costs_keeps_a_simple_payment_payable() {
    let mut g = table_with(&["sisay-legends-toolbox", "krenko-mono-red-goblins"], 1, 40);
    lands(&mut g, P, "Forest", 2, false);
    let mut plan = vec![Later::ability(0, ""); 2000];
    plan.push(Later::ability(0, "G"));
    assert!(reserve::payable(&g, P, &plan));
}

use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::state::{Ctx, Game, Step};
use std::sync::Arc;

fn board(human: bool) -> Game {
    let mut g = table_with(&["sisay-legends-toolbox", "krenko-mono-red-goblins"], 1, 40);
    for pl in &mut g.players {
        pl.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    if human {
        g.humans.add(
            P,
            Arc::new(ScriptHuman::from_fn(|r: &Request| {
                if r.kind == "priority" {
                    Answer::Action(serde_json::json!({"do":"pass"}))
                } else if r.choices.is_empty() {
                    Answer::Yes
                } else {
                    Answer::Pick(0)
                }
            })),
        );
    }
    g
}

#[test]
fn mandatory_return_and_tap_costs_are_paid_before_the_spell_enters() {
    for human in [false, true] {
        for name in ["Fear of Isolation", "Warlord's Elite"] {
            let mut g = board(human);
            let a = token(&mut g, P, 1);
            let b = token(&mut g, P, 1);
            let c = hand(&mut g, P, &[name])[0];
            assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap().was_cast());
            if name == "Fear of Isolation" {
                assert_eq!(usize::from(g.perm(a).on_bf) + usize::from(g.perm(b).on_bf), 1, "human {human}");
            } else {
                assert!(g.perm(a).tapped && g.perm(b).tapped, "human {human}");
            }
        }
    }
}

#[test]
fn mandatory_sacrifice_legality_is_shared_by_ai_and_person() {
    for human in [false, true] {
        for kind in ["commander", "army", "no_sac", "planeswalker", "treasure"] {
            let mut g = board(human);
            let mut food = None;
            let name = match kind {
                "commander" => {
                    let m = perm(&mut g, P, "Captain Sisay");
                    g.perm_mut(m).is_cmd = true;
                    food = Some(m);
                    "Culling the Weak"
                }
                "army" => {
                    zones::amass(&mut g, P, 1).unwrap();
                    food = Some(g.player(P).perms[0]);
                    "Diabolic Intent"
                }
                "no_sac" => {
                    food = Some(perm(&mut g, P, "Alexios, Deimos of Kosmos"));
                    "Diabolic Intent"
                }
                "planeswalker" => {
                    food = Some(perm(&mut g, P, "Liliana of the Veil"));
                    "Silence the Echo"
                }
                _ => {
                    g.player_mut(P).treasures = 1;
                    "Stir Up Trouble"
                }
            };
            let c = hand(&mut g, P, &[name])[0];
            let result = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
            assert_eq!(result.was_cast(), kind != "no_sac", "{kind}, human {human}");
            if let Some(m) = food {
                assert_eq!(g.perm(m).on_bf, kind == "no_sac", "{kind}, human {human}");
            } else {
                assert_eq!(g.player(P).treasures, 0);
            }
        }
    }
}

#[test]
fn compiled_life_costs_are_paid_before_a_counter() {
    use sim_core::state::{DataKey, Val};
    for human in [false, true] {
        for name in ["Necrologia", "Vicious Rivalry", "Redirect Lightning"] {
            let mut g = board(human);
            let c = hand(&mut g, P, &[name])[0];
            let chalice = perm(&mut g, PlayerId(1), "Chalice of the Void");
            let mv = g.db.get(c).cmc as i64;
            g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(mv));
            let life = g.player(P).life;
            let outcome = cast::cast_card(&mut g, P, c, "hand", Ctx { x: 3, ..Ctx::default() }).unwrap();
            assert_eq!(outcome, cast::CastOutcome::Countered, "{name}, human {human}");
            assert_eq!(g.player(P).life, life - if name == "Redirect Lightning" { 5 } else { 3 });
        }
    }
}

#[test]
fn every_mandatory_cost_in_the_oracle_data_has_a_shared_cost_entry() {
    let g = board(false);
    let cache: serde_json::Value = serde_json::from_str(include_str!("../../../../data/scryfall_cache.json")).unwrap();
    let mut missing = vec![];
    for d in g.db.iter() {
        let text = cache[d.name.to_lowercase()]["oracle_text"].as_str().unwrap_or("");
        if text
            .lines()
            .any(|line| line.starts_with("As an additional cost to cast this spell,") && !line.contains("you may"))
        {
            let c = card(&g, &d.name);
            if !cast::has_extra_cost(&g, c) {
                missing.push(d.name.to_string());
            }
        }
    }
    assert!(missing.is_empty(), "mandatory costs absent from shared casting: {}", missing.join(", "));
}

#[test]
fn an_unknown_mandatory_cost_is_refused_by_every_shared_entry() {
    use sim_core::cards::CardDb;
    let mut raw = sim_core::export::load_cards(&data_dir().join("cards.json")).unwrap();
    raw.iter_mut().find(|c| c.name == "Memnite").unwrap().dsl = Some(serde_json::json!([
        {"type":"additional_cost","text":"as an additional cost to cast ~, pay two energy counters"}
    ]));
    let db = Arc::new(CardDb::from_raw(&raw).unwrap());
    for human in [false, true] {
        let mut g = board(human);
        g.db = db.clone();
        let c = hand(&mut g, P, &["Memnite"])[0];
        assert!(!cast::extra_payable(&g, P, c));
        assert_eq!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap(), cast::CastOutcome::NotCast);
        assert!(g.player(P).hand.contains(&c));
    }
}

#[test]
fn uncompiled_mandatory_costs_are_paid_and_never_free() {
    for human in [false, true] {
        for name in [
            "Crop Rotation",
            "Duty Beyond Death",
            "Feed the Cycle",
            "Grab the Prize",
            "Lethal Throwdown",
            "Reshape",
            "Eliminate the Competition",
        ] {
            let mut g = board(human);
            let c = hand(&mut g, P, &[name])[0];
            assert_eq!(
                cast::cast_card(&mut g, P, c, "hand", Ctx { x: 1, ..Ctx::default() }).unwrap(),
                cast::CastOutcome::NotCast,
                "{name}, human {human}"
            );
        }
        for way in ["food", "graveyard", "mana"] {
            let mut g = board(human);
            let target = perm(&mut g, PlayerId(1), "Grave Titan");
            let c = hand(&mut g, P, &["Feed the Cycle"])[0];
            match way {
                "food" => g.player_mut(P).foods = 1,
                "graveyard" => {
                    let island = card(&g, "Island");
                    g.player_mut(P).gy = vec![island; 3];
                }
                _ if human => g.player_mut(P).pool.add('B', 1),
                _ => {
                    lands(&mut g, P, "Swamp", 1, false);
                }
            }
            assert!(
                cast::cast_card(&mut g, P, c, "hand", Ctx { target: Some(target), ..Ctx::default() })
                    .unwrap()
                    .was_cast(),
                "{way}, human {human}"
            );
            assert_eq!(g.player(P).foods, 0);
            if way == "graveyard" {
                assert_eq!(g.player(P).exile.len(), 3);
            }
        }
    }
}

#[test]
fn a_person_pays_forage_and_discards_for_grab_the_prize_once() {
    for name in ["Feed the Cycle", "Grab the Prize"] {
        let mut g = board(true);
        g.player_mut(P).pool.add('B', 1);
        g.player_mut(P).pool.add('R', 2);
        g.player_mut(P).foods = 1;
        perm(&mut g, PlayerId(1), "Grave Titan");
        hand(&mut g, P, &["Mountain"]);
        let c = hand(&mut g, P, &[name])[0];
        let problem = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
        assert!(problem.is_none(), "{name}: {problem:?}");
        assert!(g.player(P).gy.contains(&c), "{name} was cast");
        if name == "Feed the Cycle" {
            assert_eq!(g.player(P).foods, 0);
        }
    }
}
#[test]
fn delve_is_paid_during_casting_for_person_and_ai_even_if_countered() {
    use sim_core::state::{DataKey, Val};
    for human in [false, true] {
        for name in ["Treasure Cruise", "Dig Through Time", "Temporal Trespass"] {
            let mut g = board(human);
            let island = card(&g, "Island");
            g.player_mut(P).gy = vec![island; 12];
            let c = hand(&mut g, P, &[name])[0];
            let generic = g.db.get(c).generic;
            let mv = g.db.get(c).cmc;
            let chalice = perm(&mut g, PlayerId(1), "Chalice of the Void");
            g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(mv as i64));
            assert_eq!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap(), cast::CastOutcome::Countered);
            assert_eq!(g.player(P).exile.len(), generic as usize, "{name}, human {human}");
        }
    }
}

#[test]
fn convoke_matches_all_creatures_and_floating_mana() {
    for human in [false, true] {
        for pooled in [false, true] {
            let mut g = board(human);
            perm(&mut g, P, "Captain Sisay");
            if pooled {
                if human {
                    g.player_mut(P).pool.add('G', 1);
                    g.player_mut(P).pool.add('W', 1);
                } else {
                    g.player_mut(P).mana.add(sim_core::engine::pool::Kind::G, 1);
                    g.player_mut(P).mana.add(sim_core::engine::pool::Kind::W, 1);
                }
            } else {
                perm(&mut g, P, "Kinnan, Bonder Prodigy");
                perm(&mut g, P, "Brago, King Eternal");
            }
            let c = hand(&mut g, P, &["March of the Multitudes"])[0];
            let cost = sim_core::engine::mana::cost_of(&g, P, c);
            if human {
                assert_eq!(sim_core::human::mana::card_cost_problem(&g, P, c, &cost), None, "pooled {pooled}");
                assert_eq!(sim_core::human::human::cast(&mut g, P, c, "hand").unwrap(), None);
            } else {
                assert!(sim_core::engine::mana::can_pay_spell(&g, P, c, &cost, true), "pooled {pooled}");
                assert!(sim_core::engine::mana::pay_spell(&mut g, P, c, &cost, true).unwrap().ok());
            }
        }
    }
}
#[test]
fn scepter_starts_from_modified_repeatable_mana_for_ai_and_person() {
    use sim_core::state::{DataKey, Val};
    for human in [false, true] {
        let mut g = board(human);
        let scepter = perm(&mut g, P, "Isochron Scepter");
        let reversal = card(&g, "Dramatic Reversal");
        g.player_mut(P).exile.push(reversal);
        g.perm_mut(scepter).data.set(DataKey::Imprint, Val::Card(reversal));
        perm(&mut g, P, "Sol Ring");
        perm(&mut g, P, "Nyxbloom Ancient");
        perm(&mut g, PlayerId(1), "Sphere of Resistance");
        hand(&mut g, P, &["Walking Ballista"]);
        lands(&mut g, P, "Island", 3, false);
        if human {
            g.player_mut(P).pool.add('U', 10);
            g.player_mut(P).pool.add('C', 10);
        }
        let i = sim_core::impls::combos::combo_index("Isochron Scepter").unwrap();
        assert!(sim_core::impls::combos::ready_to_go(&g, P, i), "human {human}");
    }
}
