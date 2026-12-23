//! Independent review of d81255d46..6630ecf83. Oracle activation enumeration below deliberately reads no Unit,
//! planner, price, or engine colour helpers. Open reproductions run with --ignored.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::mana::{self, can_pay, mana_units, pay, plan_pay, total_mana};
use sim_core::engine::pool::Kind;
use sim_core::human::mana::{self as hm, Spending};
use sim_core::state::{DataKey, Step, Val};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::Instant;

fn board() -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters("WUBRG");
    g.player_mut(P0).turns = 10;
    g.step = Step::Main1;
    g.leyline_deck = true;
    g
}

const COLOURS: &str = "WUBRGC";
type Mana = [u16; 6];
fn vector(s: &str) -> Mana {
    let mut m = [0; 6];
    for c in s.chars() {
        m[COLOURS.find(c).unwrap()] += 1;
    }
    m
}

#[derive(Clone, Debug)]
struct Activation {
    mana: Mana,
    damage: i32,
    pay_life: i32,
    seed: u16,
}

fn output(s: &str, damage: i32, pay_life: i32) -> Activation {
    Activation { mana: vector(s), damage, pay_life, seed: 0 }
}

#[derive(Clone, Debug, Default)]
struct Rules {
    nyx: bool,
    sphere: bool,
    ghast: bool,
    wake: bool,
    kinnan: bool,
    cub: bool,
    urborg: bool,
    leyline: bool,
    moon: bool,
    gisela: bool,
    enemy_gisela: bool,
    bloodletter: bool,
    floor: bool,
}

const LAND_NAMES: &[&str] = &[
    "Plains",
    "Island",
    "Swamp",
    "Mountain",
    "Forest",
    "Underground River",
    "Battlefield Forge",
    "Bayou",
    "Underground Sea",
    "Ancient Tomb",
    "City of Brass",
    "Mana Confluence",
    "Golgari Rot Farm",
    "Azorius Chancery",
    "Lotus Field",
    "Mishra's Workshop",
    "Eldrazi Temple",
    "Secluded Courtyard",
    "Urborg, Tomb of Yawgmoth",
];

/// Printed abilities, not net-yield tags: a Signet consumes one mana before producing its pair (CR 605.3).
fn printed(name: &str) -> Vec<Activation> {
    let any = |n: usize, hurt, life| {
        "WUBRG".chars().map(|c| output(&c.to_string().repeat(n), hurt, life)).collect::<Vec<_>>()
    };
    match name {
        "Plains" => vec![output("W", 0, 0)],
        "Island" => vec![output("U", 0, 0)],
        "Swamp" | "Urborg, Tomb of Yawgmoth" => vec![output("B", 0, 0)],
        "Mountain" => vec![output("R", 0, 0)],
        "Forest" => vec![output("G", 0, 0)],
        "Bayou" => vec![output("B", 0, 0), output("G", 0, 0)],
        "Underground Sea" => vec![output("B", 0, 0), output("U", 0, 0)],
        "Underground River" | "Talisman of Progress" => vec![
            output("C", 0, 0),
            output("U", 1, 0),
            output(if name == "Underground River" { "B" } else { "W" }, 1, 0),
        ],
        "Battlefield Forge" => vec![output("C", 0, 0), output("R", 1, 0), output("W", 1, 0)],
        "Ancient Tomb" => vec![output("CC", 2, 0)],
        "City of Brass" => any(1, 1, 0),
        "Mana Confluence" => any(1, 0, 1),
        "Lotus Field" | "Gilded Lotus" => any(3, 0, 0),
        "Golgari Rot Farm" => vec![output("BG", 0, 0)],
        "Azorius Chancery" => vec![output("WU", 0, 0)],
        "Azorius Signet" => {
            let mut a = output("WU", 0, 0);
            a.seed = 1;
            vec![a]
        }
        "Sol Ring" | "The Mightstone and Weakstone" => vec![output("CC", 0, 0)],
        // No spell is being paid for in this matrix: only unrestricted abilities are eligible.
        "Eldrazi Temple" | "Secluded Courtyard" => vec![output("C", 0, 0)],
        "Mishra's Workshop" => vec![],
        "Birds of Paradise" | "Treasure" => any(1, 0, 0),
        "Llanowar Elves" => vec![output("G", 0, 0)],
        _ => panic!("no Oracle model for {name}"),
    }
}

/// An Aura's trigger is a separate source, unaffected by replacements on the land's mana (CR 106.12).
#[derive(Clone, Debug)]
struct Spec {
    name: &'static str,
    auras: Vec<&'static str>,
}

impl Spec {
    fn plain(name: &'static str) -> Self {
        Self { name, auras: vec![] }
    }

    fn activations(&self, r: &Rules) -> Vec<Activation> {
        let land = LAND_NAMES.contains(&self.name);
        let basic = ["Plains", "Island", "Swamp", "Mountain", "Forest"].contains(&self.name);
        let moon = land && !basic && r.moon;
        let mut options = if moon { vec![output("R", 0, 0)] } else { printed(self.name) };
        if land && !moon {
            if r.leyline {
                options.extend(
                    "WUBRG".chars().map(|c| output(&c.to_string(), i32::from(self.name == "City of Brass"), 0)),
                );
            } else if r.urborg && !r.moon {
                options.push(output("B", i32::from(self.name == "City of Brass"), 0));
            }
        }
        let swamp = land
            && !moon
            && (r.leyline
                || (r.urborg && !r.moon)
                || ["Swamp", "Bayou", "Underground Sea", "Urborg, Tomb of Yawgmoth"].contains(&self.name));
        let creature = ["Birds of Paradise", "Llanowar Elves"].contains(&self.name);
        let mut out = vec![];
        for a in options {
            let amount = a.mana.iter().sum::<u16>();
            let mut replacements = vec![];
            if land && r.sphere {
                if amount >= 2 {
                    replacements.push(vector(if r.nyx { "CCC" } else { "C" }));
                }
                // Nyxbloom first, then Sphere. On a one-mana land this is the ONLY possible order.
                if amount * if r.nyx { 3 } else { 1 } >= 2 {
                    replacements.push(vector("C"));
                } else {
                    replacements.push(a.mana);
                }
            } else {
                replacements.push(a.mana.map(|n| n * if r.nyx { 3 } else { 1 }));
            }
            for own in replacements {
                let mut totals = vec![own];
                for enabled in [land && r.wake, !land && r.kinnan] {
                    if enabled {
                        totals = totals
                            .into_iter()
                            .flat_map(|m| {
                                (0..6).filter(|&k| own[k] > 0).map(move |k| {
                                    let mut m = m;
                                    m[k] += 1;
                                    m
                                })
                            })
                            .collect();
                    }
                }
                for m in &mut totals {
                    m[2] += u16::from(swamp && r.ghast);
                    m[4] += u16::from(creature && r.cub);
                }
                for aura in &self.auras {
                    let adds: Vec<Mana> = match *aura {
                        "Wild Growth" => vec![vector("G")],
                        "Overgrowth" => vec![vector("GG")],
                        "Utopia Sprawl" => vec![vector("U")],
                        "Fertile Ground" => "WUBRG".chars().map(|c| vector(&c.to_string())).collect(),
                        _ => unreachable!(),
                    };
                    totals = totals
                        .into_iter()
                        .flat_map(|m| adds.iter().map(move |x| std::array::from_fn(|k| m[k] + x[k])))
                        .collect();
                }
                out.extend(totals.into_iter().map(|mana| Activation { mana, ..a.clone() }));
            }
        }
        out
    }
}

fn attach(g: &mut Game, land: PermId, aura: &str) {
    let a = perm(g, P0, aura);
    g.perm_mut(a).attached = Some(land);
    if aura == "Utopia Sprawl" {
        g.perm_mut(a).data.set(DataKey::ChosenColor, Val::Str("U"));
    }
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
}

fn instantiate(specs: &[Spec], r: &Rules, life: i32) -> Game {
    let mut g = board();
    for (enabled, name, p) in [
        (r.nyx, "Nyxbloom Ancient", P0),
        (r.sphere, "Damping Sphere", P0),
        (r.ghast, "Crypt Ghast", P0),
        (r.wake, "Mirari's Wake", P0),
        (r.kinnan, "Kinnan, Bonder Prodigy", P0),
        (r.cub, "Badgermole Cub", P0),
        (r.leyline, "Leyline of the Guildpact", P0),
        (r.moon, "Blood Moon", P0),
        (r.gisela, "Gisela, Blade of Goldnight", P0),
        (r.enemy_gisela, "Gisela, Blade of Goldnight", P1),
        (r.bloodletter, "Bloodletter of Aclazotz", P1),
    ] {
        if enabled {
            perm(&mut g, p, name);
        }
    }
    if r.urborg {
        lands(&mut g, P0, "Urborg, Tomb of Yawgmoth", 1, true);
    }
    for s in specs {
        if s.name == "Treasure" {
            g.player_mut(P0).treasures += 1;
        } else if LAND_NAMES.contains(&s.name) {
            let l = lands(&mut g, P0, s.name, 1, false)[0];
            for a in &s.auras {
                attach(&mut g, l, a);
            }
        } else {
            perm(&mut g, P0, s.name);
        }
    }
    if r.floor {
        g.player_mut(P0).emblems.push("serra");
        token(&mut g, P0, 1);
    }
    g.active = Some(if r.bloodletter { P1 } else { P0 });
    g.player_mut(P0).life = life;
    g
}

