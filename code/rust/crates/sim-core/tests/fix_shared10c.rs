//! Follow-ups requested after the round-eight coordinator review.
use sim_core::control::Answer;
use sim_core::engine::damage;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::testkit::*;
use std::sync::Arc;
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
fn game() -> sim_core::state::Game {
    table(&["arzakon_retired", "krenko-mono-red-goblins", "captain_sisay"])
}
#[test]
fn thor_before_gisela_can_minimize_damage() {
    let mut g = game();
    perm(&mut g, Q, "Gisela, Blade of Goldnight");
    perm(&mut g, P, "Thor, Asgard's Avenger");
    assert_eq!(damage::amount(&g, Some(P), None, Q, 2), 1);
    assert_eq!(damage::chosen_amount(&g, Some(P), None, Q, 2).unwrap(), 1);
}
#[test]
fn human_is_asked_when_equal_sorted_orders_hide_a_better_order() {
    let mut g = game();
    perm(&mut g, Q, "Gisela, Blade of Goldnight");
    perm(&mut g, P, "Thor, Asgard's Avenger");
    perm(&mut g, P, "Twinflame Tyrant");
    let h =
        Arc::new(ScriptHuman::from_fn(|r| Answer::Pick(r.choices.iter().position(|s| s.contains("add")).unwrap_or(0))));
    g.humans.add(Q, h.clone());
    assert_eq!(damage::chosen_amount(&g, Some(P), None, Q, 4).unwrap(), 4);
    assert_eq!(h.asked_kind("replacement").len(), 2);
}

fn mutate(g: &mut sim_core::state::Game, m: sim_core::ids::PermId) {
    sim_core::impls::rules::transform_away(g, m, sim_core::sym::intern("mutate")).unwrap();
}
fn shelter(g: &mut sim_core::state::Game, m: sim_core::ids::PermId) -> sim_core::ids::PermId {
    let a = perm(g, Q, "Sheltered by Ghosts");
    assert_eq!(g.perm(a).attached, Some(m));
    a
}
#[test]
fn granted_mana_ward_obeys_layer_six_timestamps() {
    for later in [false, true] {
        let mut g = game();
        let m = perm(&mut g, Q, "Light-Paws, Emperor's Voice");
        if later {
            mutate(&mut g, m);
        }
        shelter(&mut g, m);
        if !later {
            mutate(&mut g, m);
        }
        assert_eq!(sim_core::engine::ward::has_ward(&g, m), later);
        assert_eq!(sim_core::engine::ward::pay_ward(&mut g, P, m).unwrap(), !later);
    }
}
#[test]
fn granted_life_ward_obeys_layer_six_timestamps() {
    for later in [false, true] {
        let mut g = game();
        let m = token(&mut g, Q, 2);
        if later {
            mutate(&mut g, m);
        }
        perm(&mut g, Q, "Hexing Squelcher");
        if !later {
            mutate(&mut g, m);
        }
        assert_eq!(sim_core::engine::ward::has_ward(&g, m), later);
        assert!(sim_core::engine::ward::pay_ward(&mut g, P, m).unwrap());
        assert_eq!(g.player(P).life, if later { 38 } else { 40 });
    }
}
#[test]
fn printed_wards_are_removed_even_when_another_ward_is_granted_later() {
    for name in [
        "Valgavoth, Terror Eater",
        "Prismari, the Inspiration",
        "Hexing Squelcher",
        "Ulamog, the Defiler",
        "Ulamog's Dreadsire",
        "Sauron, the Dark Lord",
        "Kappa Cannoneer",
    ] {
        let mut g = game();
        let m = perm(&mut g, Q, name);
        mutate(&mut g, m);
        assert!(!sim_core::engine::ward::has_ward(&g, m), "{name}");
        shelter(&mut g, m);
        g.humans.add(
            P,
            Arc::new(ScriptHuman::from_fn(|r| {
                Answer::Pick(r.choices.iter().position(|s| s.contains("yes")).unwrap_or(0))
            })),
        );
        g.player_mut(P).pool.add('C', 2);
        assert!(sim_core::engine::ward::pay_ward(&mut g, P, m).unwrap(), "{name}");
        assert_eq!(g.player(P).life, 40, "{name}");
        assert_eq!(g.player(P).pool.total(), 0, "{name}");
    }
}

