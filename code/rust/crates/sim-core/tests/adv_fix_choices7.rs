//! Independent review of the fifth repair round of the card choices (9ea8f45f6..55126970e). Oracle source:
//! code/data/scryfall_cache.json. An open defect is ignored only after its assertion was seen to fail.

use sim_core::ai::brain::{Situation, hook_options};
use sim_core::ai::{act, planner};
use sim_core::control::{Answer, Request};
use sim_core::engine::cast::{self, CastOutcome};
use sim_core::engine::{altcost, mana, stack, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{combos, legends, t6_counters};
use sim_core::state::{Ctx, Game, StackKind, Step};
use sim_core::testkit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[path = "fix_shared5_table.rs"]
#[allow(dead_code)]
mod table;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const SISAY: &str = "sisay-legends-toolbox";
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";
const KRENKO: &str = "krenko-mono-red-goblins";
const THRAS: &str = "rograkh-thrasios-creature-combo";
const URZA: &str = "urza-mono-blue-artifacts";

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

/// c in no library, hand, graveyard or exile
fn nowhere(g: &mut Game, c: CardId) {
    for p in &mut g.players {
        p.library.retain(|&x| x != c);
        p.hand.retain(|&x| x != c);
        p.gy.retain(|&x| x != c);
        p.exile.retain(|&x| x != c);
    }
}

/// every zone card c is in
fn zones_of(g: &Game, c: CardId) -> Vec<String> {
    let mut v = vec![];
    for pl in &g.players {
        let mut add = |n: usize, z: &str| (0..n).for_each(|_| v.push(format!("{}{z}", pl.id.0)));
        add(pl.hand.iter().filter(|&&x| x == c).count(), "hand");
        add(pl.gy.iter().filter(|&&x| x == c).count(), "gy");
        add(pl.exile.iter().filter(|&&x| x == c).count(), "exile");
        add(pl.library.iter().filter(|&&x| x == c).count(), "library");
        add(pl.perms.iter().chain(&pl.lands).filter(|&&m| g.perm(m).cd == Some(c)).count(), "field");
    }
    v
}

fn tapped(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&m| g.perm(m).tapped).count()
}

fn stat(g: &Game, name: &str) -> bool {
    g.player(P).stats.iter().any(|(k, _)| format!("{k}").contains(name))
}

/// a small generator of its own, so that a board does not depend on the game's
struct Dice(u64);
impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

// ------------------------------------------------------------------ 1. a sum checked at once and paid in parts
const SOURCES: [&str; 23] = [
    "Dimir Signet",
    "Azorius Signet",
    "Orzhov Signet",
    "Simic Signet",
    "Rakdos Signet",
    "Talisman of Dominance",
    "Talisman of Progress",
    "Exotic Orchard",
    "City of Brass",
    "Mana Confluence",
    "Sol Ring",
    "Ancient Tomb",
    "Island",
    "Swamp",
    "Plains",
    "Forest",
    "Mountain",
    "Command Tower",
    "Fellwar Stone",
    "Arcane Signet",
    "Underground Sea",
    "Tundra",
    "Prismatic Lens",
];

/// P gets one mana source after another, in the order the dice say, until `enough`
fn sources_until(g: &mut Game, dice: &mut Dice, enough: &dyn Fn(&mut Game) -> bool) -> Option<Vec<&'static str>> {
    let mut added = vec![];
    for _ in 0..40 {
        if enough(g) {
            return Some(added);
        }
        let n = SOURCES[dice.below(SOURCES.len())];
        if added.contains(&n) {
            continue;
        }
        added.push(n);
        let c = card(g, n);
        if g.db.get(c).land {
            g.add_land(P, c, false);
        } else {
            ready_perm(g, P, n);
        }
    }
    None
}

fn line_index(line: &str) -> usize {
    combos::combo_index(line).unwrap()
}

/// row `r`'s board with nobody holding a card against it, its own lands tapped (not a piece of the line) and other
/// sources added one by one until the engine offers the line: it has what it needs and hardly more
fn exact_board(r: &table::Row, seed: u64) -> Option<(Game, Vec<&'static str>)> {
    let i = line_index(r.line);
    let cmb = combos::all()[i];
    let mut g = table::build(r);
    for q in 1..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    for m in g.player(P).lands.to_vec() {
        if !cmb.groups.iter().any(|x| x.contains(&g.perm(m).name)) {
            g.perm_mut(m).tapped = true;
        }
    }
    let added = sources_until(&mut g, &mut Dice(seed * 7919 + 13), &|g| combos::ready_to_go(g, P, i))?;
    Some((g, added))
}

