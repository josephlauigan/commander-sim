//! Adversarial tests for the redesigned mana sources (one tap, one ability; life costs from one place; the attack
//! penalty in place of hidden attackers; lands put in by effects), written by a reviewer who did not write the code.
//!
//! The first part is a brute force: `Board::taps` lists from the Oracle text every way each source can be tapped,
//! `Board::reach` every total of mana and life, and the engine's answers are compared with that. The rest is one test
//! per finding. A test that fails for a real defect is ignored with its reason: run them with `--ignored`.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::mana::{can_pay, mana_units, pay, total_mana};
use sim_core::human::mana::{can_tap_to_pay, sources, tap, tap_to_pay};
use sim_core::state::{DataKey, Step, Val};

fn tbl() -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters("WUBRG");
    g.player_mut(P0).turns = 10;
    g.leyline_deck = true; // (set as a game begins, when a deck holds the Leyline)
    g
}

const LETTERS: [char; 6] = ['W', 'U', 'B', 'R', 'G', 'C'];
type Mana = [u32; 6];

/// one way to tap a source: the mana it makes and the life it costs
#[derive(Clone, Copy, PartialEq, Debug)]
struct Tap {
    mana: Mana,
    life: i32,
}

fn made(s: &str, life: i32) -> Tap {
    let mut mana = [0; 6];
    for c in s.chars() {
        mana[LETTERS.iter().position(|&x| x == c).unwrap()] += 1;
    }
    Tap { mana, life }
}

/// the abilities printed on a land (its Oracle text), `n`: creatures P0 controls
fn printed(name: &str, n: usize) -> Vec<Tap> {
    let any =
        |k: usize, life: i32| ["W", "U", "B", "R", "G"].iter().map(|c| made(&c.repeat(k), life)).collect::<Vec<_>>();
    match name {
        "Plains" => vec![made("W", 0)],
        "Island" => vec![made("U", 0)],
        "Swamp" | "Urborg, Tomb of Yawgmoth" => vec![made("B", 0)],
        "Mountain" => vec![made("R", 0)],
        "Forest" | "Yavimaya, Cradle of Growth" => vec![made("G", 0)],
        "Bayou" => vec![made("B", 0), made("G", 0)],
        "Underground Sea" => vec![made("U", 0), made("B", 0)],
        "Battlefield Forge" => vec![made("C", 0), made("R", 1), made("W", 1)],
        "Underground River" => vec![made("C", 0), made("U", 1), made("B", 1)],
        "Tarnished Citadel" => [vec![made("C", 0)], any(1, 3)].concat(),
        "Grand Coliseum" => [vec![made("C", 0)], any(1, 1)].concat(),
        "Mana Confluence" => any(1, 1),
        "City of Brass" => any(1, 0), // (its trigger is counted for every tap)
        "Command Tower" => any(1, 0),
        "Ancient Tomb" => vec![made("CC", 2)],
        "City of Traitors" => vec![made("CC", 0)],
        "Golgari Rot Farm" => vec![made("BG", 0)],
        "Azorius Chancery" => vec![made("WU", 0)],
        "Lotus Field" => any(3, 0),
        "Gaea's Cradle" => vec![made(&"G".repeat(n), 0)],
        "Eye of Ugin" | "Maze of Ith" => vec![],
        "Sol Ring" => vec![made("CC", 0)],
        "Talisman of Progress" => vec![made("C", 0), made("W", 1), made("U", 1)],
        "Gilded Lotus" => any(3, 0),
        "Chromatic Lantern" | "Birds of Paradise" => any(1, 0),
        "Llanowar Elves" => vec![made("G", 0)],
        "Elves of Deep Shadow" => vec![made("B", 1)],
        "token" => vec![],
        _ => vec![],
    }
}

const BASICS: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
const CREATURES: [&str; 5] =
    ["Birds of Paradise", "Llanowar Elves", "Elves of Deep Shadow", "token", "Dryad of the Ilysian Grove"];

struct Board {
    lands: Vec<&'static str>,
    perms: Vec<&'static str>,
    life: i32,
}

impl Board {
    fn has(&self, n: &str) -> bool {
        self.lands.contains(&n) || self.perms.contains(&n)
    }

    /// the basic land types of land l
    fn types(&self, l: &str) -> String {
        if self.has("Blood Moon") && !BASICS.contains(&l) {
            return "R".into();
        }
        if self.has("Dryad of the Ilysian Grove") || self.has("Leyline of the Guildpact") {
            return "WUBRG".into();
        }
        let mut t = match l {
            "Swamp" => "B",
            "Forest" => "G",
            "Bayou" => "BG",
            "Underground Sea" => "UB",
            _ => "",
        }
        .to_string();
        if self.has("Urborg, Tomb of Yawgmoth") && !self.has("Blood Moon") {
            t.push('B');
        }
        if self.has("Yavimaya, Cradle of Growth") && !self.has("Blood Moon") {
            t.push('G');
        }
        t
    }