/// Exhaust all source orders, ability choices and payments for activation costs. Keep actual life for each state,
/// not a sum of nominal prices: damage under a life floor is not additive.
fn reachable(specs: &[Spec], rules: &Rules, life: i32) -> HashMap<Mana, i32> {
    let options: Vec<Vec<Activation>> = specs.iter().map(|s| s.activations(rules)).collect();
    let mut todo = vec![(0u32, [0u16; 6], life)];
    let mut visited = HashSet::new();
    let mut reach = HashMap::new();
    while let Some((mask, pool, life)) = todo.pop() {
        if !visited.insert((mask, pool, life)) {
            continue;
        }
        reach.entry(pool).and_modify(|v: &mut i32| *v = (*v).max(life)).or_insert(life);
        for (i, abilities) in options.iter().enumerate() {
            if mask & (1 << i) != 0 {
                continue;
            }
            for a in abilities {
                if a.pay_life > life {
                    continue;
                }
                let factor = if rules.bloodletter { 2 } else { 1 };
                let mut after = life - a.pay_life * factor;
                let mut damage = a.damage * if rules.enemy_gisela { 2 } else { 1 };
                if rules.gisela {
                    damage /= 2;
                }
                damage *= factor;
                after = if rules.floor && damage > 0 { (after - damage).max(1) } else { after - damage };
                if after <= 0 {
                    continue;
                }
                let costs: Vec<Mana> = if a.seed == 0 {
                    vec![pool]
                } else {
                    (0..6)
                        .filter(|&k| pool[k] > 0)
                        .map(|k| {
                            let mut m = pool;
                            m[k] -= 1;
                            m
                        })
                        .collect()
                };
                for paid in costs {
                    todo.push((mask | (1 << i), std::array::from_fn(|k| paid[k] + a.mana[k]), after));
                }
            }
        }
    }
    reach
}

fn oracle_loss(reach: &HashMap<Mana, i32>, life: i32, generic: u32, pips: &str) -> Option<i32> {
    let cost = vector(pips);
    reach
        .iter()
        .filter(|(m, _)| {
            (0..6).all(|k| m[k] >= cost[k])
                && m.iter().map(|&n| u32::from(n)).sum::<u32>() >= generic + pips.len() as u32
        })
        .map(|(_, &remaining)| life - remaining)
        .min()
}

#[derive(Debug, Default)]
struct Counts {
    pairs: usize,
    refused: usize,
    accepted: usize,
    failed: usize,
    lethal: usize,
    excess_life: usize,
    wrong_total: usize,
    human_refused: usize,
    human_failed: usize,
    human_lethal: usize,
}

fn sweep(seed: u64, rounds: usize, replacement_collision: bool, signets: bool, restricted: bool) -> Counts {
    let mut rng = sim_core::rng::Rng::from_u64(seed);
    let names = [
        "Plains",
        "Island",
        "Swamp",
        "Forest",
        "Bayou",
        "Underground Sea",
        "Underground River",
        "Battlefield Forge",
        "Ancient Tomb",
        "City of Brass",
        "Mana Confluence",
        "Golgari Rot Farm",
        "Azorius Chancery",
        "Lotus Field",
        "Gilded Lotus",
        "Sol Ring",
        "Talisman of Progress",
        "Birds of Paradise",
        "Llanowar Elves",
        "Treasure",
    ];
    let mut names = names.to_vec();
    if signets {
        names.push("Azorius Signet");
    }
    if restricted {
        names.extend(["Mishra's Workshop", "Eldrazi Temple", "Secluded Courtyard", "The Mightstone and Weakstone"]);
    }
    let mut count = Counts::default();
    for i in 0..rounds {
        let mut specs = vec![];
        for _ in 0..2 + rng.below(3) {
            let mut s = Spec::plain(names[rng.below(names.len() as u64) as usize]);
            if LAND_NAMES.contains(&s.name) && rng.below(4) == 0 {
                s.auras.push(if rng.below(2) == 0 { "Wild Growth" } else { "Overgrowth" });
                if rng.below(4) == 0 {
                    s.auras.push("Fertile Ground");
                }
            }
            specs.push(s);
        }
        // (its enters ability kills an opposing Gisela or Bloodletter: the oracle knows no enters abilities)
        let stone = specs.iter().any(|s| s.name.starts_with("The Mightstone"));
        let r = Rules {
            nyx: replacement_collision || i % 11 == 0,
            sphere: replacement_collision || i % 11 == 1,
            ghast: i % 7 == 0,
            wake: i % 7 == 1,
            kinnan: i % 7 == 2,
            cub: i % 7 == 3,
            urborg: i % 9 == 0,
            leyline: i % 9 == 1,
            moon: i % 9 == 2,
            gisela: i % 13 == 0,
            enemy_gisela: i % 13 == 1 && !stone,
            bloodletter: i % 13 == 2 && !stone,
            ..Rules::default()
        };
        let life = [1, 2, 3, 4, 7, 40][rng.below(6) as usize];
        let g = instantiate(&specs, &r, life);
        let reach = reachable(&specs, &r, life);
        let human_specs: Vec<Spec> = specs.iter().filter(|s| s.name != "Treasure").cloned().collect();
        let hr = reachable(&human_specs, &r, life);
        let most = reach.keys().map(|m| m.iter().map(|&n| u32::from(n)).sum::<u32>()).max().unwrap();
        count.wrong_total += usize::from(total_mana(&g, P0, false) != most);
        for pips in ["", "W", "U", "B", "R", "G", "C", "WU", "UB", "BG", "CC", "GG", "WUBRG"] {
            for generic in [0, 1, 3, 6] {
                count.pairs += 1;
                let want = oracle_loss(&reach, life, generic, pips);
                let got = can_pay(&g, P0, generic, pips, false);
                count.refused += usize::from(want.is_some() && !got);
                count.accepted += usize::from(want.is_none() && got);
                if want.is_none() && got && count.accepted < 4 && !signets && !replacement_collision {
                    eprintln!("accepted: {specs:?} {r:?} life={life} cost={generic}+{pips}");
                }
                if got {
                    let mut paid = g.clone();
                    let ok = pay(&mut paid, P0, generic, pips, false).unwrap();
                    count.failed += usize::from(!ok);
                    count.lethal += usize::from(!paid.player(P0).alive || paid.player(P0).life <= 0);
                    if let Some(loss) = want {
                        if life - paid.player(P0).life > loss && count.excess_life < 3 {
                            eprintln!(
                                "excess: {specs:?} {r:?} life={life} cost={generic}+{pips} want={loss} got={}",
                                life - paid.player(P0).life
                            );
                        }
                        count.excess_life += usize::from(life - paid.player(P0).life > loss);
                    }
                }
                // Auto tap excludes Treasures (a person chooses sacrifices). The oracle omits those sources too.
                let human_want = oracle_loss(&hr, life, generic, pips).is_some();
                let mut person = g.clone();
                seat(&mut person, P0, vec![]);
                let offered = hm::can_tap_to_pay(&person, P0, generic, pips);
                count.human_refused += usize::from(human_want && !offered);
                if offered {
                    let worked = hm::tap_to_pay(&mut person, P0, generic, pips).unwrap();
                    if !worked && count.human_failed < 3 {
                        eprintln!(
                            "human failed: {specs:?} {r:?} life={life} cost={generic}+{pips}, oracle_survives={human_want}, pool={:?}",
                            person.player(P0).pool
                        );
                    }
                    count.human_failed += usize::from(!worked);
                    if human_want && person.player(P0).life <= 0 && count.human_lethal < 3 {
                        eprintln!(
                            "human lethal: {specs:?} {r:?} life={life} cost={generic}+{pips}; pool={:?}",
                            person.player(P0).pool
                        );
                    }
                    count.human_lethal += usize::from(human_want && person.player(P0).life <= 0);
                }
            }
        }
    }
    eprintln!("sweep seed={seed} boards={rounds} collision={replacement_collision}: {count:?}");
    count
}

