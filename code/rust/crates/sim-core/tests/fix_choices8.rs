//! The sixth repair round of the card choices: a plan paid in parts, the one total of a cost (CR 601.2f), what a cast's
//! other cost takes, and the locks every way of casting asks. Oracle source: code/data/scryfall_cache.json.

use sim_core::ai::brain;
use sim_core::control::{Answer, Request};
use sim_core::engine::cast;
use sim_core::engine::cost::Cost;
use sim_core::engine::mana;
use sim_core::engine::pool::Kind;
use sim_core::engine::reserve::{self, Later};
use sim_core::engine::zones;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::legends;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const SISAY: &str = "sisay-legends-toolbox";
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";
const KRENKO: &str = "krenko-mono-red-goblins";

fn game_of(keys: &[&str], seed: u64) -> Game {
    let mut g = table_with(keys, seed, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

fn ready_perm(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    g.perm_mut(m).sick = false;
    m
}

/// a small generator of its own, so that a board does not depend on the game's
struct Dice(u64);
impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

// ------------------------------------------------------------------ a sum paid in parts
/// sources that make one mana, two, one of several colours, a filter, a creature's and a restricted one
const SOURCES: [&str; 24] = [
    "Island",
    "Swamp",
    "Plains",
    "Forest",
    "Mountain",
    "Command Tower",
    "City of Brass",
    "Mana Confluence",
    "Underground Sea",
    "Tundra",
    "Ancient Tomb",
    "Exotic Orchard",
    "Dimir Signet",
    "Azorius Signet",
    "Orzhov Signet",
    "Simic Signet",
    "Talisman of Dominance",
    "Sol Ring",
    "Arcane Signet",
    "Fellwar Stone",
    "Prismatic Lens",
    "Mana Vault",
    "Birds of Paradise",
    "Llanowar Elves",
];

fn board(seed: u64) -> (Game, Dice, Vec<String>) {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    let mut d = Dice(seed.wrapping_mul(7919) + 13);
    let mut added = vec![];
    for _ in 0..1 + d.below(5) {
        let n = SOURCES[d.below(SOURCES.len())];
        if added.iter().any(|x| x == n) {
            continue;
        }
        added.push(n.to_string());
        let c = card(&g, n);
        if g.db.get(c).land {
            g.add_land(P, c, false);
        } else {
            ready_perm(&mut g, P, n);
        }
    }
    let treasures = d.below(3) as u32;
    g.player_mut(P).treasures = treasures;
    added.push(format!("{treasures} Treasures"));
    // (a ritual's mana already in the pool)
    if d.below(3) == 0 {
        let n = 1 + d.below(3) as u32;
        g.player_mut(P).mana.add(Kind::Any, n);
        added.push(format!("{n} floating"));
    }
    (g, d, added)
}

/// one to four costs, each {0}-{3} and up to two symbols
fn parts(d: &mut Dice) -> Vec<(u32, String)> {
    (0..2 + d.below(3))
        .map(|_| {
            let generic = d.below(3) as u32;
            let pips = (0..d.below(3)).map(|_| ['W', 'U', 'B', 'R', 'G', 'C'][d.below(6)]).collect();
            (generic, pips)
        })
        .collect()
}

/// whenever the sum is payable from the sources there are, every part is paid, one after another
#[test]
fn every_part_of_a_payable_sum_is_paid() {
    let (mut payable, mut bad) = (0, vec![]);
    for seed in 0..6000 {
        let (mut g, mut d, added) = board(seed);
        let ps = parts(&mut d);
        let gn: u32 = ps.iter().map(|x| x.0).sum();
        let pips: String = ps.iter().map(|x| x.1.as_str()).collect();
        if !mana::can_pay(&g, P, gn, &pips, false) {
            continue;
        }
        payable += 1;
        let later: Vec<Later> = ps.iter().map(|(n, s)| Later::ability(*n, s)).collect();
        for k in 0..later.len() {
            if !reserve::pay_part(&mut g, P, &later[k], &later[k + 1..]).unwrap().ok() {
                bad.push(format!("seed {seed}: part {k} of {ps:?} from {added:?}"));
                break;
            }
        }
    }
    assert!(payable > 800, "{payable}");
    assert!(bad.is_empty(), "{} of {payable}:\n{}", bad.len(), bad[..bad.len().min(10)].join("\n"));
}

/// the same with spells among the parts: one restricted mana may pay (Mishra's Workshop), one with convoke (the
/// creatures that make mana too), one with Phyrexian symbols
#[test]
fn every_part_is_paid_with_spells_among_them() {
    let (mut payable, mut convoked, mut restricted, mut bad) = (0, 0, 0, vec![]);
    for seed in 0..6000 {
        let (mut g, mut d, mut added) = board(seed);
        for n in ["Mishra's Workshop", "Island"] {
            if d.below(2) == 0 {
                let c = card(&g, n);
                g.add_land(P, c, false);
                added.push(n.to_string());
            }
        }
        for n in ["Llanowar Elves", "Birds of Paradise", "Grave Titan"] {
            if d.below(2) == 0 && !added.iter().any(|x| x == n) {
                ready_perm(&mut g, P, n);
                added.push(n.to_string());
            }
        }
        let mut later: Vec<Later> = parts(&mut d).iter().take(2).map(|(n, s)| Later::ability(*n, s)).collect();
        let mut kinds = [false; 3];
        for (k, name) in ["Chromatic Lantern", "Chord of Calling", "Dismember"].into_iter().enumerate() {
            if d.below(2) != 0 {
                continue;
            }
            let c = hand(&mut g, P, &[name])[0];
            let part = match k {
                1 => Later::Spell { card: c, cost: Cost::stated(d.below(3) as u32, "G"), convoke: true },
                _ => Later::spell(c, &mana::cost_of(&g, P, c)),
            };
            kinds[k] = true;
            let at = d.below(later.len() + 1);
            later.insert(at, part);
        }
        if !reserve::payable(&g, P, &later) {
            continue;
        }
        payable += 1;
        restricted += u32::from(kinds[0] && added.iter().any(|x| x == "Mishra's Workshop"));
        convoked += u32::from(kinds[1]);
        for k in 0..later.len() {
            if !reserve::pay_part(&mut g, P, &later[k], &later[k + 1..]).unwrap().ok() {
                bad.push(format!("seed {seed}: part {k} of {} from {added:?}, spells {kinds:?}", later.len()));
                break;
            }
        }
    }
    assert!(payable > 800 && convoked > 100 && restricted > 100, "{payable} {convoked} {restricted}");
    assert!(bad.is_empty(), "{} of {payable}:\n{}", bad.len(), bad[..bad.len().min(10)].join("\n"));
}

/// nothing is paid when the rest could not be paid after
#[test]
fn a_part_is_not_paid_when_the_rest_could_not_be() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    lands(&mut g, P, "Island", 2, false);
    let rest = [Later::ability(0, "B")];
    assert!(!reserve::pay_part(&mut g, P, &Later::ability(1, ""), &rest).unwrap().ok());
    assert!(g.player(P).lands.iter().all(|&m| !g.perm(m).tapped));
}

/// Mishra's Workshop's mana pays artifact spells only: the Island pays the ability, whichever comes first
#[test]
fn restricted_mana_is_left_for_the_part_it_may_pay() {
    for ability_first in [true, false] {
        let mut g = game_of(&[KRAUM, SISAY], 1);
        lands(&mut g, P, "Mishra's Workshop", 1, false);
        lands(&mut g, P, "Island", 1, false);
        let rock = hand(&mut g, P, &["Chromatic Lantern"])[0];
        let spell = Later::spell(rock, &mana::cost_of(&g, P, rock));
        let ability = Later::ability(1, "");
        let order = if ability_first { [ability, spell] } else { [spell, ability] };
        for k in 0..2 {
            assert!(
                reserve::pay_part(&mut g, P, &order[k], &order[k + 1..]).unwrap().ok(),
                "ability first: {ability_first}, part {k}"
            );
        }
    }
}

/// a convoke spell after an ability: the creature that convokes is not the one tapped for the ability's mana
#[test]
fn a_convoke_part_keeps_its_creatures() {
    for n in [2, 3] {
        let mut g = game_of(&[SISAY, KRAUM], 1);
        lands(&mut g, P, "Forest", 1, false);
        for _ in 0..n {
            ready_perm(&mut g, P, "Llanowar Elves");
        }
        let chord = hand(&mut g, P, &["Chord of Calling"])[0];
        let spell = Later::Spell { card: chord, cost: Cost::stated(0, "GGG"), convoke: true };
        let order = [Later::ability(0, "G"), spell];
        let can = reserve::payable(&g, P, &order);
        assert_eq!(can, n == 3, "{n} Elves");
        if can {
            for k in 0..2 {
                assert!(reserve::pay_part(&mut g, P, &order[k], &order[k + 1..]).unwrap().ok(), "{n} Elves, part {k}");
            }
        }
    }
}

// ------------------------------------------------------------------ one total (CR 601.2f)
/// the cards that change costs, alone and in pairs: (name, its controller, generic more, generic less, at least)
type Changer = (&'static str, PlayerId, u32, u32, u32);

fn boards(medallion: &'static str) -> Vec<Vec<Changer>> {
    let tri: Changer = ("Trinisphere", R, 0, 0, 3);
    let thorn: Changer = ("Thorn of Amethyst", R, 1, 0, 0);
    let grid: Changer = ("Defense Grid", R, 3, 0, 0);
    let less: Changer = (medallion, P, 0, 1, 0);
    vec![
        vec![],
        vec![tri],
        vec![thorn],
        vec![grid],
        vec![less],
        vec![tri, less],
        vec![thorn, less],
        vec![tri, thorn],
        vec![grid, tri],
        vec![grid, less],
    ]
}

/// a person who answers by the prompt: the first of `picks` whose key is in it takes the first choice that holds its
/// value
fn person(g: &mut Game, picks: Vec<(&'static str, String)>) {
    let mut used = vec![false; picks.len()];
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        for (i, (key, want)) in picks.iter().enumerate() {
            if used[i] || !r.prompt.contains(key) {
                continue;
            }
            if let Some(k) = r.choices.iter().position(|c| c.contains(want.as_str())) {
                used[i] = true;
                return Answer::Pick(k);
            }
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P, h);
}

/// a spell with something added to its cost: the card, the printed generic and symbols, what the choices add, and the
/// answers that make them
struct Added {
    name: &'static str,
    medallion: &'static str,
    base: (u32, &'static str),
    more: (u32, &'static str),
    picks: &'static [(&'static str, &'static str)],
}

const ADDED: [Added; 9] = [
    // multikicker {1} once and X = 2
    Added {
        name: "Comet Storm",
        medallion: "Ruby Medallion",
        base: (0, "RR"),
        more: (3, ""),
        picks: &[("multikicker", "kick once"), ("choose X", "X = 2")],
    },
    // X alone
    Added {
        name: "Comet Storm",
        medallion: "Ruby Medallion",
        base: (0, "RR"),
        more: (2, ""),
        picks: &[("multikicker", "no kicker"), ("choose X", "X = 2")],
    },
    // kicker {W}
    Added {
        name: "Orim's Chant",
        medallion: "Pearl Medallion",
        base: (0, "W"),
        more: (0, "W"),
        picks: &[("kicker", "kick it")],
    },
    // kicker {2}{W}
    Added {
        name: "Galadriel's Dismissal",
        medallion: "Pearl Medallion",
        base: (0, "W"),
        more: (2, "W"),
        picks: &[("kicker?", "kicker {2}{W}")],
    },
    // entwine {1}{R}
    Added {
        name: "Savage Beating",
        medallion: "Ruby Medallion",
        base: (3, "RR"),
        more: (1, "R"),
        picks: &[("entwine", "")],
    },
    // overload {6}{U} of {1}{U}
    Added {
        name: "Cyclonic Rift",
        medallion: "Sapphire Medallion",
        base: (1, "U"),
        more: (5, ""),
        picks: &[("cast", "overload")],
    },
    // overload {4}{R} of {R}
    Added {
        name: "Vandalblast",
        medallion: "Ruby Medallion",
        base: (0, "R"),
        more: (4, ""),
        picks: &[("cast", "overload")],
    },
    // overload {4}{W}{W} of {1}{W}
    Added {
        name: "Winds of Abandon",
        medallion: "Pearl Medallion",
        base: (1, "W"),
        more: (3, "W"),
        picks: &[("how?", "overload")],
    },
    // strive: {2}{R} for the second target
    Added {
        name: "Twinflame",
        medallion: "Ruby Medallion",
        base: (1, "R"),
        more: (2, "R"),
        picks: &[("target creature #1", ""), ("target creature #2", "")],
    },
];

/// every kind of added cost, with real cards, under each pair of cards that change costs: a person pays exactly the
/// rules' total, once
#[test]
fn a_cost_with_an_addition_is_one_total() {
    let mut bad = vec![];
    let mut n = 0;
    for a in &ADDED {
        for board in boards(a.medallion) {
            let mut g = game_of(&[SISAY, KRAUM, "jin_gitaxias_retired"], 1);
            // (Defense Grid taxes what is cast on another player's turn; only the instants can be)
            let grid = board.iter().any(|x| x.0 == "Defense Grid");
            let c = card(&g, a.name);
            if grid && !g.db.get(c).instant {
                continue;
            }
            if grid {
                g.active = Some(Q);
            }
            let c = hand(&mut g, P, &[a.name])[0];
            ready_perm(&mut g, P, "Llanowar Elves");
            ready_perm(&mut g, P, "Birds of Paradise");
            ready_perm(&mut g, Q, "Sol Ring");
            ready_perm(&mut g, Q, "Grave Titan");
            let (mut more, mut less, mut floor) = (0, 0, 0);
            for &(name, who, m, l, f) in &board {
                perm(&mut g, who, name);
                (more, less, floor) = (more + m, less + l, floor.max(f));
            }
            let pips = format!("{}{}", a.base.1, a.more.1);
            let symbols = pips.len() as u32;
            let generic = (a.base.0 + a.more.0 + more).saturating_sub(less).max(floor.saturating_sub(symbols));
            let total = generic + symbols;
            // three more than the total in the pool: what is left shows what was paid
            for x in pips.chars() {
                g.player_mut(P).pool.add(x, 1);
            }
            g.player_mut(P).pool.add('C', generic + 3);
            // (an empty value: the first choice)
            person(&mut g, a.picks.iter().map(|&(k, v)| (k, v.to_string())).collect());
            let said = if a.name == "Twinflame" {
                // (a person strives through the card's own way to cast it)
                sim_core::human::cards::cast_from_hand(&mut g, P, c)
            } else {
                sim_core::human::human::cast(&mut g, P, c, "hand")
            };
            let left = g.player(P).pool.total();
            n += 1;
            if g.player(P).hand.contains(&c) || left != 3 {
                let names: Vec<&str> = board.iter().map(|x| x.0).collect();
                bad.push(format!(
                    "{} under {names:?}: paid {} for {total} ({said:?})",
                    a.name,
                    total as i64 + 3 - i64::from(left)
                ));
            }
        }
    }
    assert!(n > 70, "{n}");
    assert!(bad.is_empty(), "{} of {n}:\n{}", bad.len(), bad.join("\n"));
}

// ------------------------------------------------------------------ the locks
/// split second and Rule of Law stop a free cast as they stop any other
#[test]
fn a_free_cast_asks_split_second_and_rule_of_law() {
    for lock in ["", "Krosan Grip", "Rule of Law"] {
        let mut g = game_of(&[KRAUM, SISAY], 1);
        let c = card(&g, "Brainstorm");
        g.player_mut(P).library.retain(|&x| x != c);
        g.player_mut(P).exile.push(c);
        match lock {
            "Krosan Grip" => {
                let grip = card(&g, "Krosan Grip");
                g.locks_used = true;
                let it = sim_core::engine::stack::spell_item(&mut g, Q, grip, Ctx::default(), 5.0);
                g.stack.push(it);
            }
            "Rule of Law" => {
                perm(&mut g, Q, "Rule of Law");
                let other = card(&g, "Ponder");
                let st = g.turn_stamp();
                g.player_mut(P).turn_casts = Some((st, vec![other]));
            }
            _ => {}
        }
        let paid = cast::pay_free(&mut g, P, c, "exile").unwrap().ok();
        assert_eq!(paid, lock.is_empty(), "{lock}");
    }
}

/// a spell cast while something resolves, or in response on the caster's own turn, is never at sorcery timing: Teferi,
/// Time Raveler stops it, and only he does
#[test]
fn teferi_stops_a_cast_during_a_resolution_and_a_response() {
    for teferi in [false, true] {
        let mut g = game_of(&[KRAUM, SISAY], 1);
        let c = card(&g, "Brainstorm");
        if teferi {
            perm(&mut g, Q, "Teferi, Time Raveler");
        }
        assert_eq!(cast::pay_free_resolving(&mut g, P, c, "exile").unwrap().ok(), !teferi);
        assert!(cast::castable(&g, P, c, "hand"), "an empty stack in P's own main phase");
        let it = sim_core::engine::stack::spell_item(&mut g, Q, c, Ctx::default(), 5.0);
        g.stack.push(it);
        assert_eq!(cast::castable(&g, P, c, "hand"), !teferi, "a spell on the stack");
    }
}

/// Fierce Guardianship with a commander out is free: a tax is all its caster pays
#[test]
fn fierce_guardianship_is_free_with_a_commander_out() {
    for (tax, cost) in [("", 0), ("Thorn of Amethyst", 1), ("Trinisphere", 3)] {
        for n in 0..4 {
            let mut g = game_of(&[KRAUM, SISAY, KRENKO], 1);
            if !tax.is_empty() {
                perm(&mut g, R, tax);
            }
            let commander = g.player(Q).cmds_in_zone().next().unwrap();
            let name = g.db.get(commander).name.to_string();
            let m = perm(&mut g, Q, &name);
            g.perm_mut(m).is_cmd = true;
            let tutor = card(&g, "Demonic Tutor");
            let it = sim_core::engine::stack::spell_item(&mut g, P, tutor, Ctx::default(), 9.0);
            let id = it.id;
            g.stack.push(it);
            let fg = hand(&mut g, Q, &["Fierce Guardianship"])[0];
            let wastes = lands(&mut g, Q, "Wastes", n, false);
            let went = sim_core::engine::stack::cast_counter_spell(&mut g, Q, fg, id).unwrap();
            let paid = wastes.iter().filter(|&&m| g.perm(m).tapped).count();
            assert_eq!((went, paid), (n >= cost, if n >= cost { cost } else { 0 }), "{tax}, {n} Wastes");
        }
    }
}

// ------------------------------------------------------------------ the record of the mana spent
/// Satoru draws for a creature cast with no mana spent: a free spell's window holds a paid one, whose window holds a
/// flash creature cast free by a cascade trigger. Each keeps its own record
#[test]
fn casts_nested_three_deep_keep_their_own_record_of_mana_spent() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    ready_perm(&mut g, P, "Satoru, the Infiltrator");
    let [outer, middle, inner] = ["Llanowar Elves", "Birds of Paradise", "Snapcaster Mage"].map(|n| card(&g, n));
    for c in [outer, middle, inner] {
        g.player_mut(P).library.retain(|&x| x != c);
    }
    let drawn = |g: &Game| g.player(P).hand.len();

    cast::clear_mana_record(&mut g);
    let first = sim_core::engine::stack::cast_begin(
        &mut g,
        P,
        outer,
        sim_core::sym::intern("hand"),
        Ctx::default(),
        1.0,
        vec![],
    )
    .unwrap();
    let record = cast::take_mana_record(&mut g, P);
    assert_eq!(record, (0, false));

    g.mana_spent = 2;
    g.mana_colored = true;
    let second = sim_core::engine::stack::cast_begin(
        &mut g,
        P,
        middle,
        sim_core::sym::intern("hand"),
        Ctx::default(),
        1.0,
        vec![],
    )
    .unwrap();
    assert!(sim_core::engine::stack::cast_finish(&mut g, P, second).unwrap().is_some());

    // inside it: a cascade (a trigger) casts a flash creature free
    g.player_mut(P).library.push(inner);
    let before = drawn(&g);
    assert!(legends::cascade(&mut g, P, 6, "Cascade").unwrap());
    assert_eq!(drawn(&g), before + 1, "the cascaded creature had no mana spent on it");

    let paid = cast::take_mana_record(&mut g, P);
    assert_eq!(paid, (0, false), "the middle spell's record was taken as it was cast");
    let before = drawn(&g);
    assert!(sim_core::engine::stack::cast_finish(&mut g, P, first).unwrap().is_some());
    zones::enter(&mut g, P, outer, zones::Enter { was_cast: true, ..Default::default() }).unwrap();
    assert_eq!(drawn(&g), before + 1, "no mana was spent on the outer creature");
}

/// a copy of a permanent spell enters as a token: the record of the spell being paid for is not its own, and stays
#[test]
fn a_copy_of_a_permanent_spell_leaves_the_record_alone() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    let c: CardId = card(&g, "Grave Titan");
    let creatures = g.player(P).perms.len();
    g.mana_spent = 6;
    g.mana_colored = true;
    cast::copy_spell(&mut g, P, c, None, false).unwrap();
    assert!(g.player(P).perms.len() > creatures, "the token entered");
    assert_eq!(cast::take_mana_record(&mut g, P), (6, true));
}

// ------------------------------------------------------------------ the parts of a total after it is made
/// convoke pays for the total after every increase and minimum (601.2f, 702.51a): what is left for mana is that total
/// less the creatures, and neither the tax nor Trinisphere is put on it again
#[test]
fn convoke_leaves_the_total_less_the_creatures() {
    for (spell, creature, total) in
        [("Triplicate Spirits", "Llanowar Elves", 6), ("Clever Concealment", "Esper Sentinel", 4)]
    {
        for (tax, more) in [("", 0), ("Thorn of Amethyst", 1), ("Trinisphere", 0)] {
            let mut g = game_of(&[KRAUM, SISAY, KRENKO], 1);
            if !tax.is_empty() {
                perm(&mut g, R, tax);
            }
            let c = hand(&mut g, P, &[spell])[0];
            let creatures: Vec<PermId> = (0..3).map(|_| ready_perm(&mut g, P, creature)).collect();
            g.player_mut(P).pool.add('W', 2);
            g.player_mut(P).pool.add('C', 10);
            let picks = [("phase out which", ""), ("convoke", creature), ("convoke", creature), ("convoke", creature)];
            person(&mut g, picks.iter().map(|&(k, v)| (k, v.to_string())).collect());
            let said = sim_core::human::cards::cast_from_hand(&mut g, P, c);
            assert!(!g.player(P).hand.contains(&c), "{spell}, {tax}: {said:?}");
            assert_eq!(12 - g.player(P).pool.total(), total + more - 3, "{spell}, {tax}: {said:?}");
            // (Clever Concealment may phase the creatures out after they have paid)
            assert!(creatures.iter().all(|&m| g.perm(m).tapped), "{spell}, {tax}");
        }
    }
}

/// a symbol K'rrik lets life pay still counts towards a minimum total, also when something is added to the cost
/// afterwards; a printed Phyrexian symbol paid with life is no mana of the total (601.2b: Trinisphere asks for {3})
#[test]
fn a_symbol_paid_with_life_still_counts_towards_the_minimum() {
    for (name, needs) in [("Mental Misstep", ""), ("Dark Ritual", "K'rrik, Son of Yawgmoth")] {
        for trinisphere in [false, true] {
            let mut g = game_of(&[KRAUM, SISAY, KRENKO], 1);
            if !needs.is_empty() {
                perm(&mut g, P, needs);
            }
            if trinisphere {
                perm(&mut g, R, "Trinisphere");
            }
            let c = hand(&mut g, P, &[name])[0];
            let by_life = mana::cost_of(&g, P, c).with_pips(String::new());
            let floor = match (trinisphere, needs.is_empty()) {
                (false, _) => 0,
                (true, true) => 3,  // Mental Misstep
                (true, false) => 2, // Dark Ritual's {B}, K'rrik's
            };
            assert_eq!((by_life.generic(), by_life.pips()), (floor, ""), "{name}, Trinisphere {trinisphere}");
            assert_eq!(by_life.plus(1, "").generic(), floor.max(1), "{name}: one added");
            assert_eq!(by_life.plus(4, "").generic(), 4, "{name}: four added");
        }
    }
}

/// a reduction that was not used up covers what is added later (601.2f): Emet-Selch off a spell cast from a graveyard,
/// and the same reduction put on a cost made for a card in no zone (Tergrid's Lantern)
#[test]
fn an_unused_reduction_covers_a_later_addition() {
    for emet in [false, true] {
        let mut g = game_of(&[KRAUM, SISAY], 1);
        if emet {
            perm(&mut g, P, "Emet-Selch of the Third Seat");
        }
        let c = card(&g, "Orim's Chant");
        g.player_mut(P).gy.push(c);
        let cost = mana::cost_of(&g, P, c);
        for added in 0..5 {
            let want = if emet { u32::saturating_sub(added, 2) } else { added };
            assert_eq!(cost.plus(added, "").generic(), want, "Emet-Selch {emet}, {added} added");
        }
        assert_eq!(cost.pips(), "W", "no reduction takes a coloured symbol");
    }
    let mut g = game_of(&[KRAUM, SISAY], 1);
    for n in ["Etherium Sculptor", "Foundry Inspector"] {
        perm(&mut g, P, n);
    }
    let lantern = card(&g, "Tergrid's Lantern");
    let cost = mana::named_cost(&g, P, lantern, 3, "B").reduced(2, 0);
    assert_eq!((cost.generic(), cost.plus(1, "").generic(), cost.plus(3, "").generic()), (0, 0, 2));
}

// ------------------------------------------------------------------ what another cost takes
/// Sephara's four flyers are not what pays her {W}: with no other source a mana flyer pays and four others are tapped,
/// and with only three others she is not offered
#[test]
fn the_flyers_tapped_for_sephara_do_not_pay_her_white() {
    for others in [3, 4] {
        let mut g = game_of(&[KRAUM, SISAY], 1);
        let birds = ready_perm(&mut g, P, "Birds of Paradise");
        let flyers: Vec<PermId> = ["Lyra Dawnbringer", "Reya Dawnbringer", "Dazzling Angel", "Sunblast Angel"]
            .iter()
            .take(others)
            .map(|n| ready_perm(&mut g, P, n))
            .collect();
        let c = hand(&mut g, P, &["Sephara, Sky's Blade"])[0];
        let f = g.registry.get(c).unwrap().hand_options.unwrap();
        let o = f(&mut g, c, P, Some(false)).unwrap();
        assert_eq!(o.len(), others - 3, "{others} other flyers");
        if let Some(act) = o.first().and_then(|o| o.act.as_ref()) {
            assert!(sim_core::ai::act::perform(&mut g, P, act).unwrap());
            assert!(!g.player(P).hand.contains(&c));
            assert!(flyers.iter().chain(&[birds]).all(|&m| g.perm(m).tapped));
        }
    }
}

// ------------------------------------------------------------------ mana of any type
/// "mana of any type can be spent to cast it" pays a {C} too: Gonti, Lord of Luxury's card and Bloodsoaked Insight's,
/// taken through the cards' own code. Thought-Knot Seer is {3}{C}
#[test]
fn mana_of_any_type_pays_colorless() {
    for way in ["Gonti, Lord of Luxury", "Bloodsoaked Insight // Sanguine Morass"] {
        let mut g = game_of(&[KRAUM, SISAY], 1);
        let seer = card(&g, "Thought-Knot Seer");
        g.player_mut(Q).library = vec![seer];
        if way.starts_with("Gonti") {
            let gonti = card(&g, way);
            zones::enter(&mut g, P, gonti, zones::Enter::default()).unwrap();
        } else {
            let insight = hand(&mut g, P, &[way])[0];
            lands(&mut g, P, "Swamp", 7, false);
            // (cheaper by what opponents lost this turn; the computer casts it only once it is cheap)
            sim_core::engine::life::lose_life(&mut g, Q, 5, Some(P), sim_core::sym::intern("drain"), None).unwrap();
            let f = g.registry.get(insight).unwrap().hand_options.unwrap();
            let o = f(&mut g, insight, P, Some(false)).unwrap();
            assert!(sim_core::ai::act::perform(&mut g, P, o[0].act.as_ref().unwrap()).unwrap());
        }
        assert!(g.player(P).hand.contains(&seer), "{way}: taken");
        let cost = mana::cost_of(&g, P, seer);
        assert_eq!((cost.generic(), cost.pips()), (4, ""), "{way}");
    }
}

// ------------------------------------------------------------------ what an ability's cost takes
fn scion(g: &mut Game, p: PlayerId) -> PermId {
    let spec = zones::Tokens { sick: false, types: vec!["eldrazi", "scion"], ..zones::Tokens::new(1, 1) };
    zones::make_tokens(g, p, spec).unwrap()[0]
}

/// Vampiric Rites is "{1}{B}, Sacrifice a creature". A Scion sacrificed for its mana is not also the creature
#[test]
fn a_creature_sacrificed_for_mana_is_not_the_creature_sacrificed_for_the_cost() {
    let mut g = game_of(&[SISAY, KRAUM, KRENKO], 1);
    let rites = ready_perm(&mut g, P, "Vampiric Rites");
    let swamp = lands(&mut g, P, "Swamp", 1, false)[0];
    let s = scion(&mut g, P);
    let life = g.player(P).life;
    assert!(!sim_core::dsl::activate(&mut g, P, rites, 0).unwrap(), "the only creature is the only {{1}}");
    assert!(g.perm(s).on_bf && !g.perm(swamp).tapped, "nothing is spent");
    assert_eq!(g.player(P).life, life);
    // with another creature the Scion pays and the other is sacrificed
    let other = token(&mut g, P, 1);
    assert!(sim_core::dsl::activate(&mut g, P, rites, 0).unwrap());
    assert!(!g.perm(s).on_bf && !g.perm(other).on_bf, "both are gone");
    assert_eq!(g.player(P).life, life + 1);
}

/// Survival of the Fittest's cost is {G} and a discarded creature card: an Elvish Spirit Guide exiled for the {G} is
/// not discarded
#[test]
fn a_card_exiled_for_mana_is_not_the_card_discarded_for_the_cost() {
    let mut g = game_of(&[SISAY, KRAUM, KRENKO], 1);
    let guide = hand(&mut g, P, &["Elvish Spirit Guide"])[0];
    assert!(!reserve::pay_keeping_cards(&mut g, P, 0, "G", &[guide]).unwrap());
    assert!(!reserve::pay_leaving_a_card(&mut g, P, 0, "G").unwrap());
    assert!(g.player(P).hand.contains(&guide), "nothing is spent");
    let forest = lands(&mut g, P, "Forest", 1, false)[0];
    assert!(reserve::pay_keeping_cards(&mut g, P, 0, "G", &[guide]).unwrap());
    assert!(g.perm(forest).tapped && g.player(P).hand.contains(&guide));
}

/// a creature tapped for mana may be sacrificed by the same ability: its mana ability is activated first (CR 601.2g-h)
#[test]
fn a_creature_tapped_for_mana_may_then_be_sacrificed() {
    let mut g = game_of(&[SISAY, KRAUM, KRENKO], 1);
    let elf = ready_perm(&mut g, P, "Llanowar Elves");
    assert!(reserve::pay_sparing(&mut g, P, 0, "G", &[elf]).unwrap());
    assert!(g.perm(elf).on_bf && g.perm(elf).tapped);
}

/// Deadly Dispute ({1}{B}, sacrifice an artifact or creature) with a cheap Scion that the mana needs: the Treasure is
/// sacrificed instead, and the spell is cast
#[test]
fn deadly_dispute_takes_a_treasure_when_the_mana_needs_the_scion() {
    let mut g = game_of(&[SISAY, KRAUM, KRENKO], 1);
    let c = hand(&mut g, P, &["Deadly Dispute"])[0];
    lands(&mut g, P, "Swamp", 1, false);
    let s = scion(&mut g, P);
    g.player_mut(P).treasures = 1;
    g.player_mut(P).tapped_treasures = 1;
    let sit = sim_core::ai::brain::Situation::new(&g, P);
    let o = sim_core::ai::pool::spell_options(&g, P, &sit, Some(false));
    let o = o.iter().find(|o| o.label == "Deadly Dispute").expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    assert!(!g.player(P).hand.contains(&c) && !g.perm(s).on_bf, "cast, the Scion having paid");
}

/// "{1}{G}, {T}: create a Food": a Gilded Goose that could make the mana by being tapped pays none of it
#[test]
fn a_source_tapped_by_the_cost_pays_none_of_the_mana() {
    let mut g = game_of(&[SISAY, KRAUM, KRENKO], 1);
    let elf = ready_perm(&mut g, P, "Llanowar Elves");
    assert!(!reserve::pay_tapping(&mut g, P, &[elf], 0, "G").unwrap(), "its own mana is not there to pay with");
    assert!(!g.perm(elf).tapped, "nothing is spent");
    let forest = lands(&mut g, P, "Forest", 1, false)[0];
    assert!(reserve::pay_tapping(&mut g, P, &[elf], 0, "G").unwrap());
    assert!(g.perm(forest).tapped && !g.perm(elf).tapped);
}

/// a creature that Enduring Vitality lets tap for mana is not offered its own {T} ability when no other source pays
#[test]
fn an_ability_is_not_offered_when_only_its_own_source_pays() {
    let mut g = game_of(&[SISAY, KRAUM, KRENKO], 1);
    g.active = Some(P);
    let vitality = ready_perm(&mut g, P, "Enduring Vitality");
    g.perm_mut(vitality).tapped = true;
    ready_perm(&mut g, P, "Formidable Speaker");
    for _ in 0..2 {
        let c = ready_perm(&mut g, P, "Llanowar Elves"); // the Cradle is worth untapping
        g.perm_mut(c).tapped = true;
    }
    lands(&mut g, P, "Gaea's Cradle", 1, true);
    hand(&mut g, P, &["Birds of Paradise"]); // something waits for the mana
    let offered = |g: &mut Game| {
        let all = brain::main_options(g, P, false).unwrap();
        all.iter().any(|o| o.label.contains("(Formidable Speaker)"))
    };
    assert!(!offered(&mut g), "the Speaker is the only untapped source");
    lands(&mut g, P, "Forest", 1, false);
    assert!(offered(&mut g), "the Forest pays, and the Speaker taps");
}

/// with a Scion and a Treasure as the only mana neither can be the sacrifice: a third creature is, and without one the
/// card isn't offered
#[test]
fn deadly_dispute_is_offered_only_with_a_sacrifice_the_mana_leaves() {
    let mut g = game_of(&[SISAY, KRAUM, KRENKO], 1);
    let c = hand(&mut g, P, &["Deadly Dispute"])[0];
    let s = scion(&mut g, P);
    g.player_mut(P).treasures = 1;
    let offer = |g: &Game| {
        let sit = sim_core::ai::brain::Situation::new(g, P);
        sim_core::ai::pool::spell_options(g, P, &sit, Some(false)).into_iter().find(|o| o.label == "Deadly Dispute")
    };
    assert!(offer(&g).is_none(), "the mana takes both");
    let elf = ready_perm(&mut g, P, "Llanowar Elves");
    g.perm_mut(elf).tapped = true;
    let o = offer(&g).expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    assert!(!g.player(P).hand.contains(&c) && !g.perm(elf).on_bf && !g.perm(s).on_bf);
    assert_eq!(g.player(P).treasures, 1, "the old one paid; Dispute made one");
}

/// an opponent's optional tax is not paid out of the mana a line under way still needs
#[test]
fn a_tax_is_declined_when_paying_it_would_starve_a_line() {
    let mut g = game_of(&[SISAY, KRAUM, KRENKO], 1);
    g.active = Some(P);
    let islands = lands(&mut g, P, "Island", 2, false);
    let line = vec![Later::ability(2, "")];
    let unpaid = reserve::keeping(&mut g, P, line, |g| sim_core::cardcode::rhystic_unpaid(g, P).unwrap());
    assert!(unpaid && islands.iter().all(|&l| !g.perm(l).tapped), "both Islands are the line's");
    assert!(!sim_core::cardcode::rhystic_unpaid(&mut g, P).unwrap(), "with nothing held the {{1}} is paid");
}
