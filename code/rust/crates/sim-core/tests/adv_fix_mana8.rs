//! Independent adversarial review of the eighth round of the mana set (fd70cec13..4fdf140b9). The oracle lists the mana
//! abilities of real cards from their Oracle texts and plays every order of activations; it reads nothing of the planner.
//! An ignored test is an open defect and fails with --ignored.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::combat::tap_sick;
use sim_core::engine::mana::{self, can_pay, pay, pay_spell, total_mana};
use sim_core::engine::pool::{Kind, Restr};
use sim_core::human::human;
use sim_core::human::mana as hm;
use sim_core::state::{DataKey, Step};
use std::collections::HashSet;
use std::sync::Arc;

fn board(ident: &str) -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
        let lib = card(&g, "Wastes");
        g.player_mut(p).library = vec![lib; 30];
    }
    g.player_mut(P0).ident = Colors::from_letters(ident);
    g.player_mut(P0).turns = 10;
    g.step = Step::Main1;
    g.active = Some(P0);
    g
}
fn on(g: &mut Game, name: &str) -> PermId {
    if g.db.get(card(g, name)).land { lands(g, P0, name, 1, false)[0] } else { perm(g, P0, name) }
}
fn with(ident: &str, names: &[&str]) -> Game {
    let mut g = board(ident);
    for n in names {
        on(&mut g, n);
    }
    g
}
fn mine(g: &Game) -> Vec<PermId> {
    let pl = g.player(P0);
    pl.lands.iter().chain(&pl.perms).copied().collect()
}
fn find(g: &Game, name: &str) -> PermId {
    mine(g).into_iter().find(|&m| g.perm(m).name == name).unwrap_or_else(|| panic!("no {name}"))
}
fn person(g: &mut Game) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(json!({"do": "pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

// ==================================================================================== the oracle
const SYM: &str = "WUBRGC";
type V = [u8; 6];
fn v(s: &str) -> V {
    let mut m = [0; 6];
    for c in s.chars() {
        m[SYM.find(c).unwrap()] += 1;
    }
    m
}
/// what else is on the battlefield
#[derive(Clone, Copy, Debug, Default)]
struct World {
    nyx: bool,
    kinnan: bool,
    wake: bool,
    sphere: bool,
    blood: bool,
    urborg: bool,
    yavimaya: bool,
    cub: bool,
    vitality: bool,
}
impl World {
    /// the permanents that make it so, the mana ones among them being P0's: (name, P0's?)
    fn cards(self) -> Vec<(&'static str, bool)> {
        [
            (self.nyx, "Nyxbloom Ancient", true),
            (self.kinnan, "Kinnan, Bonder Prodigy", true),
            (self.wake, "Mirari's Wake", true),
            (self.sphere, "Damping Sphere", false),
            (self.blood, "Blood Moon", false),
            (self.urborg, "Urborg, Tomb of Yawgmoth", false),
            (self.yavimaya, "Yavimaya, Cradle of Growth", false),
            (self.cub, "Badgermole Cub", true),
            (self.vitality, "Enduring Vitality", true),
        ]
        .into_iter()
        .filter(|x| x.0)
        .map(|x| (x.1, x.2))
        .collect()
    }
}
/// a mana ability: generic and coloured pips, damage (or life paid as a cost), what it adds
#[derive(Clone, Debug, Default)]
struct Ab {
    need: u8,
    pips: V,
    hurt: i32,
    pays_life: bool,
    out: V,
}
fn ab(out: &str) -> Ab {
    Ab { out: v(out), ..Ab::default() }
}
fn any() -> Vec<Ab> {
    ["W", "U", "B", "R", "G"].map(ab).to_vec()
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    Mana,
    /// {G}, {T}: untap target Elf
    Lodge,
    /// {1}, {T}: untap target artifact
    Key,
    /// {T}, tap an untapped creature: one mana of any color
    Drum,
}
struct Card {
    land: bool,
    basic: bool,
    creature: bool,
    elf: bool,
    artifact: bool,
    abs: Vec<Ab>,
    also: What,
}
fn text(n: &str, elves: usize) -> Card {
    let mk = |land, creature, elf, artifact, abs| Card {
        land,
        basic: false,
        creature,
        elf,
        artifact,
        abs,
        also: What::Mana,
    };
    let land = |abs| mk(true, false, false, false, abs);
    let rock = |abs| mk(false, false, false, true, abs);
    let dork = |elf, abs| mk(false, true, elf, false, abs);
    let basic = |c| Card { basic: true, ..land(vec![ab(c)]) };
    match n {
        "Plains" => basic("W"),
        "Island" => basic("U"),
        "Swamp" => basic("B"),
        "Mountain" => basic("R"),
        "Forest" => basic("G"),
        "Tropical Island" => land(vec![ab("G"), ab("U")]),
        "Underground River" => land(vec![ab("C"), Ab { hurt: 1, ..ab("U") }, Ab { hurt: 1, ..ab("B") }]),
        "Ancient Tomb" => land(vec![Ab { hurt: 2, ..ab("CC") }]),
        "Mana Confluence" => land(any().into_iter().map(|a| Ab { hurt: 1, pays_life: true, ..a }).collect()),
        "Azorius Chancery" => land(vec![ab("WU")]),
        "Wirewood Lodge" => Card { also: What::Lodge, ..land(vec![ab("C")]) },
        "Sol Ring" => rock(vec![ab("CC")]),
        "Thran Dynamo" => rock(vec![ab("CCC")]),
        "Azorius Signet" => rock(vec![Ab { need: 1, ..ab("WU") }]),
        "Talisman of Dominance" => rock(vec![ab("C"), Ab { hurt: 1, ..ab("U") }, Ab { hurt: 1, ..ab("B") }]),
        "Voltaic Key" => Card { also: What::Key, ..rock(vec![]) },
        "Springleaf Drum" => Card { also: What::Drum, ..rock(vec![]) },
        "Llanowar Elves" => dork(true, vec![ab("G")]),
        "Elves of Deep Shadow" => dork(true, vec![Ab { hurt: 1, ..ab("B") }]),
        "Birds of Paradise" => dork(false, any()),
        "Priest of Titania" => dork(true, vec![ab(&"G".repeat(elves))]),
        "Grave Titan" => dork(false, vec![]),
        _ => panic!("{n}"),
    }
}
type S = (u16, V, i32);
/// every state that can be reached: (tapped, floating, life)
fn reach(names: &[&str], w: World, life: i32, tapped0: u16, die: bool) -> HashSet<S> {
    let elves =
        names.iter().filter(|n| matches!(**n, "Llanowar Elves" | "Elves of Deep Shadow" | "Priest of Titania")).count();
    let cards: Vec<Card> = names.iter().map(|n| text(n, elves)).collect();
    // what one mana ability of card i adds with the triggers and replacements of the board
    let outs = |i: usize, a: &Ab| -> Vec<V> {
        let c = &cards[i];
        let own: u8 = a.out.iter().sum();
        let mut base = vec![];
        // two replacements of one event (Nyxbloom, Damping Sphere): the player orders them (616.1)
        let f = if w.nyx { 3 } else { 1 };
        if c.land && w.sphere {
            if own * f >= 2 {
                base.push(v("C"));
            }
            if own >= 2 {
                base.push(v("C").map(|x| x * f));
            }
            if own * f < 2 {
                base.push(a.out);
            }
        } else {
            base.push(a.out.map(|x| x * f));
        }
        let types = |b: &V| (0..6).filter(|&k| b[k] > 0).collect::<Vec<_>>();
        let mut res = base;
        if c.land && w.wake || !c.land && w.kinnan {
            res = res
                .iter()
                .flat_map(|b| {
                    types(b).into_iter().map(|k| {
                        let mut m = *b;
                        m[k] += 1;
                        m
                    })
                })
                .collect();
        }
        if c.creature && w.cub {
            res.iter_mut().for_each(|b| b[4] += 1);
        }
        res
    };
    let mut abs: Vec<Vec<Ab>> = vec![];
    for (i, c) in cards.iter().enumerate() {
        let mut list = c.abs.clone();
        if c.land && !c.basic && w.blood {
            list = vec![ab("R")]; // a nonbasic land is a Mountain and nothing else (305.7), Urborg and Yavimaya too
        }
        // (Urborg and Yavimaya are nonbasic: under Blood Moon they add nothing)
        if c.land && w.urborg && !w.blood {
            list.push(ab("B"));
        }
        if c.land && w.yavimaya && !w.blood {
            list.push(ab("G"));
        }
        if c.creature && w.vitality {
            list.extend(any());
        }
        abs.push(list.iter().flat_map(|a| outs(i, a).into_iter().map(|o| Ab { out: o, ..a.clone() })).collect());
    }
    let spend = |pool: V, need: u8, pips: V| -> Vec<V> {
        let mut ps = vec![pool];
        if (0..6).any(|k| pool[k] < pips[k]) {
            return vec![];
        }
        (0..6).for_each(|k| ps[0][k] -= pips[k]);
        for _ in 0..need {
            ps = ps
                .iter()
                .flat_map(|m| {
                    (0..6).filter(|&k| m[k] > 0).map(|k| {
                        let mut m = *m;
                        m[k] -= 1;
                        m
                    })
                })
                .collect();
        }
        ps
    };
    let mut seen = HashSet::new();
    let mut todo: Vec<S> = vec![(tapped0, [0; 6], life)];
    while let Some(st) = todo.pop() {
        if !seen.insert(st) {
            continue;
        }
        let (mask, pool, now) = st;
        for i in 0..cards.len() {
            if mask >> i & 1 == 1 {
                continue;
            }
            for a in &abs[i] {
                // (no more life can be paid than there is, rule 119.4)
                if now <= a.hurt && !die || a.pays_life && now < a.hurt || a.out == [0; 6] {
                    continue;
                }
                for m in spend(pool, a.need, a.pips) {
                    todo.push((mask | 1 << i, std::array::from_fn(|k| m[k] + a.out[k]), now - a.hurt));
                }
            }
            let moon = cards[i].land && w.blood;
            let (need, pips) = match cards[i].also {
                What::Lodge if !moon => (0, v("G")),
                What::Key => (1, [0; 6]),
                What::Drum => (0, [0; 6]),
                _ => continue,
            };
            for m in spend(pool, need, pips) {
                for x in 0..cards.len() {
                    if x == i {
                        continue;
                    }
                    let bit = 1u16 << x;
                    match cards[i].also {
                        What::Lodge if cards[x].elf => todo.push((mask & !bit | 1 << i, m, now)),
                        What::Key if cards[x].artifact => todo.push((mask & !bit | 1 << i, m, now)),
                        What::Drum if cards[x].creature && mask & bit == 0 => {
                            for a in any() {
                                for o in outs(i, &a) {
                                    let sum = std::array::from_fn(|k| m[k] + o[k]);
                                    todo.push((mask | bit | 1 << i, sum, now));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    seen
}
fn covers(a: &V, b: &V) -> bool {
    (0..6).all(|k| a[k] >= b[k])
}
fn total(m: &V) -> u32 {
    m.iter().map(|&x| u32::from(x)).sum()
}
/// the AI's floating mana, each {any} as every colour
fn floats(g: &Game, by_hand: bool) -> Vec<V> {
    const K: [Kind; 6] = [Kind::W, Kind::U, Kind::B, Kind::R, Kind::G, Kind::C];
    let mut out = vec![[0u8; 6]];
    let mut wild = 0;
    if by_hand {
        let pool = &g.player(P0).pool;
        (0..6).for_each(|k| out[0][k] = pool.m[k] as u8);
        wild = pool.m[6];
    } else {
        for m in g.player(P0).mana.iter() {
            assert!(m.key.restr == Restr::None);
            match K.iter().position(|&k| k == m.key.kind) {
                Some(k) => out[0][k] += m.amt as u8,
                None => wild += m.amt,
            }
        }
    }
    for _ in 0..wild {
        out = out
            .iter()
            .flat_map(|x| {
                (0..5).map(move |k| {
                    let mut y = *x;
                    y[k] += 1;
                    y
                })
            })
            .collect();
    }
    out
}
struct Rng(u64);
impl Rng {
    fn to(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}
/// n random boards of `pool`'s cards in the worlds `world` makes; every failure as a line, by kind
fn random_boards(
    seed: u64,
    n: usize,
    size: usize,
    pool: &[&'static str],
    world: &dyn Fn(&mut Rng) -> World,
) -> Vec<String> {
    let mut r = Rng(seed);
    let mut bad = vec![];
    for _ in 0..n {
        let w = world(&mut r);
        let k = 2 + r.to(size - 1);
        let names: Vec<&str> = (0..k).map(|_| pool[r.to(pool.len())]).collect();
        let life = [40, 6, 2, 1][r.to(4)];
        let mut g = board("WUBRG");
        for (n, own) in w.cards() {
            let p = if own { P0 } else { P1 };
            if g.db.get(card(&g, n)).land {
                lands(&mut g, p, n, 1, true);
            } else {
                let m = perm(&mut g, p, n);
                g.perm_mut(m).tapped = true;
            }
        }
        let ids: Vec<PermId> = names.iter().map(|n| on(&mut g, n)).collect();
        let mut tapped0 = 0u16;
        for (i, &m) in ids.iter().enumerate() {
            if r.to(6) == 0 {
                g.perm_mut(m).tapped = true;
                tapped0 |= 1 << i;
            }
        }
        g.player_mut(P0).life = life;
        let states = reach(&names, w, life, tapped0, false);
        let fatal = reach(&names, w, life, tapped0, true);
        let (gen_, pips) = {
            let np = r.to(4);
            let pips: String = (0..np).map(|_| char::from(b"WUBRG"[r.to(5)])).collect();
            (r.to(6) as u32, pips)
        };
        let cost = v(&pips);
        let want = gen_ + np(&pips);
        if want == 0 {
            continue;
        }
        let what = format!("{names:?} tapped {tapped0:b} life {life} {w:?}: {{{gen_}}}{pips}");
        for by_hand in [false, true] {
            // (a person may pay life they do not have, and is asked; the AI does not)
            let from = |s: &'_ &S| covers(&s.1, &cost) && total(&s.1) >= want;
            let mut ways: Vec<&S> = states.iter().filter(from).collect();
            if ways.is_empty() && by_hand {
                ways = fatal.iter().filter(from).collect();
            }
            let mut h = g.clone();
            let ok = if by_hand {
                person(&mut h);
                let could = hm::can_tap_to_pay(&h, P0, gen_, &pips);
                let done = hm::tap_to_pay(&mut h, P0, gen_, &pips).unwrap()
                    && hm::pay_from_pool(&mut h, P0, gen_, &pips).is_none();
                if could != done {
                    bad.push(format!("SAID {what} by hand: could {could} did {done}"));
                }
                done
            } else {
                let could = can_pay(&h, P0, gen_, &pips, false);
                let done = pay(&mut h, P0, gen_, &pips, false).unwrap();
                if could != done {
                    bad.push(format!("SAID {what}: could {could} did {done}"));
                }
                done
            };
            if ok != !ways.is_empty() {
                bad.push(format!("{} {what} by hand {by_hand}", if ok { "ILLEGAL" } else { "MISSED" }));
                continue;
            }
            if !ok {
                continue;
            }
            let mask = ids.iter().enumerate().fold(0u16, |m, (i, &x)| m | u16::from(h.perm(x).tapped) << i);
            let now = h.player(P0).life;
            // the state left is one the payment can lead to
            let left = floats(&h, by_hand);
            let legal = ways.iter().any(|s| {
                s.0 == mask
                    && s.2 == now
                    && left.iter().any(|f| {
                        total(&s.1) == want + total(f) && (0..6).all(|k| s.1[k] >= f[k]) && {
                            let paid: V = std::array::from_fn(|k| s.1[k] - f[k]);
                            covers(&paid, &cost)
                        }
                    })
            });
            if !legal {
                bad.push(format!("BOOKS {what} by hand {by_hand}: tapped {mask:b} life {now} left {:?}", left[0]));
            }
            if let Some(s) = ways.iter().filter(|s| s.2 > now).max_by_key(|s| s.2) {
                bad.push(format!(
                    "HURT {what} by hand {by_hand}: tapped {mask:b} life {now}, {:b} leaves {}",
                    s.0, s.2
                ));
            }
            // fewer taps for as much life: a strict subset of what was tapped
            if let Some(s) = ways.iter().find(|s| s.0 != mask && s.0 & !mask == 0 && s.2 >= now) {
                bad.push(format!("WASTE {what} by hand {by_hand}: tapped {mask:b} life {now}, {:b} does", s.0));
            }
        }
    }
    bad
}
fn np(s: &str) -> u32 {
    s.len() as u32
}
fn none_bad(bad: &[String]) {
    assert!(bad.is_empty(), "{} boards, such as\n{}", bad.len(), bad[..bad.len().min(6)].join("\n"));
}

// ==================================================================================== what held
#[test]
fn random_boards_of_lands_rocks_and_creatures_pay_as_their_texts_say() {
    let pool = [
        "Forest",
        "Island",
        "Tropical Island",
        "Underground River",
        "Ancient Tomb",
        "Mana Confluence",
        "Azorius Chancery",
        "Sol Ring",
        "Azorius Signet",
        "Talisman of Dominance",
        "Llanowar Elves",
        "Birds of Paradise",
        "Priest of Titania",
    ];
    none_bad(&random_boards(0x1234_5678_9abc, 1500, 6, &pool, &|r| {
        let w = World {
            nyx: r.to(5) == 0,
            kinnan: r.to(5) == 0,
            wake: r.to(5) == 0,
            sphere: r.to(5) == 0,
            blood: r.to(6) == 0,
            urborg: r.to(6) == 0,
            yavimaya: r.to(6) == 0,
            cub: r.to(6) == 0,
            vitality: false,
        };
        // (`a_lent_ability_under_nyxbloom_and_damping_sphere_costs_no_life` is that board)
        let open = w.nyx && w.sphere;
        World { urborg: w.urborg && !open, yavimaya: w.yavimaya && !open, ..w }
    }));
}

#[test]
fn larger_random_boards_pay_as_their_texts_say() {
    let pool = [
        "Forest",
        "Forest",
        "Island",
        "Island",
        "Swamp",
        "Tropical Island",
        "Underground River",
        "Azorius Chancery",
        "Sol Ring",
        "Azorius Signet",
        "Llanowar Elves",
    ];
    none_bad(&random_boards(0x5151_5678_9abc, 250, 11, &pool, &|r| World {
        kinnan: r.to(6) == 0,
        wake: r.to(6) == 0,
        ..World::default()
    }));
}

#[test]
fn a_permanent_without_abilities_makes_no_mana_next_turn_either() {
    for n in ["Sol Ring", "Forest", "Llanowar Elves", "Ancient Tomb", "Azorius Signet"] {
        let mut g = with("WUBRG", &["Swamp", n]);
        let m = find(&g, n);
        g.perm_mut(m).neutered = true;
        assert_eq!((mana::next_turn_mana(&g, P0), total_mana(&g, P0, false)), (1, 1), "{n}");
    }
}

#[test]
fn a_summoning_sick_elf_is_no_target_worth_untapping() {
    for tapped in [false, true] {
        let mut g = with("G", &["Forest", "Priest of Titania", "Wirewood Lodge"]);
        let m = find(&g, "Priest of Titania");
        (g.perm_mut(m).sick, g.perm_mut(m).tapped) = (true, tapped);
        assert_eq!(total_mana(&g, P0, false), 2, "tapped {tapped}");
    }
}

fn tap_for(g: &mut Game, name: &str, last: bool, colour: Option<char>) {
    let s = hm::sources(g, P0);
    let mut of = s.iter().filter(|x| x.name.starts_with(name));
    let id = (if last { of.next_back() } else { of.next() }).unwrap_or_else(|| panic!("no source {name}: {s:?}")).id;
    assert_eq!(hm::tap(g, P0, id as i64, colour).unwrap(), None, "{name}");
}
fn cast(g: &mut Game, name: &str) {
    let i = g.player(P0).hand.iter().position(|&c| &*g.db.get(c).name == name).unwrap();
    assert_eq!(human::apply(g, P0, &json!({"do": "cast", "card": i})).unwrap(), None, "{name}");
}
fn sick(g: &Game, name: &str) -> Vec<bool> {
    mine(g).into_iter().filter(|&m| g.perm(m).name == name).map(|m| tap_sick(g, m)).collect()
}

#[test]
fn each_of_arenas_two_mana_gives_its_own_creature_haste() {
    let mut g = with("R", &["Mountain", "Mountain", "Arena of Glory"]);
    hand(&mut g, P0, &["Goblin Lackey", "Goblin Lackey", "Goblin Lackey"]);
    person(&mut g);
    tap_for(&mut g, "Mountain", false, None);
    tap_for(&mut g, "Arena of Glory", true, Some('R'));
    cast(&mut g, "Goblin Lackey");
    cast(&mut g, "Goblin Lackey");
    tap_for(&mut g, "Mountain", false, None);
    cast(&mut g, "Goblin Lackey");
    assert_eq!(sick(&g, "Goblin Lackey"), [false, false, true]);
    assert_eq!(g.perm(find(&g, "Arena of Glory")).data.int(DataKey::Frozen), 1);
}

// ==================================================================================== open: new in this branch
/// not a test by itself: the board of the next one, run in a process of its own (a stack overflow ends the process)
#[test]
fn bog_witch_board_in_a_child_process() {
    let Ok(names) = std::env::var("ADV8_BOG") else { return };
    let (on_board, in_hand) = names.split_once('|').unwrap();
    let mut g = with("B", &["Bog Witch", "Swamp", "Swamp", "Swamp"]);
    if !on_board.is_empty() {
        on(&mut g, on_board);
    }
    hand(&mut g, P0, &[in_hand, "Swamp", "Vampire Nighthawk"]);
    assert!(can_pay(&g, P0, 1, "B", false));
}

#[test]
#[ignore = "adv8: Bog Witch's unit asks which card is spare, which asks what the mana can pay: endless recursion, open"]
fn bog_witch_beside_a_card_that_values_mana_or_discards_does_not_recurse() {
    let mut died = vec![];
    for board in [
        "Containment Construct|Sign in Blood",
        "Faith of the Devoted|Sign in Blood",
        "Moonstone, Harsh Mistress|Sign in Blood",
        "Cabal Coffers|Sign in Blood",
        "|Asylum Visitor",
    ] {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "bog_witch_board_in_a_child_process"])
            .env("ADV8_BOG", board)
            .output()
            .unwrap();
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            died.push(format!("{board}: {}", err.lines().find(|l| l.contains("overflow")).unwrap_or("failed")));
        }
    }
    assert!(died.is_empty(), "{died:#?}");
}

#[test]
#[ignore = "adv8: a payment never counts what Cabal Coffers would float, so the next spell of the turn is lost, open"]
fn coffers_mana_is_there_for_the_next_spell_of_the_phase() {
    // nine mana: {1}{B}, {1}{B}, {3}{B}{B} (seed 810149, Gix)
    let mut g = with("B", &["Cabal Coffers", "Swamp", "Urborg, Tomb of Yawgmoth", "Swamp", "Swamp", "Swamp"]);
    assert_eq!(total_mana(&g, P0, false), 9);
    assert!(pay(&mut g, P0, 1, "B", false).unwrap() && pay(&mut g, P0, 1, "B", false).unwrap());
    let third = can_pay(&g, P0, 3, "BB", false);
    // five mana: {2}{R}, then a Signet (seed 810253, Sauron)
    let mut h = with("UBR", &["Command Tower", "Cabal Coffers", "Swamp", "Urborg, Tomb of Yawgmoth"]);
    assert!(pay(&mut h, P0, 2, "R", false).unwrap());
    assert_eq!((third, can_pay(&h, P0, 2, "", false)), (true, true));
}

#[test]
#[ignore = "adv8: past five pips Swamps and a Sol Ring are worth the same, and the tie goes to the lands, open"]
fn sol_ring_pays_generic_mana_before_seven_swamps() {
    // (seed 810145, Sephiroth: a last {B} was missing)
    let mut g = with("B", &["Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Sol Ring"]);
    assert!(pay(&mut g, P0, 2, "", false).unwrap());
    assert!(
        can_pay(&g, P0, 0, "BBBBBBB", false),
        "the Ring is still untapped: {}",
        !g.perm(find(&g, "Sol Ring")).tapped
    );
}

#[test]
#[ignore = "adv8: the AI exerts Arena of Glory for haste, then pays with other mana, open"]
fn the_ai_spends_the_mana_it_exerted_arena_of_glory_for() {
    let mut bad = vec![];
    for (n, pips) in [(1, "R"), (2, "R")] {
        for names in [
            ["Arena of Glory", "Mountain", "Mountain", "Mountain"],
            ["Mountain", "Mountain", "Mountain", "Arena of Glory"],
        ] {
            let mut g = with("R", &names);
            let c = card(&g, "Goblin Piledriver");
            assert!(pay_spell(&mut g, P0, c, n, pips, false).unwrap());
            let exerted = g.perm(find(&g, "Arena of Glory")).data.int(DataKey::Frozen) > 0;
            let left = total(&floats(&g, false)[0]);
            // four lands make five with the exert
            let taps = mine(&g).into_iter().filter(|&m| g.perm(m).tapped).count() as u32;
            if exerted && (g.haste_cast.is_none() || left + n + 1 > taps || left > 0) {
                bad.push(format!("{names:?} {{{n}}}{pips}: haste {}, {left} mana floats", g.haste_cast.is_some()));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
#[ignore = "adv8: Arena's {R} spent on a cost that is no spell leaves its haste to other {R}, open"]
fn haste_goes_with_the_mana_spent_on_a_tax() {
    let mut g = with("R", &["Mountain", "Mountain", "Arena of Glory"]);
    hand(&mut g, P0, &["Goblin Lackey"]);
    person(&mut g);
    tap_for(&mut g, "Mountain", false, None);
    tap_for(&mut g, "Arena of Glory", true, Some('R'));
    assert!(hm::pay_cost_ask(&mut g, P0, 2, "", "a tax", None).unwrap());
    assert_eq!(pool_total(&g, P0), 0);
    tap_for(&mut g, "Mountain", false, None);
    cast(&mut g, "Goblin Lackey");
    assert_eq!(sick(&g, "Goblin Lackey"), [true], "a Mountain's mana gives no haste");
}

#[test]
#[ignore = "adv8: a rock paid with a Mountain's and Arena's {R} floating takes Arena's, open"]
fn a_noncreature_spell_leaves_arenas_mana_to_the_creature() {
    let mut g = with("R", &["Mountain", "Mountain", "Arena of Glory"]);
    hand(&mut g, P0, &["Goblin Lackey", "Sol Ring"]);
    person(&mut g);
    tap_for(&mut g, "Mountain", false, None);
    tap_for(&mut g, "Arena of Glory", true, Some('R'));
    tap_for(&mut g, "Mountain", false, None);
    cast(&mut g, "Sol Ring");
    // {R}{R} floats, one of it Arena's at worst
    let left = g.player(P0).pool.haste;
    assert_eq!(left, 2, "the {{1}} is paid by the Mountain's {{R}}");
}

#[test]
#[ignore = "adv8: a person has no way to use ninjutsu, open"]
fn a_person_can_use_ninjutsu() {
    let mut g = table(&["yuriko-dimir-ninjas", "seph"]);
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &["Ninja of the Deep Hours"]);
    let elf = perm(&mut g, P0, "Llanowar Elves");
    lands(&mut g, P0, "Island", 4, false);
    (g.active, g.step) = (Some(P0), Step::Combat);
    pool(&mut g, P0, &[('U', 2)]);
    let h = person(&mut g);
    let mut attack = vec![elf];
    sim_core::cardcode::defend_hooks(&mut g, P0, &mut attack, P1, &mut vec![]).unwrap();
    let ninja = card(&g, "Ninja of the Deep Hours");
    let offered = !sim_core::human::alt::hand_alts(&mut g, P0, ninja).unwrap().is_empty();
    assert!(offered || !h.asked().is_empty() || attack != [elf]);
}

fn the_other_player_pays_two(g: &mut Game, _: PermId, _: PlayerId, _: i64) -> sim_core::flow::Res<bool> {
    Ok(can_pay(g, P1, 2, "", false))
}

#[test]
#[ignore = "adv8: `Game::paying_ability` does not say whose ability it is, open"]
fn an_opponents_ability_does_not_free_restricted_mana() {
    // Shang-Chi's two mana pay only for abilities of creature sources, not for a tax an opponent's creature asks
    let mut g = board("G");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P1, "Shang-Chi, Master of Kung Fu");
    assert!(!can_pay(&g, P1, 2, "", false));
    let a = sim_core::hooks::Action::Ability { src: elf, f: the_other_player_pays_two, arg: 0 };
    assert!(!sim_core::ai::act::perform(&mut g, P0, &a).unwrap());
}

#[test]
#[ignore = "adv8: `land_colors_with_board` gives a land without abilities nothing under Dryad of the Ilysian Grove, open"]
fn the_colours_of_a_land_without_abilities_are_those_it_pays() {
    let mut g = with("WUBRG", &["Wastes", "Dryad of the Ilysian Grove"]);
    let l = find(&g, "Wastes");
    g.perm_mut(l).neutered = true;
    let says = mana::land_colors_with_board(&g, P0, l);
    for c in "WUBRG".chars() {
        assert_eq!(says.has(c), can_pay(&g, P0, 0, &c.to_string(), false), "{c}");
    }
}

// ==================================================================================== open: older than this branch
#[test]
#[ignore = "adv8: Springleaf Drum taps a creature that already paid with its own mana (also on main), open"]
fn springleaf_drum_needs_a_creature_still_untapped() {
    let mut bad = vec![];
    for (names, n) in [
        (&["Springleaf Drum", "Llanowar Elves"][..], 2),
        (&["Springleaf Drum", "Springleaf Drum", "Llanowar Elves"][..], 3),
    ] {
        for by_hand in [false, true] {
            let mut g = with("WUBRG", names);
            let paid = if by_hand {
                person(&mut g);
                hm::tap_to_pay(&mut g, P0, n, "").unwrap()
            } else {
                pay(&mut g, P0, n, "", false).unwrap()
            };
            if paid {
                bad.push(format!("{names:?} paid {{{n}}}, by hand {by_hand}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
#[ignore = "adv8: Voltaic Key and Wirewood Lodge untap the target of most mana, whatever colour is asked (also on main), open"]
fn boards_with_wirewood_lodge_and_voltaic_key_pay_as_their_texts_say() {
    let pool = [
        "Forest",
        "Island",
        "Wirewood Lodge",
        "Voltaic Key",
        "Sol Ring",
        "Thran Dynamo",
        "Azorius Signet",
        "Llanowar Elves",
        "Elves of Deep Shadow",
        "Priest of Titania",
        "Priest of Titania",
        "Talisman of Dominance",
    ];
    none_bad(&random_boards(0x77_5678_9abc, 1500, 6, &pool, &|r| World {
        nyx: r.to(5) == 0,
        kinnan: r.to(6) == 0,
        ..World::default()
    }));
}

#[test]
#[ignore = "adv8: Priest of Titania still counts the Elf Wirewood Symbiote returned (also on main), open"]
fn the_elf_returned_to_wirewood_symbiote_is_not_counted() {
    let mut g = with("G", &["Priest of Titania", "Quirion Ranger", "Elvish Visionary", "Wirewood Symbiote"]);
    let m = find(&g, "Priest of Titania");
    g.perm_mut(m).tapped = true;
    assert_eq!(total_mana(&g, P0, false), 2);
}

#[test]
#[ignore = "adv8: the {B} Urborg lends costs Ancient Tomb no life under Nyxbloom Ancient and Damping Sphere (also on main), open"]
fn a_lent_ability_under_nyxbloom_and_damping_sphere_costs_no_life() {
    let table = || {
        let mut g = with("WUBRG", &["Ancient Tomb", "Ancient Tomb"]);
        let m = perm(&mut g, P0, "Nyxbloom Ancient");
        g.perm_mut(m).tapped = true;
        perm(&mut g, P1, "Damping Sphere");
        lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, true);
        g.player_mut(P0).life = 1;
        g
    };
    let ai = pay(&mut table(), P0, 2, "", false).unwrap();
    let mut g = table();
    person(&mut g);
    let by_hand = hm::tap_to_pay(&mut g, P0, 2, "").unwrap();
    assert_eq!((ai, by_hand, g.player(P0).life), (true, true, 1));
}
