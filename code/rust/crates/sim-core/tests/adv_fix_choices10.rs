//! Independent round-eight review. Oracle source: code/data/scryfall_cache.json.
//! Ignored tests describe open defects and must fail when explicitly run.

use sim_core::ai::{act, brain};
use sim_core::cards::Colors;
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, mana};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::impls::combos;
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const EDGAR: &str = "edgar-markov-mardu-vampires";
const SISAY: &str = "sisay-legends-toolbox";

fn board(deck: &str) -> Game {
    let mut g = table_with(&[deck, "krenko-mono-red-goblins"], 1, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

fn person(g: &mut Game) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P, h.clone());
    h
}

#[test]
fn big_score_is_offered_with_one_real_discard_and_refused_without_one() {
    for other in [false, true] {
        let mut g = board(EDGAR);
        lands(&mut g, P, "Mountain", 4, false);
        let score = hand(&mut g, P, &["Big Score"])[0];
        if other {
            hand(&mut g, P, &["Swamp"]);
        }
        let options = brain::main_options(&mut g, P, false).unwrap();
        let offer = options.iter().find(|o| o.label == "Big Score");
        assert_eq!(offer.is_some(), other);
        if let Some(o) = offer {
            assert!(act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
            assert!(g.player(P).gy.contains(&score));
            assert_eq!(g.player(P).treasures, 2);
        }
    }
}

/// Free casts, impulse, graveyard and casts of a card copy still pay a mandatory additional cost (118.9d).
#[test]
fn the_shared_cast_entry_pays_a_sacrifice_exactly_once_in_each_zone() {
    for zone in ["hand", "exile", "gy", "escape", "lib", "copy"] {
        for human in [false, true] {
            let mut g = board("mikaeus");
            if human {
                person(&mut g);
            }
            let first = token(&mut g, P, 1);
            let second = token(&mut g, P, 1);
            let c = take(&mut g, P, "Village Rites");
            match zone {
                "hand" => g.player_mut(P).hand.push(c),
                "exile" => g.player_mut(P).exile.push(c),
                "gy" | "escape" => g.player_mut(P).gy.push(c),
                _ => {}
            }
            let out = cast::cast_card(&mut g, P, c, zone, Ctx::default()).unwrap();
            assert!(out.was_cast(), "{zone}, human {human}");
            assert_eq!(
                usize::from(g.perm(first).on_bf) + usize::from(g.perm(second).on_bf),
                1,
                "{zone}, human {human}"
            );
        }
    }
}

#[test]
fn additional_cost_is_paid_even_if_the_spell_is_countered() {
    let mut g = board("mikaeus");
    let food = token(&mut g, P, 1);
    let chalice = perm(&mut g, Q, "Chalice of the Void");
    g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(1));
    let c = hand(&mut g, P, &["Village Rites"])[0];
    let out = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    assert_eq!(out, cast::CastOutcome::Countered);
    assert!(!g.perm(food).on_bf);
}

#[test]
fn an_explicitly_paid_extra_cost_is_not_charged_again() {
    let mut g = board("mikaeus");
    let food = token(&mut g, P, 1);
    let c = hand(&mut g, P, &["Village Rites"])[0];
    assert!(cast::additional_cost(&mut g, P, c, false).unwrap());
    assert!(!g.perm(food).on_bf);
    assert!(cast::cast_card(&mut g, P, c, "hand", Ctx { extra_paid: true, ..Ctx::default() }).unwrap().was_cast());
}

#[test]
#[ignore = "engine audit: compiled sacrifice costs exclude the commander"]
fn a_sacrifice_cost_can_take_the_only_commander() {
    let mut g = board(SISAY);
    let m = perm(&mut g, P, "Sisay, Weatherlight Captain");
    g.perm_mut(m).is_cmd = true;
    let c = hand(&mut g, P, &["Culling the Weak"])[0];
    assert!(cast::castable(&g, P, c, "hand"), "a commander is a legal sacrifice");
    assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap().was_cast());
    assert!(!g.perm(m).on_bf);
}

