//! Repairs from the eleventh choices brief. Oracle source: code/data/scryfall_cache.json.
use sim_core::engine::reserve::{self, Later};
use sim_core::ids::PlayerId;
use sim_core::testkit::*;

const P: PlayerId = PlayerId(0);

#[test]
fn the_remaining_shared_token_paths_preserve_subtypes() {
    use sim_core::engine::{combat, stack, values::has_type};
    let mut missing = vec![];
    for human in [false, true] {
        let mut g = board(human);
        let c = card(&g, "Swan Song");
        stack::counter_side_effects(&mut g, PlayerId(1), P, c).unwrap();
        if !has_type(&g, *g.player(P).perms.last().unwrap(), "bird") {
            missing.push("Swan Song");
        }
        let mut g = board(human);
        perm(&mut g, P, "Rabble Rousing");
        let attacker = token(&mut g, P, 1);
        combat::attack_triggers(&mut g, P, &[attacker], PlayerId(1)).unwrap();
        if !has_type(&g, *g.player(P).perms.last().unwrap(), "citizen") {
            missing.push("Rabble Rousing");
        }
        let mut g = board(human);
        for name in ["Field of the Dead", "Forest", "Island", "Swamp", "Mountain", "Plains", "Wastes"] {
            lands(&mut g, P, name, 1, false);
        }
        zones::landfall(&mut g, P).unwrap();
        if !has_type(&g, *g.player(P).perms.last().unwrap(), "zombie") {
            missing.push("Field of the Dead");
        }
    }
    assert!(missing.is_empty(), "missing types: {missing:?}");
}

#[test]
fn token_copies_keep_their_printed_keywords() {
    use sim_core::engine::{combat, values::has_type};
    for human in [false, true] {
        let mut g = board(human);
        let chariot = perm(&mut g, P, "Esika's Chariot");
        let mut data = sim_core::state::PermData::default();
        data.set(sim_core::state::DataKey::Kws, sim_core::state::Val::List(vec![sim_core::state::Val::Str("trample")]));
        let original = zones::make_tokens(
            &mut g,
            P,
            zones::Tokens {
                data,
                dt: true,
                types: vec!["snake"],
                color: Some(sim_core::cards::Colors::from_letters("B")),
                ..zones::Tokens::new(1, 5)
            },
        )
        .unwrap()[0];
        if human {
            g.humans.add(
                P,
                Arc::new(ScriptHuman::from_fn(|r: &Request| {
                    if r.kind == "priority" {
                        Answer::Action(serde_json::json!({"do":"pass"}))
                    } else if r.choices.is_empty() {
                        Answer::Yes
                    } else {
                        Answer::Pick(r.choices.len() - 1)
                    }
                })),
            );
        }
        combat::attack_triggers(&mut g, P, &[chariot], PlayerId(1)).unwrap();
        let copy = *g.player(P).perms.last().unwrap();
        assert_ne!(copy, original);
        assert!(has_type(&g, copy, "snake") && g.perm(copy).dt);
        assert!(sim_core::dsl::has_kw(&g, copy, "trample"));
    }
}

#[test]
fn grists_insects_are_black_and_green() {
    use sim_core::engine::values::{colors_of, has_type};
    for human in [false, true] {
        let mut g = board(human);
        let grist = perm(&mut g, P, "Grist, the Hunger Tide");
        g.player_mut(P).library.clear();
        sim_core::impls::rules2::grist_plus(&mut g, P, grist).unwrap();
        let insect = *g.player(P).perms.last().unwrap();
        assert!(has_type(&g, insect, "insect"));
        assert_eq!(colors_of(&g, insect), sim_core::cards::Colors::from_letters("BG"));
    }
}

#[test]
fn compiled_tokens_preserve_their_printed_card_types() {
    let mut g = board(false);
    let c = card(&g, "Sram's Expertise");
    cast::resolve(&mut g, P, c, &Ctx::default(), "hand").unwrap();
    let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
    assert_eq!(made.len(), 3);
    assert!(made.iter().all(|&m| sim_core::engine::values::ptypes(&g, m).has(sim_core::cards::Types::ARTIFACT)));
}