/// the lines of `lines` that the engine offers on such a board, goes for and then cannot finish, nobody answering
fn unfinished(lines: &[&str], seeds: u64) -> (usize, Vec<String>) {
    let (mut boards, mut bad) = (0, vec![]);
    for r in table::rows().iter().filter(|r| lines.iter().any(|l| r.line.starts_with(l))) {
        let i = line_index(r.line);
        let mut off = 0;
        let mut first = String::new();
        for seed in 0..seeds {
            let Some((mut g, added)) = exact_board(r, seed) else { continue };
            boards += 1;
            combos::attempt(&mut g, P, i as i64).unwrap();
            if stat(&g, "combo_stopped") {
                off += 1;
                if first.is_empty() {
                    first = format!("{added:?}");
                }
            }
        }
        if off > 0 {
            bad.push(format!("{off} of {seeds}: {} ({}), first with {first}", r.line, r.deck));
        }
    }
    (boards, bad)
}

/// every line whose own payments can starve one another. The mana was there for all of it: see
/// `the_oracle_line_could_have_been_paid`
const STARVED: [&str; 8] = [
    "Thassa's Oracle + Demonic",
    "(Magnetic Theft attaches)",
    "Dualcaster",
    "Goblin Welder + Goblin Engineer",
    "Godo already out, Hammer out: Jaxis",
    "Scion as Prismari",
    "then Cursed Mirror / Sculpting Steel",
    "then a copy spell on Godo",
];

#[test]
#[ignore = "advc: a line's casts are checked as one sum and paid one by one, open"]
fn a_line_the_mana_pays_for_is_paid_to_its_end() {
    let (boards, bad) = unfinished(&STARVED, 120);
    assert!(boards > 500, "{boards}");
    assert!(bad.is_empty(), "lines that ran out of their own mana:\n{}", bad.join("\n"));
}

