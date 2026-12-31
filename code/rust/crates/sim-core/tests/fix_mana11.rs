//! The last repair round of the mana set: the last review's defects and uncaught mutations, decision B's clause for the
//! sources' other uses, decision A2, and the mana abilities of Loot and Vivi.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::mana::{can_pay, pay, pay_spell, total_mana};
use sim_core::engine::pool::{Keep, Key, Kind, Restr};
use sim_core::human::mana as hm;
use sim_core::state::{DataKey, Step};

fn bare(ident: &str) -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters(ident);
    g.player_mut(P0).turns = 10;
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}
fn person(g: &mut Game) {
    let h = ScriptHuman::from_fn(|r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(json!({"do": "pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    });
    g.humans.add(P0, std::sync::Arc::new(h));
}
fn tapped(g: &Game, m: PermId) -> bool {
    g.perm(m).tapped
}

// ------------------------------------------------------------------ a tax or a trigger is no ability's cost (m04)
#[test]
fn a_tax_is_not_paid_with_mana_for_creature_abilities() {
    for human in [true, false] {
        let mut g = bare("R");
        let shang = perm(&mut g, P0, "Shang-Chi, Master of Kung Fu");
        if human {
            person(&mut g);
        }
        // an activation is being paid for around it (a ward or a trigger in the middle of one)
        g.paying_ability = Some((P0, shang));
        let pays = |g: &Game| if human { hm::can_tap_to_pay(g, P0, 2, "") } else { can_pay(g, P0, 2, "", false) };
        assert!(pays(&g), "Shang-Chi's mana pays the ability");
        if human {
            assert!(!hm::pay_tax(&mut g, P0, 2, "a tax").unwrap());
        }
        assert_eq!(hm::may_pay(&mut g, P0, &[(2, "")], "a trigger").unwrap(), None, "person {human}");
        assert!(!tapped(&g, shang));
        assert_eq!(g.paying_ability, Some((P0, shang)), "the activation around it is as it was");
    }
}

// ------------------------------------------------------------------ Arena of Glory's marked mana
#[test]
fn one_marked_mana_is_reserved_where_reserving_both_strands_a_filter() {
    let mut g = bare("UR");
    let signet = perm(&mut g, P0, "Izzet Signet");
    let pool = &mut g.player_mut(P0).mana;
    pool.add(Kind::R, 2);
    pool.mark_haste(2);
    // one {C} only a creature spell may use: it cannot start the Signet
    pool.add_key(Key { restr: Restr::CreatureSpell, kind: Kind::C, keep: Keep::Turn }, 1);
    let c = card(&g, "Goblin Electromancer");
    assert!(pay_spell(&mut g, P0, c, 1, "UR", false).unwrap());
    assert!(tapped(&g, signet));
    assert!(g.haste_cast.is_some(), "no marked mana paid for the creature");
}

#[test]
fn an_activation_cost_takes_plain_red_before_arenas() {
    let mut g = bare("UR");
    perm(&mut g, P0, "Izzet Signet");
    let pool = &mut g.player_mut(P0).mana;
    pool.add(Kind::R, 2);
    pool.mark_haste(1);
    // {U} from the Signet, which a floating {R} starts
    assert!(pay(&mut g, P0, 0, "U", false).unwrap());
    assert_eq!(g.player(P0).mana.haste(), 1, "the marked {{R}} started the Signet");
}

// ------------------------------------------------------------------ ninjutsu returns a commander (m16)
#[test]
fn a_person_may_return_their_commander_with_ninjutsu() {
    let mut g = bare("U");
    hand(&mut g, P0, &["Moon-Circuit Hacker"]);
    lands(&mut g, P0, "Island", 1, false);
    let elf = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(elf).is_cmd = true;
    g.step = Step::Combat;
    person(&mut g);
    let mut attack = vec![elf];
    sim_core::cardcode::ninjutsu(&mut g, P0, &mut attack, P1, &mut []).unwrap();
    assert!(!g.perm(elf).on_bf && attack != [elf], "the commander could not be returned");
}

// ------------------------------------------------------------------ listing plays leaves no ability context (m20)
#[test]
fn listing_the_abilities_leaves_no_payment_context() {
    let mut g = bare("R");
    perm(&mut g, P0, "Shang-Chi, Master of Kung Fu");
    perm(&mut g, P0, "Geier Reach Sanitarium");
    perm(&mut g, P0, "Walking Ballista");
    perm(&mut g, P0, "Hedron Archive");
    lands(&mut g, P0, "Mountain", 4, false);
    sim_core::dsl::ability_options(&mut g, P0, true).unwrap();
    assert_eq!(g.paying_ability, None);
}

// ------------------------------------------------------------------ a damped lent ability (m02)
#[test]
fn a_lent_ability_the_sphere_made_colourless_is_not_tripled_after() {
    let mut g = bare("B");
    lands(&mut g, P0, "Forest", 1, false);
    perm(&mut g, P0, "Nyxbloom Ancient");
    perm(&mut g, P1, "Damping Sphere");
    lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, true);
    // the Forest makes {G}{G}{G} or the lent {B}{B}{B}: two or more, so {C}
    assert_eq!(total_mana(&g, P0, false), 1);
}

#[test]
fn a_damped_lent_ability_adds_one_colourless_without_the_lands_damage() {
    let mut g = bare("B");
    lands(&mut g, P0, "Ancient Tomb", 1, false);
    perm(&mut g, P0, "Nyxbloom Ancient");
    perm(&mut g, P1, "Damping Sphere");
    lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, true);
    // the Tomb's own tap makes {C}{C}{C} and deals its damage; the {B} Urborg lends is one {C}, not three
    assert!(pay(&mut g, P0, 3, "", false).unwrap());
    assert_eq!(g.player(P0).life, 38);
}

// ------------------------------------------------------------------ decision B's clause: the sources' other uses
/// `n` lands of the three colours, the permanent, {1} paid: is the permanent still untapped?
fn keeps(name: &str, n: usize, step: Step) -> bool {
    let mut g = bare("WBR");
    g.step = step;
    for l in ["Plains", "Swamp", "Mountain"].into_iter().cycle().take(n) {
        lands(&mut g, P0, l, 1, false);
    }
    let m = perm(&mut g, P0, name);
    assert!(pay(&mut g, P0, 1, "", false).unwrap());
    !tapped(&g, m)
}

#[test]
fn with_five_coloured_mana_left_a_mana_creature_stays_back_to_attack() {
    assert!(keeps("Arbor Elf", 6, Step::Main1));
    // below five the coloured mana is kept, as before
    assert!(!keeps("Arbor Elf", 5, Step::Main1));
    // its attack is over: a spare coloured mana is worth more again
    assert!(!keeps("Arbor Elf", 6, Step::Main2));
}

#[test]
fn with_five_coloured_mana_left_a_rock_keeps_its_own_ability() {
    assert!(keeps("Mind Stone", 6, Step::Main1));
    assert!(keeps("Mind Stone", 6, Step::End));
    assert!(!keeps("Mind Stone", 5, Step::Main1));
    // a rock with no other ability is tapped before a coloured source
    assert!(!keeps("Coldsteel Heart", 6, Step::Main1));
}

// ------------------------------------------------------------------ decision A2: floats count in one's main phase
#[test]
fn in_their_main_phase_a_payment_floats_what_it_can_still_spend() {
    for (step, ring) in [(Step::Main1, true), (Step::Combat, false)] {
        let mut g = bare("G");
        g.step = step;
        lands(&mut g, P0, "Forest", 2, false);
        let sol = perm(&mut g, P0, "Sol Ring");
        assert!(pay(&mut g, P0, 1, "G", false).unwrap());
        // {G} and a floating {C} are more than {C}{C}; in combat the float is lost
        assert_eq!(tapped(&g, sol), ring, "{step:?}");
    }
}

#[test]
fn no_tap_that_could_be_left_out_is_made_for_what_would_float() {
    let mut g = bare("WUG");
    let birds = perm(&mut g, P0, "Birds of Paradise");
    let signet = perm(&mut g, P0, "Azorius Signet");
    assert!(pay(&mut g, P0, 1, "", false).unwrap());
    assert!(tapped(&g, birds) && !tapped(&g, signet));
}

// ------------------------------------------------------------------ Loot's exhaust ability
#[test]
fn loot_adds_three_mana_of_one_colour_once() {
    for human in [false, true] {
        let mut g = bare("URG");
        if human {
            person(&mut g);
        }
        let loot = perm(&mut g, P0, "Loot, the Pathfinder");
        let forest = lands(&mut g, P0, "Forest", 1, false)[0];
        // (a person's `can_pay` is their pool alone: what they could tap is asked of their own payment)
        let pays = |g: &Game, pips: &str| match human {
            true => hm::can_tap_to_pay(g, P0, 0, pips),
            false => can_pay(g, P0, 0, pips, false),
        };
        assert!(!pays(&g, "RRU"), "three of one colour");
        assert!(pays(&g, "RRR"));
        let paid = |g: &mut Game| match human {
            true => hm::tap_to_pay(g, P0, 0, "RRR").unwrap() && hm::pay_from_pool(g, P0, 0, "RRR").is_none(),
            false => pay(g, P0, 0, "RRR", false).unwrap(),
        };
        assert!(paid(&mut g), "person {human}");
        assert!(tapped(&g, loot) && tapped(&g, forest));
        assert!(g.perm(loot).data.truthy(DataKey::Exhausted));
        (g.perm_mut(loot).tapped, g.perm_mut(forest).tapped) = (false, false);
        g.round += 1;
        assert!(!pays(&g, "RRR"), "an exhaust ability is used once");
        assert_eq!(total_mana(&g, P0, false), 1);
    }
}

// ------------------------------------------------------------------ Vivi's {0} ability
fn vivi(power: i32) -> (Game, PermId) {
    let mut g = bare("UR");
    let v = perm(&mut g, P0, "Vivi Ornitier");
    let x = g.perm_mut(v);
    (x.plus, x.sick, x.tapped) = (power, true, true);
    (g, v)
}

#[test]
fn vivi_adds_her_power_once_in_each_of_her_controllers_turns_sick_or_tapped() {
    let (g, _) = vivi(0);
    assert_eq!(total_mana(&g, P0, false), 0);
    let (mut g, v) = vivi(3);
    assert_eq!(total_mana(&g, P0, false), 3);
    assert!(can_pay(&g, P0, 0, "UUU", false) && can_pay(&g, P0, 0, "URR", false));
    assert!(!can_pay(&g, P0, 0, "G", false));
    // not in another player's turn
    g.active = Some(P1);
    assert!(!can_pay(&g, P0, 0, "U", false));
    g.active = Some(P0);
    assert!(pay(&mut g, P0, 1, "UR", false).unwrap());
    assert!(!can_pay(&g, P0, 0, "U", false), "once each turn");
    g.round += 1;
    assert!(can_pay(&g, P0, 0, "U", false));
    assert!(g.perm(v).tapped && g.perm(v).sick, "nothing about her changed");
}

#[test]
fn a_person_activates_vivi() {
    let (mut g, _) = vivi(3);
    person(&mut g);
    assert!(hm::tap_to_pay(&mut g, P0, 1, "UR").unwrap());
    assert!(hm::pay_from_pool(&mut g, P0, 1, "UR").is_none());
    assert!(!hm::can_tap_to_pay(&g, P0, 0, "U"), "once each turn");
}

// ------------------------------------------------------------------ a hybrid activation cost stays paid as it says
#[test]
fn a_filter_land_is_not_activated_by_colourless_mana() {
    let mut g = bare("WUBRG");
    for n in ["Underground River", "Graven Cairns", "Ancient Tomb", "City of Brass"] {
        lands(&mut g, P0, n, 1, false);
    }
    perm(&mut g, P0, "Sol Ring");
    g.player_mut(P0).life = 2;
    // {R} through the Cairns, fed {B} or {R} by a source that hurts
    assert!(pay(&mut g, P0, 1, "R", false).unwrap());
    assert_eq!(g.player(P0).life, 1);
}

/// every card in the data with such an ability is one the planner knows, and no other (Arbor Elf's untap is its mana)
#[test]
fn the_cards_with_a_tap_ability_that_is_no_mana_ability_are_all_listed() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/scryfall_cache.json");
    let cache: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(data).unwrap()).unwrap();
    let g = bare("WUBRG");
    let mut found: Vec<String> = vec![];
    for i in 0..g.db.len() {
        let d = g.db.get(sim_core::ids::CardId(i as u16));
        let entry = &cache[d.name.to_lowercase()];
        let faces: Vec<&serde_json::Value> = match entry["oracle_text"].as_str() {
            Some(_) => vec![entry],
            None => entry["card_faces"].as_array().into_iter().flatten().collect(),
        };
        let makes_mana = d.land
            || d.tags.str(sim_core::tag::Tag::Rock).is_some()
            || d.tags.str(sim_core::tag::Tag::Dork).is_some()
            || !entry["produced_mana"].is_null();
        let has = faces.iter().filter_map(|f| f["oracle_text"].as_str()).flat_map(str::lines).any(|line| {
            // (reminder text aside)
            let mut plain = String::new();
            let mut depth = 0;
            for c in line.chars() {
                depth += u32::from(c == '(');
                if depth == 0 {
                    plain.push(c);
                }
                depth -= u32::from(c == ')' && depth > 0);
            }
            plain.split_once(": ").is_some_and(|(cost, effect)| {
                let adds = effect.split(|c: char| !c.is_alphabetic()).any(|w| matches!(w, "add" | "Add" | "adds"));
                cost.contains("{T}") && !cost.contains('"') && !adds
            })
        });
        if makes_mana && has && !matches!(&*d.name, "Arbor Elf") && d.name.trim() == &*d.name {
            found.push(d.name.to_string());
        }
    }
    found.sort();
    found.dedup();
    assert_eq!(found, sim_core::engine::mana::TAP_ABILITY_CARDS);
}