#[test]
fn the_random_outlaws_have_their_printed_types_and_keywords() {
    use sim_core::engine::{turn, values::has_type};
    let mut seen = [false; 3];
    for seed in 1..=30 {
        let mut g = table_with(&["sisay-legends-toolbox", "krenko-mono-red-goblins"], seed, 40);
        for pl in &mut g.players {
            pl.hand.clear();
        }
        perm(&mut g, P, "Outlaws' Merriment");
        turn::upkeep(&mut g, P).unwrap();
        let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
        assert_eq!(made.len(), 1);
        let m = made[0];
        let i = (3 - g.perm(m).pow) as usize;
        seen[i] = true;
        assert!(has_type(&g, m, "human"));
        assert!(has_type(&g, m, ["warrior", "cleric", "rogue"][i]));
        assert!(!g.perm(m).sick);
        if i == 0 {
            assert!(sim_core::dsl::has_kw(&g, m, "trample"));
        }
        if i == 1 {
            assert!(g.perm(m).lifelink);
        }
    }
    assert!(seen.into_iter().all(|x| x));
}

#[test]
fn naths_elf_warrior_does_not_gain_deathtouch() {
    for human in [false, true] {
        let mut g = board(human);
        perm(&mut g, P, "Nath of the Gilt-Leaf");
        hand(&mut g, PlayerId(1), &["Mountain"]);
        zones::discard_index(&mut g, PlayerId(1), 0).unwrap();
        let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
        assert_eq!(made.len(), 1);
        assert!(!g.perm(made[0]).dt);
    }
}

#[test]
fn tag_token_makers_keep_their_oracle_creature_types() {
    use sim_core::engine::values::{has_type, ptypes};
    for human in [false, true] {
        for (name, types, artifact) in [
            ("Rite of the Dragoncaller", vec!["dragon"], false),
            ("Murmuring Mystic", vec!["bird", "illusion"], false),
            ("Talrand, Sky Summoner", vec!["drake"], false),
            ("Young Pyromancer", vec!["elemental"], false),
            ("Third Path Iconoclast", vec!["soldier"], true),
        ] {
            let mut g = board(human);
            perm(&mut g, P, name);
            let c = card(&g, "Ponder");
            cast::magecraft(&mut g, P, Some(c), false).unwrap();
            let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
            assert_eq!(made.len(), 1, "{name}, human {human}");
            for ty in types {
                assert!(has_type(&g, made[0], ty), "{name}: {ty}, human {human}");
            }
            assert_eq!(ptypes(&g, made[0]).has(sim_core::cards::Types::ARTIFACT), artifact, "{name}");
        }
        for (name, ty, count) in [("Grave Titan", "zombie", 2), ("Hornet Queen", "insect", 4)] {
            let mut g = board(human);
            perm(&mut g, P, name);
            let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
            assert_eq!(made.len(), count);
            assert!(made.iter().all(|&m| has_type(&g, m, ty)), "{name}, human {human}");
        }
        let mut g = board(human);
        let c = card(&g, "March of the Multitudes");
        cast::resolve(&mut g, P, c, &Ctx { x: 3, ..Ctx::default() }, "hand").unwrap();
        let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
        assert_eq!(made.len(), 3);
        assert!(made.iter().all(|&m| has_type(&g, m, "soldier") && g.perm(m).lifelink && g.perm(m).sick));
    }
}

#[test]
fn attacking_tokens_keep_their_types_and_printed_keywords() {
    use sim_core::engine::{combat, values::has_type};
    for human in [false, true] {
        for (name, types, count) in [
            ("Brimaz, King of Oreskos", vec!["cat", "soldier"], 1),
            ("Hanweir Garrison", vec!["human"], 2),
            ("Adeline, Resplendent Cathar", vec!["human"], 1),
        ] {
            let mut g = board(human);
            let m = perm(&mut g, P, name);
            combat::attack_triggers(&mut g, P, &[m], PlayerId(1)).unwrap();
            let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
            assert_eq!(made.len(), count, "{name}");
            for t in made {
                assert!(types.iter().all(|ty| has_type(&g, t, ty)), "{name}, human {human}");
                if name.starts_with("Brimaz") {
                    assert!(sim_core::dsl::has_kw(&g, t, "vigilance"));
                }
            }
        }
    }
}