    /// every way each source can be tapped (Comprehensive Rules, from the Oracle text)
    fn taps(&self) -> Vec<(&'static str, Vec<Tap>)> {
        let n = self
            .perms
            .iter()
            .filter(|p| CREATURES.contains(p) || ["Nyxbloom Ancient", "Crypt Ghast"].contains(*p))
            .count();
        let any: Vec<Tap> = ["W", "U", "B", "R", "G"].iter().map(|c| made(c, 0)).collect();
        let mut out = vec![];
        for &l in &self.lands {
            let moon = self.has("Blood Moon") && !BASICS.contains(&l);
            let mut t = if moon { vec![made("R", 0)] } else { printed(l, n) };
            if !moon {
                if self.has("Chromatic Lantern")
                    || self.has("Dryad of the Ilysian Grove")
                    || self.has("Leyline of the Guildpact")
                {
                    t.extend(any.iter().copied());
                }
                if self.has("Urborg, Tomb of Yawgmoth") && !self.has("Blood Moon") {
                    t.push(made("B", 0));
                }
                if self.has("Yavimaya, Cradle of Growth") && !self.has("Blood Moon") {
                    t.push(made("G", 0));
                }
                if self.has("Damping Sphere") {
                    for x in &mut t {
                        if x.mana.iter().sum::<u32>() >= 2 {
                            x.mana = made("C", 0).mana;
                        }
                    }
                }
                if l == "City of Brass" {
                    t.iter_mut().for_each(|x| x.life += 1);
                }
            }
            out.push((l, t));
        }
        if self.has("Nyxbloom Ancient") {
            for x in out.iter_mut().flat_map(|o: &mut (&'static str, Vec<Tap>)| &mut o.1) {
                x.mana.iter_mut().for_each(|m| *m *= 3);
            }
        }
        for o in &mut out {
            let types = self.types(o.0);
            for card in ["Crypt Ghast", "Nissa, Who Shakes the World", "Mirari's Wake", "Zendikar Resurgent"] {
                if !self.has(card) {
                    continue;
                }
                let old = std::mem::take(&mut o.1);
                for x in old.into_iter().filter(|x| x.mana.iter().sum::<u32>() > 0) {
                    let adds: Vec<usize> = match card {
                        "Crypt Ghast" if types.contains('B') => vec![2],
                        "Nissa, Who Shakes the World" if types.contains('G') => vec![4],
                        "Crypt Ghast" | "Nissa, Who Shakes the World" => vec![],
                        _ => (0..6).filter(|&i| x.mana[i] > 0).collect(),
                    };
                    if adds.is_empty() {
                        o.1.push(x);
                    }
                    for i in adds {
                        let mut y = x;
                        y.mana[i] += 1;
                        o.1.push(y);
                    }
                }
            }
        }
        for &p in &self.perms {
            let mut t = printed(p, n);
            if self.has("Cryptolith Rite")
                && (CREATURES.contains(&p) || ["Nyxbloom Ancient", "Crypt Ghast"].contains(&p))
            {
                t.extend(any.iter().copied());
            }
            if self.has("Nyxbloom Ancient") {
                t.iter_mut().for_each(|x| x.mana.iter_mut().for_each(|m| *m *= 3));
            }
            out.push((p, t));
        }
        for o in &mut out {
            o.1.retain(|x| x.mana.iter().sum::<u32>() > 0);
            let mut keep: Vec<Tap> = vec![];
            o.1.sort_by_key(|x| x.life);
            for x in &o.1 {
                if !keep.iter().any(|k| k.mana == x.mana && k.life <= x.life) {
                    keep.push(*x);
                }
            }
            o.1 = keep;
        }
        out
    }

    /// every (mana, life) total P0 can reach
    fn reach(&self) -> Vec<(Mana, i32)> {
        let mut all: std::collections::HashSet<(Mana, i32)> = [([0; 6], 0)].into();
        for (_, t) in self.taps() {
            let mut next = all.clone();
            for (m, l) in &all {
                for x in &t {
                    let mut m2 = *m;
                    (0..6).for_each(|i| m2[i] += x.mana[i]);
                    if l + x.life < self.life {
                        next.insert((m2, l + x.life));
                    }
                }
            }
            all = next;
        }
        all.into_iter().collect()
    }

    /// the least life that pays this cost (None: it can't be paid)
    fn least(&self, reach: &[(Mana, i32)], generic: u32, pips: &str) -> Option<i32> {
        reach.iter().filter(|x| pays(&[**x], generic, pips)).map(|x| x.1).min()
    }

    fn build(&self) -> Game {
        let mut g = tbl();
        for p in &self.perms {
            if *p == "token" {
                token(&mut g, P0, 1);
            } else {
                perm(&mut g, P0, p);
            }
        }
        for l in &self.lands {
            lands(&mut g, P0, l, 1, false);
        }
        g.player_mut(P0).life = self.life;
        g
    }
}

fn pays(reach: &[(Mana, i32)], generic: u32, pips: &str) -> bool {
    let need = made(pips, 0).mana;
    let sum = generic + pips.len() as u32;
    reach.iter().any(|(m, _)| (0..6).all(|i| m[i] >= need[i]) && m.iter().sum::<u32>() >= sum)
}

fn costs() -> Vec<(u32, String)> {
    let mut pips = vec![String::new()];
    for a in 0..6 {
        pips.push(LETTERS[a].to_string());
        for b in a..6 {
            pips.push(format!("{}{}", LETTERS[a], LETTERS[b]));
            for c in b..6 {
                pips.push(format!("{}{}{}", LETTERS[a], LETTERS[b], LETTERS[c]));
            }
        }
    }
    (0..=4).flat_map(|n| pips.iter().map(move |p| (n, p.clone()))).filter(|c| c.0 > 0 || !c.1.is_empty()).collect()
}

const LANDS: [&str; 22] = [
    "Plains",
    "Island",
    "Swamp",
    "Mountain",
    "Forest",
    "Bayou",
    "Underground Sea",
    "Battlefield Forge",
    "Underground River",
    "Tarnished Citadel",
    "Grand Coliseum",
    "Mana Confluence",
    "City of Brass",
    "Command Tower",
    "Ancient Tomb",
    "City of Traitors",
    "Golgari Rot Farm",
    "Azorius Chancery",
    "Lotus Field",
    "Gaea's Cradle",
    "Eye of Ugin",
    "Maze of Ith",
];
const GLOBALS: [&str; 9] = [
    "Urborg, Tomb of Yawgmoth",
    "Yavimaya, Cradle of Growth",
    "Chromatic Lantern",
    "Dryad of the Ilysian Grove",
    "Leyline of the Guildpact",
    "Blood Moon",
    "Damping Sphere",
    "Nyxbloom Ancient",
    "Cryptolith Rite",
];
const PERMS: [&str; 7] = [
    "Sol Ring",
    "Talisman of Progress",
    "Gilded Lotus",
    "Birds of Paradise",
    "Llanowar Elves",
    "Elves of Deep Shadow",
    "token",
];

const BONUS: [&str; 4] = ["Crypt Ghast", "Nissa, Who Shakes the World", "Mirari's Wake", "Zendikar Resurgent"];

fn random_board(r: &mut sim_core::rng::Rng, globals: u64, bonus: bool) -> Board {
    let mut b = Board { lands: vec![], perms: vec![], life: [1, 2, 3, 40][r.below(4) as usize] };
    for _ in 0..globals {
        let x = GLOBALS[r.below(9) as usize];
        if b.has(x) {
            continue;
        }
        if x.contains(", ") { b.lands.push(x) } else { b.perms.push(x) }
    }
    for _ in 0..1 + r.below(3) {
        b.lands.push(LANDS[r.below(22) as usize])
    }
    for _ in 0..r.below(3) {
        b.perms.push(PERMS[r.below(7) as usize])
    }
    if bonus {
        b.perms.push(BONUS[r.below(4) as usize]);
    }
    r.shuffle(&mut b.lands);
    if b.has("Damping Sphere") && b.has("Nyxbloom Ancient") {
        b.perms.retain(|p| *p != "Damping Sphere")
    }
    b
}

// ================================================================== helpers
fn board(life: i32, lands: &[&'static str], perms: &[&'static str]) -> Board {
    Board { lands: lands.to_vec(), perms: perms.to_vec(), life }
}

fn person(g: &mut Game) {
    seat(g, P0, vec![]);
}

fn land(g: &mut Game, name: &str) -> PermId {
    lands(g, P0, name, 1, false)[0]
}

fn can(g: &Game, generic: u32, pips: &str) -> bool {
    can_pay(g, P0, generic, pips, false)
}

fn life(g: &Game) -> i32 {
    g.player(P0).life
}

fn on_lands(g: &Game, p: PlayerId, name: &str) -> usize {
    g.player(p).lands.iter().filter(|&&l| g.perm(l).name == name).count()
}

/// Aura `name` of P0's on land l (a throwaway Forest and Sol Ring give it a host to enter on)
fn aura(g: &mut Game, name: &str, l: PermId) -> PermId {
    let spare = lands(g, P0, "Forest", 1, true)[0];
    let ring = perm(g, P0, "Sol Ring");
    let a = perm(g, P0, name);
    g.perm_mut(a).attached = Some(l);
    sim_core::engine::turn::remove_land(g, P0, spare, None);
    g.player_mut(P0).perms.retain(|&m| m != ring);
    g.perm_mut(ring).on_bf = false;
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    a
}

/// P0's turn from its first main phase on, no land drop left
fn rest_of_turn(g: &mut Game) {
    g.player_mut(P0).land_turn = g.player(P0).turns as i32;
    sim_core::engine::turn::continue_turn(g, P0, Step::Main1).unwrap();
}

/// every cost the board can pay and the engine refuses
fn refused(b: &Board, costs: &[(u32, String)]) -> Vec<String> {
    let (g, reach) = (b.build(), b.reach());
    costs
        .iter()
        .filter(|(n, p)| pays(&reach, *n, p) && !can(&g, *n, p))
        .map(|(n, p)| format!("life {} {:?} {:?}: {{{n}}}{p}", b.life, b.lands, b.perms))
        .collect()
}

fn all_payable(cases: &[(Board, u32, &str)]) {
    let bad: Vec<String> = cases
        .iter()
        .flat_map(|(b, n, p)| {
            assert!(pays(&b.reach(), *n, p), "the test itself: {:?} {:?} {{{n}}}{p}", b.lands, b.perms);
            refused(b, &[(*n, p.to_string())])
        })
        .collect();
    assert!(bad.is_empty(), "payable, refused:\n{}", bad.join("\n"));
}

// ================================================================== 1. planning, payment and total against brute force
/// Without bonus cards the AI is never told it can pay what it can't, a planned payment always works, never kills it, and
/// the total is right wherever life is no limit
#[test]
fn a_cost_the_ai_accepts_can_be_paid_and_never_kills_it() {
    let costs = costs();
    for globals in 0..3 {
        let mut r = sim_core::rng::Rng::named("adv3");
        for _ in 0..250 {
            let b = random_board(&mut r, globals, false);
            let (g, reach) = (b.build(), b.reach());
            let what = format!("life {} {:?} {:?}", b.life, b.lands, b.perms);
            for (n, p) in costs.iter().filter(|(n, p)| can(&g, *n, p)) {
                assert!(pays(&reach, *n, p), "{what}: {{{n}}}{p} can't be paid");
                let mut h = b.build();
                assert!(pay(&mut h, P0, *n, p, false).unwrap(), "{what}: {{{n}}}{p} planned, not paid");
                assert!(life(&h) > 0, "{what}: {{{n}}}{p} killed the AI");
            }
            if b.life == 40 {
                let max = reach.iter().map(|x| x.0.iter().sum::<u32>()).max().unwrap();
                assert_eq!(total_mana(&g, P0, false), max, "{what}");
            }
        }
    }
}

#[test]
#[ignore = "adv: the greedy planner refuses costs the board can pay, open"]
fn the_ai_can_pay_every_payable_cost_on_random_boards() {
    let costs = costs();
    let mut bad = vec![];
    for globals in 0..3 {
        let mut r = sim_core::rng::Rng::named("adv3");
        for _ in 0..250 {
            bad.extend(refused(&random_board(&mut r, globals, false), &costs));
        }
    }
    assert!(bad.is_empty(), "{} payable costs refused, as {}", bad.len(), bad[..bad.len().min(5)].join(" | "));
}

/// The sort by "painless" and "lent" comes before how many mana the tap gives
#[test]
#[ignore = "adv: a painless source or a lent colour is taken though the payment then fails, open"]
fn a_painless_or_lent_choice_does_not_make_a_cost_unpayable() {
    all_payable(&[
        (board(40, &["Mana Confluence"], &["Gilded Lotus"]), 0, "BGG"),
        (board(40, &["Golgari Rot Farm", "Ancient Tomb"], &["Chromatic Lantern"]), 1, "UUG"),
        (board(3, &["City of Brass", "City of Traitors"], &["Leyline of the Guildpact"]), 2, "W"),
        (board(3, &["Bayou", "Golgari Rot Farm"], &["Chromatic Lantern"]), 1, "BRR"),
        (board(2, &["Grand Coliseum", "Mana Confluence"], &[]), 1, "R"),
        (board(2, &["Yavimaya, Cradle of Growth", "Azorius Chancery"], &["Leyline of the Guildpact"]), 1, "WB"),
        (board(2, &["Underground River", "Mana Confluence"], &[]), 1, "U"),
        (board(40, &["Mountain", "Underground River"], &["Birds of Paradise"]), 0, "BRR"),
        (board(40, &["Command Tower", "Island", "Mountain"], &["Elves of Deep Shadow"]), 0, "BRR"),
    ]);
}

#[test]
#[ignore = "adv: a source of one colour more is not kept for the colour only it makes, open"]
fn a_source_is_kept_for_the_colour_only_it_makes() {
    all_payable(&[
        (board(40, &["Bayou"], &["Gilded Lotus"]), 0, "BBG"),
        (board(40, &["Bayou", "Golgari Rot Farm"], &[]), 0, "BGG"),
        (board(40, &["Command Tower", "City of Traitors", "Yavimaya, Cradle of Growth"], &[]), 2, "GG"),
        (board(40, &["Ancient Tomb", "Yavimaya, Cradle of Growth", "Bayou"], &["Sol Ring"]), 4, "GG"),
        (board(40, &["Urborg, Tomb of Yawgmoth", "City of Brass", "Azorius Chancery"], &[]), 2, "BB"),
    ]);
}

#[test]
#[ignore = "adv: the answer depends on the order the lands came in, open"]
fn can_pay_does_not_depend_on_the_order_of_the_lands() {
    let costs = costs();
    let mut r = sim_core::rng::Rng::named("adv3 order");
    let mut bad = vec![];
    for i in 0..600 {
        let mut b = random_board(&mut r, i % 3, false);
        let a = b.build();
        b.lands.reverse();
        let z = b.build();
        for (n, p) in costs.iter().filter(|(n, p)| can(&a, *n, p) != can(&z, *n, p)) {
            bad.push(format!("life {} {:?} (reversed) {:?}: {{{n}}}{p}", b.life, b.lands, b.perms));
        }
    }
    assert!(bad.is_empty(), "{} costs, as {}", bad.len(), bad[..bad.len().min(6)].join(" | "));
}

/// Life lost by the payment, against the least the board allows
#[test]
#[ignore = "adv: the AI pays life or takes damage a painless payment would spare, open"]
fn the_ai_takes_the_painless_payment() {
    let mut bad = vec![];
    for (b, n, p) in [
        (board(40, &["Golgari Rot Farm", "Ancient Tomb"], &["Chromatic Lantern"]), 2, "WW"),
        (board(3, &["Azorius Chancery", "Plains", "Ancient Tomb"], &["Dryad of the Ilysian Grove"]), 2, "BG"),
        (board(3, &["City of Brass", "Underground River"], &["Damping Sphere", "Elves of Deep Shadow"]), 1, "U"),
        (board(40, &["Grand Coliseum", "Mana Confluence", "Eye of Ugin"], &[]), 1, "U"),
    ] {
        let least = b.least(&b.reach(), n, p).unwrap();
        let mut g = b.build();
        assert!(pay(&mut g, P0, n, p, false).unwrap());
        if b.life - life(&g) > least {
            bad.push(format!("{:?} {:?} {{{n}}}{p}: {} life, {least} would do", b.lands, b.perms, b.life - life(&g)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "adv: total_mana adds sources whose life costs can't be paid together, open"]
fn total_mana_counts_only_what_the_life_total_allows() {
    for (b, most) in [
        (board(2, &["Mana Confluence", "Mana Confluence", "Mana Confluence", "Swamp"], &[]), 2),
        (board(3, &["Ancient Tomb", "Ancient Tomb"], &[]), 2),
        (board(2, &[], &["Elves of Deep Shadow", "Elves of Deep Shadow"]), 1),
    ] {
        let g = b.build();
        assert!(can(&g, most, "") && !can(&g, most + 1, ""), "{:?}", b.lands);
        assert_eq!(total_mana(&g, P0, false), most, "life {} {:?} {:?}", b.life, b.lands, b.perms);
    }
}

/// Grand Coliseum: "{T}: Add {C}. {T}: Add one mana of any color. This land deals 1 damage to you."
#[test]
#[ignore = "adv: Grand Coliseum has no {C} ability for the AI or a person, open"]
fn grand_coliseum_makes_colourless() {
    let mut g = tbl();
    land(&mut g, "Grand Coliseum");
    let ai = can(&g, 0, "C");
    person(&mut g);
    let told = tap(&mut g, P0, 0, Some('C')).unwrap();
    assert!(ai && told.is_none() && pool_text(&g, P0) == "{C}", "AI {ai}, person {told:?}");
}

#[test]
#[ignore = "adv: a Talisman's {C} does not pay a {C} pip, open"]
fn a_talisman_pays_a_colourless_pip() {
    let mut g = tbl();
    perm(&mut g, P0, "Talisman of Progress");
    assert!(can(&g, 0, "C"));
}

// ================================================================== the cards that have a mana ability of another kind
#[test]
fn coffers_and_the_one_use_artifacts_pay_what_they_make() {
    // Cabal Coffers with four Swamps, {2} from two of them: {B}{B}{B}{B} and two Swamps left
    let mut g = tbl();
    land(&mut g, "Cabal Coffers");
    lands(&mut g, P0, "Swamp", 4, false);
    assert!(can(&g, 3, "BBB") && !can(&g, 0, "BBBBBBB"), "{:?}", mana_units(&g, P0, false));
    assert!(pay(&mut g, P0, 3, "BBB", false).unwrap());
    // no Swamp: Coffers makes nothing, and with Urborg it is itself a Swamp
    let mut g = tbl();
    land(&mut g, "Cabal Coffers");
    lands(&mut g, P0, "Forest", 2, false);
    assert_eq!(total_mana(&g, P0, false), 2);
    for (name, n) in [("Lotus Petal", 1), ("Lion's Eye Diamond", 0)] {
        let mut g = tbl();
        perm(&mut g, P0, name);
        assert_eq!(total_mana(&g, P0, false), n, "{name}");
        if n == 1 {
            assert!(can(&g, 0, "U") && !can(&g, 0, "C"), "{name}");
            assert!(pay(&mut g, P0, 0, "U", false).unwrap());
            assert!(perms_named(&g, P0, name).is_empty(), "{name} is sacrificed");
        }
    }
    let mut g = tbl();
    perm(&mut g, P0, "Mox Amber");
    assert_eq!(total_mana(&g, P0, false), 0, "no legendary creature");
}

/// Emrakul's grant ("{T}: Add {C}{C}") beside the land's own ability and a lent one: one tap, one of them
#[test]
fn a_granted_land_taps_for_one_ability() {
    for (name, extra) in [("Bayou", None), ("Golgari Rot Farm", None), ("Ancient Tomb", Some("Chromatic Lantern"))] {
        let mut g = tbl();
        let l = land(&mut g, name);
        g.perm_mut(l).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
        if let Some(x) = extra {
            let m = perm(&mut g, P0, x);
            g.perm_mut(m).tapped = true;
        }
        assert!(can(&g, 0, "CC"), "{name}");
        assert!(!can(&g, 0, "CCC") && !can(&g, 1, "CG") && !can(&g, 3, ""), "{name}: one ability only");
        assert_eq!(total_mana(&g, P0, false), 2, "{name}");
    }
}

// ================================================================== 7. bonus mana has its own colour
/// (board, pips that can be paid, pips that can't)
fn pips_of(what: &str, g: &Game, yes: &[&str], no: &[&str], bad: &mut Vec<String>) {
    bad.extend(yes.iter().filter(|p| !can(g, 0, p)).map(|p| format!("{what}: {p} refused")));
    bad.extend(no.iter().filter(|p| can(g, 0, p)).map(|p| format!("{what}: {p} allowed")));
}

#[test]
#[ignore = "adv: bonus mana takes any colour of the land it is added to, open"]
fn bonus_mana_has_the_colour_its_card_says() {
    let mut bad = vec![];
    for (l, extra, yes, no) in [
        ("Command Tower", "Mirari's Wake", ["UU", "GG"], ["UB", "WG"]),
        ("Bayou", "Zendikar Resurgent", ["BB", "GG"], ["BG", "UU"]),
        ("Underground Sea", "Crypt Ghast", ["UB", "BB"], ["UU", "GG"]),
        ("Bayou", "Nissa, Who Shakes the World", ["BG", "GG"], ["BB", "UU"]),
    ] {
        let mut g = tbl();
        land(&mut g, l);
        perm(&mut g, P0, extra);
        pips_of(&format!("{l} + {extra}"), &g, &yes, &no, &mut bad);
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Kinnan: "Whenever you tap a nonland permanent for mana, add one mana of any type that permanent produced"
#[test]
fn kinnans_extra_mana_is_of_the_type_produced() {
    let mut bad = vec![];
    let mut g = tbl();
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    perm(&mut g, P0, "Birds of Paradise");
    pips_of("Birds + Kinnan", &g, &["UU", "BB"], &["UB", "WG"], &mut bad);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn land_auras_add_mana_of_their_own_colour() {
    let mut bad = vec![];
    let mut g = tbl();
    let l = land(&mut g, "Island");
    aura(&mut g, "Wild Growth", l);
    pips_of("Island + Wild Growth", &g, &["UG"], &["UU", "GG", "UB"], &mut bad);
    let mut g = tbl();
    let l = land(&mut g, "Command Tower");
    aura(&mut g, "Overgrowth", l);
    pips_of("Command Tower + Overgrowth", &g, &["UGG", "GGG"], &["UBG", "UUG"], &mut bad);
    let mut g = tbl();
    let l = land(&mut g, "Forest");
    aura(&mut g, "Fertile Ground", l);
    pips_of("Forest + Fertile Ground", &g, &["UG", "GG"], &["UU", "UB"], &mut bad);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Damping Sphere replaces what the land makes ({C} for two or more mana); the triggered extra mana is separate, and
/// Nyxbloom Ancient triples only what the permanent makes
#[test]
#[ignore = "adv: bonus mana is added before Damping Sphere and Nyxbloom Ancient look, open"]
fn bonus_mana_is_not_part_of_what_the_land_produced() {
    let mut bad = vec![];
    for (extra, most) in [("Damping Sphere", 2), ("Nyxbloom Ancient", 4)] {
        for (l, bonus) in [("Swamp", "Crypt Ghast"), ("Forest", "Mirari's Wake")] {
            let mut g = tbl();
            land(&mut g, l);
            perm(&mut g, P0, bonus);
            perm(&mut g, P0, extra);
            let n = total_mana(&g, P0, false);
            if n != most {
                bad.push(format!("{l} + {bonus} + {extra}: {n}, not {most}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "adv: a Dryad of the Ilysian Grove land is not a Swamp or Forest for Crypt Ghast and Nissa, open"]
fn the_dryads_lands_are_swamps_and_forests_for_the_bonus() {
    for bonus in ["Crypt Ghast", "Nissa, Who Shakes the World"] {
        let mut g = tbl();
        land(&mut g, "Island");
        perm(&mut g, P0, "Dryad of the Ilysian Grove");
        let c = perm(&mut g, P0, bonus);
        g.perm_mut(c).tapped = true;
        assert_eq!(total_mana(&g, P0, false), 2, "{bonus}");
    }
}

// ================================================================== 2. life
/// Bloodletter of Aclazotz: "If an opponent would lose life during your turn, they lose twice that much life instead";
/// Gisela doubles damage to its controller's opponents
#[test]
#[ignore = "adv: the life check does not know doubled damage or life loss, so the AI kills itself, open"]
fn the_ai_does_not_die_to_a_doubled_life_cost() {
    let mut g = tbl();
    land(&mut g, "Ancient Tomb");
    perm(&mut g, P1, "Gisela, Blade of Goldnight");
    g.player_mut(P0).life = 3;
    pay(&mut g, P0, 2, "", false).unwrap();
    let gisela = life(&g);
    let mut g = tbl();
    land(&mut g, "Mana Confluence");
    perm(&mut g, P1, "Bloodletter of Aclazotz");
    g.active = Some(P1);
    g.player_mut(P0).life = 2;
    pay(&mut g, P0, 0, "U", false).unwrap();
    assert!(gisela > 0 && life(&g) > 0, "life {gisela} (Gisela, Tomb), {} (Bloodletter, Confluence)", life(&g));
}

/// Glacial Chasm: "Prevent all damage that would be dealt to you": a source that deals damage is free
#[test]
#[ignore = "adv: prevented damage still counts as a life cost, open"]
fn prevented_damage_is_no_cost() {
    let mut bad = vec![];
    for (l, n, p) in [("Ancient Tomb", 2, ""), ("City of Brass", 0, "U"), ("Tarnished Citadel", 0, "U")] {
        let mut g = tbl();
        land(&mut g, "Glacial Chasm");
        land(&mut g, l);
        g.player_mut(P0).life = 1;
        if !can(&g, n, p) {
            bad.push(l);
        }
    }
    assert!(bad.is_empty(), "refused at 1 life behind Glacial Chasm: {bad:?}");
}

/// ... while Mana Confluence's life is a cost, which nothing prevents
#[test]
fn glacial_chasm_does_not_prevent_a_life_payment() {
    let mut g = tbl();
    land(&mut g, "Glacial Chasm");
    land(&mut g, "Mana Confluence");
    assert!(pay(&mut g, P0, 0, "U", false).unwrap());
    assert_eq!(life(&g), 39);
    g.player_mut(P0).life = 1;
    let l = g.player(P0).lands[1];
    g.perm_mut(l).tapped = false;
    assert!(!can(&g, 0, "U"));
}

/// Arcane Omens' converge plan picks its sources itself (kefka.rs `converge_plan`), with no life check
#[test]
#[ignore = "adv: Arcane Omens' own payment plan has no life check and kills the AI, open"]
fn arcane_omens_does_not_pay_the_ai_to_death() {
    let mut g = tbl();
    lands(&mut g, P0, "Swamp", 5, false);
    land(&mut g, "Mana Confluence");
    land(&mut g, "City of Brass");
    hand(&mut g, P0, &["Arcane Omens"]);
    hand(&mut g, P1, &["Island", "Island", "Sol Ring"]);
    g.player_mut(P0).life = 2;
    let opts = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    let o = opts.iter().find(|o| o.label.contains("Arcane Omens")).expect("offered");
    let _ = sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap());
    assert!(life(&g) > 0, "{}: life {}", o.label, life(&g));
}

// ================================================================== 3. lands put in by an effect
/// Each land of the data, put in by an effect and played, on three boards: tapped or not alike
#[test]
fn a_land_put_in_by_an_effect_enters_as_a_played_one() {
    let names: Vec<String> = tbl().db.iter().filter(|c| c.land && !c.creature).map(|c| c.name.to_string()).collect();
    assert!(names.len() > 100, "{}", names.len());
    let mut bad = vec![];
    for name in &names {
        for (base, n) in [("Forest", 0), ("Island", 2), ("Swamp", 5)] {
            let one = |played: bool| {
                let mut g = tbl();
                lands(&mut g, P0, base, n, true);
                let c = take(&mut g, P0, name);
                if played {
                    sim_core::engine::turn::play_land_card(&mut g, P0, c, "plays").unwrap();
                } else {
                    sim_core::impls::yoshimaru_p7::land_enters(&mut g, P0, c).unwrap();
                }
                (g.perms.last().map(|l| (l.name.to_string(), l.tapped)), life(&g))
            };
            let (a, b) = (one(true), one(false));
            if a != b {
                bad.push(format!("{name} beside {n} {base}: played {a:?}, put {b:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A person whose Coiling Oracle finds a shock land is asked about the 2 life
#[test]
fn a_person_chooses_for_a_shock_land_put_in_by_an_effect() {
    for (pays, tapped, left) in [(true, false, 38), (false, true, 40)] {
        let mut g = tbl();
        let c = take(&mut g, P0, "Breeding Pool");
        g.player_mut(P0).library.push(c);
        let answer = move || -> F {
            Box::new(move |r| match (r.prompt.contains("pay 2 life"), pays) {
                (true, true) => Answer::Pick(0),  // "yes"
                (true, false) => Answer::Pick(1), // "no"
                _ => Answer::Action(json!({"do": "pass"})),
            })
        };
        let h = seat(&mut g, P0, (0..6).map(|_| answer()).collect());
        perm(&mut g, P0, "Coiling Oracle");
        drop(h);
        let l = g.player(P0).lands[0];
        assert_eq!((g.perm(l).tapped, life(&g)), (tapped, left));
    }
}

/// Coiling Oracle's land enters: "When this land enters, return a land you control to its owner's hand" is not only for
/// a land drop (`put_land` + `landfall` run neither `land_etb` nor the bounce and Chasm part of `land_arrives`)
#[test]
#[ignore = "adv: Coiling Oracle, Crop Rotation and Citadel lands skip their own enters abilities, open"]
fn a_land_put_in_by_an_effect_has_its_enters_ability() {
    let mut bad = vec![];
    for (name, left, hand_n, gy_n) in [("Simic Growth Chamber", 2, 1, 0), ("Lotus Field", 1, 0, 2)] {
        let mut g = tbl();
        lands(&mut g, P0, "Forest", 2, true);
        let c = take(&mut g, P0, name);
        g.player_mut(P0).library.push(c);
        perm(&mut g, P0, "Coiling Oracle");
        let p = g.player(P0);
        if (p.lands.len(), p.hand.len(), p.gy.len()) != (left, hand_n, gy_n) {
            bad.push(format!(
                "Oracle, {name}: {} lands, {} in hand, {} in graveyard",
                p.lands.len(),
                p.hand.len(),
                p.gy.len()
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Bolas's Citadel plays the land: its enters ability triggers and City of Traitors is sacrificed
#[test]
#[ignore = "adv: a land played with Bolas's Citadel skips its enters ability and City of Traitors, open"]
fn a_land_played_with_bolass_citadel_is_a_played_land() {
    let mut g = tbl();
    perm(&mut g, P0, "Bolas's Citadel");
    land(&mut g, "City of Traitors");
    let c = take(&mut g, P0, "Simic Growth Chamber");
    g.player_mut(P0).library.push(c);
    let opts = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    let o = opts.iter().find(|o| o.label.starts_with("Citadel: play")).expect("offered");
    sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap();
    assert_eq!(on_lands(&g, P0, "City of Traitors"), 0, "sacrificed as another land was played");
}

/// Talon Gates of Madara put in with its {4} ability under an opponent's Thalia, Heretic Cathar ("nonbasic lands your
/// opponents control enter tapped")
#[test]
#[ignore = "adv: Talon Gates of Madara enters untapped past Thalia, Heretic Cathar, open"]
fn talon_gates_enters_tapped_under_thalia() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 4, false);
    perm(&mut g, P1, "Thalia, Heretic Cathar");
    perm(&mut g, P1, "Craterhoof Behemoth"); // what its enters ability phases out
    hand(&mut g, P0, &["Talon Gates of Madara"]);
    g.player_mut(P0).land_turn = g.player(P0).turns as i32;
    g.player_mut(P0).lands_played = 1;
    let opts = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    let o = opts.iter().find(|o| o.label.contains("Talon Gates")).expect("offered");
    sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap();
    let l = g.player(P0).lands.iter().copied().find(|&l| g.perm(l).name == "Talon Gates of Madara").expect("put in");
    assert!(g.perm(l).tapped);
}

// ================================================================== 4. animated lands
#[test]
fn an_animated_land_taps_once_and_goes_back() {
    let mut g = tbl();
    let l = land(&mut g, "Mutavault");
    land(&mut g, "Urborg, Tomb of Yawgmoth");
    let m = sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    assert_eq!(total_mana(&g, P0, false), 2);
    assert!(can(&g, 0, "BB"), "a Swamp under Urborg");
    g.perm_mut(m).tapped = true;
    assert_eq!(total_mana(&g, P0, false), 1, "tapped to attack");
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    assert_eq!((g.player(P0).lands.len(), total_mana(&g, P0, false)), (2, 1), "still tapped");
    // one that came in this turn is summoning sick
    let mut g = tbl();
    let c = take(&mut g, P0, "Mutavault");
    let l = g.add_land(P0, c, false);
    sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    assert_eq!(total_mana(&g, P0, false), 0);
}

#[test]
#[ignore = "adv: Cabal Coffers does not count an animated land that is a Swamp, open"]
fn an_animated_swamp_still_counts_for_cabal_coffers() {
    let mut g = tbl();
    land(&mut g, "Cabal Coffers");
    let m = land(&mut g, "Mutavault");
    lands(&mut g, P0, "Swamp", 3, false);
    land(&mut g, "Urborg, Tomb of Yawgmoth");
    let before = total_mana(&g, P0, false);
    sim_core::impls::lands::animate(&mut g, P0, m, 2, 2, &[], false);
    assert_eq!(total_mana(&g, P0, false), before);
}

// ================================================================== 5. the attack penalty
/// Four 2/2 creatures against 4 life and one blocker: three get through for 6
#[test]
#[ignore = "adv: a lethal attack past a chump blocker is not seen, and its attackers are tapped, open"]
fn a_lethal_attack_past_one_blocker_is_not_tapped_away() {
    let left = |spell: bool| {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        for _ in 0..4 {
            token(&mut g, P0, 2);
        }
        token(&mut g, P1, 1);
        token(&mut g, P2, 9);
        token(&mut g, P2, 9);
        g.player_mut(P1).life = 4;
        if spell {
            hand(&mut g, P0, &["Archon of Emeria"]);
        }
        rest_of_turn(&mut g);
        g.player(P1).alive
    };
    assert!(!left(false), "the attack kills P1");
    assert!(!left(true), "a castable Archon of Emeria must not cost the kill");
}

/// 22 commander damage kills at any life total
#[test]
#[ignore = "adv: a commander-damage kill is not seen, and the commander is tapped for mana, open"]
fn a_lethal_commander_attack_is_not_tapped_away() {
    let left = |spell: bool| {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        set_commander(&mut g, P0, "Archon of Emeria");
        g.player_mut(P0).cmd_in_zone = false;
        let m = perm(&mut g, P0, "Archon of Emeria");
        g.perm_mut(m).is_cmd = true;
        g.perm_mut(m).plus = 20;
        if spell {
            hand(&mut g, P0, &["Llanowar Elves"]);
        }
        rest_of_turn(&mut g);
        g.player(P1).alive && g.player(P2).alive
    };
    assert!(!left(false), "the attack kills");
    assert!(!left(true), "a castable Llanowar Elves must not cost the kill");
}

#[test]
#[ignore = "adv: a lethal infect attack is not seen, and the attacker is tapped for mana, open"]
fn a_lethal_infect_attack_is_not_tapped_away() {
    let left = |spell: bool| {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        perm(&mut g, P0, "Blightsteel Colossus");
        if spell {
            hand(&mut g, P0, &["Llanowar Elves"]);
        }
        rest_of_turn(&mut g);
        g.player(P1).alive && g.player(P2).alive
    };
    assert!(!left(false), "11 infect damage kills");
    assert!(!left(true), "a castable Llanowar Elves must not cost the kill");
}

/// Propaganda: two attackers cost {4}; the lands must not be spent on Birds of Paradise first
#[test]
#[ignore = "adv: the mana for the attack tax of a lethal attack is spent on another play, open"]
fn the_attack_tax_of_a_lethal_attack_is_kept() {
    let left = |spell: bool| {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        lands(&mut g, P0, "Forest", 4, false);
        token(&mut g, P0, 5);
        token(&mut g, P0, 5);
        perm(&mut g, P1, "Propaganda");
        g.player_mut(P1).life = 10;
        token(&mut g, P2, 9);
        if spell {
            hand(&mut g, P0, &["Archon of Emeria", "Birds of Paradise"]);
        }
        rest_of_turn(&mut g);
        g.player(P1).alive
    };
    assert!(!left(false), "the taxed attack kills P1");
    assert!(!left(true), "castable Archon of Emeria and Birds of Paradise must not cost the kill");
}

/// Four 2/2 creatures against two opponents at 4 life each and no blockers: two attackers at each win the game. (Combat
/// itself, not the attack penalty: the AI sends everything at one player.)
#[test]
#[ignore = "adv: the AI does not split an attack that would kill both opponents, open"]
fn an_attack_that_can_kill_both_opponents_is_split() {
    let mut g = tbl();
    for _ in 0..4 {
        token(&mut g, P0, 2);
    }
    g.player_mut(P1).life = 4;
    g.player_mut(P2).life = 4;
    rest_of_turn(&mut g);
    assert_eq!([P1, P2].iter().filter(|&&q| g.player(q).alive).count(), 0);
}

/// Arcane Omens is a plan action (`omens_hand`), and those are never marked down, combo or not
#[test]
#[ignore = "adv: an ordinary play offered as a plan action is never marked down for a lethal attack, open"]
fn a_plan_action_that_is_no_combo_does_not_tap_a_lethal_attack_away() {
    let left = |spell: bool| {
        let mut g = tbl();
        perm(&mut g, P0, "Cryptolith Rite");
        for _ in 0..6 {
            token(&mut g, P0, 3);
        }
        g.player_mut(P1).life = 18;
        if spell {
            hand(&mut g, P0, &["Arcane Omens"]);
            hand(&mut g, P1, &["Island", "Island", "Sol Ring", "Brainstorm"]);
        }
        rest_of_turn(&mut g);
        g.player(P1).alive
    };
    assert!(!left(false), "the attack kills P1");
    assert!(!left(true), "a castable Arcane Omens must not cost the kill");
}

/// Craterhoof Behemoth paid by some of the attackers: how many opponents the turn kills must not drop
#[test]
fn craterhoof_paid_by_attackers_kills_no_fewer() {
    for p1 in [4, 9, 12] {
        for p2 in [6, 12, 20, 40] {
            let dead = |hoof: bool| {
                let mut g = tbl();
                perm(&mut g, P0, "Cryptolith Rite");
                lands(&mut g, P0, "Forest", 4, false);
                for _ in 0..12 {
                    token(&mut g, P0, 1);
                }
                if hoof {
                    hand(&mut g, P0, &["Craterhoof Behemoth"]);
                }
                g.player_mut(P1).life = p1;
                g.player_mut(P2).life = p2;
                rest_of_turn(&mut g);
                [P1, P2].iter().filter(|&&q| !g.player(q).alive).count()
            };
            let (without, with) = (dead(false), dead(true));
            assert!(with >= without, "P1 {p1}, P2 {p2}: {without} without Craterhoof, {with} with it");
        }
    }
}

// ================================================================== 6. a person's page and automatic payments
/// Every colour a source offers makes mana the card can make, for its cost, and nothing it can make is missing
/// (Grand Coliseum and a pain land under Blood Moon have tests of their own)
#[test]
fn a_persons_sources_offer_what_the_cards_make() {
    for globals in 0..2 {
        let mut r = sim_core::rng::Rng::named("adv3p");
        for _ in 0..150 {
            let b = random_board(&mut r, globals, false);
            if b.has("Grand Coliseum") || b.has("Blood Moon") {
                continue;
            }
            let mut g = b.build();
            person(&mut g);
            let what = format!("life {} {:?} {:?}", b.life, b.lands, b.perms);
            for (name, t) in b.taps() {
                for (i, s) in sources(&g, P0).iter().enumerate().filter(|x| x.1.name == name) {
                    for c in s.colours.chars() {
                        let mut h = b.build();
                        person(&mut h);
                        let id = sources(&h, P0)[i].id as i64;
                        assert_eq!(tap(&mut h, P0, id, Some(c)).unwrap(), None, "{what}: {name} offers {c}");
                        let m = &h.player(P0).pool.m;
                        let got = Tap { mana: [m[0], m[1], m[2], m[3], m[4], m[5]], life: b.life - life(&h) };
                        assert!(t.contains(&got), "{what}: {name} for {c} made {got:?}");
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "adv: a pain land under Blood Moon still offers a person {C}, open"]
fn a_pain_land_under_blood_moon_is_a_mountain() {
    let mut g = tbl();
    land(&mut g, "Battlefield Forge");
    perm(&mut g, P1, "Blood Moon");
    person(&mut g);
    let _ = tap(&mut g, P0, 0, Some('C'));
    assert_ne!(pool_text(&g, P0), "{C}");
}

/// The ability another card lends has no restriction: Leyline and Cryptolith Rite give "{T}: Add one mana of any color"
#[test]
#[ignore = "adv: a colour lent to a restricted source keeps the source's restriction for a person, open"]
fn a_lent_colour_is_not_restricted() {
    let mut bad = vec![];
    for name in ["Secluded Courtyard", "Rivaz of the Claw"] {
        let build = || {
            let mut g = tbl();
            if name == "Rivaz of the Claw" {
                perm(&mut g, P0, name);
                perm(&mut g, P0, "Cryptolith Rite");
            } else {
                let l = land(&mut g, name);
                g.perm_mut(l).data.set(DataKey::Ctype, Val::Str("elf"));
                perm(&mut g, P0, "Leyline of the Guildpact");
            }
            person(&mut g);
            g
        };
        let n = sources(&build(), P0).len();
        let free = (0..n).any(|i| {
            let mut g = build();
            matches!(tap(&mut g, P0, i as i64, Some('U')), Ok(None)) && can(&g, 0, "U")
        });
        if !free {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "no unrestricted {{U}} offered for {bad:?}");
}

#[test]
#[ignore = "adv: a person's bonus mana has the land's colour, open"]
fn a_persons_bonus_mana_has_its_own_colour() {
    let mut bad = vec![];
    for (l, bonus, c, want) in
        [("Bayou", "Crypt Ghast", 'G', "BG"), ("Bayou", "Nissa, Who Shakes the World", 'B', "BG")]
    {
        let mut g = tbl();
        land(&mut g, l);
        perm(&mut g, P0, bonus);
        person(&mut g);
        assert_eq!(tap(&mut g, P0, 0, Some(c)).unwrap(), None);
        if !can(&g, 0, want) {
            bad.push(format!("{l} + {bonus} for {c}: {}", pool_text(&g, P0)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// An automatic payment (ward, a tax) at 1 life with a painless source untapped beside Mana Confluence
#[test]
#[ignore = "adv: a person's automatic payment takes the first source, though it is the painful one and kills them, open"]
fn an_automatic_payment_does_not_kill_when_a_painless_source_is_there() {
    let mut g = tbl();
    land(&mut g, "Mana Confluence");
    land(&mut g, "Underground Sea");
    g.player_mut(P0).life = 1;
    person(&mut g);
    assert!(can_tap_to_pay(&g, P0, 1, ""));
    assert!(tap_to_pay(&mut g, P0, 1, "").unwrap());
    assert_eq!(life(&g), 1, "the Sea pays it");
}

#[test]
#[ignore = "adv: the automatic payment says yes and then fails with the sources tapped, open"]
fn an_automatic_payment_that_is_offered_succeeds() {
    let mut g = tbl();
    for l in ["Tarnished Citadel", "Plains", "Mana Confluence"] {
        land(&mut g, l);
    }
    g.player_mut(P0).life = 1;
    person(&mut g);
    let said = can_tap_to_pay(&g, P0, 3, "");
    let did = tap_to_pay(&mut g, P0, 3, "").unwrap();
    assert_eq!(said, did);
}

#[test]
#[ignore = "adv: a person's automatic payment is refused though the sources can pay it, open"]
fn an_automatic_payment_finds_the_colours() {
    let mut bad = vec![];
    for (l, m, n, p) in
        [(vec!["Underground River", "Swamp"], None, 0, "BC"), (vec!["Command Tower"], Some("Gilded Lotus"), 0, "WWU")]
    {
        let mut g = tbl();
        for x in &l {
            land(&mut g, x);
        }
        if let Some(x) = m {
            perm(&mut g, P0, x);
        }
        person(&mut g);
        if !can_tap_to_pay(&g, P0, n, p) {
            bad.push(format!("{l:?} {m:?}: {{{n}}}{p}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// A cast given up keeps the mana already made, and the card
#[test]
fn a_cancelled_cast_leaves_the_mana_in_the_pool() {
    let mut g = tbl();
    land(&mut g, "Plains");
    token(&mut g, P1, 3);
    token(&mut g, P2, 3);
    hand(&mut g, P0, &["Swords to Plowshares"]);
    main(
        &mut g,
        P0,
        vec![
            act(json!({"do": "tap", "source": 0, "color": "W", "colour": "W"})),
            act(json!({"do": "cast", "card": 0})),
            cancel(),
        ],
    );
    assert_eq!((pool_text(&g, P0).as_str(), g.player(P0).hand.len()), ("{W}", 1));
}

// ================================================================== 9. looking ahead
/// Rating the main phase asks nobody, rolls nothing and leaves the payment context as it was
#[test]
fn rating_the_main_phase_leaves_the_game_alone() {
    let mut g = tbl();
    perm(&mut g, P0, "Cryptolith Rite");
    for n in ["Sisay, Weatherlight Captain", "Thrasios, Triton Hero", "Kinnan, Bonder Prodigy"] {
        perm(&mut g, P0, n);
    }
    for _ in 0..8 {
        token(&mut g, P0, 2);
    }
    g.player_mut(P1).life = 6;
    hand(&mut g, P0, &["Sol Ring", "Brainstorm", "Craterhoof Behemoth"]);
    let h = seat(&mut g, P1, vec![]);
    let state = |g: &Game| {
        (
            format!("{:?}", g.rng),
            g.players.iter().map(|p| (p.life, p.hand.clone(), p.library.clone(), p.gy.clone())).collect::<Vec<_>>(),
            g.perms.iter().map(|m| (m.tapped, m.on_bf)).collect::<Vec<_>>(),
        )
    };
    let before = state(&g);
    sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    assert!(before == state(&g));
    assert!(g.keep_untapped.is_empty() && g.pay_for.is_none());
    assert!(h.told().is_empty());
}