#[test]
#[ignore = "engine audit: sacrifice-or-pay ignores Treasures"]
fn stir_up_trouble_can_take_a_treasure_instead_of_four_mana() {
    let mut g = board("mikaeus");
    g.player_mut(P).treasures = 1;
    lands(&mut g, P, "Swamp", 1, false);
    let target = perm(&mut g, Q, "Grave Titan");
    let c = hand(&mut g, P, &["Stir Up Trouble"])[0];
    assert!(brain::cast_removal(&mut g, P, c, &[target], 0, None).unwrap());
    assert!(!g.perm(target).on_bf);
    assert_eq!(g.player(P).treasures, 0);
}

#[test]
#[ignore = "engine audit: sacrifice candidates omit planeswalkers"]
fn silence_the_echo_can_take_a_planeswalker() {
    let mut g = board("mikaeus");
    let food = perm(&mut g, P, "Liliana of the Veil");
    lands(&mut g, P, "Swamp", 2, false);
    let target = perm(&mut g, Q, "Grave Titan");
    let c = hand(&mut g, P, &["Silence the Echo"])[0];
    assert!(brain::cast_removal(&mut g, P, c, &[target], 0, None).unwrap());
    assert!(!g.perm(food).on_bf);
    assert!(!g.perm(target).on_bf);
}

#[test]
#[ignore = "engine audit: tag tokens have fixed count and no Elf Warrior types"]
fn elven_ambush_makes_one_elf_warrior_for_each_elf() {
    for name in ["Elven Ambush", "Elvish Promenade"] {
        let mut g = board("marwyn-mono-green-elves");
        for elf in ["Llanowar Elves", "Elvish Mystic", "Priest of Titania"] {
            perm(&mut g, P, elf);
        }
        let c = hand(&mut g, P, &[name])[0];
        assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap().was_cast());
        let tokens: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
        assert_eq!(tokens.len(), 3, "{name}");
        for m in tokens {
            assert_eq!(sim_core::engine::values::colors_of(&g, m), Colors::from_letters("G"));
            assert!(sim_core::engine::values::has_type(&g, m, "elf"), "{name}");
            assert!(sim_core::engine::values::has_type(&g, m, "warrior"), "{name}");
        }
    }
}

fn cruise(countered: bool) -> (Game, usize) {
    let mut g = board("tatyova-simic-landfall");
    let sphere = perm(&mut g, Q, "Damping Sphere");
    let previous = card(&g, "Memnite");
    g.player_mut(P).turn_casts = Some((g.turn_stamp(), vec![previous; 2]));
    let island = card(&g, "Island");
    g.player_mut(P).gy = vec![island; 12];
    lands(&mut g, P, "Island", 1, false);
    let c = hand(&mut g, P, &["Treasure Cruise"])[0];
    let cost = mana::cost_of(&g, P, c);
    assert_eq!(cost.total(), 1);
    assert!(mana::pay_spell(&mut g, P, c, &cost, false).unwrap().ok());
    if countered {
        let chalice = perm(&mut g, Q, "Chalice of the Void");
        g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(8));
    }
    assert!(g.perm(sphere).on_bf);
    let result = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    assert_eq!(result, if countered { cast::CastOutcome::Countered } else { cast::CastOutcome::Resolved });
    (g, 9)
}

#[test]
fn delve_under_damping_sphere_exiles_exactly_the_generic_cost() {
    let (g, expected) = cruise(false);
    assert_eq!(g.player(P).exile.len(), expected);
    assert_eq!(g.player(P).gy.len(), 12 - expected + 1);
}

#[test]
#[ignore = "engine audit: cast-counter returns before paying delve"]
fn delve_is_paid_even_when_the_spell_is_countered() {
    let (g, expected) = cruise(true);
    assert_eq!(g.player(P).exile.len(), expected, "delve is paid while casting (702.66a)");
}