#[test]
fn upkeep_tokens_keep_saproling_types_and_changeling() {
    use sim_core::engine::{turn, values::has_type};
    for human in [false, true] {
        let mut g = board(human);
        let m = perm(&mut g, P, "Mycoloth");
        g.perm_mut(m).plus = 3;
        turn::upkeep(&mut g, P).unwrap();
        let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
        assert_eq!(made.len(), 3);
        assert!(made.iter().all(|&m| has_type(&g, m, "saproling")));
        let mut g = board(human);
        perm(&mut g, P, "Black Market Connections");
        turn::upkeep(&mut g, P).unwrap();
        let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
        assert_eq!(made.len(), 1);
        assert!(has_type(&g, made[0], "shapeshifter"));
        assert!(has_type(&g, made[0], "elf") && has_type(&g, made[0], "dragon"), "human {human}");
        for ty in ["artifact", "land", "enchantment", "creature", "equipment"] {
            assert!(!has_type(&g, made[0], ty), "changeling does not give the card type {ty}, human {human}");
        }
    }
}

#[test]
fn removal_tokens_have_their_printed_subtypes() {
    for human in [false, true] {
        for (name, ty, size) in [("Beast Within", "beast", 3), ("Pongify", "ape", 3), ("Generous Gift", "elephant", 3)]
        {
            let mut g = board(human);
            let victim = perm(&mut g, PlayerId(1), "Llanowar Elves");
            let c = card(&g, name);
            cast::resolve(&mut g, P, c, &Ctx { target: Some(victim), ..Ctx::default() }, "hand").unwrap();
            let made: Vec<_> = g.player(PlayerId(1)).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
            assert_eq!(made.len(), 1);
            assert!(sim_core::engine::values::has_type(&g, made[0], ty), "{name}");
            assert_eq!(g.perm(made[0]).pow, size);
        }
    }
}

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
            assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap());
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
                    perm(&mut g, PlayerId(1), "Llanowar Elves"); // (a target that is not what is sacrificed)
                    food = Some(perm(&mut g, P, "Liliana of the Veil"));
                    "Silence the Echo"
                }
                _ => {
                    g.player_mut(P).treasures = 1;
                    perm(&mut g, PlayerId(1), "Llanowar Elves"); // (it destroys a creature: there must be one)
                    "Stir Up Trouble"
                }
            };
            let c = hand(&mut g, P, &[name])[0];
            let result = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
            // (this person's first target is the walker they then sacrifice: the spell is cast and fizzles)
            assert_eq!(result, kind != "no_sac" && !(human && kind == "planeswalker"), "{kind}, human {human}");
            if let Some(m) = food {
                assert_eq!(g.perm(m).on_bf, kind == "no_sac", "{kind}, human {human}");
            } else {
                assert_eq!(g.player(P).treasures, 0);
            }
        }
    }
}