#[test]
fn every_external_mana_ward_grant_obeys_the_same_timestamps() {
    use sim_core::state::{DataKey, Val};
    for (source, ward) in [
        ("Sheltered by Ghosts", 2),
        ("Chains of Custody", 2),
        ("Thran Power Suit", 2),
        ("Winged Boots", 4),
        ("Rith, Liberated Primeval", 2),
        ("Bronze Guardian", 2),
        ("Gold-Forged Thopteryx", 2),
        ("Innkeeper's Talent", 1),
        ("Royal Treatment", 1),
    ] {
        for later in [false, true] {
            let mut g = game();
            let m = perm(&mut g, Q, "Rith, Liberated Primeval");
            // (made an artifact too: a card is by `DataKey::Artifact`, `ttypes` are a token's, `chars::card_types`)
            g.perm_mut(m).data.set(DataKey::Artifact, Val::Int(1));
            g.perm_mut(m).plus = 1;
            if later {
                sim_core::engine::chars::remove_abilities(&mut g, m);
            }
            if source == "Royal Treatment" {
                sim_core::impls::green_cards::royal_apply(&mut g, m);
            } else {
                let s = perm(&mut g, Q, source);
                if source == "Innkeeper's Talent" {
                    g.perm_mut(s).data.set(DataKey::Level, Val::Int(2));
                }
                if ["Thran Power Suit", "Winged Boots"].contains(&source) {
                    sim_core::impls::cloud::attach(&mut g, s, m);
                }
            }
            if !later {
                sim_core::engine::chars::remove_abilities(&mut g, m);
            }
            assert_eq!(sim_core::cardcode::aura_ward(&g, m), if later { ward } else { 0 }, "{source}, later={later}");
        }
    }
}
#[test]
fn reattaching_existing_equipment_refreshes_its_grant_timestamp() {
    let mut g = game();
    let m = token(&mut g, Q, 3);
    let other = token(&mut g, Q, 2);
    let suit = perm(&mut g, Q, "Thran Power Suit");
    sim_core::impls::cloud::attach(&mut g, suit, m);
    mutate(&mut g, m);
    assert!(!sim_core::engine::ward::has_ward(&g, m));
    sim_core::impls::cloud::attach(&mut g, suit, other);
    sim_core::impls::cloud::attach(&mut g, suit, m);
    assert!(sim_core::engine::ward::has_ward(&g, m));
}

#[test]
fn nested_empty_target_scope_does_not_inherit_outer_ward_payment() {
    for spell in [false, true] {
        let mut g = game();
        let m = perm(&mut g, Q, "Kappa Cannoneer");
        let h = Arc::new(ScriptHuman::from_fn(|r| {
            Answer::Pick(r.choices.iter().position(|s| s.contains("yes") || s.contains("Kappa Cannoneer")).unwrap_or(0))
        }));
        g.humans.add(P, h.clone());
        g.player_mut(P).pool.add('C', 8);
        let bolt = card(&g, "Repel the Darkness");
        damage::targeted(&mut g, P, &[m], |g| {
            if spell {
                sim_core::engine::cast::resolve(g, P, bolt, &Default::default(), "copy")
            } else {
                damage::targeted(g, P, &[], |g| {
                    assert!(damage::ward(g, P, m)?);
                    Ok(())
                })
            }
        })
        .unwrap();
        assert_eq!(h.asked().iter().filter(|r| r.prompt.contains("ward")).count(), 2, "spell={spell}");
        assert_eq!(g.player(P).pool.total(), 0);
    }
}

#[test]
fn a_missing_target_cannot_become_available_after_an_earlier_effect() {
    for human in [false, true] {
        let mut g = game();
        let m = token(&mut g, P, 1);
        let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Pick(0)));
        if human {
            g.humans.add(P, h.clone());
        }
        let effects: Vec<_> = serde_json::from_value(serde_json::json!([
            {"do":"pump","pow":3,"tgh":0,"what":{"sel":"self"}},
            {"do":"tap","what":{"sel":"target","filter":{"type":"creature","controller":"you","min_pow":4}}}
        ]))
        .unwrap();
        sim_core::dsl::execute(&mut g, P, &effects, Some(m), &mut Default::default(), None, 0).unwrap();
        assert!(!g.perm(m).tapped, "human={human}");
        assert!(h.asked_kind("target").is_empty());
    }
}

