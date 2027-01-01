//! Independent review of the sixth repair round of the card choices (b2a383dc0..f7a4caf21). Oracle source:
//! code/data/scryfall_cache.json. An open defect is ignored only after its assertion was seen to fail.

use sim_core::cards::Colors;
use sim_core::control::{Answer, Request};
use sim_core::engine::cost::Cost;
use sim_core::engine::mana::{self, Shape, Source, Unit};
use sim_core::engine::pool::Kind;
use sim_core::engine::reserve::{self, Later};
use sim_core::engine::{altcost, cast, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;
use std::time::Instant;

#[path = "fix_shared5_table.rs"]
#[allow(dead_code)]
mod table;

const P: PlayerId = PlayerId(0);
#[allow(dead_code)]
const Q: PlayerId = PlayerId(1);
#[allow(dead_code)]
const R: PlayerId = PlayerId(2);
const SISAY: &str = "sisay-legends-toolbox";
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";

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

// ------------------------------------------------------------------ 1. a brute-force solver of its own
/// one cost: the spell (restricted mana), generic, symbols; or mana that arrives
#[derive(Clone, Debug)]
enum Part {
    Cost(Option<CardId>, u32, String),
    Gain(Kind, u32),
}

/// one mana a source can make: the colours it may be
type Bit = Colors;

/// every way source `w` can be tapped: the mana each way makes
fn ways(w: &Unit, colourless: bool) -> Vec<Vec<Bit>> {
    let one = |c: char| Colors::from_letters(&c.to_string());
    let letters: Vec<char> = "WUBRG".chars().filter(|&c| w.cols.has(c)).collect();
    let mut out = match w.shape {
        Shape::Free => vec![vec![w.cols; w.amt as usize]],
        Shape::One => letters.iter().map(|&c| vec![one(c); w.amt as usize]).collect(),
        Shape::Each => {
            let sets = w.amt as usize / letters.len().max(1);
            let mut v = vec![];
            for &c in &letters {
                v.extend(vec![one(c); sets]);
            }
            v.resize(w.amt as usize, w.cols);
            vec![v]
        }
        _ => vec![vec![w.cols; w.amt as usize]],
    };
    if colourless && !w.cols.is_empty() {
        out.push(vec![Colors::NONE; w.amt as usize]);
    }
    out
}

/// Can the parts be paid, whatever is tapped for what? Each mana pays one symbol; a source may be tapped for any part
/// from the first on, and what it makes floats. `may[i][k]`: source i's mana may pay part k
///
/// (An ability with a cost of its own, a Signet's "{1}, {T}", is paid for: its mana is made only when other mana pays
/// that cost first, CR 605.3a and 601.2g. The solver first counted what such a source shows as free mana, which was the
/// old "net one mana" model of the Signets, and called sums payable that no order of activations pays. A pain land also
/// has its "{T}: Add {C}".)
fn brute(units: &[Unit], may: &[Vec<bool>], parts: &[Part], g: &Game) -> bool {
    // the demands: (part, colour or None, the activation it pays: its place in the order, MAX for a part's own)
    let mut want: Vec<Need> = vec![];
    for (k, p) in parts.iter().enumerate() {
        if let Part::Cost(_, n, pips) = p {
            want.extend(pips.chars().map(|c| (k, Some(c), usize::MAX)));
            want.extend((0..*n).map(|_| (k, None, usize::MAX)));
        }
    }
    let mut bits: Vec<Mana> = vec![];
    for (k, p) in parts.iter().enumerate() {
        if let Part::Gain(kind, n) = p {
            let c = kind.cols();
            let after = (0..parts.len()).map(|j| j > k).collect::<Vec<_>>();
            bits.extend((0..*n).map(|_| Mana { cols: c, may: after.clone(), c: true, rank: 0, ability: true }));
        }
    }
    // (when an ability may be activated to matter: at the first cost, or once a ritual's mana is there)
    let times: Vec<usize> = (0..parts.len())
        .filter(|&k| matches!(parts[k], Part::Cost(..)) && (k == 0 || matches!(parts[k - 1], Part::Gain(..))))
        .collect();
    let acts = units.iter().filter(|w| w.act.is_some()).count();
    let solver = Solver { units, may, g, times, acts };
    solver.choose(0, &mut bits, &mut want)
}

type Need = (usize, Option<char>, usize);

#[derive(Clone)]
struct Mana {
    cols: Colors,
    may: Vec<bool>,
    /// may it be {C}
    c: bool,
    /// it is there for the activations after this place in the order (0: needs none)
    rank: usize,
    /// may it pay an ability's cost (not mana only spells may use)
    ability: bool,
}

struct Solver<'a> {
    units: &'a [Unit],
    may: &'a [Vec<bool>],
    g: &'a Game,
    times: Vec<usize>,
    acts: usize,
}