#[test]
fn querying_a_restricted_line_keeps_the_real_game_and_person_unchanged() {
    let mut g = board("kinnan-simic-mana-combo");
    lands(&mut g, P, "Island", 3, false);
    lands(&mut g, P, "Forest", 2, false);
    for name in ["Kinnan, Bonder Prodigy", "Hullbreaker Horror", "Sol Ring"] {
        perm(&mut g, P, name);
    }
    hand(&mut g, P, &["Talisman of Curiosity"]);
    perm(&mut g, Q, "Damping Sphere");
    let h = person(&mut g);
    g.player_mut(P).pool.add('U', 10);
    g.player_mut(P).pool.add('G', 10);
    g.log = Some(vec!["before".to_string()]);
    let before = (g.rng.clone(), format!("{:?}", g.players), g.log.clone(), g.work);
    let i = combos::combo_index("Hullbreaker Horror + Kinnan + two rocks cast between each other").unwrap();
    for _ in 0..3 {
        assert!(combos::ready_to_go(&g, P, i));
    }
    assert_eq!(before, (g.rng.clone(), format!("{:?}", g.players), g.log.clone(), g.work));
    assert!(h.asked().is_empty(), "a trial must not ask the real person");
}

/// Convoke can use a summoning-sick creature, but cannot use its colourless body for a coloured pip.
#[test]
fn convoke_accepts_summoning_sickness_and_respects_colours() {
    let mut g = board(SISAY);
    let m = perm(&mut g, P, "Llanowar Elves");
    g.perm_mut(m).sick = true;
    assert!(mana::can_pay(&g, P, 0, "G", true));
    assert!(!mana::can_pay(&g, P, 0, "W", true));
    assert!(mana::pay(&mut g, P, 0, "G", true).unwrap().ok());
    assert!(g.perm(m).tapped);
}

#[test]
#[ignore = "engine audit: Scepter yield checks unmodified rock mana before counting doublers"]
fn scepter_can_loop_from_one_tripled_sol_ring() {
    let mut g = board("jin_gitaxias");
    let m = perm(&mut g, P, "Isochron Scepter");
    let c = take(&mut g, P, "Dramatic Reversal");
    g.player_mut(P).exile.push(c);
    g.perm_mut(m).data.set(DataKey::Imprint, Val::Card(c));
    perm(&mut g, P, "Sol Ring");
    perm(&mut g, P, "Nyxbloom Ancient");
    hand(&mut g, P, &["Walking Ballista"]);
    perm(&mut g, Q, "Sphere of Resistance");
    lands(&mut g, P, "Island", 3, false);
    let i = combos::combo_index("Isochron Scepter").unwrap();
    assert!(combos::ready_to_go(&g, P, i), "six mana pay activation two plus copy tax one");
}