#[test]
fn independent_random_activation_oracle() {
    let c = sweep(0x4ad4, 1500, false, false, false);
    // Human lethal counts are reported too; the Aura/host reconstruction regression has its own ignored witness.
    assert_eq!(
        (c.refused, c.accepted, c.failed, c.lethal, c.excess_life, c.wrong_total, c.human_refused, c.human_failed),
        (0, 0, 0, 0, 0, 0, 0, 0)
    );
}

#[test]
#[ignore = "adv4: Sphere misses Nyxbloom-created multi-mana events, open"]
fn independent_random_replacement_order_oracle() {
    let c = sweep(0x4ad5, 80, true, false, false);
    assert_eq!((c.refused, c.accepted, c.failed, c.lethal, c.excess_life, c.wrong_total), (0, 0, 0, 0, 0, 0));
}

#[test]
#[ignore = "adv4: Sphere misses Nyxbloom-created multi-mana events, open"]
fn sphere_sees_the_mana_nyxbloom_would_make() {
    let g = instantiate(&[Spec::plain("Forest")], &Rules { sphere: true, nyx: true, ..Rules::default() }, 40);
    assert_eq!(total_mana(&g, P0, false), 1, "Nyxbloom replaces G with GGG; Sphere must replace that with C");
    assert!(can_pay(&g, P0, 0, "C", false));
    assert!(!can_pay(&g, P0, 0, "G", false));
}

#[test]
#[ignore = "adv4: Signet net-yield model loses activation cost and pair, open"]
fn a_signet_needs_seed_mana_and_preserves_both_colours() {
    let mut g = board();
    perm(&mut g, P0, "Azorius Signet");
    let without_seed = can_pay(&g, P0, 0, "W", false);
    lands(&mut g, P0, "Forest", 1, false);
    let seeded_pair = can_pay(&g, P0, 0, "WU", false);
    assert_eq!(
        (without_seed, seeded_pair),
        (false, true),
        "without mana the Signet cannot activate; with G it makes WU"
    );
}

#[test]
#[ignore = "adv4: Cub extra is attributed to the creature by ManaTapped, open"]
fn cub_bonus_is_not_mana_produced_by_the_creature_for_tyvar() {
    let mut g = board();
    let elf = perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P0, "Badgermole Cub");
    perm(&mut g, P0, "Tyvar the Bellicose");
    assert!(pay(&mut g, P0, 0, "GG", false).unwrap());
    assert_eq!(g.perm(elf).plus, 1, "Elf produced G; Cub produced the extra G");
}

#[test]
#[ignore = "adv4: ManaTapped receives spent rather than produced mana, open"]
fn tyvar_reads_produced_mana_even_when_most_floats() {
    let mut g = board();
    let elf = perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P0, "Nyxbloom Ancient");
    perm(&mut g, P0, "Tyvar the Bellicose");
    assert!(pay(&mut g, P0, 0, "G", false).unwrap());
    assert_eq!(g.perm(elf).plus, 3, "the mana ability produced GGG");
}

#[test]
fn animated_lands_follow_the_live_controller_and_are_counted_once() {
    let mut g = board();
    let l = lands(&mut g, P0, "Swamp", 1, false)[0];
    let body = sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    assert_eq!(sim_core::impls::lands::count(&g, P0), 1);
    g.perm_mut(body).phased = true;
    assert_eq!(sim_core::impls::lands::count(&g, P0), 0);
    g.perm_mut(body).phased = false;
    g.perm_mut(body).owner = P1;
    g.player_mut(P0).perms.retain(|&m| m != body);
    g.player_mut(P1).perms.push(body);
    assert_eq!(sim_core::impls::lands::count(&g, P0), 0);
    assert_eq!(sim_core::impls::lands::controlled(&g, P1).collect::<Vec<_>>(), vec![l]);
    sim_core::engine::zones::die(&mut g, body, "destroy").unwrap();
    assert_eq!(sim_core::impls::lands::count(&g, P1), 0);
}

#[test]
fn a_copied_creature_land_listed_in_both_zones_counts_once() {
    let mut g = board();
    let forest = card(&g, "Forest");
    let exc = sim_core::state::CopyExc {
        add_types: sim_core::cards::Types::CREATURE,
        add_subtype: Some("dragon"),
        pt: Some((3, 3)),
        fly: true,
        ..Default::default()
    };
    let l = sim_core::engine::turn::enter_token_land_copy(&mut g, P0, forest, exc).unwrap().unwrap();
    assert!(g.player(P0).lands.contains(&l) && g.player(P0).perms.contains(&l));
    assert_eq!(sim_core::impls::lands::count(&g, P0), 1);
    assert_eq!(sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false), l);
    assert_eq!(sim_core::impls::lands::count(&g, P0), 1);
    sim_core::engine::zones::die(&mut g, l, "destroy").unwrap();
    assert_eq!(sim_core::impls::lands::count(&g, P0), 0);
}

