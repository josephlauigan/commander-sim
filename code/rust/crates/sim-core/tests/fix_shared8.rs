//! The sixth review's repairs, by cause: searches, put-in lands, batches of damage, player targeting, per-permanent
//! "once each turn", shock lands and lines of several spells.

use sim_core::control::Answer;
use sim_core::engine::{cast, combat, hooks, life, stack, turn, zones};
use sim_core::hooks::Event;
use sim_core::human::human::{AbilityKind, abilities_of, use_land};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::collections::BTreeSet;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const KR: &str = "kraum-tymna-blue-breach-midrange";
const KRENKO: &str = "krenko-mono-red-goblins";

fn seats(keys: &[&str]) -> Game {
    let mut g = table(keys);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..keys.len() {
        g.player_mut(PlayerId(q as u8)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

/// a person who says yes, and takes the first choice of everything else
fn yes_man(g: &mut Game, who: PlayerId) {
    let h = ScriptHuman::from_fn(move |r| match r.kind {
        "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
        _ if r.choices.is_empty() => Answer::Cancel,
        _ => Answer::Pick(0),
    });
    g.humans.add(who, Arc::new(h));
}

// ------------------------------------------------------------------ searches

/// every card of every deck whose text searches a library, from the card texts
/// the cards of the owned, cEDH and pool decks whose Oracle text says one of these
fn cards_saying(phrases: &[&str]) -> Vec<String> {
    let text = std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap();
    let cache: serde_json::Value = serde_json::from_str(&text).unwrap();
    let says = |name: &str| {
        let c = &cache[name.to_lowercase()];
        let faces = c["card_faces"].as_array().into_iter().flatten().chain([c]);
        faces.filter_map(|f| f["oracle_text"].as_str()).any(|t| {
            let t = t.to_lowercase();
            phrases.iter().any(|p| t.contains(p))
        })
    };
    let mut out = BTreeSet::new();
    for d in decks() {
        for n in d.cards.iter().chain([&d.commander]).chain(d.commander2.iter()) {
            if says(n) {
                out.insert(n.clone());
            }
        }
    }
    out.into_iter().collect()
}

/// what the searches can find: something for every filter the decks' tutors have
const STOCK: [&str; 43] = [
    "Gaea's Cradle",
    "Archon of Cruelty",
    "Razaketh, the Foulblooded",
    "Forest",
    "Island",
    "Swamp",
    "Mountain",
    "Plains",
    "Breeding Pool",
    "Watery Grave",
    "Godless Shrine",
    "Stomping Ground",
    "Dryad Arbor",
    "Sol Ring",
    "Mana Vault",
    "Grim Monolith",
    "Basalt Monolith",
    "Walking Ballista",
    "Ornithopter",
    "Llanowar Elves",
    "Elvish Clancaller",
    "Elvish Archdruid",
    "Goblin Matron",
    "Goblin Piledriver",
    "Young Pyromancer",
    "Terror of the Peaks",
    "Utvara Hellkite",
    "Craterhoof Behemoth",
    "Skullclamp",
    "Lightning Greaves",
    "Rancor",
    "Rhystic Study",
    "Counterspell",
    "Demonic Tutor",
    "Cultivate",
    "Ramosian Lieutenant",
    "Sisay, Weatherlight Captain",
    "Yawgmoth, Thran Physician",
    "Aven Mindcensor",
    "Seasoned Pyromancer",
    "Recruiter of the Guard",
    "Vampire Nighthawk",
    "Karmic Guide",
];

/// bring `name` into play or resolve it for P, then use what it has: its abilities, an attack, its death. `top`: the
/// four cards on top of P's library. Under Opposition Agent or Aven Mindcensor (Q's)
fn drive(name: &str, watcher: &str, person: bool, top: [&str; 4], from_hand: bool) -> (Game, Vec<CardId>) {
    drive_with(name, watcher, person, top, from_hand, &mut |_| {})
}

/// `drive`, with more of the table set up before P acts
fn drive_with(
    name: &str,
    watcher: &str,
    person: bool,
    top: [&str; 4],
    from_hand: bool,
    setup: &mut dyn FnMut(&mut Game),
) -> (Game, Vec<CardId>) {
    // P's deck is one that runs the card, so that the AI's plan for it is on
    let runs = |d: &&sim_core::export::RawDeck| d.cards.iter().chain([&d.commander]).any(|n| n == name);
    let mine = decks().iter().find(runs).map_or(KR, |d| d.key.as_str());
    let mut g = seats(&[mine, if mine == KRENKO { KR } else { KRENKO }]);
    g.player_mut(P).hand.clear();
    perm(&mut g, Q, watcher);
    lands(&mut g, Q, "Island", 30, false); // "if an opponent controls more lands"
    for n in ["Forest", "Island", "Swamp", "Mountain", "Plains"] {
        lands(&mut g, P, n, 4, false);
    }
    for _ in 0..3 {
        token(&mut g, P, 2);
    }
    perm(&mut g, P, "Ornithopter");
    perm(&mut g, P, "Sol Ring");
    let id = |g: &Game, n: &str| g.db.id(n);
    let mut lib: Vec<CardId> = STOCK.iter().filter_map(|n| id(&g, n)).filter(|_| true).collect();
    lib.retain(|&c| !top.iter().any(|t| *g.db.get(c).name == **t));
    lib.extend(top.iter().map(|n| card(&g, n)));
    let c = card(&g, name);
    lib.retain(|&x| x != c);
    g.player_mut(P).library = lib.clone();
    if person {
        yes_man(&mut g, P);
    }
    let d = g.db.get(c);
    let (land, spell) = (d.land, !d.perm && !d.land);
    for col in ['W', 'U', 'B', 'R', 'G', 'C'] {
        g.player_mut(P).pool.add(col, 9);
    }
    setup(&mut g);
    settle(&mut g);
    if from_hand {
        hand(&mut g, P, &[name]);
        if person {
            for (_, o) in sim_core::human::alt::hand_alts(&mut g, P, c).unwrap() {
                if g.player(P).hand.contains(&c) {
                    sim_core::human::alt::run(&mut g, P, c, &o).unwrap();
                    settle(&mut g);
                }
            }
        } else {
            for post in [false, true] {
                let opts = sim_core::ai::brain::main_options(&mut g, P, post).unwrap();
                for a in opts.into_iter().filter_map(|o| o.act) {
                    if g.player(P).hand.contains(&c) && !matches!(a, sim_core::hooks::Action::Cast { .. }) {
                        sim_core::ai::act::perform(&mut g, P, &a).unwrap();
                        settle(&mut g);
                    }
                }
            }
        }
    } else if land {
        let l = turn::put_land(&mut g, P, c, false).unwrap();
        sim_core::cardcode::land_etb(&mut g, P, l).unwrap();
        settle(&mut g);
        if g.perm(l).on_bf {
            g.perm_mut(l).tapped = false;
        }
        if g.db.get(c).tag(sim_core::tag::Tag::F) && !person {
            turn::crack_fetch(&mut g, P, l).unwrap();
        } else if !g.perm(l).on_bf {
        } else if person {
            use_land(&mut g, P, l).unwrap();
        } else {
            options(&mut g, l);
        }
    } else if spell {
        hand(&mut g, P, &[name]);
        let own = g.player(P).perms[0];
        let ctx = Ctx { x: 6, target: Some(own), ..Ctx::default() };
        cast::cast_card(&mut g, P, c, "hand", ctx).unwrap();
    } else {
        let m = zones::enter(&mut g, P, c, zones::Enter { was_cast: true, ..Default::default() }).unwrap();
        settle(&mut g);
        let ready = |g: &mut Game| {
            g.perm_mut(m).sick = false;
            g.perm_mut(m).tapped = false;
        };
        ready(&mut g);
        if g.perm(m).on_bf {
            if person {
                let n = abilities_of(&mut g, P, m).unwrap().len();
                for k in 0..n {
                    if !g.perm(m).on_bf {
                        break;
                    }
                    ready(&mut g);
                    let abil = abilities_of(&mut g, P, m).unwrap();
                    let Some((_, kind)) = abil.into_iter().nth(k) else { break };
                    match kind {
                        AbilityKind::Extra(f) => drop(f(&mut g, P, m).unwrap()),
                        AbilityKind::Hook(a) => drop(sim_core::ai::act::perform(&mut g, P, &a).unwrap()),
                        AbilityKind::Equip => {}
                    }
                    settle(&mut g);
                }
            } else {
                options(&mut g, m);
            }
        }
        turn::upkeep(&mut g, P).unwrap();
        for _ in 0..3 {
            sim_core::impls::common::saga_step(&mut g, P).unwrap();
            settle(&mut g);
        }
        // an Equipment attacks on a token's back
        let equipped = g.perm(m).on_bf && !g.is_creature(m) && {
            let t = g.player(P).perms.iter().copied().find(|&t| t != m && g.is_creature(t)).unwrap();
            sim_core::impls::cloud::attach(&mut g, m, t)
        };
        let m = match g.perm(m).attached {
            Some(t) if equipped => t,
            _ => m,
        };
        if g.perm(m).on_bf && g.is_creature(m) {
            g.perm_mut(m).sick = false;
            g.perm_mut(m).tapped = false;
            g.step = Step::Combat;
            g.in_combat = vec![m];
            g.atk_targets = vec![(m, Q)];
            let atk = combat::attack_triggers(&mut g, P, &[m], Q).unwrap();
            combat::resolve_blocks(&mut g, P, atk, Q, vec![], &mut 0).unwrap();
            g.step = Step::Main2;
            settle(&mut g);
        }
        life::gain(&mut g, P, 3).unwrap();
        settle(&mut g);
        turn::end_step(&mut g, P).unwrap();
        settle(&mut g);
        if g.perm(m).on_bf {
            zones::die(&mut g, m, "sac").unwrap();
        }
    }
    settle(&mut g);
    (g, lib)
}

/// an AI's activated abilities of permanent m, each tried once
fn options(g: &mut Game, m: PermId) {
    for (src, imp) in hooks::hooked(g, Event::Options) {
        if src != m || !g.perm(m).on_bf {
            continue;
        }
        g.perm_mut(m).sick = false;
        g.perm_mut(m).tapped = false;
        let opts = (imp.options.unwrap())(g, src, P, Some(false)).unwrap();
        for a in opts.into_iter().filter_map(|o| o.act) {
            g.perm_mut(m).tapped = false;
            let done = sim_core::ai::act::perform(g, P, &a).unwrap();
            settle(g);
            if done {
                return;
            }
        }
    }
    for post in [false, true] {
        let opts = sim_core::ai::brain::main_options(g, P, post).unwrap();
        for a in opts.into_iter().filter_map(|o| o.act) {
            use sim_core::hooks::Action;
            let of_m = matches!(a, Action::Ability { src, .. } | Action::Dsl { src, .. } | Action::Loyalty { src, .. } if src == m);
            if of_m && g.perm(m).on_bf {
                g.perm_mut(m).tapped = false;
                let done = sim_core::ai::act::perform(g, P, &a).unwrap();
                settle(g);
                if done {
                    return;
                }
            }
        }
    }
}

/// the cards gone from P's library that P has now (in a zone of its own). Doomsday exiles all it does not keep, so
/// for it: what it kept
fn found_by_p(name: &str, g: &Game, before: &[CardId]) -> Vec<String> {
    if name == "Doomsday" && g.player(P).stats.get("doomsday").is_some() {
        return g.player(P).library.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    }
    let mut left = g.player(P).library.clone();
    let mut gone = vec![];
    for &c in before {
        match left.iter().position(|&x| x == c) {
            Some(i) => drop(left.remove(i)),
            None => gone.push(c),
        }
    }
    let mut theirs: Vec<CardId> = g.player(Q).hand.clone();
    theirs.extend(g.player(Q).exile.iter().copied());
    gone.retain(|&c| match theirs.iter().position(|&x| x == c) {
        Some(i) => {
            theirs.remove(i);
            false
        }
        None => true,
    });
    let drawn = &g.player(P).drawn_cards;
    gone.iter().filter(|c| !drawn.contains(c)).map(|&c| g.db.get(c).name.to_string()).collect()
}

const TOP: [&str; 4] = ["Forest", "Sol Ring", "Llanowar Elves", "Island"];

/// Under Opposition Agent no card of any deck's tutor finds anything for its searcher, the AI's or a person's.
/// Under Aven Mindcensor nothing comes from below the top four.
#[test]
fn every_tutor_asks_the_agent_and_the_mindcensor() {
    let names = cards_saying(&["search your library", "search their library"]);
    assert!(names.len() > 100, "{}", names.len());
    let (mut wrong, mut silent) = (vec![], vec![]);
    for name in &names {
        for person in [false, true] {
            let who = if person { "person" } else { "AI" };
            let mut took = false;
            for from_hand in [false, true] {
                let (g, before) = drive(name, "Opposition Agent", person, TOP, from_hand);
                let got = found_by_p(name, &g, &before);
                if !got.is_empty() {
                    wrong.push(format!("{name} ({who}, hand {from_hand}) Agent: {got:?}"));
                }
                took |= !g.player(Q).hand.is_empty();
                let (g, before) = drive(name, "Aven Mindcensor", person, TOP, from_hand);
                let got = found_by_p(name, &g, &before);
                let below: Vec<_> = got.iter().filter(|n| !TOP.contains(&n.as_str())).collect();
                if !below.is_empty() {
                    wrong.push(format!("{name} ({who}, hand {from_hand}) Mindcensor: {below:?}"));
                }
            }
            if !took {
                silent.push(format!("{name} ({who})"));
            }
        }
    }
    println!("{} searchers; no card reached the Agent from: {silent:#?}", names.len());
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// ------------------------------------------------------------------ "target player", "target opponent"

/// what a spell or ability that targets a player could change of theirs
fn held(g: &Game) -> [i64; 6] {
    let q = g.player(Q);
    let creatures = q.perms.iter().filter(|&&m| g.is_creature(m)).count();
    [
        q.life as i64,
        q.hand.len() as i64,
        q.gy.len() as i64,
        q.library.len() as i64,
        q.exile.len() as i64,
        creatures as i64,
    ]
}

#[test]
fn no_card_reaches_a_protected_player_it_targets() {
    let mut reached = vec![];
    let mut silent = vec![]; // never changed an unprotected player either: the sweep says nothing about these
    for name in &cards_saying(&["target player", "target opponent"]) {
        let mut did = false;
        for protected in [true, false] {
            for person in [false, true] {
                for from_hand in [false, true] {
                    let mut before = [0; 6];
                    let (g, _) = drive_with(name, "Sol Ring", person, TOP, from_hand, &mut |g| {
                        hand(g, Q, &["Llanowar Elves", "Mountain", "Lightning Bolt", "Mind Stone", "Counterspell"]);
                        let gy = ["Llanowar Elves", "Lightning Bolt", "Forest", "Sol Ring"].map(|n| card(g, n));
                        g.player_mut(Q).gy = gy.to_vec();
                        g.player_mut(Q).library = vec![card(g, "Island"); 30];
                        for _ in 0..3 {
                            token(g, Q, 2);
                        }
                        g.player_mut(Q).ring_prot = protected; // protection from everything
                        before = held(g);
                    });
                    let after = held(&g);
                    // what these also do that targets no player: Braids's "each opponent discards", Kozilek's Command's
                    // creature target, Liliana of the Veil's "each player discards"
                    let untargeted = ["Braids's Frightful Return", "Kozilek's Command", "Liliana of the Veil"]
                        .contains(&name.as_str());
                    if before != after && protected && !untargeted {
                        let who = if person { "person" } else { "AI" };
                        reached.push(format!("{name} ({who}, hand {from_hand}): {before:?} -> {after:?}"));
                    }
                    did |= !protected && before != after;
                }
            }
        }
        if !did {
            silent.push(name.clone());
        }
    }
    println!("not exercised: {silent:#?}");
    assert!(reached.is_empty(), "{reached:#?}");
}

#[test]
#[ignore]
fn debug_drive() {
    for name in std::env::var("DRIVE").unwrap().split(';') {
        for person in [false, true] {
            let (g, _) = drive(name, "Opposition Agent", person, TOP, false);
            println!("== {name} person {person}: {:#?}", g.log);
        }
    }
}

// ------------------------------------------------------------------ once each turn, per permanent

/// a second permanent with the same ability, as a copy that the legend rule leaves alone
fn second(g: &mut Game, name: &str) -> PermId {
    let m = perm(g, P, name);
    g.perm_mut(m).name = "a copy";
    m
}

#[test]
fn a_second_leech_collector_triggers_and_a_late_one_waits_for_the_next_turn() {
    let mut g = seats(&[KR, KRENKO]);
    let a = perm(&mut g, P, "Leech Collector // Bloodletting");
    let b = second(&mut g, "Leech Collector // Bloodletting");
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    let prepared = |g: &Game, m: PermId| g.perm(m).data.truthy(sim_core::state::DataKey::Prepared);
    assert!(prepared(&g, a) && prepared(&g, b), "both see the first gain");
    let late = second(&mut g, "Leech Collector // Bloodletting");
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(!prepared(&g, late), "it was not the first gain of the turn");
}

#[test]
fn each_urza_makes_a_powerstone_for_any_artifact_discard() {
    let mut g = seats(&[KR, KRENKO]);
    perm(&mut g, P, "Urza, Powerstone Prodigy");
    second(&mut g, "Urza, Powerstone Prodigy");
    let stones = |g: &Game| g.player(P).perms.iter().filter(|&&m| g.perm(m).name == "Powerstone").count();
    for (card, want) in [("Island", 0), ("Mind Stone", 2), ("Sol Ring", 2)] {
        let c = hand(&mut g, P, &[card]);
        zones::discard_cards(&mut g, P, &c[c.len() - 1..]).unwrap();
        settle(&mut g);
        assert_eq!(stones(&g), want, "{card}: {:?}", g.log);
    }
}

#[test]
fn a_second_venat_draws_for_the_next_legendary_spell() {
    let mut g = seats(&[KR, KRENKO]);
    let venat = "Venat, Heart of Hydaelyn // Hydaelyn, the Mothercrystal";
    lands(&mut g, P, "Island", 6, false);
    lands(&mut g, P, "Forest", 6, false);
    let top: Vec<CardId> = (0..8).map(|_| take(&mut g, P, "Island")).collect();
    g.player_mut(P).library = top;
    perm(&mut g, P, venat);
    let mut drawn = vec![];
    for _ in 0..2 {
        let c = hand(&mut g, P, &["Kinnan, Bonder Prodigy"]);
        let before = g.player(P).library.len();
        sim_core::ai::brain::do_cast(&mut g, P, *c.last().unwrap(), None).unwrap();
        settle(&mut g);
        drawn.push(before - g.player(P).library.len());
        second(&mut g, venat);
    }
    assert_eq!(drawn, [1, 1], "the first Venat has had its turn, the second has not: {:?}", g.log);
}

#[test]
fn jins_counter_leaves_an_uncounterable_spell_and_a_second_jin_takes_the_next() {
    let mut g = seats(&[KR, "jin_gitaxias"]);
    for l in ["Island", "Swamp", "Forest"] {
        lands(&mut g, P, l, 5, false);
    }
    perm(&mut g, Q, "Jin-Gitaxias, Progress Tyrant");
    let ring = perm(&mut g, Q, "Sol Ring");
    let decay = hand(&mut g, P, &["Abrupt Decay"]);
    let at = Ctx { target: Some(ring), ..Default::default() };
    assert!(sim_core::ai::brain::do_cast_with(&mut g, P, decay[0], None, at).unwrap());
    settle(&mut g);
    assert!(!g.perm(ring).on_bf, "an uncounterable spell resolves through Jin: {:?}", g.log);
    let j = perm(&mut g, Q, "Jin-Gitaxias, Progress Tyrant");
    g.perm_mut(j).name = "a copy";
    let cast = |g: &mut Game| {
        let c = hand(g, P, &["Mind Stone"]);
        let had = g.player(P).perms.len();
        sim_core::ai::brain::do_cast(g, P, *c.last().unwrap(), None).unwrap();
        settle(g);
        g.player(P).perms.len() - had
    };
    assert_eq!(cast(&mut g), 0, "countered: {:?}", g.log);
    assert_eq!(cast(&mut g), 1, "both Jins have triggered");
    let j = perm(&mut g, Q, "Jin-Gitaxias, Progress Tyrant");
    g.perm_mut(j).name = "another copy";
    assert_eq!(cast(&mut g), 0, "the third Jin has not: {:?}", g.log);
}

// ------------------------------------------------------------------ lines of two spells under Rule of Law

#[test]
fn the_copied_kinnan_line_counts_the_copy_and_godo() {
    let ready = |lock: bool| {
        let mut g = seats(&[KR, KRENKO, "edgar-markov-mardu-vampires"]);
        perm(&mut g, P, "Basalt Monolith");
        perm(&mut g, PlayerId(2), "Kinnan, Bonder Prodigy");
        lands(&mut g, P, "Mountain", 12, false);
        hand(&mut g, P, &["Godo, Bandit Warlord", "Heat Shimmer"]);
        let top: Vec<CardId> =
            ["Helm of the Host", "Hammer of Nazahn", "Mountain"].iter().map(|n| take(&mut g, P, n)).collect();
        g.player_mut(P).library = top;
        if lock {
            perm(&mut g, Q, "Rule of Law");
        }
        settle(&mut g);
        let line = combos::combo_index("Godo + Basalt Monolith + a copied Kinnan").unwrap();
        combos::ready_to_go(&g, P, line)
    };
    assert!(ready(false), "control");
    assert!(!ready(true));
}

// ------------------------------------------------------------------ lands put in

/// p with Tatyova (a life and a card for each landfall), lands to cast anything, and `top` on the library
fn tatyova(top: &[&str]) -> Game {
    let mut g = seats(&["tatyova-simic-landfall", KR]);
    perm(&mut g, P, "Tatyova, Benthic Druid");
    let mut lib: Vec<CardId> = (0..20).map(|_| take(&mut g, P, "Island")).collect();
    lib.extend(top.iter().map(|n| take(&mut g, P, n)));
    g.player_mut(P).library = lib;
    settle(&mut g);
    g
}

fn resolve(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) {
    for col in ['W', 'U', 'B', 'R', 'G'] {
        g.player_mut(p).pool.add(col, 6);
    }
    let c = hand(g, p, &[name]);
    cast::cast_card(g, p, *c.last().unwrap(), "hand", ctx).unwrap();
    settle(g);
}

#[test]
fn lands_put_in_at_once_are_a_landfall_each() {
    for (name, ctx) in [
        ("Genesis Wave", Ctx { x: 3, ..Ctx::default() }),
        ("Splendid Reclamation", Ctx::default()),
    ] {
        let mut g = tatyova(&["Forest", "Swamp", "Mountain"]);
        if name == "Splendid Reclamation" {
            let lands: Vec<CardId> = ["Forest", "Swamp", "Mountain"].iter().map(|n| take(&mut g, P, n)).collect();
            g.player_mut(P).gy = lands;
        }
        let life = g.player(P).life;
        resolve(&mut g, P, name, ctx);
        assert_eq!((g.player(P).lands.len(), g.player(P).life - life), (3, 3), "{name}: {:?}", g.log);
    }
}

#[test]
fn a_land_that_is_transformed_has_not_entered() {
    let mut g = tatyova(&[]);
    let elf = perm(&mut g, Q, "Llanowar Elves");
    sim_core::impls::rules::transform_away(&mut g, elf, sim_core::sym::intern("forest")).unwrap();
    let life = g.player(Q).life;
    zones::lands_entered(&mut g, Q).map(|x| assert!(x.is_empty(), "the transform entered")).unwrap();
    assert_eq!(g.player(Q).life, life);
}

#[test]
fn a_put_in_land_enters_by_its_own_rule() {
    let mut g = tatyova(&["Temple Garden"]);
    g.player_mut(P).life = 8;
    let c = g.player_mut(P).library.pop().unwrap();
    let l = turn::land_put_in(&mut g, P, c, Default::default()).unwrap();
    settle(&mut g);
    assert!(g.perm(l).tapped, "a shock land at 8 life is not paid for");
    assert_eq!(g.player(P).life, 9, "and it is a landfall: {:?}", g.log);
}

// ------------------------------------------------------------------ paying for an untapped land

#[test]
fn a_shock_or_modal_land_is_paid_for_only_when_the_mana_is_used() {
    // (the card in hand, the land, what p's other lands are, how many, pays?)
    for (spell, land, lands_of, n, pays) in [
        ("Lightning Bolt", "Shatterskull Smashing // Shatterskull, the Hammer Pass", "Island", 2, true),
        ("Mind Stone", "Shatterskull Smashing // Shatterskull, the Hammer Pass", "Island", 2, false),
        ("Lightning Bolt", "Steam Vents", "Island", 2, true),
        ("Mind Stone", "Steam Vents", "Island", 1, true),
        ("Mind Stone", "Steam Vents", "Island", 2, false),
        ("Gitaxian Probe", "Steam Vents", "Island", 0, false),
    ] {
        let mut g = seats(&[KR, KRENKO]);
        lands(&mut g, P, lands_of, n, false);
        hand(&mut g, P, &[spell]);
        let c = card(&g, land);
        settle(&mut g);
        assert_eq!(turn::pays_for_land(&g, P, c, 2), pays, "{spell} with {land} and {n} {lands_of}");
    }
}