/// a spell of seat 1's aimed at a creature, on the stack: what Redirect Lightning needs to be cast at all (CR 601.2c)
fn aimed_spell(g: &mut Game) {
    use sim_core::state::{StackItem, StackKind};
    let q = PlayerId(1);
    let target = perm(g, q, "Llanowar Elves");
    let c = card(g, "Lightning Bolt");
    g.stack.push(StackItem {
        id: 9_000,
        controller: q,
        card: Some(c),
        ctx: Ctx { target: Some(target), ..Ctx::default() },
        zone: "hand",
        imp: 8.0,
        aff: vec![],
        generic: false,
        kind: StackKind::Spell,
        name: "Lightning Bolt".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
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
            if name == "Redirect Lightning" {
                aimed_spell(&mut g);
            }
            let life = g.player(P).life;
            let outcome = cast::cast_outcome(&mut g, P, c, "hand", Ctx { x: 3, ..Ctx::default() }).unwrap();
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
    for text in [
        "as an additional cost to cast ~, pay two energy counters",
        "as an additional cost to cast ~, discard a card and pay two energy counters",
        "as an additional cost to cast ~, sacrifice a creature and pay two energy counters",
    ] {
        let mut raw = sim_core::export::load_cards(&data_dir().join("cards.json")).unwrap();
        raw.iter_mut().find(|c| c.name == "Memnite").unwrap().dsl = Some(serde_json::json!([
            {"type":"additional_cost","text":text}
        ]));
        let db = Arc::new(CardDb::from_raw(&raw).unwrap());
        for human in [false, true] {
            let mut g = board(human);
            g.db = db.clone();
            token(&mut g, P, 1);
            hand(&mut g, P, &["Mountain"]);
            let c = hand(&mut g, P, &["Memnite"])[0];
            assert!(!cast::extra_payable(&g, P, c), "{text}");
            assert_eq!(cast::cast_outcome(&mut g, P, c, "hand", Ctx::default()).unwrap(), cast::CastOutcome::NotCast);
            assert!(g.player(P).hand.contains(&c));
        }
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
                cast::cast_outcome(&mut g, P, c, "hand", Ctx { x: 1, ..Ctx::default() }).unwrap(),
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
                    ,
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
            assert_eq!(cast::cast_outcome(&mut g, P, c, "hand", Ctx::default()).unwrap(), cast::CastOutcome::Countered);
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
                assert_eq!(sim_core::human::mana::card_cost_problem(&g, P, c, cost.generic(), cost.pips()), None, "pooled {pooled}");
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

#[test]
fn elf_spells_count_elves_and_keep_both_types() {
    for name in ["Elven Ambush", "Elvish Promenade"] {
        let mut g = board(false);
        for elf in ["Llanowar Elves", "Elvish Mystic", "Priest of Titania"] {
            perm(&mut g, P, elf);
        }
        let c = hand(&mut g, P, &[name])[0];
        assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap());
        let made: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
        assert_eq!(made.len(), 3, "{name}");
        for m in made {
            for kind in ["elf", "warrior"] {
                assert!(sim_core::engine::values::has_type(&g, m, kind));
            }
        }
    }
}

#[test]
fn summoners_tokens_keep_their_types_and_keywords() {
    let mut g = board(false);
    perm(&mut g, P, "Trostani's Summoner");
    for (pow, ty, kw) in [(2, "knight", Some("vigilance")), (3, "centaur", None), (4, "rhino", Some("trample"))] {
        let m = g.player(P).perms.iter().copied().find(|&m| g.perm(m).token && g.perm(m).pow == pow).unwrap();
        assert!(sim_core::engine::values::has_type(&g, m, ty));
        if let Some(kw) = kw {
            assert!(sim_core::engine::chars::has_keyword(&g, m, kw));
        }
    }
}

#[test]
fn kemba_makes_one_two_two_cat_per_equipment() {
    let mut g = board(false);
    let k = perm(&mut g, P, "Kemba, Kha Regent");
    for name in ["Skullclamp", "Lightning Greaves"] {
        let e = perm(&mut g, P, name);
        g.perm_mut(e).attached = Some(k);
    }
    sim_core::engine::turn::upkeep(&mut g, P).unwrap();
    let cats: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
    assert_eq!(cats.len(), 2);
    for m in cats {
        assert_eq!((g.perm(m).pow, g.perm(m).tgh), (2, 2));
        assert!(sim_core::engine::values::has_type(&g, m, "cat"));
    }
}

#[test]
fn eris_makes_a_dragon_elemental_with_flying_and_prowess() {
    let mut g = board(false);
    perm(&mut g, P, "Eris, Roar of the Storm");
    g.player_mut(P).spells_this_turn = 1;
    let c = hand(&mut g, P, &["Memnite"])[0];
    assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap());
    let m = g.player(P).perms.iter().copied().find(|&m| g.perm(m).token).unwrap();
    for ty in ["dragon", "elemental"] {
        assert!(sim_core::engine::values::has_type(&g, m, ty));
    }
    assert!(g.perm(m).fly);
    assert!(g.perm(m).data.truthy(sim_core::state::DataKey::Prowess));
}

#[test]
fn hazezon_waits_for_the_next_upkeep_even_after_leaving() {
    for leave in [false, true] {
        let mut g = board(false);
        lands(&mut g, P, "Forest", 2, false);
        let h = perm(&mut g, P, "Hazezon Tamar");
        assert!(!g.player(P).perms.iter().any(|&m| g.perm(m).token));
        if leave {
            zones::bounce(&mut g, h).unwrap();
        }
        lands(&mut g, P, "Forest", 1, false);
        sim_core::engine::turn::upkeep(&mut g, P).unwrap();
        let tokens: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
        assert_eq!(tokens.len(), 3, "leave {leave}");
        for m in tokens {
            for ty in ["sand", "warrior"] {
                assert!(sim_core::engine::values::has_type(&g, m, ty));
            }
        }
        if !leave {
            zones::bounce(&mut g, h).unwrap();
            assert!(!g.player(P).perms.iter().any(|&m| g.perm(m).token));
        }
        sim_core::engine::turn::upkeep(&mut g, P).unwrap();
        assert_eq!(g.player(P).perms.iter().filter(|&&m| g.perm(m).token).count(), if leave { 3 } else { 0 });
    }
}

#[test]
fn talismans_make_colourless_without_damage_for_ai_and_person() {
    use sim_core::engine::mana;
    for human in [false, true] {
        let mut g = board(human);
        let m = perm(&mut g, P, "Talisman of Curiosity");
        let life = g.player(P).life;
        let units = mana::human_sources(&g, P);
        let (used, cols) = mana::plan_pay(&g, &units, 0, "C").expect("Talisman has a colourless ability");
        for (i, &n) in used.iter().enumerate().filter(|(_, n)| **n > 0) {
            mana::spend_unit(&mut g, P, units[i], n, &cols[i]).unwrap();
        }
        assert!(g.perm(m).tapped);
        assert_eq!(g.player(P).life, life);
    }
}

#[test]
fn an_animated_land_keeps_its_land_mana_without_double_tapping() {
    use sim_core::engine::mana;
    for human in [false, true] {
        let mut g = board(human);
        let l = lands(&mut g, P, "Forest", 1, false)[0];
        let m = sim_core::impls::lands::animate(&mut g, P, l, 3, 3, &[], false);
        let units = mana::human_sources(&g, P);
        assert!(mana::plan_pay(&g, &units, 0, "G").is_some());
        let all = mana::mana_units(&g, P, true);
        assert!(mana::plan_pay(&g, &all, 1, "G").is_none());
        let (used, cols) = mana::plan_pay(&g, &units, 0, "G").unwrap();
        for (i, &n) in used.iter().enumerate().filter(|(_, n)| **n > 0) {
            mana::spend_unit(&mut g, P, units[i], n, &cols[i]).unwrap();
        }
        assert!(g.perm(m).tapped);
    }
}
fn horror_beside_spheres(spheres: usize) {
    let mut g = board(false);
    g.log = Some(vec![]);
    lands(&mut g, P, "Island", 10, false);
    lands(&mut g, P, "Forest", 10, false);
    for name in ["Kinnan, Bonder Prodigy", "Hullbreaker Horror", "Sol Ring"] {
        let m = perm(&mut g, P, name);
        g.perm_mut(m).sick = false;
    }
    hand(&mut g, P, &["Talisman of Curiosity", "Memnite", "Ornithopter", "Walking Ballista"]);
    perm(&mut g, PlayerId(1), "Grave Titan");
    let blockers: Vec<_> = (0..spheres).map(|_| perm(&mut g, PlayerId(1), "Damping Sphere")).collect();
    let i = sim_core::impls::combos::combo_index("Hullbreaker Horror + Kinnan + two rocks cast between each other")
        .unwrap();
    assert!(sim_core::impls::combos::ready_to_go(&g, P, i));
    assert!(sim_core::impls::combos::attempt(&mut g, P, i as i64).unwrap());
    assert!(g.over && g.winner == Some(P));
    assert!(blockers.iter().all(|&m| !g.perm(m).on_bf));
    assert_eq!(
        g.log.as_ref().unwrap().iter().filter(|l| l.contains("Hullbreaker Horror returns Damping Sphere")).count(),
        spheres
    );
}

#[test]
fn hullbreaker_prefers_the_sphere_that_unlocks_its_winning_line() {
    horror_beside_spheres(1);
}

#[test]
fn hullbreaker_clears_two_spheres_with_the_available_extra_casts() {
    horror_beside_spheres(2);
}

#[test]
fn lavinias_free_cast_counter_is_checked_independently_of_her_land_limit() {
    let mut g = board(false);
    lands(&mut g, P, "Island", 5, false);
    perm(&mut g, PlayerId(1), "Lavinia, Azorius Renegade");
    let c = hand(&mut g, P, &["Misdirection", "Brainstorm"])[0];
    assert!(cast::cast_allowed(&g, P, c, "hand"), "the printed mana value does not exceed the lands");
    assert!(cast::free_cast_countered(&g, P, c, 0));
}

#[test]
fn woe_striders_goat_keeps_its_exact_printed_colour_and_type() {
    let mut g = board(false);
    perm(&mut g, P, "Woe Strider");
    let m = g.player(P).perms.iter().copied().find(|&m| g.perm(m).token).unwrap();
    assert_eq!(sim_core::engine::values::colors_of(&g, m), sim_core::cards::Colors::from_letters("W"));
    assert!(sim_core::engine::values::has_type(&g, m, "goat"));
}

#[test]
fn additional_mana_counts_as_mana_spent_on_the_spell() {
    let mut g = board(false);
    lands(&mut g, P, "Mountain", 4, false);
    perm(&mut g, P, "Manaform Hellkite");
    let c = hand(&mut g, P, &["Redirect Lightning"])[0];
    aimed_spell(&mut g);
    assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap());
    assert!(g.player(P).perms.iter().any(|&m| g.perm(m).token && g.perm(m).pow == 2));
}

#[test]
fn escape_and_delve_use_different_graveyard_cards() {
    for name in ["Treasure Cruise", "Dig Through Time", "Temporal Trespass"] {
        let mut g = board(true);
        perm(&mut g, P, "Underworld Breach");
        let island = card(&g, "Island");
        let c = card(&g, name);
        g.player_mut(P).gy = vec![island; 5];
        g.player_mut(P).gy.push(c);
        g.player_mut(P).pool.add('U', 10);
        g.player_mut(P).pool.add('C', 10);
        assert_eq!(sim_core::human::human::cast(&mut g, P, c, "gy").unwrap(), None);
        assert_eq!(g.player(P).spells_this_turn, 1, "{name}");
        assert_eq!(g.player(P).exile.len(), 5 + usize::from(name == "Temporal Trespass"), "{name}");
    }
}

#[test]
fn scepter_never_counts_a_stripped_rock_in_its_modified_yield() {
    use sim_core::state::{DataKey, Val};
    let mut g = board(false);
    let s = perm(&mut g, P, "Isochron Scepter");
    let reversal = card(&g, "Dramatic Reversal");
    g.perm_mut(s).data.set(DataKey::Imprint, Val::Card(reversal));
    perm(&mut g, P, "Sol Ring");
    perm(&mut g, P, "Mind Stone");
    let dead = perm(&mut g, P, "Gilded Lotus");
    g.perm_mut(dead).neutered = true;
    for _ in 0..3 {
        perm(&mut g, PlayerId(1), "Sphere of Resistance");
    }
    lands(&mut g, P, "Island", 10, false);
    hand(&mut g, P, &["Walking Ballista"]);
    let i = sim_core::impls::combos::combo_index("Isochron Scepter").unwrap();
    assert!(!sim_core::impls::combos::ready_to_go(&g, P, i));
}

#[test]
fn crop_rotation_prefers_a_spare_land_to_a_key_mana_engine() {
    let mut g = board(false);
    let cradle = lands(&mut g, P, "Gaea's Cradle", 1, true)[0];
    let forest = lands(&mut g, P, "Forest", 1, false)[0];
    let c = hand(&mut g, P, &["Crop Rotation"])[0];
    assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap());
    assert!(g.perm(cradle).on_bf);
    assert!(!g.perm(forest).on_bf);
}