impl Solver<'_> {
    fn choose(&self, i: usize, bits: &mut Vec<Mana>, want: &mut Vec<Need>) -> bool {
        let Some(w) = self.units.get(i) else { return matching(bits, want) };
        let name = match w.src {
            Source::Perm(m) | Source::Land(m) => self.g.perm(m).name,
            _ => "",
        };
        let colourless = w.cols.is_empty() || ["Talisman of Dominance", "Underground River"].contains(&name);
        let ability = name != "Mishra's Workshop";
        let add = |made: Vec<Bit>, from: usize, rank: usize, bits: &mut Vec<Mana>| {
            let may: Vec<bool> = self.may[i].iter().enumerate().map(|(k, &x)| x && k >= from).collect();
            bits.extend(made.into_iter().map(|b| Mana { cols: b, may: may.clone(), c: colourless, rank, ability }));
        };
        let n = bits.len();
        let plain = if w.act.is_some() && w.shape == Shape::Filter { vec![vec![]] } else { ways(w, colourless) };
        for way in plain {
            add(way, 0, 0, bits);
            let r = self.choose(i + 1, bits, want);
            bits.truncate(n);
            if r {
                return true;
            }
        }
        let Some(act) = w.act else { return false };
        let made = Unit { cols: act.cols, amt: act.amt, shape: act.shape, act: None, ..*w };
        let mut cost: Vec<Option<char>> = vec![None; usize::from(act.generic)];
        for (k, c) in "WUBRG".chars().enumerate() {
            cost.extend(std::iter::repeat_n(Some(c), usize::from(act.pips[k])));
        }
        // (a hybrid symbol of the cost is paid with either of its colours)
        let hybrid: Vec<Vec<Option<char>>> = match act.hybrid.is_empty() {
            true => vec![cost],
            false => "WUBRG"
                .chars()
                .filter(|&c| act.hybrid.has(c))
                .map(|c| cost.iter().copied().chain([Some(c)]).collect())
                .collect(),
        };
        for (way, cost) in
            ways(&made, act.cols.is_empty()).into_iter().flat_map(|w| hybrid.iter().map(move |c| (w.clone(), c)))
        {
            for &at in &self.times {
                for rank in 1..=self.acts {
                    let m = want.len();
                    want.extend(cost.iter().map(|&c| (at, c, rank)));
                    add(way.clone(), at, rank, bits);
                    let r = self.choose(i + 1, bits, want);
                    bits.truncate(n);
                    want.truncate(m);
                    if r {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// a perfect matching of the demands (augmenting paths)
fn matching(bits: &[Mana], want: &[Need]) -> bool {
    fn fits(b: &Mana, w: &Need) -> bool {
        b.may[w.0]
            && (w.2 == usize::MAX || b.ability && b.rank < w.2)
            && match w.1 {
                None => true,
                Some('C') => b.cols.is_empty() && b.c,
                Some(c) => b.cols.has(c),
            }
    }
    fn go(w: usize, bits: &[Mana], want: &[Need], seen: &mut [bool], at: &mut [Option<usize>]) -> bool {
        for b in 0..bits.len() {
            if !seen[b] && fits(&bits[b], &want[w]) {
                seen[b] = true;
                if at[b].is_none_or(|x| go(x, bits, want, seen, at)) {
                    at[b] = Some(w);
                    return true;
                }
            }
        }
        false
    }
    let mut at = vec![None; bits.len()];
    bits.len() >= want.len() && (0..want.len()).all(|w| go(w, bits, want, &mut vec![false; bits.len()], &mut at))
}

const LANDS: [&str; 18] = [
    "Island",
    "Swamp",
    "Plains",
    "Mountain",
    "Forest",
    "Command Tower",
    "Underground Sea",
    "Tundra",
    "Ancient Tomb",
    "Golgari Rot Farm",
    "Azorius Chancery",
    "Rakdos Carnarium",
    "Lotus Field",
    "Mishra's Workshop",
    "Underground River",
    "Mystic Gate",
    "City of Brass",
    "Eldrazi Temple",
];
const ROCKS: [&str; 14] = [
    "Dimir Signet",
    "Azorius Signet",
    "Rakdos Signet",
    "Gilded Lotus",
    "Sol Ring",
    "Mana Vault",
    "Arcane Signet",
    "Talisman of Dominance",
    "Fellwar Stone",
    "Lotus Petal",
    "Birds of Paradise",
    "Llanowar Elves",
    "Thran Dynamo",
    "Coalition Relic",
];

/// `first`: what is on every board
fn a_board(seed: u64, first: &[&str]) -> (Game, Dice, Vec<String>) {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    let mut d = Dice(seed.wrapping_mul(104729) + 7);
    let mut added: Vec<String> = vec![];
    for &n in first {
        if n == "Scion" {
            scion(&mut g);
        } else if n == "Treasure" {
            g.player_mut(P).treasures += 1;
        } else {
            let c = card(&g, n);
            if g.db.get(c).land {
                g.add_land(P, c, false);
            } else {
                ready_perm(&mut g, P, n);
            }
        }
        added.push(n.to_string());
    }
    for _ in 0..1 + d.below(4) {
        let land = d.below(3) > 0;
        let n = if land { LANDS[d.below(LANDS.len())] } else { ROCKS[d.below(ROCKS.len())] };
        if added.iter().any(|x| x == n) {
            continue;
        }
        let c = card(&g, n);
        if land {
            g.add_land(P, c, false);
        } else {
            ready_perm(&mut g, P, n);
        }
        added.push(n.to_string());
    }
    if d.below(3) == 0 {
        let n = 1 + d.below(2) as u32;
        g.player_mut(P).treasures += n;
        added.push(format!("{n} Treasures"));
    }
    if d.below(3) == 0 {
        let k = [Kind::Any, Kind::U, Kind::B, Kind::C, Kind::R][d.below(5)];
        let n = 1 + d.below(3) as u32;
        g.player_mut(P).mana.add(k, n);
        added.push(format!("{n} {k:?} floating"));
    }
    if d.below(4) == 0 {
        hand(&mut g, P, &["Simian Spirit Guide"]);
        added.push("Simian Spirit Guide".into());
    }
    (g, d, added)
}

fn scion(g: &mut Game) -> PermId {
    let spec = zones::Tokens { sick: false, types: vec!["eldrazi", "scion"], ..zones::Tokens::new(1, 1) };
    zones::make_tokens(g, P, spec).unwrap()[0]
}

/// two to four costs, one of them perhaps an artifact spell, a ritual's mana perhaps between them
fn a_plan(g: &mut Game, d: &mut Dice) -> Vec<Part> {
    let mut v: Vec<Part> = (0..2 + d.below(3))
        .map(|_| {
            let pips = (0..d.below(3)).map(|_| ['W', 'U', 'B', 'R', 'U', 'B', 'C'][d.below(7)]).collect();
            Part::Cost(None, d.below(4) as u32, pips)
        })
        .collect();
    if d.below(3) == 0 {
        let c = hand(g, P, &["Chromatic Lantern"])[0];
        let at = d.below(v.len());
        if let Part::Cost(_, n, _) = v[at] {
            v[at] = Part::Cost(Some(c), n + 1, String::new());
        }
    }
    if d.below(3) == 0 {
        let k = [Kind::B, Kind::R, Kind::Any][d.below(3)];
        v.insert(1 + d.below(v.len() - 1), Part::Gain(k, 1 + d.below(3) as u32));
    }
    v
}

fn later_of(parts: &[Part]) -> Vec<Later> {
    parts
        .iter()
        .map(|p| match p {
            Part::Cost(Some(c), n, pips) => Later::Spell { card: *c, cost: Cost::stated(*n, pips), convoke: false },
            Part::Cost(None, n, pips) => Later::Cost { card: None, generic: *n, pips: pips.clone(), convoke: false },
            Part::Gain(k, n) => Later::Gain(vec![(*k, *n)]),
        })
        .collect()
}

/// the sources of the board, each once, and which part each may pay
fn sources(g: &mut Game, parts: &[Part]) -> (Vec<Unit>, Vec<Vec<bool>>) {
    let mut units: Vec<Unit> = vec![];
    let mut may: Vec<Vec<bool>> = vec![];
    for (k, p) in parts.iter().enumerate() {
        let Part::Cost(c, ..) = p else { continue };
        let prev = std::mem::replace(&mut g.pay_for, *c);
        let list = mana::mana_units(g, P, false);
        g.pay_for = prev;
        let mut seen: Vec<bool> = vec![false; units.len()];
        for w in list {
            // (Treasures and floating mana: equal units are matched one to one)
            match (0..units.len()).find(|&i| !seen[i] && units[i] == w) {
                Some(i) => {
                    seen[i] = true;
                    may[i][k] = true;
                }
                None => {
                    units.push(w);
                    seen.push(true);
                    let mut m = vec![false; parts.len()];
                    m[k] = true;
                    may.push(m);
                }
            }
        }
    }
    (units, may)
}

/// (boards, payable ones, missed by `payable` and payable by my solver, the other way round, stopped half way)
struct Found {
    n: usize,
    yes: usize,
    missed: Vec<String>,
    wrong: Vec<String>,
    starved: Vec<String>,
}

fn compare(seeds: u64, first: &[&str]) -> Found {
    let (mut n, mut yes, mut missed, mut wrong, mut starved) = (0, 0, vec![], vec![], vec![]);
    for seed in 0..seeds {
        let (mut g, mut d, added) = a_board(seed, first);
        let parts = a_plan(&mut g, &mut d);
        let (units, may) = sources(&mut g, &parts);
        if units.iter().any(|w| matches!(w.src, Source::RestrLand(_)) || matches!(w.shape, Shape::OrC { .. })) {
            continue; // (one land shown as two units)
        }
        n += 1;
        let truth = brute(&units, &may, &parts, &g);
        let later = later_of(&parts);
        let said = reserve::payable(&g, P, &later);
        let text = || format!("seed {seed}: {parts:?} from {added:?}");
        if truth && !said {
            missed.push(text());
        }
        if said && !truth {
            wrong.push(text());
        }
        if !said {
            continue;
        }
        yes += 1;
        for k in 0..later.len() {
            if let Later::Gain(made) = &later[k] {
                for &(kind, n) in made {
                    g.player_mut(P).mana.add(kind, n);
                }
                continue;
            }
            if !reserve::pay_part(&mut g, P, &later[k], &later[k + 1..]).unwrap().ok() {
                starved.push(format!("part {k} of {}", text()));
                break;
            }
        }
    }
    Found { n, yes, missed, wrong, starved }
}

impl std::fmt::Display for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let show = |v: &[String]| v.iter().take(6).map(|x| format!("\n    {x}")).collect::<String>();
        write!(
            f,
            "{} boards, {} payable; missed {}{}\n  wrongly payable {}{}\n  starved {}{}",
            self.n,
            self.yes,
            self.missed.len(),
            show(&self.missed),
            self.wrong.len(),
            show(&self.wrong),
            self.starved.len(),
            show(&self.starved)
        )
    }
}

/// what is wrong on `seeds` boards that hold `first`, without the filter land the random boards may add
fn faults(seeds: u64, first: &[&str], filters: bool) -> Vec<String> {
    let f = compare(seeds, first);
    let mut v = vec![];
    for (what, list) in [("missed", f.missed), ("wrongly payable", f.wrong), ("starved", f.starved)] {
        let list: Vec<String> = list.into_iter().filter(|x| filters || !x.contains("Mystic Gate")).collect();
        if !list.is_empty() {
            v.push(format!("{first:?}: {what} {} of {} payable: {}", list.len(), f.yes, list[0]));
        }
    }
    assert!(f.yes > 100 && f.n > f.yes, "{first:?}: {} of {}", f.yes, f.n);
    v
}

#[test]
fn a_payable_plan_is_paid_to_its_end() {
    let plain: [&[&str]; 9] = [
        &[],
        &["Lotus Petal"],
        &["Chrome Mox"],
        &["Phyrexian Tower", "Llanowar Elves"],
        &["Quirion Ranger", "Llanowar Elves", "Forest"],
        &["Gilded Goose"],
        &["City of Traitors"],
        &["Mana Vault", "Treasure", "Treasure"],
        &["Lion's Eye Diamond"],
    ];
    let bad: Vec<String> = plain.iter().flat_map(|x| faults(1500, x, false)).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Rugged Prairie (Zirda), Fetid Heath: what they make is read from the other untapped lands, which the payment taps
#[test]
fn a_plan_with_a_filter_land_is_paid_to_its_end() {
    let bad: Vec<String> = ["Rugged Prairie", "Mystic Gate"].iter().flat_map(|x| faults(4000, &[x], true)).collect();
    let bad: Vec<String> = bad.into_iter().filter(|x| x.contains("starved")).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_plan_with_a_cradle_and_scions_is_paid_to_its_end() {
    let bad = faults(4000, &["Gaea's Cradle", "Scion", "Scion"], false);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_plan_is_not_refused_when_a_source_is_split_around_a_ritual() {
    let bad: Vec<String> = faults(12_000, &[], false).into_iter().filter(|x| x.contains("missed")).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Kinnan's second mana from a Talisman is blue or black; what is left over floats as mana of any colour
#[test]
#[ignore = "advc8: the payment takes the Talisman's {C} (no damage), so the extra mana that floats is {C}, not the {U} or {B} asked for, open"]
fn leftover_mana_keeps_the_colours_of_its_source() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    ready_perm(&mut g, P, "Kinnan, Bonder Prodigy");
    ready_perm(&mut g, P, "Talisman of Dominance");
    assert!(!mana::can_pay(&g, P, 1, "R", false) && !mana::can_pay(&g, P, 1, "W", false));
    assert!(mana::pay(&mut g, P, 1, "", false).unwrap().ok());
    assert!(mana::can_pay(&g, P, 0, "U", false) || mana::can_pay(&g, P, 0, "B", false), "nothing floats");
    assert!(!mana::can_pay(&g, P, 0, "R", false) && !mana::can_pay(&g, P, 0, "W", false), "{:?}", g.player(P).mana);
}

// ------------------------------------------------------------------ 3. a line's bill on boards with taxes and reducers
fn stat(g: &Game, name: &str) -> bool {
    g.player(P).stats.iter().any(|(k, _)| format!("{k}").contains(name))
}

/// row `r`'s board changed by `change`, its own lands tapped (not a piece of the line), sources added one by one until
/// the engine offers the line
fn exact_board(r: &table::Row, seed: u64, change: &dyn Fn(&mut Game)) -> Option<(Game, Vec<&'static str>)> {
    let i = combos::combo_index(r.line).unwrap();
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
    change(&mut g);
    let mut dice = Dice(seed * 7919 + 13);
    let mut added = vec![];
    for _ in 0..40 {
        if combos::ready_to_go(&mut g, P, i) {
            return Some((g, added));
        }
        let all: Vec<&'static str> = LANDS.iter().chain(&ROCKS).copied().collect();
        let n = all[dice.below(all.len())];
        if added.contains(&n) || n == "Lotus Field" || n == "Mystic Gate" {
            continue;
        }
        added.push(n);
        let c = card(&g, n);
        if g.db.get(c).land {
            g.add_land(P, c, false);
        } else {
            ready_perm(&mut g, P, n);
        }
    }
    None
}

/// (boards, those where the line stopped with nobody answering, by row)
fn stopped(rows: &[table::Row], seeds: u64, change: &dyn Fn(&mut Game)) -> (usize, Vec<String>) {
    let (mut boards, mut bad) = (0, vec![]);
    for r in rows {
        let i = combos::combo_index(r.line).unwrap();
        let (mut off, mut n, mut first) = (0, 0, String::new());
        for seed in 0..seeds {
            let Some((mut g, added)) = exact_board(r, seed, change) else { continue };
            (boards, n) = (boards + 1, n + 1);
            g.log = Some(vec![]);
            combos::attempt(&mut g, P, i as i64).unwrap();
            if stat(&g, "combo_stopped") {
                off += 1;
                if first.is_empty() {
                    let log = g.log.as_ref().unwrap();
                    first = format!("{added:?}: {}", log[log.len().saturating_sub(4)..].join(" / "));
                }
            }
        }
        if off > 0 {
            bad.push(format!("{off} of {n}: {} ({}), first {first}", r.line, r.deck));
        }
    }
    (boards, bad)
}

/// every line of the live decks, with each of `cards` out in turn (`who` controls it)
fn lines_under(cards: &[&str], who: PlayerId, seeds: u64) -> String {
    let mut out = vec![];
    // (Scion as Prismari Command digs for its win and may miss: no payment, and its deck is retired)
    let rows: Vec<_> = table::rows().into_iter().filter(|r| r.deck != "scion_retired").collect();
    for name in cards {
        let (n, bad) = stopped(&rows, seeds, &|g| {
            if !name.is_empty() {
                perm(g, who, name);
            }
        });
        assert!(n > 100, "{name}: {n} boards");
        if !bad.is_empty() {
            out.push(format!("== {name}: {n} boards\n  {}", bad.join("\n  ")));
        }
    }
    out.join("\n")
}

#[test]
fn a_line_is_paid_to_its_end_untaxed() {
    let bad = lines_under(&["", "Sapphire Medallion", "Jet Medallion", "Ruby Medallion"], P, 20);
    assert!(bad.is_empty(), "{bad}");
}

#[test]
fn a_line_is_paid_to_its_end_under_a_tax() {
    let cards = ["Thorn of Amethyst", "Sphere of Resistance", "Trinisphere", "Grand Arbiter Augustin IV"];
    let bad = lines_under(&cards, R, 20);
    assert!(bad.is_empty(), "{bad}");
}

#[test]
fn a_line_is_paid_to_its_end_under_damping_sphere() {
    let bad = lines_under(&["Damping Sphere"], R, 20);
    assert!(bad.is_empty(), "{bad}");
}

#[test]
fn a_line_of_two_spells_is_not_offered_under_archon_of_emeria() {
    let bad = lines_under(&["Archon of Emeria"], R, 10);
    assert!(bad.is_empty(), "{bad}");
}

#[test]
fn snap_in_the_graveyard_is_billed() {
    let rows: Vec<_> = table::rows().into_iter().filter(|r| r.line.contains("Eternal Witness")).collect();
    let (n, bad) = stopped(&rows, 200, &|g| {
        let c = card(g, "Snap");
        let pl = g.player_mut(P);
        pl.hand.retain(|&x| x != c);
        pl.gy.push(c);
    });
    assert!(n > 50 && bad.is_empty(), "{n} boards:\n{}", bad.join("\n"));
}

// ------------------------------------------------------------------ 9. additional costs and kickers of the deck cards
const ADDITIONAL: [(&str, &str, bool); 27] = [
    ("Big Score", "loot_retired", true),
    ("Bitter Triumph", "lurrus", true),
    ("Bone Shards", "mikaeus_retired", true),
    ("Deadly Dispute", "noctis", true),
    ("Diabolic Intent", "arzakon_retired", true),
    ("Eldritch Evolution", "captain_sisay", true),
    ("Lash of the Balrog", "mikaeus_retired", true),
    ("Natural Order", "captain_sisay", true),
    ("Reshape", "jin_gitaxias_retired", true),
    ("Ritual of the Machine", "lurrus", true),
    ("Tinker", "arzakon_retired", true),
    ("Toxic Deluge", "lurrus", true),
    ("Unexpected Windfall", "loot_retired", true),
    ("Champions of the Perfect", "lathril-golgari-elves", false),
    ("Corrupted Conviction", "teysa-orzhov-aristocrats", false),
    ("Crop Rotation", "rograkh-thrasios-creature-combo", false),
    ("Culling the Weak", "yawgmoth-mono-black-aristocrats", false),
    ("Deprive", "tatyova-simic-landfall", false),
    ("Eliminate the Competition", "zurgo-mardu-surge", false),
    ("Galadhrim Brigade", "marwyn-mono-green-elves", false),
    ("Harrow", "tatyova-simic-landfall", false),
    ("Infernal Plunge", "rograkh-silas-turbo-breach", false),
    ("Louisoix's Sacrifice", "rograkh-thrasios-creature-combo", false),
    ("March of Otherworldly Light", "dack-fayden-white-stax", false),
    ("New Blood", "edgar-markov-mardu-vampires", false),
    ("Rite of Oblivion", "teysa-orzhov-aristocrats", false),
    ("Village Rites", "teysa-orzhov-aristocrats", false),
];
const KICKERS: [(&str, &str, bool); 14] = [
    ("Beseech the Mirror", "arzakon_retired", true),
    ("Corpse Dance", "mikaeus_retired", true),
    ("Cyclonic Rift", "jin_gitaxias_retired", true),
    ("Everflowing Chalice", "jin_gitaxias_retired", true),
    ("Orim's Chant", "arzakon_retired", true),
    ("Vandalblast", "loot_retired", true),
    ("Bloodchief's Thirst", "edgar-markov-mardu-vampires", false),
    ("Constant Mists", "lord-windgrace-jund-lands", false),
    ("Damn", "isshin-mardu-attack-triggers", false),
    ("Galadhrim Brigade", "marwyn-mono-green-elves", false),
    ("Grow from the Ashes", "lord-windgrace-jund-lands", false),
    ("Joraga Warcaller", "marwyn-mono-green-elves", false),
    ("Mizzix's Mastery", "stella-lee-quick-draw", false),
    ("Sowing Mycospawn", "rograkh-thrasios-creature-combo", false),
];

/// a person who takes the first choice of everything; what was asked is kept
fn yes_person(g: &mut Game, p: PlayerId) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h.clone());
    h
}

/// a full board for `deck`: something of every kind to sacrifice, tap, discard, return or exile
fn full_board(name: &str, deck: &str) -> (Game, CardId) {
    let mut g = game_of(&[deck, KRAUM, SISAY], 1);
    for (n, k) in [("Command Tower", 8), ("Forest", 2), ("Swamp", 2), ("Island", 2), ("Mountain", 2), ("Plains", 2)] {
        lands(&mut g, P, n, k, false);
    }
    for n in ["Llanowar Elves", "Memnite", "Thalia, Heretic Cathar", "Elvish Mystic"] {
        if db().id(n).is_some() {
            let m = ready_perm(&mut g, P, n);
            g.perm_mut(m).tapped = false;
        }
    }
    let v = zones::Tokens { sick: false, types: vec!["vampire"], ..zones::Tokens::new(1, 1) };
    zones::make_tokens(&mut g, P, v).unwrap();
    g.player_mut(P).treasures = 2;
    for n in ["Grave Titan", "Avenger of Zendikar"] {
        ready_perm(&mut g, Q, n);
    }
    let c = hand(&mut g, P, &[name])[0];
    hand(&mut g, P, &["Swords to Plowshares", "Glory Seeker", "Forest"]);
    let gy = card(&g, "Grave Titan");
    g.player_mut(P).gy.push(gy);
    (g, c)
}

// ------------------------------------------------------------------ 8. Teferi, Time Raveler and paid casts in a resolution
fn madness(teferi: bool, person: bool) -> (bool, usize) {
    let mut g = game_of(&["mikaeus_retired", SISAY], 1);
    lands(&mut g, P, "Swamp", 2, false);
    if teferi {
        perm(&mut g, Q, "Teferi, Time Raveler");
    }
    if person {
        yes_person(&mut g, P);
        g.player_mut(P).pool.add('B', 2);
    }
    let imp = hand(&mut g, P, &["Kitchen Imp"])[0];
    zones::discard_cards(&mut g, P, &[imp]).unwrap();
    (
        g.player(P).perms.iter().any(|&m| g.perm(m).name == "Kitchen Imp"),
        g.player(P).lands.iter().filter(|&&l| g.perm(l).tapped).count(),
    )
}

#[test]
fn madness_is_not_cast_past_teferi() {
    for person in [false, true] {
        assert!(madness(false, person).0, "person {person}: without Teferi");
        let (cast, tapped) = madness(true, person);
        assert!(
            !cast && tapped == 0,
            "person {person}: a spell cast as a trigger resolves is not at sorcery timing: cast {cast}, {tapped} lands tapped"
        );
    }
}

fn miracle(teferi: bool, person: bool) -> bool {
    let mut g = game_of(&["molecule_man", SISAY], 1);
    g.step = Step::Start;
    ready_perm(&mut g, P, "Molecule Man");
    if teferi {
        perm(&mut g, Q, "Teferi, Time Raveler");
    }
    if person {
        yes_person(&mut g, P);
    }
    let rock = card(&g, "Thran Dynamo");
    g.player_mut(P).library.push(rock);
    zones::draw(&mut g, P, 1, true).unwrap();
    g.player(P).perms.iter().any(|&m| g.perm(m).name == "Thran Dynamo")
}

#[test]
fn a_miracle_is_not_cast_past_teferi() {
    for person in [false, true] {
        assert!(miracle(false, person), "person {person}: without Teferi");
        assert!(!miracle(true, person), "person {person}: the miracle trigger is resolving, in the draw step");
    }
}

// ------------------------------------------------------------------ 2. whose plan is held
#[test]
fn a_plan_is_kept_while_an_opponent_holds_one_too() {
    let mut bad = vec![];
    for (first, later) in [("Island", "Swamp"), ("Swamp", "Island")] {
        for nested in [false, true] {
            let mut g = game_of(&[KRAUM, SISAY], 1);
            for n in [first, later] {
                lands(&mut g, P, n, 1, false);
            }
            for want in ["U", "B"] {
                let mut g = g.clone();
                let rest = vec![Later::ability(0, want)];
                reserve::keeping(&mut g, P, rest, |g| {
                    let pay = |g: &mut Game| assert!(mana::pay(g, P, 1, "", false).unwrap().ok());
                    if nested { reserve::keeping(g, Q, vec![Later::ability(1, "")], pay) } else { pay(g) }
                });
                if !mana::can_pay(&g, P, 0, want, false) {
                    bad.push(format!("{first}, {later}: {{{want}}} is gone, nested {nested}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ------------------------------------------------------------------ 4. what is held back
/// Atzal, Cave of Eternity ({3}{B}{G}, {T}) among lands that make no {G}: only its own mana would, so it is not offered
#[test]
fn atzal_is_offered_only_when_the_other_lands_pay() {
    for (forest, want) in [(false, false), (true, true)] {
        let mut g = game_of(&["meren-golgari-recursion", SISAY], 1);
        let c = card(&g, "Journey to Eternity // Atzal, Cave of Eternity");
        let l = g.add_land(P, c, false);
        lands(&mut g, P, "Swamp", 5, false);
        if forest {
            lands(&mut g, P, "Forest", 1, false);
        }
        let titan = card(&g, "Grave Titan");
        g.player_mut(P).gy.push(titan);
        let o = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
        let o = o.iter().find(|o| o.label.contains("Atzal"));
        assert_eq!(o.is_some(), want, "a Forest {forest}, Atzal tapped {}", g.perm(l).tapped);
    }
}

/// two cards to discard, both of which could be mana, with lands that pay without them
#[test]
fn two_spirit_guides_are_both_left_for_a_discard_of_two() {
    let mut bad = vec![];
    for (lands_, pips) in [
        (["Mountain", "Forest"], "RG"),
        (["Ancient Tomb", "Mountain"], "RG"),
        (["City of Brass", "Mana Confluence"], "RG"),
    ] {
        let mut g = game_of(&[SISAY, KRAUM], 1);
        for n in lands_ {
            lands(&mut g, P, n, 1, false);
        }
        let guides = hand(&mut g, P, &["Simian Spirit Guide", "Elvish Spirit Guide"]);
        let could = lands_ != ["Ancient Tomb", "Mountain"];
        let paid = reserve::pay_keeping_cards(&mut g, P, 0, pips, &guides).unwrap();
        if paid != could {
            bad.push(format!("{lands_:?}: paid {paid}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ------------------------------------------------------------------ 6. a person's X with a huge pool
#[test]
fn choosing_x_from_a_huge_pool_is_quick() {
    let mut out = vec![];
    for (name, deck) in [
        ("Comet Storm", "loot_retired"),
        ("Stargaze", "mikaeus_retired"),
        ("Torment of Hailfire", "mikaeus_retired"),
        ("Walking Ballista", "mikaeus_retired"),
        ("Crackle with Power", "loot_retired"),
        ("Finale of Devastation", SISAY),
        ("Exsanguinate", "mikaeus_retired"),
    ] {
        if db().id(name).is_none() {
            out.push(format!("no {name}"));
            continue;
        }
        let mut g = game_of(&[deck, SISAY], 1);
        yes_person(&mut g, P);
        for k in "WUBRG".chars() {
            g.player_mut(P).pool.add(k, 5);
        }
        g.player_mut(P).pool.add('C', 10_000);
        let c = hand(&mut g, P, &[name])[0];
        let t = Instant::now();
        let said = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
        if said.is_some() || t.elapsed().as_millis() > 1000 {
            out.push(format!("{name}: {:?} {said:?}", t.elapsed()));
        }
    }
    assert!(out.is_empty(), "{out:?}");
}

/// boards of up to 14 lands, 7 rocks and 1,000 Treasures: every search ends within 5 seconds, and more Treasures
/// never make a plan unpayable
#[test]
fn a_search_ends_quickly_on_a_huge_board() {
    let (mut worst, mut bad) = (0, vec![]);
    for seed in 0..200u64 {
        let mut g = game_of(&[KRAUM, SISAY], 1);
        let mut d = Dice(seed * 31 + 5);
        for _ in 0..6 + d.below(8) {
            let n = LANDS[d.below(LANDS.len())];
            lands(&mut g, P, n, 1, false);
        }
        for _ in 0..d.below(8) {
            let n = ROCKS[d.below(ROCKS.len())];
            ready_perm(&mut g, P, n);
        }
        let parts: Vec<Later> = (0..3 + d.below(5))
            .map(|_| {
                let pips: String = (0..d.below(4)).map(|_| ['W', 'U', 'B', 'R', 'C'][d.below(5)]).collect();
                Later::ability(d.below(6) as u32, &pips)
            })
            .collect();
        let mut could = false;
        for treasures in [0, 5, 60, 300, 1000] {
            g.player_mut(P).treasures = treasures;
            let t = Instant::now();
            let yes = reserve::payable(&g, P, &parts);
            let mut g = g.clone();
            reserve::keeping(&mut g, P, parts[1..].to_vec(), |g| mana::pay(g, P, 1, "", false).unwrap().ok());
            worst = worst.max(t.elapsed().as_millis());
            if could && !yes {
                bad.push(format!(
                    "seed {seed}: payable with fewer Treasures than {treasures}, not with them: {parts:?}"
                ));
            }
            could |= yes;
        }
    }
    // 5 s, not 2: a slow GitHub machine needs close to 3 s for the worst board; a search that hangs still fails
    assert!(worst < 5000 && bad.is_empty(), "worst {worst} ms, {}: {}", bad.len(), bad.join("\n"));
}

// ------------------------------------------------------------------ 10. what is predicted of an alternative cost
#[test]
fn an_alternative_cost_spends_what_its_total_says() {
    let mut bad = vec![];
    let mut n = 0;
    for name in [
        "Force of Will",
        "Force of Negation",
        "Baleful Mastery",
        "Snuff Out",
        "Deadly Rollick",
        "Fierce Guardianship",
        "Mindbreak Trap",
        "Misdirection",
        "Snapback",
        "Daze",
        "Commandeer",
        "Force of Despair",
    ] {
        if db().id(name).is_none() {
            continue;
        }
        for tax in ["", "Thorn of Amethyst", "Trinisphere", "Jet Medallion", "Sapphire Medallion"] {
            for stop in ["Vexing Bauble", "Void Mirror"] {
                for have in 0..5 {
                    let mut g = game_of(&[KRAUM, SISAY, SISAY], 1);
                    if !tax.is_empty() {
                        perm(&mut g, if tax.contains("Medallion") { P } else { R }, tax);
                    }
                    perm(&mut g, R, stop);
                    let cmd = g.player(P).cmds_in_zone().next().unwrap();
                    let nm = g.db.get(cmd).name.to_string();
                    let m = perm(&mut g, P, &nm);
                    g.perm_mut(m).is_cmd = true;
                    lands(&mut g, P, if have % 2 == 0 { "Wastes" } else { "Swamp" }, have, false);
                    let c = hand(&mut g, P, &[name])[0];
                    hand(&mut g, P, &["Brainstorm", "Ponder", "Demonic Tutor", "Vampiric Tutor"]);
                    let total = altcost::total(&g, P, c).total();
                    let said = cast::free_cast_countered(&g, P, c, 0);
                    cast::clear_mana_record(&mut g);
                    if !altcost::pay_alt(&mut g, P, c, None).is_ok_and(|x| x.ok()) {
                        continue;
                    }
                    n += 1;
                    let countered = if stop == "Vexing Bauble" { g.mana_spent == 0 } else { !g.mana_colored };
                    let tapped = g.player(P).lands.iter().filter(|&&l| g.perm(l).tapped).count() as u32;
                    if g.mana_spent != total || tapped != total || (name != "Baleful Mastery" && said != countered) {
                        bad.push(format!("{name}, {tax}, {stop}, {have}: total {total}, spent {}, tapped {tapped}, predicted {said}, countered {countered}", g.mana_spent));
                    }
                }
            }
        }
    }
    assert!(n > 30 && bad.is_empty(), "{n}: {}\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
}

// ------------------------------------------------------------------ 5. the one total, against a calculator of its own
/// CR 601.2f by hand: mana cost and what is added, plus increases, minus reductions of the generic part (never below 0),
/// at least three with Trinisphere
fn by_hand(g: &Game, c: CardId, more: (u32, &str), on: &[&str], tax: u32) -> u32 {
    let d = g.db.get(c);
    let mut generic = d.generic as i64 + more.0 as i64 + tax as i64;
    let pips = d.pips.len() + more.1.len();
    let mut off = 0;
    for n in on {
        match *n {
            "Thalia, Guardian of Thraben" | "Thorn of Amethyst" if !d.creature => generic += 1,
            "Sphere of Resistance" => generic += 1,
            "Sapphire Medallion" if d.colors.has('U') => off += 1,
            "Jet Medallion" if d.colors.has('B') => off += 1,
            "Pearl Medallion" if d.colors.has('W') => off += 1,
            "Ruby Medallion" if d.colors.has('R') => off += 1,
            _ => {}
        }
    }
    let total = (generic - off).max(0) as u32 + pips as u32;
    if on.contains(&"Trinisphere") { total.max(3) } else { total }
}

const PRICED: [&str; 16] = [
    "Brainstorm",
    "Demonic Tutor",
    "Orim's Chant",
    "Swords to Plowshares",
    "Lightning Bolt",
    "Force of Will",
    "Grave Titan",
    "Sol Ring",
    "Mox Diamond",
    "Mystical Tutor",
    "Ad Nauseam",
    "Memnite",
    "Return the Favor",
    "Dark Ritual",
    "Rite of Flame",
    "Counterspell",
];
const CHANGERS: [&str; 8] = [
    "Thalia, Guardian of Thraben",
    "Thorn of Amethyst",
    "Sphere of Resistance",
    "Trinisphere",
    "Sapphire Medallion",
    "Jet Medallion",
    "Pearl Medallion",
    "Ruby Medallion",
];
const ADDED: [(u32, &str); 7] = [(0, ""), (0, "W"), (1, ""), (2, ""), (2, "B"), (4, "WW"), (3, "")];

#[test]
fn every_total_agrees_with_a_calculator_of_its_own() {
    let (mut n, mut bad) = (0, vec![]);
    for a in 0..CHANGERS.len() {
        for b in a..CHANGERS.len() {
            let on = if a == b { vec![CHANGERS[a]] } else { vec![CHANGERS[a], CHANGERS[b]] };
            let mut g = game_of(&["sisay-legends-toolbox", KRAUM], 1);
            for x in &on {
                perm(&mut g, P, x);
            }
            for name in PRICED {
                let c = hand(&mut g, P, &[name])[0];
                for more in ADDED {
                    n += 1;
                    let one = mana::cost_of(&g, P, c).plus(more.0, more.1);
                    // the same addition in two steps
                    let two = mana::cost_of(&g, P, c).plus(more.0, "").plus(0, more.1);
                    let want = by_hand(&g, c, more, &on, 0);
                    if one.total() != want || two.total() != want || one.generic() + one.pips().len() as u32 != want {
                        bad.push(format!(
                            "{name} + {more:?} under {on:?}: {} and {}, by hand {want}",
                            one.total(),
                            two.total()
                        ));
                    }
                    // offered on exactly that much mana and not on one less
                    if more == (0, "") {
                        for have in want.saturating_sub(1)..=want {
                            let mut g = g.clone();
                            g.player_mut(P).mana.add(Kind::Any, have);
                            if mana::can_pay_spell(&g, P, c, &one, false) != (have >= want) {
                                bad.push(format!("{name} under {on:?}: {have} mana, cost {want}"));
                            }
                        }
                    }
                }
                g.player_mut(P).hand.clear();
            }
        }
    }
    assert!(n > 3000 && bad.is_empty(), "{} of {n}: {}", bad.len(), bad[..bad.len().min(12)].join("\n"));
}

#[test]
fn the_commander_tax_is_part_of_the_one_total() {
    for tax in 0..3u32 {
        for on in
            [vec![], vec!["Trinisphere"], vec!["Sphere of Resistance"], vec!["Trinisphere", "Sphere of Resistance"]]
        {
            let mut g = game_of(&[SISAY, KRAUM], 1);
            for x in &on {
                perm(&mut g, Q, x);
            }
            let c = g.player(P).cmds_in_zone().next().unwrap();
            for _ in 0..tax {
                g.player_mut(P).add_tax(c);
            }
            let added = g.player(P).tax_of(c) as u32;
            assert_eq!(mana::cost_of(&g, P, c).total(), by_hand(&g, c, (0, ""), &on, added), "tax {added}, {on:?}");
        }
    }
}

// ------------------------------------------------------------------ 6. a person's cast: backing out, and X
type State = (u32, i32, usize, usize, u32, usize, usize);
fn state(g: &Game) -> State {
    let p = g.player(P);
    let up = p.lands.iter().chain(&p.perms).filter(|&&m| !g.perm(m).tapped).count();
    (p.pool.total(), p.life, p.hand.len(), p.lands.len() + p.perms.len(), p.treasures, p.exile.len() + p.gy.len(), up)
}

fn person_board(name: &str, deck: &str, stop: Option<usize>, top_x: bool) -> (Game, CardId, Arc<ScriptHuman>) {
    let (mut g, c) = full_board(name, deck);
    for n in ["Grave Titan", "Brainstorm", "Sol Ring"] {
        let x = card(&g, n);
        g.player_mut(P).gy.push(x);
    }
    let at = std::sync::atomic::AtomicUsize::new(0);
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        let k = at.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if Some(k) == stop {
            return Answer::Decline;
        }
        if let Some(at) = r.choices.iter().rposition(|c| c.starts_with("X = ")).filter(|_| top_x) {
            return Answer::Pick(at);
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P, h.clone());
    for k in "WUBRGC".chars() {
        g.player_mut(P).pool.add(k, 10);
    }
    (g, c, h)
}

#[test]
fn a_person_who_backs_out_has_paid_nothing() {
    let xs = [
        "Finale of Devastation",
        "Chord of Calling",
        "Whir of Invention",
        "Stroke of Genius",
        "Reshape",
        "Walking Ballista",
        "Exsanguinate",
        "Curse of the Swine",
        "Tempt with Vengeance",
        "The Meathook Massacre",
        "Torment of Hailfire",
        "Green Sun's Zenith",
        "Mockingbird",
        "Chalice of the Void",
        "Wan Shi Tong, Librarian",
        "Comet Storm",
        "Crackle with Power",
        "Stargaze",
        "Damnable Pact",
        "Return the Favor",
        "Winds of Abandon",
        "Snuff Out",
        "Dismember",
    ];
    let names: Vec<(&str, &str)> = ADDITIONAL
        .iter()
        .chain(&KICKERS)
        .map(|x| (x.0, x.1))
        .chain(xs.iter().map(|&n| (n, "arzakon_retired")))
        .collect();
    let (mut backed, mut bad) = (0, vec![]);
    for (name, deck) in names {
        for stop in 0..6 {
            let (mut g, c, h) = person_board(name, deck, Some(stop), false);
            let before = state(&g);
            let said = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
            if h.asked().iter().filter(|r| r.kind != "priority").count() <= stop {
                break; // never asked that much
            }
            if g.player(P).hand.contains(&c) {
                backed += 1;
                if state(&g) != before {
                    let q: Vec<String> =
                        h.asked().iter().filter(|r| r.kind != "priority").map(|r| r.prompt.clone()).collect();
                    bad.push(format!("{name}, question {stop} of {q:?}: {before:?} -> {:?}, {said:?}", state(&g)));
                }
            }
        }
    }
    assert!(backed > 30 && bad.is_empty(), "{backed}: {}", bad.join("\n"));
}

#[test]
fn a_persons_x_takes_the_pool_and_no_more() {
    let xs = [
        "Finale of Devastation",
        "Chord of Calling",
        "Whir of Invention",
        "Stroke of Genius",
        "Reshape",
        "Walking Ballista",
        "Exsanguinate",
        "Curse of the Swine",
        "Tempt with Vengeance",
        "The Meathook Massacre",
        "Torment of Hailfire",
        "Green Sun's Zenith",
        "Mockingbird",
        "Chalice of the Void",
        "Wan Shi Tong, Librarian",
        "Comet Storm",
        "Stargaze",
        "Damnable Pact",
    ];
    let mut bad = vec![];
    for name in xs {
        for on in ["", "Trinisphere", "Sphere of Resistance", "Jet Medallion"] {
            let (mut g, c, h) = person_board(name, "arzakon_retired", None, true);
            if !on.is_empty() {
                perm(&mut g, P, on);
            }
            // (a convoke spell's creatures pay their share: a person picks them)
            let tapped = |g: &Game| g.player(P).perms.iter().filter(|&&m| g.perm(m).tapped).count() as u32;
            let before = tapped(&g);
            let said = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
            let asked = h.asked();
            let x: Option<u32> =
                asked.iter().find_map(|r| {
                    // (the X question may be backed out of: its last X is before that choice)
                    r.choices.iter().rev().find_map(|c| c.strip_prefix("X = ")).and_then(|s| {
                        s.split(' ').next().unwrap().trim_matches(|c: char| !c.is_ascii_digit()).parse().ok()
                    })
                });
            let d = g.db.get(c);
            let left = g.player(P).pool.total();
            let per = d.xcount.max(1) as u32;
            let want = by_hand(&g, c, (x.unwrap_or(0) * per, ""), &[on], 0);
            // offered up to what the pool pays: what is left is less than one more X
            let convoked = if g.db.get(c).tag(sim_core::tag::Tag::Convoke) { tapped(&g) - before } else { 0 };
            // (Curse of the Swine's X is its number of targets: no more than the creatures there are, CR 601.2c)
            if said.is_some()
                || x.is_none()
                || 60 - left + convoked != want
                || left >= per && name != "Curse of the Swine"
            {
                bad.push(format!("{name}, {on}: X {x:?}, paid {}, by hand {want}, left {left}, {said:?}", 60 - left));
            }
        }
    }
    assert!(bad.is_empty(), "{}: {}", bad.len(), bad.join("\n"));
}

// ------------------------------------------------------------------ 8. mana of any type
#[test]
fn mana_of_any_type_ends_with_the_permission_it_came_with() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    let c = card(&g, "Thought-Knot Seer");
    // taken from Q by Gonti: mana of any type
    g.player_mut(P).agent_ids.push(c);
    g.player_mut(P).any_type_ids.push(c);
    g.player_mut(P).stolen.insert(c, Q);
    g.player_mut(P).mana.add(Kind::Any, 8);
    g.player_mut(P).hand.push(c);
    let i = mana::cost_of(&g, P, c);
    assert!(mana::pay_spell(&mut g, P, c, &i, false).unwrap().ok());
    g.player_mut(P).hand.clear();
    sim_core::testkit::parts::cast_held(&mut g, P, c, P, Default::default()).unwrap().checked();
    assert!(!g.player(P).agent_ids.contains(&c));
    // it is back in Q's library, and Q's search of it is taken by P's Opposition Agent: mana of any colour, not {C}
    zones::agent_take(&mut g, P, Q, c);
    assert_eq!(mana::cost_of(&g, P, c).pips(), "C", "any_type_ids {:?}", g.player(P).any_type_ids);
}

// ------------------------------------------------------------------ 4. a card that is also a source
#[test]
fn deadly_dispute_leaves_what_it_sacrifices() {
    // (what is out, can it be cast): a source that sacrifices itself for the mana is not there to be sacrificed
    let mut bad = vec![];
    for (land, rock, treasures, want) in [
        ("Swamp", "Lotus Petal", 0, false),
        ("Swamp", "Lotus Petal", 1, true),
        ("Swamp", "Sol Ring", 0, true),
        ("Swamp", "", 1, false),
        ("Swamp", "", 2, true),
        ("Ancient Tomb", "Lotus Petal", 0, false),
        ("Underground Sea", "Memnite", 0, false),
    ] {
        let mut g = game_of(&["noctis", SISAY], 1);
        lands(&mut g, P, land, 1, false);
        if !rock.is_empty() {
            ready_perm(&mut g, P, rock);
        }
        g.player_mut(P).treasures = treasures;
        let c = hand(&mut g, P, &["Deadly Dispute"])[0];
        let o = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
        let o = o.into_iter().find(|o| o.label == "Deadly Dispute");
        let did = o.as_ref().is_some_and(|o| sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
        if o.is_some() != want || did != want || g.player(P).hand.contains(&c) == want {
            bad.push(format!(
                "{land}, {rock}, {treasures} Treasures: offered {}, cast {did}, want {want}",
                o.is_some()
            ));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// the spells whose additional cost `cast::additional_cost` has no branch for: nobody can cast them
const NO_BRANCH: [&str; 4] = ["Deprive", "Louisoix's Sacrifice", "March of Otherworldly Light", "Rite of Oblivion"];

fn refused_additional(names: impl Fn(&str) -> bool) -> Vec<String> {
    let mut bad = vec![];
    for (name, deck, _) in ADDITIONAL {
        if !names(name) {
            continue;
        }
        let (mut g, c) = full_board(name, deck);
        if !cast::additional_cost(&mut g, P, c, true).unwrap() {
            bad.push(format!("{name} ({deck}): the additional cost can't be paid on a full board"));
        }
        let o = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
        let o = o.into_iter().filter(|o| o.label.contains(name)).max_by(|a, b| a.utility.total_cmp(&b.utility));
        let did = o.is_some_and(|o| sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
        if !did || g.player(P).hand.contains(&c) {
            bad.push(format!("{name} ({deck}): not cast by the AI"));
        }
        let (mut g, c, _h) = person_board(name, deck, None, false);
        let said = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
        if g.player(P).hand.contains(&c) {
            bad.push(format!("{name} ({deck}): not cast by a person, {said:?}"));
        }
    }
    bad
}

#[test]
fn a_spell_with_an_additional_cost_is_cast() {
    let bad = refused_additional(|n| !NO_BRANCH.contains(&n));
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// (Deprive and Louisoix's Sacrifice are counterspells: `main_options` never holds them, so only the cost and the
/// person's cast count for them)
#[test]
fn every_additional_cost_of_the_decks_can_be_paid() {
    // (March of Otherworldly Light is offered only where f7a4caf21 did until its X is modelled: after the Vivi branch)
    let bad = refused_additional(|n| NO_BRANCH.contains(&n) && n != "March of Otherworldly Light");
    let bad: Vec<_> = bad.into_iter().filter(|x| x.contains("full board")).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// a person's Lash of the Balrog at an opponent's creature: {B} and a creature, or {4} more
#[test]
fn a_person_pays_the_additional_cost_of_lash_of_the_balrog() {
    let (mut g, c) = full_board("Lash of the Balrog", "mikaeus_retired");
    g.humans.add(
        P,
        Arc::new(ScriptHuman::from_fn(|r: &Request| {
            if r.kind == "priority" {
                return Answer::Action(serde_json::json!({"do":"pass"}));
            }
            Answer::Pick(r.choices.iter().position(|x| x.contains("Grave Titan")).unwrap_or(0))
        })),
    );
    g.player_mut(P).pool.add('B', 10);
    let mine = g.player(P).perms.len();
    sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
    assert!(!g.player(P).hand.contains(&c));
    assert!(!g.player(Q).perms.iter().any(|&m| g.perm(m).name == "Grave Titan"), "the target is not destroyed");
    let paid = 10 - g.player(P).pool.total();
    assert!(g.player(P).perms.len() < mine || paid == 5, "{mine} permanents kept, {paid} mana paid");
}

/// a kicker, buyback, squad, multikicker or overload a person is not asked about
#[test]
fn a_person_is_offered_every_kicker() {
    let mut bad = vec![];
    for (name, deck, own) in KICKERS {
        if ["Everflowing Chalice", "Bloodchief's Thirst"].contains(&name) {
            continue; // offered from the hand menu (`cards::hand_ways`); its kicker follows from the target chosen
        }
        let (mut g, c, h) = person_board(name, deck, None, false);
        sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
        let asked = h.asked().iter().any(|r| {
            let t = format!("{} {}", r.prompt, r.choices.join(" ")).to_lowercase();
            ["kick", "buyback", "overload", "bargain", "squad", "how many times"].iter().any(|w| t.contains(w))
        });
        if !asked {
            bad.push(format!("{name} ({deck}{})", if own { ", owned" } else { "" }));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// the least mana that casts a spell with life, a graveyard or creatures to pay the rest (CR 601.2f-h: the total is
/// fixed, Trinisphere's three included, before life, delve and convoke pay any of it)
fn least_mana_is_wrong(names: &[&str]) -> Vec<String> {
    let mut bad = vec![];
    // (spell, also out, the least mana under nothing, Thorn of Amethyst, Trinisphere)
    for (name, also, want) in [
        // (a Phyrexian symbol paid with life is no mana of the total, 601.2b: Trinisphere asks for {3} beside it)
        ("Dismember", "", [1, 2, 3]),
        ("Gitaxian Probe", "", [0, 1, 3]),
        ("Demonic Tutor", "K'rrik, Son of Yawgmoth", [1, 2, 2]),
        ("Dig Through Time", "delve", [2, 2, 2]),
        ("Chord of Calling", "convoke", [0, 1, 0]),
    ] {
        if !names.contains(&name) {
            continue;
        }
        for (tax, want) in ["", "Thorn of Amethyst", "Trinisphere"].into_iter().zip(want) {
            let mut g = game_of(&[SISAY, KRAUM, KRAUM], 1);
            match also {
                "delve" => {
                    let x = card(&g, "Glory Seeker");
                    g.player_mut(P).gy = vec![x; 12];
                }
                "convoke" => (0..3).for_each(|_| {
                    let m = ready_perm(&mut g, P, "Llanowar Elves");
                    g.perm_mut(m).sick = true; // no mana of their own
                }),
                "" => {}
                n => drop(ready_perm(&mut g, P, n)),
            }
            if !tax.is_empty() {
                perm(&mut g, R, tax);
            }
            let c = hand(&mut g, P, &[name])[0];
            let least = (0..12).find(|&n| {
                let mut g = g.clone();
                g.player_mut(P).mana.add(Kind::Any, n);
                let cost = mana::cost_of_x(&g, P, c, 0);
                mana::can_pay_spell(&g, P, c, &cost, also == "convoke")
            });
            if least != Some(want) {
                bad.push(format!("{name}, {tax}: least mana {least:?}, by hand {want}"));
            }
        }
    }
    bad
}

#[test]
fn life_and_convoke_pay_after_the_total_is_fixed() {
    let bad = least_mana_is_wrong(&["Dismember", "Gitaxian Probe", "Demonic Tutor", "Chord of Calling"]);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn delve_pays_a_tax_too() {
    let bad = least_mana_is_wrong(&["Dig Through Time"]);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// CR 702.51a: a creature tapped for convoke pays {1} or one mana of its own colour: white creatures pay no {G}
#[test]
fn a_creature_convokes_only_for_its_own_colours() {
    for (name, want) in [("Llanowar Elves", true), ("Glory Seeker", false)] {
        let mut g = game_of(&["captain_sisay", KRAUM], 1);
        for _ in 0..3 {
            let m = ready_perm(&mut g, P, name);
            g.perm_mut(m).sick = true;
        }
        let c = hand(&mut g, P, &["Chord of Calling"])[0];
        let cost = mana::cost_of_x(&g, P, c, 0);
        assert_eq!(cost.pips(), "GGG");
        assert_eq!(mana::can_pay_spell(&g, P, c, &cost, true), want, "{{G}}{{G}}{{G}} with three {name}");
    }
}