/// the position of the review's seed 931223: Kaalia, attack still ahead, pays {1} with a land, not the Elf
#[test]
fn seed_931223_the_elf_stays_back_to_attack() {
    let mut g = bare("RWB");
    for n in ["Spectator Seating", "Vault of Champions", "Mountain", "Swamp", "Dragonskull Summit", "Plains"] {
        lands(&mut g, P0, n, 1, false);
    }
    let rocks = ["Orzhov Signet", "Grim Monolith", "Ur-Golem's Eye", "Fellwar Stone", "Emerald Medallion"];
    for n in rocks.into_iter().chain(["Bloom Tender", "Faeburrow Elder", "Isshin, Two Heavens as One"]) {
        perm(&mut g, P0, n);
    }
    let elf = perm(&mut g, P0, "Arbor Elf");
    assert!(pay(&mut g, P0, 1, "", false).unwrap());
    assert!(!tapped(&g, elf));
}

/// the position of the review's seed 931246: Prosper pays {2}{B}, then {2}{R}, and keeps the Mind Stone to crack it
#[test]
fn seed_931246_the_mind_stone_is_kept() {
    let mut g = bare("BR");
    let deck = ["Shadowblood Ridge", "Swamp", "Mountain", "Foreboding Ruins", "Blightstep Pathway // Searstep Pathway"];
    for n in deck.into_iter().chain(["Mountain", "Mountain", "Swamp"]) {
        lands(&mut g, P0, n, 1, false);
    }
    let stone = perm(&mut g, P0, "Mind Stone");
    assert!(pay(&mut g, P0, 2, "B", false).unwrap());
    assert!(pay(&mut g, P0, 2, "R", false).unwrap());
    assert!(!tapped(&g, stone));
}