#[test]
fn shared_sacrifice_preferences_spare_a_commander_without_making_it_illegal() {
    for spare in [false, true] {
        let mut g = board(false);
        let commander = perm(&mut g, P, "Captain Sisay");
        g.perm_mut(commander).is_cmd = true;
        let other = spare.then(|| perm(&mut g, P, "Avacyn, Angel of Hope"));
        let c = hand(&mut g, P, &["Culling the Weak"])[0];
        assert!(cast::extra_payable(&g, P, c));
        assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap());
        assert_eq!(g.perm(commander).on_bf, spare);
        if let Some(m) = other {
            assert!(!g.perm(m).on_bf);
        }
    }
}

#[test]
fn mandatory_life_payments_are_refused_when_life_cannot_change() {
    for human in [false, true] {
        for name in ["Redirect Lightning", "Necrologia", "Toxic Deluge"] {
            let mut g = board(human);
            g.player_mut(P).life_locked = true;
            let c = hand(&mut g, P, &[name])[0];
            assert_eq!(
                cast::cast_outcome(&mut g, P, c, "hand", Ctx { x: 3, deluge_x: Some(3), ..Ctx::default() }).unwrap(),
                cast::CastOutcome::NotCast,
                "{name}, human {human}"
            );
        }
    }
}