#[test]
fn unpaid_enter_trigger_ward_does_not_counter_the_permanent_spell() {
    for human in [false, true] {
        let mut g = game();
        let m = perm(&mut g, Q, "Kappa Cannoneer");
        if human {
            g.humans.add(
                P,
                Arc::new(ScriptHuman::from_fn(|r| {
                    if r.kind == "priority" {
                        return Answer::Action(serde_json::json!({"do":"pass"}));
                    }
                    Answer::Pick(0)
                })),
            );
        }
        let c = card(&g, "Cast Out");
        sim_core::engine::cast::resolve(
            &mut g,
            P,
            c,
            &sim_core::state::Ctx { target: Some(m), ..Default::default() },
            "hand",
        )
        .unwrap();
        assert!(g.perm(m).on_bf);
        assert!(g.player(P).perms.iter().any(|&x| g.perm(x).cd == Some(c)), "human={human}");
    }
}
#[test]
fn disguise_ward_survives_face_down_characteristics_but_not_later_ability_removal() {
    let mut g = game();
    let c = card(&g, "Forum Familiar");
    let m = sim_core::impls::galadriel::enter_face_down(&mut g, Q, c).unwrap();
    assert_eq!(sim_core::cardcode::aura_ward(&g, m), 2);
    mutate(&mut g, m);
    assert_eq!(sim_core::cardcode::aura_ward(&g, m), 0);
}
#[test]
fn coat_of_arms_counts_new_tokens_even_if_its_cache_was_already_read() {
    let mut g = game();
    perm(&mut g, P, "Coat of Arms");
    let goblin = perm(&mut g, P, "Goblin Warchief");
    assert_eq!(sim_core::impls::partials::coat_bonus(&g, goblin), 0);
    let made = sim_core::engine::zones::make_tokens(
        &mut g,
        P,
        sim_core::engine::zones::Tokens { types: vec!["goblin"], ..sim_core::engine::zones::Tokens::new(2, 1) },
    )
    .unwrap();
    assert_eq!(sim_core::impls::partials::coat_bonus(&g, goblin), 2);
    for m in made {
        assert_eq!(sim_core::impls::partials::coat_bonus(&g, m), 2);
    }
}

#[test]
fn a_blocker_killed_by_infect_still_dies_and_triggers_its_draw() {
    let mut g = game();
    let src = perm(&mut g, P, "Blightsteel Colossus");
    let blocker = perm(&mut g, Q, "Solemn Simulacrum");
    let c = card(&g, "Solemn Simulacrum");
    let n = g.player(Q).hand.len();
    sim_core::engine::combat::resolve_blocks(&mut g, P, vec![src], Q, vec![(src, blocker)], &mut 0).unwrap();
    sim_core::engine::stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(blocker).on_bf);
    assert!(g.player(Q).gy.contains(&c));
    assert_eq!(g.player(Q).hand.len(), n + 1);
}

#[test]
fn unpaid_ward_on_one_enter_trigger_target_counters_all_its_exiles() {
    for human in [false, true] {
        let mut g = game();
        let a = perm(&mut g, Q, "Kappa Cannoneer");
        let b = token(&mut g, PlayerId(2), 5);
        if human {
            g.humans.add(
                P,
                Arc::new(ScriptHuman::from_fn(|r| {
                    if r.kind == "priority" {
                        return Answer::Action(serde_json::json!({"do":"pass"}));
                    }
                    Answer::Pick(0)
                })),
            );
        }
        let c = card(&g, "Grasp of Fate");
        sim_core::engine::cast::resolve(
            &mut g,
            P,
            c,
            &sim_core::state::Ctx { target: Some(a), ..Default::default() },
            "hand",
        )
        .unwrap();
        assert!(g.perm(a).on_bf);
        // a person who names the warded creature loses the whole trigger; the AI no longer names a ward it can't pay
        assert_eq!(g.perm(b).on_bf, human, "human={human}");
        assert!(g.player(P).perms.iter().any(|&x| g.perm(x).cd == Some(c)));
    }
}

#[test]
fn combat_total_reports_damage_after_replacements() {
    let mut g = game();
    perm(&mut g, P, "Gisela, Blade of Goldnight");
    let a = token(&mut g, P, 3);
    let mut total = 0;
    sim_core::engine::combat::resolve_blocks(&mut g, P, vec![a], Q, vec![], &mut total).unwrap();
    assert_eq!(g.player(Q).life, 34);
    assert_eq!(total, 6);
}