#[test]
fn convoke_and_earthcraft_do_not_trigger_cub() {
    let mut g = board();
    let cub = perm(&mut g, P0, "Badgermole Cub");
    let body = token(&mut g, P0, 1);
    assert_eq!(mana_units(&g, P0, true).iter().find(|w| w.src == mana::Source::Perm(body)).unwrap().amt, 1);
    perm(&mut g, P0, "Earthcraft");
    lands(&mut g, P0, "Forest", 1, true);
    g.perm_mut(body).sick = true;
    g.perm_mut(cub).tapped = true;
    hand(&mut g, P0, &["Thrasios, Triton Hero"]);
    let opts = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    let o = opts.iter().find(|o| o.label.contains("untap a basic land (Earthcraft)")).expect("Earthcraft option");
    assert!(sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert_eq!(total_mana(&g, P0, false), 1, "only the untapped Forest; tapping for Earthcraft made no mana");
}

#[test]
fn large_identical_creature_classes_do_not_exhaust_the_node_budget() {
    let mut g = board();
    perm(&mut g, P0, "Cryptolith Rite");
    for _ in 0..200 {
        token(&mut g, P0, 1);
    }
    let u = mana_units(&g, P0, false);
    let before = sim_core::engine::mana_search::LIMIT_HITS.load(Ordering::Relaxed);
    let start = Instant::now();
    for (generic, pips) in [(195, "WUBRG"), (0, "WUBRG"), (195, "WUBRGC")] {
        let got = plan_pay(&g, &u, generic, pips);
        assert_eq!(got.is_some(), !pips.contains('C'));
    }
    eprintln!(
        "200 Rite creatures, three plans: {:?}; LIMIT_HITS delta={}",
        start.elapsed(),
        sim_core::engine::mana_search::LIMIT_HITS.load(Ordering::Relaxed) - before
    );
}

#[test]
fn node_limit_stress_on_one_colour_lotuses() {
    for n in [15usize, 50, 200] {
        let mut g = board();
        for _ in 0..n {
            perm(&mut g, P0, "Gilded Lotus");
        }
        // Four demands each just below a multiple of three leave four fragmented spare mana. The fifth demand
        // needs two more Lotus taps than remain. Counting total mana or individual colours cannot prove this.
        let k = (3 * n - 1) / 4;
        let k = k - (k + 1) % 3;
        let rem = 3 * n - 4 * k;
        let pips = format!("{}{}{}{}{}", "W".repeat(k), "U".repeat(k), "B".repeat(k), "R".repeat(k), "G".repeat(rem));
        assert!(4 * k.div_ceil(3) + rem.div_ceil(3) > n, "analytically unpayable fixture");
        let before = sim_core::engine::mana_search::LIMIT_HITS.load(Ordering::Relaxed);
        let start = Instant::now();
        assert!(!can_pay(&g, P0, 0, &pips, false));
        eprintln!(
            "{n} one-colour Lotuses, {} pips: {:?}, LIMIT_HITS delta={}",
            pips.len(),
            start.elapsed(),
            sim_core::engine::mana_search::LIMIT_HITS.load(Ordering::Relaxed) - before
        );
    }
}

#[test]
#[ignore = "adv4: NODE_LIMIT refuses constructively payable colour-fragmented boards, open"]
fn node_limit_must_not_refuse_a_payable_fragmented_colour_cost() {
    let mut refused = vec![];
    for n in [15usize, 50, 200] {
        let mut g = board();
        for _ in 0..n {
            perm(&mut g, P0, "Gilded Lotus");
        }
        g.player_mut(P0).treasures = 3;
        let k = (3 * n - 1) / 4;
        let k = k - (k + 1) % 3;
        let rem = 3 * n - 4 * k;
        // A constructive witness: two Treasures pay W, one pays G. The rest fit in exactly n monocolour Lotus taps.
        assert_eq!((k - 2).div_ceil(3) + 3 * k.div_ceil(3) + (rem - 1).div_ceil(3), n);
        let pips = format!("{}{}{}{}{}", "W".repeat(k), "U".repeat(k), "B".repeat(k), "R".repeat(k), "G".repeat(rem));
        let before = sim_core::engine::mana_search::LIMIT_HITS.load(Ordering::Relaxed);
        let start = Instant::now();
        let got = can_pay(&g, P0, 0, &pips, false);
        eprintln!(
            "payable {n} Lotuses + 3 Treasures: {:?}, LIMIT_HITS delta={}, accepted={got}",
            start.elapsed(),
            sim_core::engine::mana_search::LIMIT_HITS.load(Ordering::Relaxed) - before
        );
        if !got {
            refused.push(n);
        }
    }
    assert!(refused.is_empty(), "three Treasures repair the colour fragmentation; refused sizes {refused:?}");
}

#[test]
fn x_costs_reserve_coloured_pips_instead_of_treating_total_as_x() {
    let mut g = board();
    lands(&mut g, P0, "Island", 1, false);
    lands(&mut g, P0, "Forest", 1, false);
    perm(&mut g, P0, "Sol Ring");
    let c = card(&g, "Hydroid Krasis");
    let upper = mana::total_mana_spell(&g, P0, c, false);
    assert_eq!(upper, 4);
    assert_eq!(sim_core::ai::brain::max_x(&g, P0, c, 1, false), 2);
    for x in 0..=2 {
        assert!(sim_core::ai::brain::can_pay_x(&g, P0, c, x, 1, false));
    }
    assert!(
        !sim_core::ai::brain::can_pay_x(&g, P0, c, upper as i32, 1, false),
        "total_mana is a colour-blind bound, not a payable X"
    );
}

#[test]
#[ignore = "adv4: damage floor payment executes a lethal activation order, open"]
fn a_payment_under_a_damage_floor_must_sequence_life_costs_before_damage() {
    let mut g = instantiate(
        &[Spec::plain("City of Brass"), Spec::plain("Mana Confluence")],
        &Rules { floor: true, ..Rules::default() },
        2,
    );
    assert!(can_pay(&g, P0, 0, "UB", false), "Confluence then Brass pays UB and leaves 1 life");
    assert!(pay(&mut g, P0, 0, "UB", false).unwrap());
    assert!(
        g.player(P0).alive && g.player(P0).life == 1,
        "payment execution must use a surviving activation order: life={}, alive={}",
        g.player(P0).life,
        g.player(P0).alive
    );
}

#[test]
fn damage_floor_prices_must_not_discard_a_surviving_generic_payment() {
    let specs = [Spec::plain("Mana Confluence"), Spec::plain("Ancient Tomb"), Spec::plain("Ancient Tomb")];
    let r = Rules { floor: true, ..Rules::default() };
    let mut g = instantiate(&specs, &r, 2);
    let reach = reachable(&specs, &r, 2);
    for generic in 1..=4 {
        assert!(oracle_loss(&reach, 2, generic, "").is_some());
        assert!(can_pay(&g, P0, generic, "", false), "Tombs can make four mana without killing at 2 life");
    }
    assert!(pay(&mut g, P0, 4, "", false).unwrap());
    assert_eq!(g.player(P0).life, 1);
}

#[test]
#[ignore = "adv4: Blackblade still reads lands.len instead of controlled lands, open"]
fn blackblade_counts_an_animated_land() {
    let mut g = board();
    let land = lands(&mut g, P0, "Swamp", 1, false)[0];
    let body = token(&mut g, P0, 2);
    let blade = perm(&mut g, P0, "Blackblade Reforged");
    g.perm_mut(blade).attached = Some(body);
    let before = sim_core::engine::values::epow(&g, body);
    sim_core::impls::lands::animate(&mut g, P0, land, 2, 2, &[], false);
    assert_eq!(
        sim_core::engine::values::epow(&g, body),
        before,
        "a land becoming a creature does not reduce Blackblade's bonus"
    );
}

#[test]
fn pain_land_leftovers_match_manual_tapping_with_kinnan_and_nyxbloom() {
    for human in [false, true] {
        for name in ["Underground River", "Talisman of Progress"] {
            let mut g = instantiate(&[Spec::plain(name)], &Rules { nyx: true, kinnan: true, ..Rules::default() }, 40);
            if human {
                seat(&mut g, P0, vec![]);
                assert!(hm::tap_to_pay(&mut g, P0, 0, "C").unwrap());
                assert!(hm::pay_from_pool(&mut g, P0, 0, "C").is_none());
                assert_eq!(g.player(P0).pool.m[5], if name == "Underground River" { 2 } else { 3 });
                assert_eq!(g.player(P0).pool.total(), if name == "Underground River" { 2 } else { 3 });
            } else {
                assert!(pay(&mut g, P0, 0, "C", false).unwrap());
                let n = if name == "Underground River" { 2 } else { 3 };
                assert!(can_pay(&g, P0, 0, &"C".repeat(n), false), "{name} must leave only colourless mana");
                assert!(!can_pay(&g, P0, 0, "U", false), "{name} tapped for C cannot leave U");
            }
        }
    }
}

#[test]
#[ignore = "adv4: automatic sources include unasked Treasure sacrifices, open"]
fn automatic_payment_does_not_sacrifice_treasures_unasked() {
    let mut g = board();
    g.player_mut(P0).treasures = 1;
    seat(&mut g, P0, vec![]);
    let offered = hm::can_tap_to_pay(&g, P0, 1, "");
    let worked = hm::tap_to_pay(&mut g, P0, 1, "").unwrap();
    assert_eq!(
        (offered, worked, g.player(P0).treasures),
        (false, false, 1),
        "automatic payment promises not to sacrifice a source unasked"
    );
}

#[test]
#[ignore = "adv4: automatic plan ignores nonartifact spending restriction, open"]
fn automatic_payment_does_not_promise_restricted_artifact_mana_for_a_nonartifact() {
    let mut g = board();
    perm(&mut g, P0, "The Mightstone and Weakstone");
    lands(&mut g, P0, "Plains", 1, false);
    let spell = card(&g, "Archon of Emeria");
    g.pay_for = Some(spell);
    g.player_mut(P0).pool.spending = Some(Spending::Card(spell));
    seat(&mut g, P0, vec![]);
    let offered = hm::can_tap_to_pay(&g, P0, 2, "W");
    let worked = hm::tap_to_pay(&mut g, P0, 2, "W").unwrap();
    assert_eq!(
        (offered, worked),
        (false, false),
        "restricted mana cannot pay for a nonartifact; an offer must succeed"
    );
    assert!(!g.perm(g.player(P0).lands[0]).tapped, "refusal must leave sources untouched");
}

#[test]
#[ignore = "adv4: late extra_mana sources miss Cub bonus, open"]
fn cub_bonus_applies_to_a_mana_ability_granted_by_rishkar() {
    let mut g = board();
    let cub = perm(&mut g, P0, "Badgermole Cub");
    let rishkar = perm(&mut g, P0, "Rishkar, Peema Renegade");
    let body = token(&mut g, P0, 1);
    g.perm_mut(body).plus = 1;
    g.perm_mut(cub).tapped = true;
    g.perm_mut(rishkar).tapped = true;
    let available = total_mana(&g, P0, false);
    assert!(pay(&mut g, P0, 0, "G", false).unwrap());
    assert_eq!(g.player(P0).mana.get(Kind::G), 1, "Cub must still add G when the mana ability was granted by Rishkar");
    assert_eq!(available, 2);
}

#[test]
fn restricted_pool_buckets_and_plain_floating_mana_are_used_only_where_legal() {
    for allowed in [false, true] {
        let mut g = board();
        let spell = card(&g, if allowed { "Sol Ring" } else { "Archon of Emeria" });
        g.pay_for = Some(spell);
        g.player_mut(P0).pool.spending = Some(Spending::Card(spell));
        g.player_mut(P0).pool.art = 2;
        g.player_mut(P0).pool.creature[0] = 1;
        g.player_mut(P0).mana.add(Kind::U, 1);
        seat(&mut g, P0, vec![]);
        assert!(hm::can_tap_to_pay(&g, P0, 0, "U"));
        assert_eq!(hm::can_tap_to_pay(&g, P0, 3, ""), allowed);
        assert!(hm::tap_to_pay(&mut g, P0, 0, "U").unwrap());
        assert!(hm::pay_from_pool(&mut g, P0, 0, "U").is_none());
        assert_eq!(g.player(P0).pool.art, 2);
    }
}

fn option_utility(g: &mut Game, post: bool, name: &str) -> f64 {
    sim_core::ai::brain::main_options(g, P0, post).unwrap().into_iter().find(|o| o.label == name).unwrap().utility
}

#[test]
#[ignore = "adv4: lethal estimate allows only one blocker per trampler, open"]
fn two_blockers_can_both_stop_the_same_trampler() {
    let mut g = board();
    perm(&mut g, P0, "Cryptolith Rite");
    let a = token(&mut g, P0, 6);
    g.perm_mut(a).eot_kw.push("trample");
    token(&mut g, P1, 3);
    token(&mut g, P1, 3);
    g.player_mut(P1).life = 3;
    hand(&mut g, P0, &["Llanowar Elves"]);
    let normal = option_utility(&mut g, true, "Llanowar Elves");
    let held = option_utility(&mut g, false, "Llanowar Elves");
    assert!(
        normal - held < sim_core::ai::brain::LETHAL_HELD_BACK,
        "two 3/3 blockers absorb all six damage, so no kill is lost: penalty={}",
        normal - held
    );
}

#[test]
#[ignore = "adv4: lethal estimate uses first blocker toughness for all blocks, open"]
fn trample_block_estimate_does_not_depend_on_the_first_blockers_toughness() {
    let penalty = |small_first: bool| {
        let mut g = board();
        perm(&mut g, P0, "Cryptolith Rite");
        let a = token(&mut g, P0, 6);
        g.perm_mut(a).eot_kw.push("trample");
        for size in if small_first { [1, 6] } else { [6, 1] } {
            token(&mut g, P1, size);
        }
        g.player_mut(P1).life = 5;
        hand(&mut g, P0, &["Llanowar Elves"]);
        option_utility(&mut g, true, "Llanowar Elves") - option_utility(&mut g, false, "Llanowar Elves")
    };
    assert_eq!(penalty(true), penalty(false), "blocker list order cannot change whether the attack is lethal");
}

#[test]
fn plan_probe_keeps_the_original_random_stream_people_and_player_statistics() {
    let mut g = board();
    perm(&mut g, P0, "Cryptolith Rite");
    token(&mut g, P0, 10);
    lands(&mut g, P0, "Island", 4, false);
    lands(&mut g, P0, "Swamp", 4, false);
    lands(&mut g, P0, "Forest", 4, false);
    lands(&mut g, P0, "Mountain", 4, false);
    lands(&mut g, P0, "Plains", 4, false);
    hand(&mut g, P0, &["Arcane Omens"]);
    hand(&mut g, P1, &["Island", "Sol Ring", "Brainstorm", "Swamp"]);
    let rng = g.rng.clone();
    let players = format!("{:?}", g.players);
    let stats = format!("{:?}", sim_core::ai::search::stats());
    let mut ordinary = g.clone();
    let ordinary_options = sim_core::ai::brain::main_options(&mut ordinary, P0, false).unwrap();
    g.player_mut(P1).life = 10;
    let h = seat(&mut g, P1, vec![]);
    let before = format!("{:?}", g.players);
    let probed = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    assert!(probed.iter().any(|o| o.label.starts_with("Arcane Omens (")));
    assert_eq!(
        probed.iter().map(|o| (&o.label, o.utility)).collect::<Vec<_>>(),
        ordinary_options.iter().map(|o| (&o.label, o.utility)).collect::<Vec<_>>(),
        "no option should change when Omens leaves the whole attack available"
    );
    assert_eq!(g.rng, rng);
    assert_eq!(format!("{:?}", g.players), before);
    assert_eq!(format!("{:?}", ordinary.players), players);
    assert_eq!(format!("{:?}", sim_core::ai::search::stats()), stats);
    assert!(h.asked().is_empty() && h.told().is_empty());
    // The subsequent main-phase decisions still use exactly the same random stream.
    assert_eq!(g.rng.next_u64(), ordinary.rng.next_u64());
}

#[test]
fn exact_search_prices_and_rooms_match_small_exhaustive_boards() {
    let mut pairs = 0;
    let before = sim_core::engine::mana_search::SEARCHES.load(Ordering::Relaxed);
    for life in 1..=5 {
        for first in ["City of Brass", "Mana Confluence", "Underground River", "Ancient Tomb"] {
            for last in ["Lotus Field", "Gilded Lotus", "Azorius Chancery", "Golgari Rot Farm"] {
                let specs = [Spec::plain(first), Spec::plain(last)];
                let r = Rules { leyline: true, ..Rules::default() };
                let g = instantiate(&specs, &r, life);
                let reach = reachable(&specs, &r, life);
                for pips in ["", "BGG", "UUW", "WUB", "CC", "CCCC", "BBGG", "WUBRG"] {
                    for generic in 0..=5 {
                        pairs += 1;
                        assert_eq!(
                            can_pay(&g, P0, generic, pips, false),
                            oracle_loss(&reach, life, generic, pips).is_some(),
                            "{specs:?} life={life}: {generic}+{pips}"
                        );
                    }
                }
            }
        }
    }
    eprintln!(
        "cut/room/price matrix: {pairs} pairs; exact searches delta={}",
        sim_core::engine::mana_search::SEARCHES.load(Ordering::Relaxed) - before
    );
}

#[test]
#[ignore = "adv4: generic reconstruction spends unpriced painful ability, open"]
fn aura_generic_reconstruction_keeps_the_ability_whose_price_was_searched() {
    let mut results = vec![];
    for (human, life) in [(true, 1), (false, 3), (false, 40)] {
        let specs = [
            Spec::plain("Golgari Rot Farm"),
            Spec { name: "Ancient Tomb", auras: vec!["Wild Growth"] },
            Spec { name: "Mana Confluence", auras: vec!["Wild Growth"] },
        ];
        let r = Rules { urborg: true, ..Rules::default() };
        let mut g = instantiate(&specs, &r, life);
        assert_eq!(oracle_loss(&reachable(&specs, &r, life), life, 6, ""), Some(0));
        if human {
            seat(&mut g, P0, vec![]);
            assert!(hm::can_tap_to_pay(&g, P0, 6, ""));
            assert!(hm::tap_to_pay(&mut g, P0, 6, "").unwrap());
        } else {
            assert!(can_pay(&g, P0, 6, "", false));
            assert!(pay(&mut g, P0, 6, "", false).unwrap());
        }
        results.push((human, life, g.player(P0).life));
    }
    assert_eq!(
        results,
        vec![(true, 1, 1), (false, 3, 3), (false, 40, 40)],
        "Karoo's BG and two Swamp abilities plus two Growth triggers make six painlessly"
    );
}

#[test]
#[ignore = "adv4: nonadditive floor prices allow lethal payments, open"]
fn price_floor_knapsack_and_identical_classes_preserve_surviving_payments() {
    let mut refused = 0;
    let mut excessive = 0;
    let mut lethal = 0;
    let mut pairs = 0;
    for life in 1..=4 {
        for a in ["Mana Confluence", "City of Brass", "Underground River", "Ancient Tomb"] {
            for b in ["Mana Confluence", "City of Brass", "Lotus Field"] {
                for c in ["City of Brass", "Ancient Tomb", "Golgari Rot Farm"] {
                    let specs = [Spec::plain(a), Spec::plain(b), Spec::plain(c)];
                    let r = Rules { floor: true, ..Rules::default() };
                    let g = instantiate(&specs, &r, life);
                    let reach = reachable(&specs, &r, life);
                    for pips in ["", "U", "BGG", "WUB", "CC"] {
                        for generic in 0..=4 {
                            pairs += 1;
                            let want = oracle_loss(&reach, life, generic, pips);
                            let got = can_pay(&g, P0, generic, pips, false);
                            if want.is_some() && !got {
                                if refused < 3 {
                                    eprintln!("floor refused {specs:?} life={life} {generic}+{pips}");
                                }
                                refused += 1;
                            }
                            if got {
                                let mut copy = g.clone();
                                assert!(pay(&mut copy, P0, generic, pips, false).unwrap());
                                lethal += usize::from(copy.player(P0).life <= 0);
                                if let Some(loss) = want {
                                    if life - copy.player(P0).life > loss {
                                        if excessive < 3 {
                                            eprintln!(
                                                "floor excess {specs:?} life={life} {generic}+{pips}: want={loss}, got={}",
                                                life - copy.player(P0).life
                                            );
                                        }
                                        excessive += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    eprintln!(
        "floor/classes/knapsack matrix: pairs={pairs}, refused={refused}, excessive={excessive}, lethal={lethal}"
    );
    assert_eq!((refused, excessive, lethal), (0, 0, 0));
}

thread_local! {
    // Timing only, no game reads these counters. (ordinary ns, repeated ns, ordinary calls, repeated calls)
    static HOOK_TIME: std::cell::Cell<(u64, u64, u64, u64)> = const { std::cell::Cell::new((0, 0, 0, 0)) };
}

fn timed_ability_options(
    g: &mut Game,
    src: PermId,
    p: PlayerId,
    post: Option<bool>,
) -> sim_core::flow::Res<Vec<sim_core::hooks::Opt>> {
    let repeated = !g.keep_untapped.is_empty();
    let f = registry().get(g.perm(src).card()).unwrap().options.unwrap();
    let start = Instant::now();
    let result = f(g, src, p, post);
    let elapsed = start.elapsed().as_nanos() as u64;
    HOOK_TIME.with(|t| {
        let (a, b, n, m) = t.get();
        t.set(if repeated { (a, b + elapsed, n, m + 1) } else { (a + elapsed, b, n + 1, m) });
    });
    result
}

#[test]
fn repeated_ability_hook_share_of_a_complete_test_position_game() {
    let mut g = table(&["kefka", "seph"]);
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters("WUBRG");
    g.player_mut(P0).turns = 10;
    g.player_mut(P1).life = 40;
    g.step = Step::Main1;
    perm(&mut g, P0, "Cryptolith Rite");
    lands(&mut g, P0, "Forest", 3, false);
    lands(&mut g, P0, "Plains", 2, false);
    for name in ["Thrasios, Triton Hero", "Ezuri, Renegade Leader", "Captain Sisay"] {
        perm(&mut g, P0, name);
    }
    for _ in 0..12 {
        let m = token(&mut g, P0, 2);
        g.perm_mut(m).ttypes = vec!["elf"];
    }
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.is_creature(m)).count(), 15);
    let mut instrumented = sim_core::hooks::Registry::new(&g.db);
    instrumented.creature_pt = g.registry.creature_pt.clone();
    instrumented.token_pt = g.registry.token_pt.clone();
    for (i, d) in g.db.iter().enumerate() {
        if let Some(imp) = g.registry.get(sim_core::ids::CardId(i as u16)) {
            instrumented.on(&g.db, &d.name, *imp).unwrap();
        }
    }
    for name in ["Thrasios, Triton Hero", "Ezuri, Renegade Leader", "Captain Sisay"] {
        instrumented.card(&g.db, name).unwrap().options = Some(timed_ability_options);
    }
    g.registry = std::sync::Arc::new(instrumented);
    g.player_mut(P0).land_turn = g.player(P0).turns as i32;
    HOOK_TIME.with(|t| t.set((0, 0, 0, 0)));
    let start = Instant::now();
    sim_core::engine::turn::continue_turn(&mut g, P0, Step::Main1).unwrap();
    let elapsed = start.elapsed().as_nanos() as u64;
    let (ordinary, repeated, calls, repeated_calls) = HOOK_TIME.with(|t| t.get());
    eprintln!(
        "complete test-position game: {elapsed} ns; ability hooks ordinary={ordinary} ns/{calls} calls, repeated={repeated} ns/{repeated_calls} calls; repeated share={:.2}%",
        100.0 * repeated as f64 / elapsed as f64
    );
    assert!(g.over && g.winner == Some(P0), "fixture must finish a game, not estimate an unfinished run");
    assert!(calls > 0 && repeated_calls > 0);
}

#[test]
fn manual_and_automatic_bonus_mana_have_the_same_fixed_colours() {
    for manual in [false, true] {
        let mut g = instantiate(
            &[Spec::plain("Birds of Paradise")],
            &Rules { nyx: true, kinnan: true, cub: true, ..Rules::default() },
            40,
        );
        perm(&mut g, P0, "Badgermole Cub");
        seat(&mut g, P0, vec![]);
        if manual {
            let source = hm::sources(&g, P0).into_iter().find(|s| s.name.starts_with("Birds of Paradise")).unwrap();
            assert_eq!(hm::tap(&mut g, P0, source.id as i64, Some('U')).unwrap(), None);
        } else {
            assert!(hm::can_tap_to_pay(&g, P0, 0, "U"));
            assert!(hm::tap_to_pay(&mut g, P0, 0, "U").unwrap());
        }
        assert_eq!(g.player(P0).pool.m, [0, 4, 0, 0, 2, 0, 0], "manual={manual}: Birds UUU, Kinnan U, two Cubs GG");
        assert!(hm::pay_from_pool(&mut g, P0, 0, "U").is_none());
        assert_eq!(g.player(P0).pool.m, [0, 3, 0, 0, 2, 0, 0]);
    }
}

#[test]
fn several_land_auras_are_separate_triggers_and_match_manual_taps() {
    for manual in [false, true] {
        let specs = [Spec { name: "Forest", auras: vec!["Wild Growth", "Overgrowth", "Utopia Sprawl"] }];
        let r = Rules { nyx: true, ghast: true, urborg: true, ..Rules::default() };
        let mut g = instantiate(&specs, &r, 40);
        seat(&mut g, P0, vec![]);
        if manual {
            let source = hm::sources(&g, P0).into_iter().find(|s| s.name.starts_with("Forest")).unwrap();
            assert_eq!(hm::tap(&mut g, P0, source.id as i64, Some('B')).unwrap(), None);
        } else {
            assert!(hm::can_tap_to_pay(&g, P0, 0, "BBBBGGGU"));
            assert!(hm::tap_to_pay(&mut g, P0, 0, "BBBBGGGU").unwrap());
        }
        assert_eq!(g.player(P0).pool.m, [0, 1, 4, 0, 3, 0, 0], "manual={manual}: only the land's own B is tripled");
        assert_eq!(g.player(P0).life, 40, "Urborg lends a painless B ability");
    }
}

#[test]
#[ignore = "adv4: Signet activation/net-yield model disagrees with Oracle sequences, open"]
fn independent_random_signets() {
    let c = sweep(0x4ad6, 240, false, true, false);
    assert_eq!((c.refused, c.accepted, c.failed, c.lethal, c.excess_life, c.wrong_total), (0, 0, 0, 0, 0, 0));
}

#[test]
#[ignore = "adv4: gathering floating mana deletes step-limited restricted buckets, open"]
fn gathering_step_restricted_mana_preserves_it_for_legal_payments() {
    use sim_core::engine::pool::{Keep, Key, Restr};
    let mut g = board();
    let artifact = card(&g, "Sol Ring");
    g.player_mut(P0).pool.spending = Some(Spending::Card(artifact));
    // This is exactly the key float_made uses for The Mightstone and Weakstone's own mana, in auto_pay.
    g.player_mut(P0).mana.add_key(Key { kind: Kind::C, restr: Restr::NotNonartifact, keep: Keep::Step }, 2);
    seat(&mut g, P0, vec![]);
    hm::gather_floating(&mut g, P0);
    assert_eq!(g.player(P0).pool.total(), 2, "gathering must transfer this bucket, not erase it");
    assert!(hm::pool_can_pay(&g, P0, 2, ""));
}

/// Restricted sources without Signets: the AI's answers are the oracle's
#[test]
fn independent_random_restricted_sources() {
    let c = sweep(0x4ad7, 400, false, false, true);
    assert_eq!((c.refused, c.accepted, c.failed, c.lethal, c.excess_life, c.wrong_total), (0, 0, 0, 0, 0, 0));
    assert_eq!(c.human_refused, 0);
}

// ---------------------------------------------------------------- what the least-life rule spends
/// The planner takes the payment that loses the least life whatever else it uses up
#[test]
#[ignore = "adv4: the least-life search sacrifices a Treasure to save 1 life, open"]
fn the_ai_does_not_sacrifice_a_treasure_to_save_one_life() {
    let mut g = board();
    lands(&mut g, P0, "City of Brass", 1, false);
    g.player_mut(P0).treasures = 1;
    assert!(pay(&mut g, P0, 0, "U", false).unwrap());
    assert_eq!(
        (g.player(P0).treasures, g.player(P0).life),
        (1, 39),
        "at 40 life the land that untaps next turn pays, not the Treasure that is gone for good"
    );
}

#[test]
#[ignore = "adv4: the least-life search sacrifices a land (Rain of Filth) to save 2 life, open"]
fn the_ai_does_not_sacrifice_lands_to_rain_of_filth_to_save_life() {
    let mut g = board();
    lands(&mut g, P0, "Ancient Tomb", 1, false);
    lands(&mut g, P0, "Swamp", 1, true);
    let stamp = g.turn_stamp();
    g.player_mut(P0).flag_turn.insert("rain_of_filth", stamp);
    assert!(sim_core::impls::t6_blue::rain_of_filth_active(&g, P0));
    assert!(pay(&mut g, P0, 2, "", false).unwrap());
    assert_eq!(
        (g.player(P0).lands.len(), g.player(P0).life),
        (2, 38),
        "Ancient Tomb's {{C}}{{C}} pays; no land is sacrificed"
    );
}

#[test]
#[ignore = "adv4: the least-life search sacrifices an artifact (Priest of Yawgmoth) to save 2 life, open"]
fn the_ai_does_not_sacrifice_an_artifact_to_save_two_life() {
    let mut g = board();
    lands(&mut g, P0, "Ancient Tomb", 1, false);
    perm(&mut g, P0, "Priest of Yawgmoth");
    let fodder = perm(&mut g, P0, "Ichor Wellspring");
    assert!(mana_units(&g, P0, false).iter().any(|w| matches!(w.src, mana::Source::Priest(..))), "fixture");
    assert!(pay(&mut g, P0, 2, "", false).unwrap());
    assert!(g.perm(fodder).on_bf && g.player(P0).life == 38, "Ancient Tomb pays; the artifact stays");
}

#[test]
#[ignore = "adv4: a person's automatic payment sacrifices a Treasure although a land could pay, open"]
fn an_automatic_payment_takes_the_land_before_the_treasure() {
    let mut g = board();
    lands(&mut g, P0, "City of Brass", 1, false);
    g.player_mut(P0).treasures = 1;
    seat(&mut g, P0, vec![]);
    assert!(hm::can_tap_to_pay(&g, P0, 1, ""));
    assert!(hm::tap_to_pay(&mut g, P0, 1, "").unwrap());
    assert_eq!(g.player(P0).treasures, 1, "nobody asked for the Treasure to be sacrificed");
}

// ---------------------------------------------------------------- item 3: X
/// `max_x` against the oracle: the largest X the sources really pay with the coloured pips, and every X below it too
#[test]
fn every_x_up_to_max_x_is_payable_and_none_above() {
    let mut rng = sim_core::rng::Rng::from_u64(0x4ad8);
    let names = [
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Bayou",
        "Underground Sea",
        "Underground River",
        "Battlefield Forge",
        "Ancient Tomb",
        "City of Brass",
        "Mana Confluence",
        "Golgari Rot Farm",
        "Lotus Field",
        "Gilded Lotus",
        "Sol Ring",
        "Talisman of Progress",
        "Birds of Paradise",
        "Treasure",
    ];
    let (mut checked, mut none) = (0, 0);
    for i in 0..400 {
        let specs: Vec<Spec> =
            (0..3 + rng.below(3)).map(|_| Spec::plain(names[rng.below(names.len() as u64) as usize])).collect();
        let r = Rules {
            ghast: i % 5 == 0,
            wake: i % 5 == 1,
            kinnan: i % 5 == 2,
            nyx: i % 7 == 0,
            leyline: i % 7 == 1,
            ..Rules::default()
        };
        let life = [1, 2, 3, 5, 40][rng.below(5) as usize];
        let g = instantiate(&specs, &r, life);
        let reach = reachable(&specs, &r, life);
        let total = mana::total_mana(&g, P0, false);
        for (name, pips) in
            [("Hydroid Krasis", "GU"), ("Torment of Hailfire", "BB"), ("Comet Storm", "RR"), ("Disintegrate", "R")]
        {
            let c = card(&g, name);
            let payable: Vec<i32> =
                (0..=total as i32 + 1).filter(|&x| oracle_loss(&reach, life, x as u32, pips).is_some()).collect();
            let want = payable.iter().copied().max();
            for x in 0..=total as i32 + 1 {
                assert_eq!(
                    sim_core::ai::brain::can_pay_x(&g, P0, c, x, 1, false),
                    payable.contains(&x),
                    "{name} X={x} {specs:?} {r:?} life={life}"
                );
            }
            assert_eq!(sim_core::ai::brain::max_x(&g, P0, c, 1, false), want.unwrap_or(0), "{name} {specs:?} {r:?}");
            none += usize::from(want.is_none());
            checked += 1;
            // the payment for the largest X is made, at the least life
            if let Some(x) = want {
                let mut paid = g.clone();
                assert!(sim_core::ai::brain::pay_x(&mut paid, P0, c, x, 1, false).unwrap());
                assert_eq!(Some(life - paid.player(P0).life), oracle_loss(&reach, life, x as u32, pips));
            }
        }
    }
    eprintln!("X spells: {checked} boards and spells, {none} not castable at X = 0");
    assert!(none > 100 && checked - none > 500);
}

// ---------------------------------------------------------------- item 5: a person
/// What the automatic payment leaves in the pool (before the cost is paid) is one of the results of tapping exactly those
/// sources by hand, and costs the life that takes
#[test]
#[ignore = "adv4: same-type bonus mana of a pain source tapped for {C} floats coloured, open"]
fn automatic_payment_leaves_what_manual_taps_of_those_sources_make() {
    let mut rng = sim_core::rng::Rng::from_u64(0x4ad9);
    let names = [
        "Plains",
        "Island",
        "Swamp",
        "Forest",
        "Bayou",
        "Underground Sea",
        "Underground River",
        "Battlefield Forge",
        "Ancient Tomb",
        "City of Brass",
        "Mana Confluence",
        "Golgari Rot Farm",
        "Azorius Chancery",
        "Lotus Field",
        "Gilded Lotus",
        "Sol Ring",
        "Talisman of Progress",
        "Birds of Paradise",
        "Llanowar Elves",
    ];
    let (mut payments, mut any_left, mut bad) = (0, 0, vec![]);
    for i in 0..600 {
        let specs: Vec<Spec> =
            (0..2 + rng.below(3)).map(|_| Spec::plain(names[rng.below(names.len() as u64) as usize])).collect();
        let r = Rules {
            ghast: i % 7 == 0,
            wake: i % 7 == 1,
            kinnan: i % 7 == 2,
            cub: i % 7 == 3,
            nyx: i % 11 == 0,
            urborg: i % 9 == 0,
            leyline: i % 9 == 1,
            ..Rules::default()
        };
        let mut g = instantiate(&specs, &r, 40);
        seat(&mut g, P0, vec![]);
        for (generic, pips) in [(0, "U"), (1, "B"), (2, ""), (1, "GG"), (3, "W"), (0, "C"), (0, "WUB"), (4, "")] {
            let mut p = g.clone();
            if !hm::can_tap_to_pay(&p, P0, generic, pips) {
                continue;
            }
            assert!(hm::tap_to_pay(&mut p, P0, generic, pips).unwrap());
            payments += 1;
            // the sources tapped, in the order `instantiate` made them (lands and permanents apart)
            let offset = usize::from(r.urborg);
            let (mut l, mut m) = (offset, p.player(P0).perms.len());
            m -= specs.iter().filter(|s| !LAND_NAMES.contains(&s.name)).count();
            let mut used = vec![];
            for s in &specs {
                let tapped = if LAND_NAMES.contains(&s.name) {
                    l += 1;
                    p.perm(p.player(P0).lands[l - 1]).tapped
                } else {
                    m += 1;
                    p.perm(p.player(P0).perms[m - 1]).tapped
                };
                if tapped {
                    used.push(s.clone());
                }
            }
            let got = p.player(P0).pool.m;
            any_left += usize::from(got[6] > 0);
            let ok = reachable(&used, &r, 40).iter().any(|(m, &life)| {
                let short: u32 = (0..6).map(|k| u32::from(m[k]).saturating_sub(got[k])).sum();
                (0..6).all(|k| got[k] <= u32::from(m[k])) && short == got[6] && life >= p.player(P0).life
            });
            if !ok {
                bad.push(format!("{specs:?} {r:?} {generic}+{pips}: pool {got:?} life {}", p.player(P0).life));
            }
        }
    }
    eprintln!(
        "automatic payments: {payments}, with mana of any colour left: {any_left}, not a manual result: {}",
        bad.len()
    );
    assert!(payments > 1500);
    assert!(bad.is_empty(), "{}", bad.iter().take(8).cloned().collect::<Vec<_>>().join("\n"));
}

/// Kinnan: "add one mana of any type that permanent produced". A Talisman tapped without pain made {C}, so Kinnan adds
/// {C}: no blue or white mana is left for a later spell
#[test]
#[ignore = "adv4: Kinnan's mana from a painless Talisman floats coloured, open"]
fn kinnan_adds_colourless_to_a_talisman_tapped_for_colourless() {
    let mut g = board();
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    perm(&mut g, P0, "Talisman of Progress");
    assert!(pay(&mut g, P0, 1, "", false).unwrap());
    assert_eq!(g.player(P0).life, 40, "fixture: tapped for {{C}}");
    assert_eq!(total_mana(&g, P0, false), 1);
    assert!(!can_pay(&g, P0, 0, "U", false) && !can_pay(&g, P0, 0, "W", false), "the mana left is {{C}}");
}

// ---------------------------------------------------------------- item 2: boards of the real decks
/// Every deck in decks.json: random boards of its own mana sources, each cost its own cards print and a ten-pip one. No
/// search is cut off and no answer is slow
#[test]
fn boards_of_the_real_decks_stay_far_below_the_node_limit() {
    let mut rng = sim_core::rng::Rng::from_u64(0x4ada);
    let before = sim_core::engine::mana_search::LIMIT_HITS.load(Ordering::Relaxed);
    let (mut plans, mut slow) = (0u64, (0u128, String::new()));
    let start = Instant::now();
    for d in decks() {
        let mut g = board();
        let db = g.db.clone();
        let sources: Vec<&str> = d
            .cards
            .iter()
            .map(|n| &**n)
            .filter(|n| {
                let c = db.get(card(&g, n));
                c.land
                    || c.tags.str(sim_core::tag::Tag::Rock).is_some()
                    || c.tags.str(sim_core::tag::Tag::Dork).is_some()
            })
            .collect();
        let costs: HashSet<(u32, String)> = d
            .cards
            .iter()
            .map(|n| db.get(card(&g, n)))
            .filter(|c| !c.land)
            .map(|c| (c.generic, c.pips.to_string()))
            .chain([(0, "WWUUBBRRGG".to_string()), (3, "WUBRG".to_string())])
            .collect();
        g.player_mut(P0).ident = ident(&db, d);
        for size in [6, 10, 16] {
            let mut b = g.clone();
            for _ in 0..size {
                let n = sources[rng.below(sources.len() as u64) as usize];
                if db.get(card(&b, n)).land {
                    lands(&mut b, P0, n, 1, false);
                } else {
                    perm(&mut b, P0, n);
                }
            }
            b.player_mut(P0).treasures = 2;
            for creatures in [0, 12] {
                if creatures > 0 {
                    perm(&mut b, P0, "Cryptolith Rite");
                    (1..=creatures).for_each(|k| {
                        token(&mut b, P0, k); // each its own power: no two are one class
                    });
                }
                let u = mana_units(&b, P0, false);
                for (generic, pips) in &costs {
                    let t = Instant::now();
                    plan_pay(&b, &u, *generic, pips);
                    let t = t.elapsed().as_micros();
                    plans += 1;
                    if t > slow.0 {
                        slow = (t, format!("{} size {size}+{creatures}: {generic}+{pips}", d.key));
                    }
                }
            }
        }
    }
    let hits = sim_core::engine::mana_search::LIMIT_HITS.load(Ordering::Relaxed) - before;
    eprintln!(
        "real decks: {plans} plans in {:?}, slowest {} us ({}); LIMIT_HITS delta={hits}",
        start.elapsed(),
        slow.0,
        slow.1
    );
    // (the counter is shared with the tests that run at the same time; a search that is cut off takes over 20 ms)
    assert!(plans > 10_000 && slow.0 < 10_000, "slowest {slow:?}");
}

// ---------------------------------------------------------------- item 6: plans played on a copy
/// The copy keeps the opponents' real hands and the real random stream, so what the AI thinks of a play depends on cards
/// it can't see: two games that differ only in P1's hidden card must score P0's plays alike
#[test]
#[ignore = "adv4: the plan played on a copy reads the opponents' real hand and the next random numbers, open"]
fn scoring_a_plan_does_not_read_an_opponents_hidden_hand() {
    let score = |hidden: &str, seed: u64| {
        let mut g = board();
        g.rng = sim_core::rng::Rng::from_u64(seed);
        perm(&mut g, P0, "Cryptolith Rite");
        token(&mut g, P0, 10);
        lands(&mut g, P0, "Mountain", 8, false);
        g.player_mut(P1).ident = Colors::from_letters("U");
        lands(&mut g, P1, "Island", 6, false);
        hand(&mut g, P0, &["Disintegrate"]);
        hand(&mut g, P1, &[hidden]);
        g.player_mut(P1).life = 8;
        let o = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
        o.iter().find(|o| o.label.starts_with("Disintegrate the face")).expect("the option is offered").utility
    };
    let known: Vec<(u64, f64, f64)> = (0..20)
        .map(|s| (s, score("Island", s), score("Counterspell", s)))
        .filter(|(_, blank, counter)| blank != counter)
        .collect();
    assert!(known.is_empty(), "P0 can't know which card P1 holds: (seed, Island, Counterspell) {known:?}");
}

/// A second look at the same options (every plan played on a copy once more) changes nothing in the game that follows
#[test]
fn an_extra_lethal_attack_check_leaves_the_rest_of_the_game_alike() {
    let run = |extra: bool| {
        std::thread::spawn(move || {
            let mut out = vec![];
            for (k, spell) in ["Disintegrate", "Arcane Omens", "Comet Storm", "Entomb"].into_iter().enumerate() {
                let mut g = board();
                perm(&mut g, P0, "Cryptolith Rite");
                token(&mut g, P0, 9);
                for l in ["Mountain", "Swamp", "Island", "Forest", "Plains"] {
                    lands(&mut g, P0, l, 2, false);
                }
                lands(&mut g, P1, "Island", 4, false);
                hand(&mut g, P0, &[spell, "Llanowar Elves"]);
                hand(&mut g, P1, &["Counterspell", "Brainstorm"]);
                g.player_mut(P1).life = 8;
                g.player_mut(P2).life = 12;
                g.log = Some(vec![]);
                if extra {
                    for _ in 0..3 {
                        sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
                    }
                }
                let _ = sim_core::engine::turn::continue_turn(&mut g, P0, Step::Main1);
                sim_core::engine::turn::run_rounds(&mut g, 6);
                out.push((k, g.log.clone(), g.winner, g.round, g.rng.clone().next_u64()));
            }
            out
        })
        .join()
        .unwrap()
    };
    let (a, b) = (run(false), run(true));
    assert!(a.iter().all(|x| x.1.as_ref().is_some_and(|l| l.len() > 5)), "fixture: the games are played on");
    assert_eq!(a, b);
}

/// A kill `is_combo` does not know by its label keeps its score when the copy shows it kill the lethal target
#[test]
fn unrecognised_kills_are_not_marked_down_when_they_resolve() {
    let mut g = board();
    perm(&mut g, P0, "Cryptolith Rite");
    token(&mut g, P0, 10);
    lands(&mut g, P0, "Mountain", 8, false);
    hand(&mut g, P0, &["Disintegrate"]);
    g.player_mut(P1).life = 8;
    let name = "Disintegrate the face of ";
    let at = |g: &mut Game, post: bool| {
        let o = sim_core::ai::brain::main_options(g, P0, post).unwrap();
        o.iter().find(|o| o.label.starts_with(name)).expect("offered").utility
    };
    assert_eq!(at(&mut g, false), at(&mut g, true));
}

// ---------------------------------------------------------------- item 7: land counts
/// Teferi's Protection: "all permanents you control phase out" (CR 702.26b: they are treated as though they don't exist)
#[test]
#[ignore = "adv4: lands phased out by Teferi's Protection are only tapped and still counted, open"]
fn lands_phased_out_by_teferis_protection_are_not_counted() {
    let mut g = board();
    lands(&mut g, P0, "Swamp", 3, false);
    sim_core::engine::zones::teferis_protection(&mut g, P0);
    assert_eq!(total_mana(&g, P0, false), 0);
    assert_eq!(sim_core::impls::lands::count(&g, P0), 0);
}

/// Fabled Passage: "Then if you control four or more lands, untap that land."
#[test]
#[ignore = "adv4: a person's Fabled Passage does not count an animated land (human/fetch.rs), open"]
fn a_persons_fabled_passage_counts_an_animated_land() {
    let untapped = |animated: bool| {
        let mut g = board();
        let l = lands(&mut g, P0, "Swamp", 3, false);
        let passage = lands(&mut g, P0, "Fabled Passage", 1, false)[0];
        let island = card(&g, "Island");
        g.player_mut(P0).library = vec![island];
        if animated {
            sim_core::impls::lands::animate(&mut g, P0, l[0], 2, 2, &[], false);
        }
        seat(&mut g, P0, vec![pick(0)]);
        assert_eq!(sim_core::human::fetch::crack(&mut g, P0, passage).unwrap(), None);
        let new = *g.player(P0).lands.iter().find(|&&x| g.perm(x).card() == island).expect("found the Island");
        !g.perm(new).tapped
    };
    assert_eq!((untapped(false), untapped(true)), (true, true), "three other lands and the new one, animated or not");
}

/// Korlash: "power and toughness are each equal to the number of Swamps you control"; Multani counts "lands you control"
#[test]
#[ignore = "adv4: Korlash and Multani do not count an animated land, open"]
fn creatures_sized_by_lands_count_an_animated_land() {
    for name in ["Korlash, Heir to Blackblade", "Multani, Yavimaya's Avatar"] {
        let mut g = board();
        let l = lands(&mut g, P0, "Swamp", 3, false);
        let m = perm(&mut g, P0, name);
        let before = sim_core::engine::values::epow(&g, m);
        sim_core::impls::lands::animate(&mut g, P0, l[0], 2, 2, &[], false);
        assert_eq!(sim_core::engine::values::epow(&g, m), before, "{name}");
    }
}