#[test]
fn a_creature_land_can_pay_a_creature_sacrifice_for_ai_and_person() {
    for human in [false, true] {
        let mut g = board(human);
        let arbor = lands(&mut g, P, "Dryad Arbor", 1, false)[0];
        let c = hand(&mut g, P, &["Culling the Weak"])[0];
        assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap(), "human {human}");
        assert!(!g.perm(arbor).on_bf);
        assert!(!g.player(P).lands.contains(&arbor));
    }
}

#[test]
fn bitter_triumph_pays_its_life_before_a_counter_for_ai_and_person() {
    use sim_core::state::{DataKey, Val};
    for human in [false, true] {
        let mut g = board(human);
        let target = perm(&mut g, PlayerId(1), "Avacyn, Angel of Hope");
        let chalice = perm(&mut g, PlayerId(1), "Chalice of the Void");
        g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(2));
        let c = hand(&mut g, P, &["Bitter Triumph"])[0];
        let life = g.player(P).life;
        assert_eq!(
            cast::cast_outcome(&mut g, P, c, "hand", Ctx { target: Some(target), ..Ctx::default() }).unwrap(),
            cast::CastOutcome::Countered
        );
        assert_eq!(g.player(P).life, life - 3);
    }
}

#[test]
fn a_persons_normal_cast_preflight_accepts_a_creature_land_sacrifice() {
    let mut g = board(true);
    let arbor = lands(&mut g, P, "Dryad Arbor", 1, false)[0];
    g.player_mut(P).pool.add('B', 2);
    let c = hand(&mut g, P, &["Diabolic Intent"])[0];
    assert_eq!(sim_core::human::legal::check_cast(&mut g, P, c, "hand"), None);
    assert_eq!(sim_core::human::human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(!g.perm(arbor).on_bf);
}

#[test]
fn an_unneeded_coupled_mana_source_does_not_hide_a_complete_convoke_matching() {
    let mut g = board(false);
    for name in ["Captain Sisay", "Kinnan, Bonder Prodigy", "Brago, King Eternal"] {
        perm(&mut g, P, name);
    }
    lands(&mut g, P, "Izzet Boilerworks", 1, false);
    assert!(sim_core::engine::mana::can_pay(&g, P, 0, "GWW", true));
    assert!(sim_core::engine::mana::pay(&mut g, P, 0, "GWW", true).unwrap().ok());
}