/// the lines that do not starve themselves, on the same kind of board
#[test]
fn the_other_lines_finish_on_exact_mana() {
    // (Ad Nauseam's line is a gamble on what it draws; the Thrasios finishes are the next test's)
    let not = ["Ad Nauseam", "Badgermole Cub", "Eternal Witness", "Oboro", "then Jaxis copies"];
    let rows = table::rows();
    let rest: Vec<&str> =
        rows.iter().map(|r| r.line).filter(|l| !STARVED.contains(l) && !not.iter().any(|n| l.starts_with(n))).collect();
    let (boards, bad) = unfinished(&rest, 25);
    assert!(boards > 400, "{boards}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// on every board where the Oracle line starves itself, some choice of sources for the Oracle leaves the {B}
#[test]
fn the_oracle_line_could_have_been_paid() {
    let row = table::rows().into_iter().find(|r| r.line.starts_with(STARVED[0])).unwrap();
    let i = line_index(row.line);
    let mut starved = 0;
    for seed in 0..400 {
        let Some((g, added)) = exact_board(&row, seed) else { continue };
        let mut went = g.clone();
        combos::attempt(&mut went, P, i as i64).unwrap();
        if !stat(&went, "combo_stopped") {
            continue;
        }
        starved += 1;
        let (first, second) = (card(&g, "Thassa's Oracle"), card(&g, "Demonic Consultation"));
        let open: Vec<PermId> =
            g.player(P).lands.iter().chain(&g.player(P).perms).copied().filter(|&m| !g.perm(m).tapped).collect();
        let works = (0..1u32 << open.len()).any(|mask| {
            let mut h = g.clone();
            let kept: Vec<PermId> = (0..open.len()).filter(|k| mask >> k & 1 == 1).map(|k| open[k]).collect();
            kept.iter().for_each(|&m| h.perm_mut(m).tapped = true);
            let cost = mana::cost_of(&h, P, first);
            if !mana::pay_spell(&mut h, P, first, &cost, false).unwrap().ok() {
                return false;
            }
            kept.iter().for_each(|&m| h.perm_mut(m).tapped = false);
            mana::can_pay_spell(&h, P, second, &mana::cost_of(&h, P, second), false)
        });
        assert!(works, "seed {seed}, {added:?}: not payable at all");
    }
    assert!(starved > 5, "{starved}");
}

/// Silence and Orim's Chant are cast first only "when the mana for both is there": the line is still payable then
#[test]
#[ignore = "advc: the protection spell is paid with the line's mana, open"]
fn the_line_is_still_payable_after_its_protection() {
    let i = line_index("Demonic Consultation");
    let mut bad = vec![];
    for (prot, seats) in [("Silence", vec![2, 3]), ("Orim's Chant", vec![2])] {
        for seed in 0..300 {
            let mut g = game_of(&[KRAUM, KRENKO, "rograkh-silas-turbo-breach", SISAY], seed + 1);
            hand(&mut g, P, &["Thassa's Oracle", "Demonic Consultation", prot]);
            for &q in &seats {
                hand(&mut g, PlayerId(q), &["Counterspell", "Swan Song", "Force of Will", "Mana Drain"]);
                lands(&mut g, PlayerId(q), "Island", 5, false);
            }
            let c = card(&g, prot);
            let both = |g: &mut Game| {
                let (ok, _, casts) = (combos::all()[i].ready)(g, P);
                let (gn, pips) = combos::mana_need(g, P, combos::all()[i], &casts);
                let cost = mana::cost_of(g, P, c);
                ok && mana::can_pay(g, P, gn + cost.generic(), &format!("{pips}{}", cost.pips()), false)
            };
            let Some(added) = sources_until(&mut g, &mut Dice(seed * 104729 + 7), &both) else { continue };
            let went = combos::attempt(&mut g, P, i as i64).unwrap();
            if stat(&g, "t6_protect") && !went {
                bad.push(format!("{prot}, seed {seed}: {added:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} boards: the win was protected and could not be cast:\n{}", bad.len(), bad.join("\n"));
}

/// the unbounded mana casts Faerie Mastermind too when Finale of Devastation is gone: it casts Thrasios and Finale
#[test]
#[ignore = "advc: the finishing Mastermind is paid from the lands and not from the loop, open"]
fn a_thrasios_loop_finishes_through_faerie_mastermind() {
    let mut bad = vec![];
    for r in table::rows().iter().filter(|r| r.deck == THRAS && !r.line.contains("Hullbreaker")) {
        let i = line_index(r.line);
        for seed in 0..60 {
            let mut g = table::build(r);
            for q in 1..4 {
                g.player_mut(PlayerId(q)).hand.clear();
            }
            let finale = card(&g, "Finale of Devastation");
            nowhere(&mut g, finale);
            g.player_mut(P).exile.push(finale);
            for m in g.player(P).lands.to_vec() {
                if !combos::all()[i].groups.iter().any(|x| x.contains(&g.perm(m).name)) {
                    g.perm_mut(m).tapped = true;
                }
            }
            let Some(added) = sources_until(&mut g, &mut Dice(seed * 31 + 5), &|g| combos::ready_to_go(g, P, i)) else {
                continue;
            };
            combos::attempt(&mut g, P, i as i64).unwrap();
            if stat(&g, "combo_stopped") {
                bad.push(format!("{} with {added:?}", r.line));
            }
        }
    }
    assert!(bad.is_empty(), "{} loops ended without their finish, first: {}", bad.len(), bad[0]);
}

/// the planner makes its plays in a copy of the game: what it plans up to the line can be paid
#[test]
fn a_tutor_plan_on_exact_mana_reaches_its_line() {
    let mut reached = 0;
    for seed in 0..150 {
        let mut g = game_of(&[KRAUM, KRENKO, "edgar-markov-mardu-vampires", "marwyn-mono-green-elves"], seed + 1);
        hand(&mut g, P, &["Demonic Tutor", "Demonic Consultation"]);
        let oracle = card(&g, "Thassa's Oracle");
        nowhere(&mut g, oracle);
        g.player_mut(P).library.push(oracle);
        let plans = |g: &mut Game| planner::plan_this_turn(g, P).unwrap().is_some();
        if sources_until(&mut g, &mut Dice(seed * 104729 + 7), &plans).is_none() {
            continue;
        }
        let plan = planner::plan_this_turn(&mut g, P).unwrap().unwrap();
        planner::perform(&mut g, P, plan[0]).unwrap();
        assert!(plans(&mut g), "seed {seed}: {} was paid and nothing goes on", planner::describe(&g, &plan));
        reached += 1;
    }
    assert!(reached > 100, "{reached}");
}

// ------------------------------------------------------------------ 2. one total cost (CR 601.2f)
const CHANGERS: [(&str, PlayerId); 5] = [
    ("Trinisphere", R),
    ("Thorn of Amethyst", R),
    ("Defense Grid", R),
    ("Sapphire Medallion", Q),
    ("Grand Arbiter Augustin IV", R),
];

/// Phantom Interference {U}, spree +{1} counter, +{3} Spirit. Both modes cost {4}{U}; Trinisphere adds nothing to
/// that, a Sapphire Medallion takes {1} off once
#[test]
#[ignore = "advc: the second spree mode is charged too little beside a Medallion or a Trinisphere, open"]
fn both_modes_of_phantom_interference_cost_their_sum() {
    let mut bad = vec![];
    for (k, (name, who)) in CHANGERS.into_iter().enumerate() {
        let both = [5, 6, 8, 4, 6][k];
        for n in 1..10 {
            let mut g = game_of(&[SISAY, KRAUM, KRENKO], 1);
            perm(&mut g, who, name);
            let titan = card(&g, "Grave Titan");
            let it = stack::spell_item(&mut g, P, titan, Ctx::default(), 5.0);
            let id = it.id;
            g.stack.push(it);
            let c = hand(&mut g, Q, &["Phantom Interference"])[0];
            lands(&mut g, Q, "Island", n, false);
            let before = g.player(Q).perms.len();
            stack::cast_counter_spell(&mut g, Q, c, id).unwrap();
            let spirit = g.player(Q).perms.len() > before;
            if spirit != (n >= both) || spirit && tapped(&g, Q) != both {
                bad.push(format!("{name}, {n} Islands: Spirit {spirit}, {} mana for {both}", tapped(&g, Q)));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// the cost with what was chosen as the spell was cast is one total, whether it is priced at once (`plus`) or what is
/// left is asked for later (`still_due`). Return the Favor {R}{R}, spree +{1}; Orim's Chant {W}, kicker {W}
#[test]
#[ignore = "advc: named_cost forgets what a minimum covers, still_due charges a covered colour, open"]
fn an_added_cost_is_part_of_the_one_total() {
    let mut bad = vec![];
    for (name, favor, chant) in
        [("Llanowar Elves", 3, 2), ("Trinisphere", 3, 3), ("Ruby Medallion", 2, 2), ("Thorn of Amethyst", 4, 3)]
    {
        let mut g = game_of(&[SISAY, KRAUM], 1);
        perm(&mut g, if name == "Ruby Medallion" { P } else { Q }, name);
        let c = card(&g, "Return the Favor");
        let one = mana::named_cost(&g, P, c, 0, "RR").plus(1, "").total();
        let c = card(&g, "Orim's Chant");
        let cost = mana::cost_of(&g, P, c);
        let kicked = cost.total() + cost.still_due(0, "W").total();
        assert_eq!(cost.plus(0, "W").total(), chant, "{name}: priced at once");
        if one != favor {
            bad.push(format!("{name}: Return the Favor with one mode costs {one}, not {favor}"));
        }
        if kicked != chant {
            bad.push(format!("{name}: Orim's Chant, then its kicker, costs {kicked}, not {chant}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Baleful Mastery may be cast for {1}{B}: a Jet Medallion makes that {B} (CR 118.9d, 601.2f)
#[test]
#[ignore = "advc: a reduction is not taken off an alternative cost with mana in it, open"]
fn a_medallion_reduces_an_alternative_cost() {
    for (medallion, price) in [(false, 2), (true, 1)] {
        for n in 0..4 {
            let mut g = game_of(&["yawgmoth-mono-black-aristocrats", KRAUM], 1);
            if medallion {
                perm(&mut g, P, "Jet Medallion");
            }
            perm(&mut g, Q, "Tymna the Weaver");
            lands(&mut g, P, "Swamp", n, false);
            let c = hand(&mut g, P, &["Baleful Mastery"])[0];
            assert_eq!(altcost::available(&g, P, c, None), n >= price, "Medallion {medallion}, {n} Swamps");
        }
    }
}

/// "spend mana as though it were mana of any color" pays no {C}: colorless is not a color (CR 105.1, 107.4c)
#[test]
#[ignore = "advc: mana of any colour pays a {C}, open"]
fn mana_of_any_colour_pays_no_colourless_symbol() {
    for (land, pays) in [("Wastes", true), ("Swamp", false)] {
        let mut g = game_of(&["anikthea-enduring-enchantments", KRAUM], 1);
        lands(&mut g, P, land, 4, false);
        let c = hand(&mut g, P, &["Thought-Knot Seer"])[0]; // {3}{C}
        let any = mana::cost_of(&g, P, c).any_colour();
        assert_eq!(mana::can_pay_spell(&g, P, c, &any, false), pays, "four {land}");
    }
}

/// the counterspells with an alternative cost that is no mana: offered exactly when the increases can be paid (CR
/// 118.9d), and those are charged once
#[test]
fn an_alternative_cost_is_taxed_once() {
    let boards: [(&[&str], usize); 7] = [
        (&[], 0),
        (&["Defense Grid"], 3),
        (&["Thalia, Guardian of Thraben"], 1),
        (&["Grand Arbiter Augustin IV"], 1),
        (&["Trinisphere"], 3),
        (&["Defense Grid", "Thalia, Guardian of Thraben"], 4),
        (&["Trinisphere", "Thorn of Amethyst"], 3),
    ];
    let names = [
        "Force of Will",
        "Force of Negation",
        "Pact of Negation",
        "Mindbreak Trap",
        "Disrupting Shoal",
        "Commandeer",
        "Misdirection",
        "Snapback",
        "Daze",
        "Mental Misstep",
    ];
    for name in names {
        for (changers, tax) in boards {
            for n in 0..7 {
                let mut g = game_of(&[SISAY, KRAUM, "jin_gitaxias"], 1);
                for x in changers {
                    perm(&mut g, R, x);
                }
                perm(&mut g, Q, "Tymna the Weaver");
                let three: Vec<CardId> = ["Brainstorm", "Preordain", "Ponder"].iter().map(|x| card(&g, x)).collect();
                let ponder = three[2];
                let st = g.turn_stamp();
                g.player_mut(P).spells_this_turn = 3;
                g.player_mut(P).turn_casts = Some((st, three));
                let it = stack::spell_item(&mut g, P, ponder, Ctx::default(), 9.0);
                let id = it.id;
                g.stack.push(it);
                // (no blue mana: only the alternative cost can pay. The tapped Island is Daze's)
                let c = hand(&mut g, Q, &[name, "Serum Visions", "Opt"])[0];
                let wastes = lands(&mut g, Q, "Wastes", n, false);
                lands(&mut g, Q, "Island", 1, true);
                let went = stack::cast_counter_spell(&mut g, Q, c, id).unwrap();
                let paid = wastes.iter().filter(|&&m| g.perm(m).tapped).count();
                assert_eq!((went, paid), (n >= tax, if n >= tax { tax } else { 0 }), "{name}, {changers:?}, {n} mana");
            }
        }
    }
}

/// one addition to a cost (a kicker, an {X}, a mode) under each pair of cards that change costs: the total is the
/// rules' own (CR 601.2f): increases, then reductions off the generic part, then Trinisphere's minimum
fn sums(additions: &[&[(u32, &str)]]) -> (usize, Vec<String>) {
    let boards: [(&[(&str, PlayerId)], u32, u32, u32); 10] = [
        (&[], 0, 0, 0),
        (&[("Trinisphere", R)], 0, 0, 3),
        (&[("Thorn of Amethyst", R)], 1, 0, 0),
        (&[("Defense Grid", R)], 3, 0, 0),
        (&[("Sapphire Medallion", P)], 0, 1, 0),
        (&[("Trinisphere", R), ("Sapphire Medallion", P)], 0, 1, 3),
        (&[("Thorn of Amethyst", R), ("Sapphire Medallion", P)], 1, 1, 0),
        (&[("Trinisphere", R), ("Thorn of Amethyst", R)], 1, 0, 3),
        (&[("Defense Grid", R), ("Trinisphere", R)], 3, 0, 3),
        (&[("Defense Grid", R), ("Sapphire Medallion", P)], 3, 1, 0),
    ];
    let (mut n, mut bad) = (0, vec![]);
    for (board, more, less, floor) in boards {
        let mut g = game_of(&[SISAY, KRAUM, "jin_gitaxias"], 1);
        g.active = Some(Q); // Defense Grid taxes P then
        for &(name, who) in board {
            perm(&mut g, who, name);
        }
        let c = card(&g, "Brainstorm"); // any blue instant: the base cost is given
        for generic in 0..4 {
            for pips in ["", "U", "UU"] {
                for adds in additions {
                    let mut cost = mana::cost_of_alt(&g, P, c, generic, pips);
                    let (mut all, mut named) = (generic, pips.len() as u32);
                    for &(x, y) in *adds {
                        cost = cost.plus(x, y);
                        (all, named) = (all + x, named + y.len() as u32);
                    }
                    let rule = ((all + more).saturating_sub(less) + named).max(floor);
                    n += 1;
                    if cost.total() != rule {
                        bad.push(format!("{board:?}: {generic}{pips} and {adds:?} is {}, not {rule}", cost.total()));
                    }
                }
            }
        }
    }
    (n, bad)
}

#[test]
fn a_cost_with_one_addition_is_the_rules_total() {
    let (n, bad) = sums(&[&[], &[(0, "U")], &[(1, "")], &[(2, "")], &[(3, "")], &[(1, "U")], &[(0, "UU")]]);
    assert!(n > 800 && bad.is_empty(), "{n}: {}", bad.join("\n"));
}

#[test]
#[ignore = "advc: a coloured addition uses up a reduction it cannot use, open"]
fn a_cost_with_two_additions_is_the_rules_total() {
    let (_, bad) = sums(&[&[(0, "U"), (1, "")], &[(1, "U"), (2, "")], &[(0, "UU"), (0, "U")]]);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// a person's Force of Will: cast for its alternative cost exactly when the pool pays what taxes it, and that once
#[test]
fn a_persons_force_of_will_is_taxed_once() {
    let taxes = [
        ("", 0),
        ("Thalia, Guardian of Thraben", 1),
        ("Grand Arbiter Augustin IV", 1),
        ("Defense Grid", 3),
        ("Trinisphere", 3),
    ];
    for (name, tax) in taxes {
        for n in 0..5 {
            let mut g = game_of(&[SISAY, KRAUM, "jin_gitaxias"], 1);
            if !name.is_empty() {
                perm(&mut g, R, name);
            }
            let c = card(&g, "Demonic Tutor");
            let it = stack::spell_item(&mut g, P, c, Ctx::default(), 9.0);
            g.stack.push(it);
            let force = hand(&mut g, Q, &["Force of Will", "Serum Visions"])[0];
            if n > 0 {
                g.player_mut(Q).pool.add('C', n as _);
            }
            let cast_it = AtomicBool::new(false);
            g.humans.add(
                Q,
                Arc::new(ScriptHuman::from_fn(move |r: &Request| {
                    if r.kind == "priority" {
                        let act = if cast_it.swap(true, Ordering::Relaxed) { "pass" } else { "cast" };
                        return Answer::Action(serde_json::json!({"do": act, "card": 0}));
                    }
                    if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
                })),
            );
            stack::counter_window(&mut g, P, c, 9.0, vec![]).unwrap();
            let went = !g.player(Q).hand.contains(&force);
            let left = g.player(Q).pool.total() as usize;
            assert_eq!((went, left), (n >= tax, if n >= tax { n - tax } else { n }), "{name}, {n} in the pool");
        }
    }
}

// ------------------------------------------------------------------ 3. what an unpaid cost leaves behind
/// Tamiyo, Field Researcher's emblem makes the Embercleave in hand free; it is priced again once it has left the hand
#[test]
#[ignore = "advc: Embercleave is priced and paid after it left the hand, and is lost, open"]
fn an_embercleave_that_is_not_paid_for_stays_in_hand() {
    let mut g = game_of(&[SISAY, KRAUM], 1);
    let c = card(&g, "Embercleave");
    nowhere(&mut g, c);
    g.player_mut(P).hand.push(c);
    g.player_mut(P).emblems.push("tamiyo");
    let atk: Vec<PermId> = ["Llanowar Elves", "Birds of Paradise"].map(|n| ready_perm(&mut g, P, n)).to_vec();
    assert!(mana::can_pay_spell(&g, P, c, &mana::cost_of(&g, P, c), false), "free from the hand");
    let flash = g.registry.get(c).unwrap().hand_attack.unwrap();
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        flash(&mut g, c, P, &atk, Q).unwrap();
        zones_of(&g, c)
    }));
    assert_eq!(ran.expect("the payment's own check failed"), ["0field"]);
}

/// Emry, Lurker of the Loch; Q removes the creature whose mana was to pay for the card. Emry is tapped and the ability
/// was used: that is a change, and no payment here can be called checked
#[test]
#[ignore = "advc: a payment after an answered ability is called checked, open"]
fn an_ability_whose_mana_is_removed_in_response_was_still_used() {
    let mut g = game_of(&[URZA, KRAUM], 1);
    let emry = ready_perm(&mut g, P, "Emry, Lurker of the Loch");
    let elf = ready_perm(&mut g, P, "Llanowar Elves");
    let ring = card(&g, "Sol Ring");
    nowhere(&mut g, ring);
    g.player_mut(P).gy.clear();
    g.player_mut(P).gy.push(ring);
    hand(&mut g, Q, &["Swords to Plowshares"]);
    let cast_it = AtomicBool::new(false);
    g.humans.add(
        Q,
        Arc::new(ScriptHuman::from_fn(move |r: &Request| {
            if r.kind == "priority" {
                let act = if cast_it.swap(true, Ordering::Relaxed) { "pass" } else { "cast" };
                return Answer::Action(serde_json::json!({"do": act, "card": 0}));
            }
            match r.choices.iter().position(|c| c.contains("Llanowar")) {
                Some(i) => Answer::Pick(i),
                None if r.choices.is_empty() => Answer::Yes,
                None => Answer::Pick(0),
            }
        })),
    );
    g.player_mut(Q).pool.add('W', 1);
    let s = Situation::new(&g, P);
    let opts = hook_options(&mut g, P, &s, Some(true)).unwrap();
    let o = opts.iter().find(|o| o.label.starts_with("Emry: cast Sol Ring")).expect("Emry's option");
    let did = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap()
    }))
    .expect("the payment's own check failed");
    assert!(!g.perm(elf).on_bf && g.perm(emry).tapped && g.player(P).gy.contains(&ring));
    assert!(did, "Emry was tapped and its ability resolved, and the play is reported as not made");
}

/// Nature's Rhythm: the harmonize option counts the mana of the creature it then taps
#[test]
#[ignore = "advc: the creature tapped for harmonize was also the mana, open"]
fn harmonize_is_offered_only_when_it_can_be_cast() {
    let mut g = game_of(&[THRAS, KRAUM], 1);
    let v = ready_perm(&mut g, P, "Enduring Vitality"); // 3/3, and creatures tap for mana
    lands(&mut g, P, "Forest", 3, false);
    let c = card(&g, "Nature's Rhythm");
    nowhere(&mut g, c);
    g.player_mut(P).gy.push(c);
    let opts: Vec<Opt> = (g.registry.get(c).unwrap().gy_options.unwrap())(&mut g, c, P, Some(false)).unwrap();
    for o in &opts {
        let Some(Action::Plan { f, arg }) = &o.act else { continue };
        let went = f(&mut g, P, *arg).unwrap();
        assert!(went || !g.perm(v).tapped, "Enduring Vitality was tapped and nothing was cast");
    }
}

/// Louisoix's Sacrifice: the legend sacrificed may not be the only source of the {U}
#[test]
#[ignore = "advc: Louisoix's Sacrifice sacrifices the legend that was to pay for it, open"]
fn louisoixs_sacrifice_keeps_the_legend_that_pays() {
    let mut g = game_of(&[THRAS, KRAUM], 1);
    let legend = ready_perm(&mut g, P, "Tymna the Weaver");
    let v = perm(&mut g, P, "Enduring Vitality");
    g.perm_mut(v).tapped = true;
    let c = hand(&mut g, P, &["Louisoix's Sacrifice"])[0];
    let titan = card(&g, "Grave Titan");
    let mut it = stack::spell_item(&mut g, Q, titan, Ctx::default(), 50.0);
    (it.kind, it.card) = (StackKind::Ability, None);
    let id = it.id;
    g.stack.push(it);
    let cast = t6_counters::louisoix_answer(&mut g, P, id).unwrap();
    assert!(cast || g.perm(legend).on_bf, "the legend is gone, the card still in {:?}", zones_of(&g, c));
}

// ------------------------------------------------------------------ 5. what forbids a free cast
/// Conqueror's Flail attached: "your opponents can't cast spells during your turn", free or not
#[test]
#[ignore = "advc: a free cast does not ask Conqueror's Flail, open"]
fn a_free_cast_asks_conquerors_flail() {
    for name in ["Grand Abolisher", "Conqueror's Flail"] {
        let mut g = game_of(&[URZA, KRAUM], 1);
        g.active = Some(Q);
        let elf = perm(&mut g, Q, "Llanowar Elves");
        let m = perm(&mut g, Q, name);
        if name == "Conqueror's Flail" {
            g.perm_mut(m).attached = Some(elf);
        }
        let c = card(&g, "Mystical Tutor");
        assert!(!cast::may_cast(&g, P, c), "{name}");
        assert!(!cast::pay_free(&mut g, P, c, "exile").unwrap().ok(), "{name}: cast free on its controller's turn");
    }
}

/// Teferi, Time Raveler: "Each opponent can cast spells only any time they could cast a sorcery", so never while a
/// spell or ability resolves (its ruling of 2019-05-03); Isochron Scepter asks it, cascade and discover do not
#[test]
#[ignore = "advc: a spell is cast free during a resolution past Teferi, Time Raveler, open"]
fn no_spell_is_cast_during_a_resolution_past_teferi() {
    for teferi in [false, true] {
        for how in ["cascade", "discover"] {
            let mut g = game_of(&[URZA, KRAUM], 1);
            if teferi {
                perm(&mut g, Q, "Teferi, Time Raveler");
            }
            let c = card(&g, "Solemn Simulacrum");
            nowhere(&mut g, c);
            g.player_mut(P).library.push(c);
            match how {
                "cascade" => drop(legends::cascade(&mut g, P, 6, "Maelstrom Nexus").unwrap()),
                _ => legends::discover(&mut g, P, 5, "Caparocti Sunborn").unwrap(),
            }
            assert_eq!(zones_of(&g, c) == ["0field"], !teferi, "{how}, Teferi {teferi}: {:?}", zones_of(&g, c));
        }
    }
}

// ------------------------------------------------------------------ 4. a held card goes back to its owner
/// P casts Q's held card free: not cast, it is as it was; countered, it is in Q's graveyard; resolved, P has it
#[test]
fn a_held_card_of_another_player_goes_to_its_owner() {
    for (lock, counter) in [(false, false), (false, true), (true, false)] {
        let mut g = game_of(&[SISAY, KRAUM, "jin_gitaxias"], 1);
        let c = card(&g, "Wurmcoil Engine");
        nowhere(&mut g, c);
        if counter {
            hand(&mut g, R, &["Counterspell"]);
            lands(&mut g, R, "Island", 2, false);
        }
        if lock {
            perm(&mut g, R, "Drannith Magistrate");
        }
        let went = if cast::pay_free(&mut g, P, c, "exile").unwrap().ok() {
            cast::cast_held(&mut g, P, c, Q, Ctx::default()).unwrap()
        } else {
            CastOutcome::NotCast
        };
        let z = zones_of(&g, c);
        match went {
            CastOutcome::NotCast => assert!(lock && z.is_empty(), "{z:?}"),
            CastOutcome::Countered => assert!(counter && z == ["1gy"], "{z:?}"),
            CastOutcome::Resolved => assert!(!lock && z == ["0field"], "{z:?}"),
        }
        assert!(!lock || went == CastOutcome::NotCast);
    }
}

// ------------------------------------------------------------------ 6. a rating reads nothing hidden
/// hands and libraries dealt again, c staying in P's hand: a hidden card is anyone's
fn redeal(g: &mut Game, c: CardId, dice: &mut Dice) {
    for pl in &mut g.players {
        let held = pl.hand.contains(&c);
        let h = pl.hand.len() - usize::from(held);
        let mut all: Vec<CardId> = pl.hand.iter().chain(&pl.library).copied().filter(|&x| x != c).collect();
        for k in (1..all.len()).rev() {
            all.swap(k, dice.below(k + 1));
        }
        pl.library = all.split_off(h);
        pl.hand.clear();
        pl.hand.extend(all);
        if held {
            pl.hand.push(c);
        }
    }
}

#[test]
fn no_rating_moves_when_hidden_cards_are_dealt_again() {
    let (mut rated, mut some) = (0, 0);
    for r in table::rows() {
        let i = line_index(r.line);
        let base = table::build(&r);
        let pl = base.player(P);
        let out = pl.perms.iter().chain(&pl.lands).filter_map(|&m| base.perm(m).cd);
        let cards: Vec<CardId> = out.chain(pl.hand.iter().copied()).chain(pl.commanders()).collect();
        for seed in 0..6 {
            for &c in &cards {
                let mut g = base.clone();
                redeal(&mut g, c, &mut Dice(seed + 1));
                for x in [0, 3, 10] {
                    let of = |g: &Game| combos::line_threat(g, P, c, Some(x), i).map(|v| v.0);
                    let name = &base.db.get(c).name;
                    assert_eq!(of(&base), of(&g), "{}: {name}, X = {x}, seed {seed}", r.line);
                    let imp = |g: &Game| cast::spell_imp(g, P, c, &Ctx { x, ..Ctx::default() });
                    if pl.hand.contains(&c) {
                        assert_eq!(imp(&base), imp(&g), "{}: {name}, X = {x}, seed {seed}", r.line);
                    }
                    rated += 1;
                    some += usize::from(of(&base).is_some());
                }
            }
        }
    }
    assert!(rated > 2000 && some > 200, "{rated} {some}");
}

// ------------------------------------------------------------------ 8. the record of the mana spent
/// Satoru, the Infiltrator draws for a nontoken creature that was not cast or had no mana spent on it: the record of a
/// countered creature spell before it, or of a counterspell cast inside its window, is not its own
#[test]
fn the_record_of_one_spell_is_not_the_next_ones() {
    let mut g = game_of(&[SISAY, KRAUM], 1);
    ready_perm(&mut g, P, "Satoru, the Infiltrator");
    lands(&mut g, P, "Tropical Island", 6, false);
    hand(&mut g, Q, &["Counterspell"]);
    lands(&mut g, Q, "Island", 2, false);
    let paid = hand(&mut g, P, &["Coiling Oracle"])[0];
    let before = g.player(P).hand.len();
    sim_core::ai::brain::do_cast(&mut g, P, paid, None).unwrap();
    let after = g.player(P).hand.len();
    // (cast and paid: Satoru draws nothing, resolved or countered; Coiling Oracle itself finds one card)
    assert!(after < before + 1, "{before} {after}");
    // three deep: a free spell, the record of a paid one before it, a second paid one inside its window
    let free = card(&g, "Llanowar Elves");
    nowhere(&mut g, free);
    cast::clear_mana_record(&mut g);
    let through = cast::cast_unstacked(&mut g, P, free).unwrap();
    assert!(through.resolves);
    let inner = hand(&mut g, P, &["Birds of Paradise"])[0];
    sim_core::ai::brain::do_cast(&mut g, P, inner, None).unwrap();
    let mut through = through;
    assert!(through.window(&mut g, P, free, 1.0, vec![]).unwrap());
    let hand_was = g.player(P).hand.len();
    zones::enter(&mut g, P, free, zones::Enter { was_cast: true, ..Default::default() }).unwrap();
    assert_eq!(g.player(P).hand.len(), hand_was + 1, "no mana was spent on the Elves");
    // put onto the battlefield, not cast
    let put = card(&g, "Elvish Mystic");
    nowhere(&mut g, put);
    zones::enter(&mut g, P, put, zones::Enter::default()).unwrap();
    assert_eq!(g.player(P).hand.len(), hand_was + 2, "it was not cast");
}