/// A white/green creature must pay a white pip when the pool already has one green and one white.
#[test]
#[ignore = "engine audit: person convoke assigns the wrong pip to a multicoloured creature"]
fn a_person_can_convoke_white_instead_of_green_from_a_multicoloured_creature() {
    let mut g = board(SISAY);
    let m = perm(&mut g, P, "Captain Sisay");
    let c = hand(&mut g, P, &["March of the Multitudes"])[0];
    person(&mut g);
    g.player_mut(P).pool.add('G', 1);
    g.player_mut(P).pool.add('W', 1);
    let cost = mana::cost_of(&g, P, c);
    assert_eq!(sim_core::human::mana::card_cost_problem(&g, P, c, &cost), None);
    assert_eq!(sim_core::human::human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(g.perm(m).tapped);
    assert!(g.player(P).gy.contains(&c));
}

/// Three two-colour creatures have a perfect assignment: GU pays G, GW pays W, and UW pays W.
#[test]
#[ignore = "engine audit: person convoke preflight misses a legal matching"]
fn a_persons_convoke_check_finds_a_complete_colour_assignment() {
    let mut g = board(SISAY);
    for n in ["Captain Sisay", "Kinnan, Bonder Prodigy", "Brago, King Eternal"] {
        perm(&mut g, P, n);
    }
    let c = hand(&mut g, P, &["March of the Multitudes"])[0];
    person(&mut g);
    let cost = mana::cost_of(&g, P, c);
    assert_eq!(sim_core::human::mana::card_cost_problem(&g, P, c, &cost), None);
}

/// Independent small boards: conditional sources, coloured multi-mana sources, restrictions and Scion/convoke overlap.
#[test]
fn every_payable_independent_plan_is_paid_to_its_end() {
    use sim_core::engine::reserve::{self, Later};
    use sim_core::engine::zones;
    let arrangements: &[&[&str]] = &[
        &["Gaea's Cradle", "Elvish Mystic", "Scion", "Scion"],
        &["Priest of Titania", "Elvish Mystic", "Scion", "Scion"],
        &["Nykthos, Shrine to Nyx", "Elvish Archdruid", "Llanowar Elves", "Forest"],
        &["Rugged Prairie", "Mountain", "Scion"],
        &["Fetid Heath", "Plains", "Scion"],
        &["Sol Ring", "Nyxbloom Ancient", "Scion"],
        &["Selvala, Heart of the Wilds", "Captain Sisay", "Scion"],
        &["Mox Opal", "Sol Ring", "Lotus Petal", "Scion"],
        &["Ancient Tomb", "Captain Sisay", "Kinnan, Bonder Prodigy", "Scion"],
        &["Command Tower", "Cavern of Souls", "Mox Amber", "Captain Sisay"],
    ];
    let mut failures = vec![];
    let mut accepted = 0;
    for (board_id, sources) in arrangements.iter().enumerate() {
        for convoke in [false, true] {
            for (ga, pa) in [(0, "G"), (1, "G"), (0, "GG"), (0, "C"), (0, "W"), (1, ""), (2, ""), (0, "CC"), (0, "GGG")]
            {
                for (gb, pb) in
                    [(0, "G"), (1, "G"), (0, "GG"), (0, "C"), (0, "W"), (1, ""), (2, ""), (0, "CC"), (0, "GGG")]
                {
                    let mut g = board(SISAY);
                    for n in *sources {
                        if *n == "Scion" {
                            zones::make_tokens(
                                &mut g,
                                P,
                                zones::Tokens {
                                    types: vec!["eldrazi", "scion"],
                                    color: Some(Colors::NONE),
                                    ..zones::Tokens::new(1, 1)
                                },
                            )
                            .unwrap();
                        } else {
                            let c = card(&g, n);
                            if g.db.get(c).land {
                                g.add_land(P, c, false);
                            } else {
                                let m = perm(&mut g, P, n);
                                g.perm_mut(m).sick = false;
                            }
                        }
                    }
                    let plan = [
                        Later::Cost { card: None, generic: ga, pips: pa.into(), convoke },
                        Later::Cost { card: None, generic: gb, pips: pb.into(), convoke },
                    ];
                    if !reserve::payable(&g, P, &plan) {
                        continue;
                    }
                    accepted += 1;
                    for k in 0..plan.len() {
                        if !reserve::pay_part(&mut g, P, &plan[k], &plan[k + 1..]).unwrap().ok() {
                            failures.push(format!(
                                "board {board_id}, convoke {convoke}, {ga}{pa}+{gb}{pb}, failed part {k}"
                            ));
                            break;
                        }
                    }
                }
            }
        }
    }
    println!("Checked 1620 independent boards; {accepted} payable plans paid to completion");
    assert!(accepted > 100, "only {accepted} plans accepted");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[ignore = "engine audit: compiled return-permanent and tap-two costs are skipped"]
fn an_unrecognised_compiled_cost_is_not_silently_skipped_by_a_free_cast() {
    let mut bad = vec![];
    for name in ["Fear of Isolation", "Warlord's Elite"] {
        let mut g = board(SISAY);
        let c = hand(&mut g, P, &[name])[0];
        let out = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
        if out != cast::CastOutcome::NotCast {
            bad.push(format!("{name}: {out:?} with nothing to pay the cost"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "engine audit: person cannot pay compiled return-permanent and tap-two costs"]
fn a_person_can_pay_return_a_permanent_and_tap_two_permanents() {
    let mut bad = vec![];
    for name in ["Fear of Isolation", "Warlord's Elite"] {
        let mut g = board(SISAY);
        token(&mut g, P, 1);
        token(&mut g, P, 1);
        let c = hand(&mut g, P, &[name])[0];
        person(&mut g);
        for col in "WU".chars() {
            g.player_mut(P).pool.add(col, 5);
        }
        let why = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
        if why.is_some() || g.player(P).hand.contains(&c) {
            bad.push(format!("{name}: {why:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "engine audit: Summoner token types are discarded"]
fn trostanis_summoner_tokens_keep_their_knight_centaur_and_rhino_types() {
    let mut g = board(SISAY);
    perm(&mut g, P, "Trostani's Summoner");
    for (power, kind) in [(2, "knight"), (3, "centaur"), (4, "rhino")] {
        let tokens: Vec<_> = g
            .player(P)
            .perms
            .iter()
            .copied()
            .filter(|&m| g.perm(m).token && sim_core::engine::values::epow(&g, m) == power)
            .collect();
        assert_eq!(tokens.len(), 1);
        assert!(sim_core::engine::values::has_type(&g, tokens[0], kind), "the {power}/{power} token must be a {kind}");
    }
}

#[test]
#[ignore = "engine audit: tag sacrifice preflight excludes Army tokens"]
fn an_army_is_a_legal_creature_for_diabolic_intent() {
    let mut g = board(SISAY);
    sim_core::engine::zones::amass(&mut g, P, 1).unwrap();
    let c = hand(&mut g, P, &["Diabolic Intent"])[0];
    assert!(cast::castable(&g, P, c, "hand"));
    assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap().was_cast());
    assert!(g.player(P).perms.is_empty());
}

#[test]
#[ignore = "engine audit: tag sacrifice cost accepts an unsacrificable creature"]
fn a_creature_that_cannot_be_sacrificed_does_not_pay_diabolic_intent() {
    let mut g = board(SISAY);
    let m = perm(&mut g, P, "Alexios, Deimos of Kosmos");
    let c = hand(&mut g, P, &["Diabolic Intent"])[0];
    let out = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    assert_eq!(out, cast::CastOutcome::NotCast);
    assert!(g.perm(m).on_bf);
}

#[test]
#[ignore = "engine audit: AI convoke planner misses a legal matching"]
fn ai_convoke_finds_a_complete_colour_assignment() {
    let mut g = board(SISAY);
    for n in ["Captain Sisay", "Kinnan, Bonder Prodigy", "Brago, King Eternal"] {
        perm(&mut g, P, n);
    }
    assert!(mana::can_pay(&g, P, 0, "GWW", true), "GU pays G, GW pays W, UW pays W");
    assert!(mana::pay(&mut g, P, 0, "GWW", true).unwrap().ok());
}

/// A long tail must not make the first payment forget to float Cradle's mana before sacrificing its creatures.
#[test]
#[ignore = "engine audit: recursive payment planning overflows the stack before the step limit"]
fn a_long_tail_preserves_the_mana_needed_after_the_first_payment() {
    const CHILD: &str = "ADV_CHOICES_LONG_TAIL_CHILD";
    const TEST: &str = "a_long_tail_preserves_the_mana_needed_after_the_first_payment";
    if std::env::var_os(CHILD).is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST, "--include-ignored", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "long-tail child failed: {}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    use sim_core::engine::reserve::{self, Later};
    let mut base = board(SISAY);
    lands(&mut base, P, "Gaea's Cradle", 1, false);
    let elf = perm(&mut base, P, "Elvish Mystic");
    base.perm_mut(elf).sick = false;
    for _ in 0..2 {
        sim_core::engine::zones::make_tokens(
            &mut base,
            P,
            sim_core::engine::zones::Tokens {
                types: vec!["eldrazi", "scion"],
                color: Some(Colors::NONE),
                ..sim_core::engine::zones::Tokens::new(1, 1)
            },
        )
        .unwrap();
    }
    for padding in [0, 8, 384, 400] {
        eprintln!("checking padding {padding}");
        let mut g = base.clone();
        let mut plan = vec![Later::ability(0, "CC")];
        plan.extend(vec![Later::ability(0, ""); padding]);
        plan.push(Later::ability(0, "GGG"));
        assert!(reserve::payable(&g, P, &plan), "padding {padding}: Cradle can float GGG before the Scions die");
        assert!(reserve::pay_part(&mut g, P, &plan[0], &plan[1..]).unwrap().ok(), "padding {padding}");
        assert!(reserve::payable(&g, P, &plan[1..]), "padding {padding}: the accepted first payment strands the tail");
    }
}
