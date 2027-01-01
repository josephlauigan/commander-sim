//! The findings of the adversarial review of fix-choices-2026-12-22, and their fixes: what a caster gives for an
//! additional cost is what its play was scored on, a cast copy pays its additional costs (CR 118.9d), and no source of a
//! split payment gives more than it makes (CR 107.5, 106.6).

use sim_core::engine::mana;
use sim_core::engine::reserve::{self, Later};
use sim_core::ids::PlayerId;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;

const P: PlayerId = PlayerId(0);

fn bare() -> Game {
    let mut g = table_with(&["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange"], 1, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

fn pool(g: &Game) -> u32 {
    g.player(P).mana.iter().map(|m| m.amt).sum()
}

/// Plains, Rugged Prairie, Boros Signet make three mana in all. Paying {R}{W} keeping {R} must leave exactly one.
#[test]
fn a_share_does_not_use_one_plains_for_two_activations() {
    for order in [["Rugged Prairie", "Plains"], ["Plains", "Rugged Prairie"]] {
        let mut g = bare();
        for n in order {
            lands(&mut g, P, n, 1, false);
        }
        let s = perm(&mut g, P, "Boros Signet");
        g.perm_mut(s).sick = false;
        let parts = [Later::ability(0, "RW"), Later::ability(0, "R")];
        let said = reserve::payable(&g, P, &parts);
        let paid = reserve::pay_part(&mut g, P, &parts[0], &parts[1..]).unwrap().ok();
        println!("{order:?}: payable {said}, paid {paid}, floating {:?}", g.player(P).mana.iter().collect::<Vec<_>>());
        assert!(!paid || pool(&g) <= 1, "{order:?}: three mana paid two and left {}", pool(&g));
    }
}

#[test]
fn a_three_mana_board_does_not_pay_four() {
    for order in [["Rugged Prairie", "Plains"], ["Plains", "Rugged Prairie"]] {
        let mut g = bare();
        for n in order {
            lands(&mut g, P, n, 1, false);
        }
        let s = perm(&mut g, P, "Boros Signet");
        g.perm_mut(s).sick = false;
        let parts = [Later::ability(0, "RW"), Later::ability(0, "R")];
        let paid = reserve::pay_part(&mut g, P, &parts[0], &parts[1..]).unwrap().ok();
        let more = paid && mana::pay(&mut g, P, 2, "", false).unwrap().ok();
        assert!(!more, "{order:?}: {{R}}{{W}} and then {{2}} paid from three mana");
    }
}

/// Workshop mana pays artifact spells only: it cannot feed a Signet, so {2}{W} is not payable from Workshop and
/// Boros Signet, ritual to come or not (CR 106.6).
#[test]
fn a_share_does_not_feed_a_signet_with_workshop_mana() {
    let mut g = bare();
    lands(&mut g, P, "Mishra's Workshop", 1, false);
    let s = perm(&mut g, P, "Boros Signet");
    g.perm_mut(s).sick = false;
    let c = hand(&mut g, P, &["Sol Ring"])[0];
    let spell = Later::spell(c, &sim_core::engine::cost::Cost::default().plus(2, "W"));
    let parts = [spell, Later::Gain(vec![(sim_core::engine::pool::Kind::R, 1)]), Later::ability(0, "R")];
    let said = reserve::payable(&g, P, &parts);
    let paid = reserve::pay_part(&mut g, P, &parts[0], &parts[1..]).unwrap().ok();
    assert!(!paid, "payable {said}: paid {{2}}{{W}} with Workshop mana feeding the Signet");
}

/// Big Score's discard is an additional cost: a copy cast without paying its mana cost still pays it (CR 118.9d,
/// 601.2h). The AI's Panoptic Mirror and Mizzix's Mastery copies go this way.
#[test]
fn a_cast_copy_of_big_score_discards() {
    let mut g = bare();
    let c = g.db.id("Big Score").unwrap();
    hand(&mut g, P, &["Plains", "Island"]);
    let before = g.player(P).gy.len();
    sim_core::engine::cast::copy_spell(&mut g, P, c, None, true).unwrap();
    // two drawn, and one of the two lands held must have been discarded
    assert_eq!(g.player(P).gy.len(), before + 1, "no card was discarded; hand {}", g.player(P).hand.len());
}

/// Lethal Throwdown's AI plan names the modified creature (to draw the card) and must sacrifice that one. Two Bears,
/// one with a +1/+1 counter.
#[test]
fn lethal_throwdown_sacrifices_the_creature_its_plan_names() {
    let mut g = bare();
    let c = hand(&mut g, P, &["Lethal Throwdown"])[0];
    lands(&mut g, P, "Swamp", 4, false);
    let plain = perm(&mut g, P, "Llanowar Elves");
    let modded = perm(&mut g, P, "Llanowar Elves");
    g.perm_mut(modded).plus = 1;
    perm(&mut g, PlayerId(1), "Serra Angel");
    let f = g.registry.get(c).and_then(|i| i.hand_options).expect("hand options");
    let opts = f(&mut g, c, P, Some(false)).unwrap();
    let a = opts.iter().find_map(|o| o.act.as_ref()).expect("offered");
    println!("{}", opts[0].label);
    sim_core::ai::act::perform(&mut g, P, a).unwrap();
    assert!(!g.perm(modded).on_bf && g.perm(plain).on_bf, "the unmodified creature was sacrificed instead");
}

/// Grab the Prize's AI option is scored on the card `discard_choice` names (a nonland: 2 damage); that card must be the
/// one discarded. Three lands and a spell behind it.
#[test]
fn grab_the_prize_discards_the_card_it_was_scored_on() {
    let mut g = bare();
    let h = hand(&mut g, P, &["Grab the Prize", "Plains", "Plains", "Plains", "Demonic Embrace"]);
    lands(&mut g, P, "Mountain", 2, false);
    let want = sim_core::impls::kefka::discard_choice(&g, P, &h[1..], 0).unwrap();
    let f = g.registry.get(h[0]).and_then(|i| i.hand_options).expect("hand options");
    let opts = f(&mut g, h[0], P, Some(false)).unwrap();
    let a = opts.iter().find_map(|o| o.act.as_ref()).expect("offered");
    sim_core::ai::act::perform(&mut g, P, a).unwrap();
    let gy: Vec<&str> = g.player(P).gy.iter().map(|&c| &*g.db.get(c).name).collect();
    assert!(g.player(P).gy.contains(&want), "meant to discard {}; graveyard {gy:?}", g.db.get(want).name);
}

/// A mana-value-0 commander is the fodder of choice (it is recast for the tax alone): Diabolic Intent sacrifices
/// Rograkh, not the Angel beside it.
#[test]
fn diabolic_intent_gives_the_free_commander() {
    let mut g = bare();
    let c = hand(&mut g, P, &["Diabolic Intent"])[0];
    lands(&mut g, P, "Swamp", 2, false);
    let rog = perm(&mut g, P, "Rograkh, Son of Rohgahh");
    g.perm_mut(rog).is_cmd = true;
    let angel = perm(&mut g, P, "Serra Angel");
    let cast = sim_core::ai::brain::do_cast(&mut g, P, c, None).unwrap();
    assert!(cast);
    assert!(g.perm(angel).on_bf && !g.perm(rog).on_bf, "Serra Angel was sacrificed and Rograkh kept");
}

/// Toxic Deluge's X life is an additional cost: a cast copy pays it (CR 118.9d). Main paid it as the spell resolved.
#[test]
fn a_cast_copy_of_toxic_deluge_pays_life() {
    let mut g = bare();
    let c = g.db.id("Toxic Deluge").unwrap();
    let angel = perm(&mut g, PlayerId(1), "Serra Angel");
    sim_core::engine::cast::copy_spell(&mut g, P, c, None, true).unwrap();
    assert!(g.player(P).life < 40, "Angel alive {}, no life paid", g.perm(angel).on_bf);
}

/// Silas Renn lets its controller CAST the chosen artifact card (a land cannot be cast: CR 305.9)
#[test]
fn a_person_cannot_cast_an_artifact_land_with_silas() {
    use sim_core::control::Answer;
    use sim_core::human::script::ScriptHuman;
    let mut g = bare();
    let silas = perm(&mut g, P, "Silas Renn, Seeker Adept");
    let seat = take(&mut g, P, "Seat of the Synod");
    g.player_mut(P).gy.push(seat);
    let st = g.turn_stamp();
    g.player_mut(P).flag_turn.insert(sim_core::sym::intern(&format!("silas_{}", seat.0)), st);
    g.active = Some(P);
    let i = g.player(P).perms.iter().position(|&m| m == silas).unwrap();
    let use_it: Box<dyn FnMut(&sim_core::control::Request) -> Answer + Send> =
        Box::new(move |_| Answer::Action(serde_json::json!({"do": "use", "perm": i})));
    let pick: Box<dyn FnMut(&sim_core::control::Request) -> Answer + Send> = Box::new(|r| {
        println!("offered: {:?}", r.choices);
        match r.choices.iter().position(|x| x.contains("Seat")) {
            Some(k) => Answer::Pick(k),
            None => Answer::Decline,
        }
    });
    let pass: Box<dyn FnMut(&sim_core::control::Request) -> Answer + Send> =
        Box::new(|_| Answer::Action(serde_json::json!({"do": "pass"})));
    let h = std::sync::Arc::new(ScriptHuman::from_funcs(vec![use_it, pick, pass]));
    g.humans.add(P, h.clone());
    sim_core::human::human::human_main(&mut g, P, false).unwrap();
    for t in h.told() {
        println!("told: {}", t.1);
    }
    let among_perms = g.player(P).perms.iter().any(|&m| g.perm(m).name == "Seat of the Synod");
    let among_lands = g.player(P).lands.iter().any(|&m| g.perm(m).name == "Seat of the Synod");
    println!("in gy {} perm {among_perms} land {among_lands}", g.player(P).gy.contains(&seat));
    assert!(g.player(P).gy.contains(&seat), "a land was cast from the graveyard");
}

/// Diabolic Intent with no spare creature and no tutor plan: main refused the play (nothing sacrificed).
/// (The review had a lone Serra Angel here, but main does sacrifice that one: it is worth 3.0, the most `spare_creature`
/// gives. A Shivan Dragon, worth 5.0, is one main keeps; both checked by running main's `do_cast`.)
#[test]
fn diabolic_intent_does_not_sacrifice_a_bomb_main_kept() {
    let mut g = bare();
    let dragon = perm(&mut g, P, "Shivan Dragon");
    lands(&mut g, P, "Swamp", 2, false);
    let c = hand(&mut g, P, &["Diabolic Intent"])[0];
    let did = sim_core::ai::brain::do_cast(&mut g, P, c, None).unwrap();
    println!("cast {did}, dragon alive {}", g.perm(dragon).on_bf);
    assert!(g.perm(dragon).on_bf, "the branch sacrificed a creature main kept");
}

/// Fear of Isolation with two Islands: pay {1}{U}, return one of the tapped Islands (main could)
#[test]
fn fear_of_isolation_casts_off_two_islands() {
    let mut g = bare();
    lands(&mut g, P, "Island", 2, false);
    let c = hand(&mut g, P, &["Fear of Isolation"])[0];
    let did = sim_core::ai::brain::do_cast(&mut g, P, c, None).unwrap();
    let on_bf = g.player(P).perms.iter().any(|&m| g.perm(m).cd == Some(c));
    println!("cast {did}, on battlefield {on_bf}, lands {}", g.player(P).lands.len());
    assert!(on_bf, "not cast: {did}");
}

/// The same refusal where the play is offered: with nothing worth giving and no line planned, Diabolic Intent is not one
/// of the AI's options (CR 601.2h: the AI does not offer a cast it will not pay for)
#[test]
fn diabolic_intent_is_not_offered_without_fodder() {
    let mut g = bare();
    let dragon = perm(&mut g, P, "Shivan Dragon");
    lands(&mut g, P, "Swamp", 2, false);
    let c = hand(&mut g, P, &["Diabolic Intent"])[0];
    let opts = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
    let cast = opts.iter().any(|o| matches!(o.act, Some(sim_core::hooks::Action::Cast { card, .. }) if card == c));
    assert!(!cast && g.perm(dragon).on_bf);
}

/// Eliminate the Competition's plan is scored on the least valuable creatures: those are the ones sacrificed, each once,
/// not what the payer would pick by itself (a creature held until end of turn)
#[test]
fn eliminate_the_competition_sacrifices_the_creatures_it_was_scored_on() {
    let mut g = bare();
    let c = hand(&mut g, P, &["Eliminate the Competition"])[0];
    lands(&mut g, P, "Swamp", 8, false);
    let (a, b) = (token(&mut g, P, 1), token(&mut g, P, 1));
    let held = perm(&mut g, P, "Serra Angel");
    g.player_mut(P).borrowed.push(held);
    let x = perm(&mut g, PlayerId(1), "Sheoldred, the Apocalypse");
    let y = perm(&mut g, PlayerId(1), "Serra Angel");
    let f = g.registry.get(c).and_then(|i| i.hand_options).expect("hand options");
    let opts = f(&mut g, c, P, Some(false)).unwrap();
    assert_eq!(opts[0].label, "Eliminate the Competition (X=2)");
    sim_core::ai::act::perform(&mut g, P, opts[0].act.as_ref().unwrap()).unwrap();
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf && g.perm(held).on_bf, "not the two tokens");
    assert!(!g.perm(x).on_bf && !g.perm(y).on_bf);
}

/// Reshape's sacrifice is an additional cost: a cast copy pays it, and with no artifact it is not cast (CR 118.9d, 601.2h)
#[test]
fn a_cast_copy_of_reshape_sacrifices_an_artifact() {
    let mut g = bare();
    let c = g.db.id("Reshape").unwrap();
    assert!(!sim_core::engine::cast::cast_spell_copy(&mut g, P, c, None).unwrap(), "cast with nothing to sacrifice");
    let ring = perm(&mut g, P, "Sol Ring");
    assert!(sim_core::engine::cast::cast_spell_copy(&mut g, P, c, None).unwrap());
    assert!(!g.perm(ring).on_bf, "no artifact was sacrificed");
}

/// Crop Rotation's land likewise
#[test]
fn a_cast_copy_of_crop_rotation_sacrifices_a_land() {
    let mut g = bare();
    let c = g.db.id("Crop Rotation").unwrap();
    assert!(!sim_core::engine::cast::cast_spell_copy(&mut g, P, c, None).unwrap(), "cast with no land to sacrifice");
    let forest = lands(&mut g, P, "Forest", 1, false)[0];
    sim_core::engine::cast::copy_spell(&mut g, P, c, None, true).unwrap();
    assert!(!g.perm(forest).on_bf, "the land was not sacrificed");
}

/// a copy that is cast pays the cost increase and its additional cost, each once, and the mana of the increase is mana
/// spent on it (Vexing Bauble lets it be)
#[test]
fn a_cast_copy_pays_the_tax_and_then_its_cost() {
    let mut g = bare();
    perm(&mut g, PlayerId(1), "Thalia, Guardian of Thraben");
    perm(&mut g, PlayerId(1), "Vexing Bauble");
    let land = lands(&mut g, P, "Mountain", 1, false)[0];
    hand(&mut g, P, &["Plains", "Island"]);
    let c = g.db.id("Big Score").unwrap();
    sim_core::engine::cast::copy_spell(&mut g, P, c, None, true).unwrap();
    assert!(g.perm(land).tapped, "the increase was not paid");
    assert_eq!((g.player(P).gy.len(), g.player(P).hand.len(), g.player(P).treasures), (1, 3, 2));
}

/// where the additional cost can't be paid nothing is paid: not the increase either
#[test]
fn a_cast_copy_that_cannot_pay_its_cost_pays_no_tax() {
    let mut g = bare();
    perm(&mut g, PlayerId(1), "Thalia, Guardian of Thraben");
    let land = lands(&mut g, P, "Mountain", 1, false)[0];
    let c = g.db.id("Big Score").unwrap();
    assert!(!sim_core::engine::cast::cast_spell_copy(&mut g, P, c, None).unwrap());
    assert!(!g.perm(land).tapped && g.player(P).hand.is_empty());
}

/// mana paid as an additional cost (Lash of the Balrog's "or pay {4}") is mana spent on the copy (CR 601.2f-h)
#[test]
fn a_cast_copy_records_the_mana_of_its_additional_cost() {
    let mut g = bare();
    perm(&mut g, PlayerId(1), "Vexing Bauble");
    let angel = perm(&mut g, PlayerId(1), "Serra Angel");
    let mine = lands(&mut g, P, "Mountain", 4, false);
    let c = g.db.id("Lash of the Balrog").unwrap();
    sim_core::engine::cast::copy_spell(&mut g, P, c, None, true).unwrap();
    assert!(mine.iter().all(|&l| g.perm(l).tapped), "{{4}} was not paid");
    assert!(!g.perm(angel).on_bf, "countered as if no mana was spent");
}

/// a person's cast copy pays it once too
#[test]
fn a_persons_cast_copy_discards_once() {
    use sim_core::control::Answer;
    use sim_core::human::script::ScriptHuman;
    let mut g = bare();
    let c = g.db.id("Big Score").unwrap();
    hand(&mut g, P, &["Plains", "Island"]);
    let pick = || -> Box<dyn FnMut(&sim_core::control::Request) -> Answer + Send> { Box::new(|_| Answer::Pick(0)) };
    g.humans.add(P, std::sync::Arc::new(ScriptHuman::from_funcs((0..8).map(|_| pick()).collect())));
    sim_core::engine::cast::copy_spell(&mut g, P, c, None, true).unwrap();
    assert_eq!((g.player(P).gy.len(), g.player(P).hand.len()), (1, 3));
}

/// a copy PUT on the stack is not cast: it pays nothing (CR 707.10)
#[test]
fn a_copy_put_on_the_stack_pays_no_additional_cost() {
    let mut g = bare();
    let c = g.db.id("Big Score").unwrap();
    hand(&mut g, P, &["Plains", "Island"]);
    sim_core::engine::cast::copy_spell(&mut g, P, c, None, false).unwrap();
    assert_eq!((g.player(P).gy.len(), g.player(P).hand.len()), (0, 4));
}

/// a random board of lands, filter lands, Signets, Talismans and Mishra's Workshop, and a plan of several costs paid one
/// at a time: what the costs take and what is left floating is never more than the board makes (CR 107.5, 106.6)
#[test]
fn parts_paid_one_at_a_time_never_get_more_than_the_board_makes() {
    const LANDS: [&str; 5] = ["Plains", "Mountain", "Island", "Rugged Prairie", "Cascade Bluffs"];
    const ROCKS: [&str; 4] = ["Boros Signet", "Dimir Signet", "Talisman of Conviction", "Izzet Signet"];
    let mut seed = 0x2027_0101_u64;
    let mut roll = move |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % n
    };
    let (mut paid_some, mut boards) = (0, 0);
    for _ in 0..4000 {
        let mut g = bare();
        let (mut plain, mut signets, mut shop) = (0, 0, 0);
        let mut names = vec![];
        for n in LANDS {
            if roll(3) == 0 {
                lands(&mut g, P, n, 1, false);
                (plain, names) = (plain + 1, [names, vec![n]].concat());
            }
        }
        for n in ROCKS {
            if roll(3) == 0 {
                let m = perm(&mut g, P, n);
                g.perm_mut(m).sick = false;
                names.push(n);
                if n.contains("Signet") { signets += 1 } else { plain += 1 }
            }
        }
        if roll(3) == 0 {
            lands(&mut g, P, "Mishra's Workshop", 1, false);
            (shop, names) = (3, [names, vec!["Mishra's Workshop"]].concat());
        }
        let ring = hand(&mut g, P, &["Sol Ring"])[0];
        let mut parts = vec![];
        for _ in 0..2 + roll(2) {
            let pips = ["", "R", "W", "U", "B", "RW", "UR", "WW"][roll(8) as usize];
            parts.push(Later::ability(roll(3) as u32, pips));
        }
        // a spell first, which Workshop may pay
        let spell = roll(3) == 0;
        if spell {
            parts[0] = Later::spell(ring, &sim_core::engine::cost::Cost::default().plus(2, "W"));
        }
        if !reserve::payable(&g, P, &parts) {
            continue;
        }
        boards += 1;
        // a Signet nets one mana, and only with a source that needs no activation to feed it (not Workshop)
        let most = plain + if plain > 0 { signets } else { 0 } + if spell { shop } else { 0 };
        let mut taken = 0;
        for i in 0..parts.len() {
            if !reserve::pay_part(&mut g, P, &parts[i], &parts[i + 1..]).unwrap().ok() {
                break;
            }
            taken += match &parts[i] {
                Later::Spell { cost, .. } => cost.total(),
                Later::Cost { generic, pips, .. } => generic + pips.len() as u32,
                Later::Gain(_) => 0,
            };
            paid_some += 1;
            let all = taken + pool(&g);
            assert!(all <= most, "{names:?} {parts:?}: {all} from a board that makes {most}, after part {i}");
        }
    }
    assert!(boards > 400 && paid_some > 800, "too few payable boards: {boards}, {paid_some} parts");
}

/// Hullbreaker Horror is blue: the AI's best target with protection from blue can't be chosen (CR 702.16b), so it takes
/// the best one that can
#[test]
fn hullbreaker_horror_picks_a_permanent_it_may_target() {
    let q = PlayerId(1);
    let mut g = bare();
    perm(&mut g, P, "Hullbreaker Horror");
    let sheoldred = perm(&mut g, q, "Sheoldred, the Apocalypse");
    let study = perm(&mut g, q, "Rhystic Study");
    g.perm_mut(sheoldred).eot_kw.push("pro_U"); // Giver of Runes: protection from blue
    lands(&mut g, P, "Forest", 3, false);
    hand(&mut g, P, &["Llanowar Elves"]);
    let c = card(&g, "Llanowar Elves");
    g.probe_audit = Some(Default::default());
    assert!(sim_core::ai::brain::do_cast(&mut g, P, c, None).unwrap(), "{:?}", g.log);
    let illegal = g.probe_audit.take().unwrap().chooser_illegal;
    assert!(illegal.is_empty(), "{illegal:?}");
    assert!(g.perm(sheoldred).on_bf, "protection from blue: {:?}", g.log);
    assert!(!g.perm(study).on_bf, "the best legal target is returned: {:?}", g.log);
}
