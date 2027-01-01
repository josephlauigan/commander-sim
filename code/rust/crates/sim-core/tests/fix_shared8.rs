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
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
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
    let mut g = seats(&[KR, "jin_gitaxias_retired"]);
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
    for (name, ctx) in [("Genesis Wave", Ctx { x: 3, ..Ctx::default() }), ("Splendid Reclamation", Ctx::default())] {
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

// ------------------------------------------------------------------ a fog against a combo claim

#[test]
fn a_persons_fog_in_the_loop_window_stops_an_attack_claim() {
    for cast_it in [false, true] {
        let mut g = seats(&["kinnan-bonder-mana-combo", KR]);
        for n in ["Kiki-Jiki, Mirror Breaker", "Zealous Conscripts"] {
            let m = perm(&mut g, P, n);
            g.perm_mut(m).sick = false;
        }
        lands(&mut g, Q, "Forest", 8, false);
        hand(&mut g, Q, &["Constant Mists"]);
        g.player_mut(Q).pool.add('G', 2); // floating, as a person taps before casting
        let mut act = cast_it.then(|| serde_json::json!({"do":"cast","card":0}));
        let h = ScriptHuman::from_fn(move |r| match r.kind {
            "priority" => Answer::Action(act.take().unwrap_or_else(|| serde_json::json!({"do":"pass"}))),
            _ => r.choices.iter().position(|c| c.contains("none")).map_or(Answer::Cancel, Answer::Pick),
        });
        g.humans.add(Q, Arc::new(h));
        settle(&mut g);
        let line = combos::combo_index("Kiki-Jiki + Zealous Conscripts / Felidar / Resto").unwrap();
        assert!(combos::attempt(&mut g, P, line as i64).unwrap());
        assert_eq!(g.player(Q).alive, cast_it, "cast {cast_it}: {:?}", g.log);
    }
}

// ------------------------------------------------------------------ the sixth review's untested points

#[test]
fn a_creature_damaged_by_dragonfire_that_dies_later_is_exiled() {
    let mut g = seats(&[KR, KRENKO]);
    let m = perm(&mut g, Q, "Archon of Cruelty"); // 6/6
    settle(&mut g);
    let fire = card(&g, "Scorching Dragonfire");
    sim_core::engine::removal::apply_removal(&mut g, Some(P), m, "dmg3", Some(fire)).unwrap();
    settle(&mut g);
    assert!(g.perm(m).on_bf, "{:?}", g.log);
    zones::die(&mut g, m, "destroy").unwrap();
    let cd = g.perm(m).card();
    assert!(g.player(Q).exile.contains(&cd) && !g.player(Q).gy.contains(&cd), "{:?}", g.log);
}

#[test]
fn an_umbra_takes_the_damage_with_it_and_a_phased_creature_keeps_out_of_it() {
    let mut g = seats(&[KR, KRENKO]);
    let m = perm(&mut g, Q, "Llanowar Elves");
    let a = perm(&mut g, Q, "Hyena Umbra");
    g.perm_mut(a).attached = Some(m);
    g.auras.push(a);
    settle(&mut g);
    life::damage_creatures(&mut g, P, None, &[(m, 3)]).unwrap();
    settle(&mut g);
    assert!(g.perm(m).on_bf && !g.perm(a).on_bf, "the Umbra is destroyed instead: {:?}", g.log);
    assert_eq!(life::marked(&g, m), 0, "and the damage is removed");
    let t = perm(&mut g, Q, "Archon of Cruelty");
    life::mark(&mut g, t, 6);
    g.perm_mut(t).phased = true;
    settle(&mut g);
    assert!(g.perm(t).on_bf, "a phased-out creature is not looked at: {:?}", g.log);
}

#[test]
fn archivist_sees_each_search_that_puts_a_land_in() {
    let mut g = seats(&[KR, KRENKO]);
    perm(&mut g, Q, "Archivist of Oghma");
    let top: Vec<CardId> = (0..10).map(|_| take(&mut g, P, "Forest")).collect();
    g.player_mut(P).library = top;
    let life = g.player(Q).life;
    for (n, name) in ["Rampant Growth", "Cultivate", "Farseek"].iter().enumerate() {
        if *name == "Farseek" {
            let swamp = take(&mut g, P, "Swamp");
            g.player_mut(P).library.push(swamp);
        }
        resolve(&mut g, P, name, Ctx::default());
        assert_eq!(g.player(Q).life - life, n as i32 + 1, "{name}: {:?}", g.log);
    }
}

#[test]
fn put_in_lands_keep_the_table_rules_and_their_own() {
    let put = |g: &mut Game, name: &str| {
        let c = take(g, P, name);
        let l = turn::land_put_in(g, P, c, Default::default()).unwrap();
        settle(g);
        l
    };
    let mut g = seats(&[KR, KRENKO]);
    let l = put(&mut g, "Glacial Fortress");
    assert!(g.perm(l).tapped, "a check land with no Plains or Island");
    let l = put(&mut g, "Spirebluff Canal");
    assert!(!g.perm(l).tapped, "a fast land with one other land");
    lands(&mut g, P, "Island", 3, false);
    let l = put(&mut g, "Spirebluff Canal");
    assert!(g.perm(l).tapped, "a fast land with five others");
    let l = put(&mut g, "Glacial Fortress");
    assert!(!g.perm(l).tapped, "a check land with an Island");
    let l = put(&mut g, "Simic Growth Chamber");
    assert!(g.perm(l).tapped, "a bounce land comes in tapped");
    let mut g = seats(&[KR, KRENKO]);
    perm(&mut g, Q, "Blood Moon");
    let life = g.player(P).life;
    let l = put(&mut g, "Steam Vents");
    assert!(!g.perm(l).tapped && g.player(P).life == life, "a Mountain under Blood Moon: nothing to pay");
    let mut g = seats(&[KR, KRENKO]);
    perm(&mut g, P, "Spelunking");
    let l = put(&mut g, "Glacial Fortress");
    assert!(!g.perm(l).tapped, "Spelunking");
}

/// each of two copies triggers, and a doubler adds one to each
#[test]
fn two_copies_and_a_doubler_count_each_trigger() {
    // (the card, the doubler, what its controller's opponent loses when a creature comes in or dies)
    for (copies, doubler, want) in [(1, false, 1), (2, false, 2), (1, true, 2), (2, true, 4)] {
        let mut g = seats(&[KR, KRENKO]);
        for i in 0..copies {
            let m = perm(&mut g, P, "Warleader's Call");
            if i > 0 {
                g.perm_mut(m).name = "a copy";
            }
        }
        if doubler {
            perm(&mut g, P, "Panharmonicon");
        }
        settle(&mut g);
        let life = g.player(Q).life;
        let c = card(&g, "Llanowar Elves");
        zones::enter(&mut g, P, c, zones::Enter::default()).unwrap();
        settle(&mut g);
        assert_eq!(life - g.player(Q).life, want, "Warleader's Call x{copies}, {doubler}: {:?}", g.log);
    }
    for (copies, doubler, want) in [(1, false, 2), (2, false, 4), (2, true, 8)] {
        let mut g = seats(&[KR, KRENKO]);
        for i in 0..copies {
            let m = perm(&mut g, P, "Massacre Wurm");
            if i > 0 {
                g.perm_mut(m).name = "a copy";
            }
        }
        if doubler {
            perm(&mut g, P, "Teysa Karlov");
        }
        let elf = perm(&mut g, Q, "Llanowar Elves");
        settle(&mut g);
        let life = g.player(Q).life;
        zones::die(&mut g, elf, "destroy").unwrap();
        settle(&mut g);
        assert_eq!(life - g.player(Q).life, want, "Massacre Wurm x{copies}, {doubler}: {:?}", g.log);
    }
}

/// Tergrid's theft of a creature land that Containment Priest keeps out: the card stays its owner's
#[test]
fn a_stolen_land_that_never_entered_stays_its_owners_card() {
    let mut g = seats(&[KR, KRENKO]);
    perm(&mut g, P, "Tergrid, God of Fright // Tergrid's Lantern");
    perm(&mut g, Q, "Containment Priest");
    let arbor = take(&mut g, Q, "Dryad Arbor");
    g.player_mut(Q).gy.push(arbor);
    zones::tergrid_steal(&mut g, Q, arbor, Q).unwrap();
    settle(&mut g);
    assert!(g.player(Q).exile.contains(&arbor) || g.player(Q).gy.contains(&arbor), "its owner's: {:?}", g.log);
    assert!(!g.player(P).exile.contains(&arbor), "not the thief's: {:?}", g.log);
}

/// the rest of the review's table: a second copy (not a legend-rule casualty) triggers too
#[test]
fn a_second_copy_of_each_table_card_triggers() {
    let two = |name: &str| {
        let mut g = seats(&[KR, KRENKO]);
        let top: Vec<CardId> = (0..10).map(|_| take(&mut g, P, "Island")).collect();
        g.player_mut(P).library = top;
        for tag in ["Copy A", "Copy B"] {
            let m = perm(&mut g, P, name);
            g.perm_mut(m).name = tag;
        }
        settle(&mut g);
        g
    };
    let cast = |g: &mut Game, who: PlayerId| {
        let c = hand(g, who, &["Mind Stone"])[0];
        lands(g, who, "Mountain", 2, false);
        g.active = Some(who);
        assert!(sim_core::ai::brain::do_cast(g, who, c, None).unwrap(), "{:?}", g.log);
        settle(g);
    };

    let mut g = two("Aetherflux Reservoir");
    let life = g.player(P).life;
    cast(&mut g, P);
    assert_eq!(g.player(P).life - life, 2, "Aetherflux: {:?}", g.log);

    let mut g = two("Kaervek the Merciless");
    let life = g.player(Q).life;
    cast(&mut g, Q);
    assert_eq!(life - g.player(Q).life, 4, "Kaervek: {:?}", g.log);

    let mut g = two("Sauron, the Dark Lord");
    cast(&mut g, Q);
    let army: i32 =
        g.player(P).perms.iter().filter(|&&m| g.perm(m).token).map(|&m| sim_core::engine::values::epow(&g, m)).sum();
    assert_eq!(army, 2, "Sauron: {:?}", g.log);

    let mut g = two("Birgi, God of Storytelling");
    cast(&mut g, P);
    assert_eq!(g.player(P).mana.total(), 2, "Birgi: {:?}", g.log);

    let mut g = two("Eris, Roar of the Storm");
    let n = g.player(P).perms.len();
    cast(&mut g, P);
    cast(&mut g, P);
    let tokens = g.player(P).perms.iter().filter(|&&m| g.perm(m).token).count();
    assert_eq!(tokens, 2, "Eris ({n} before): {:?}", g.log);

    let mut g = two("Iron Man, Armored Avenger");
    let pow = |g: &Game| g.player(P).perms.iter().map(|&m| sim_core::engine::values::epow(g, m)).sum::<i32>();
    let before = pow(&g);
    zones::draw(&mut g, P, 1, false).unwrap();
    settle(&mut g);
    assert_eq!(pow(&g) - before, 2, "Iron Man: {:?}", g.log);

    let mut g = two("Garruk's Uprising");
    let had = g.player(P).hand.len();
    let c = card(&g, "Archon of Cruelty");
    zones::enter(&mut g, P, c, zones::Enter::default()).unwrap();
    settle(&mut g);
    // (the Archon's own entry draws one card)
    assert_eq!(g.player(P).hand.len() - had, 3, "Garruk's Uprising: {:?}", g.log);
}

/// one proliferate for each Atraxa: a single one used to proliferate twice (the card's hook, and a second loop by tag)
#[test]
fn a_second_atraxa_proliferates_at_the_end_step_too() {
    for copies in [1, 2] {
        let mut g = seats(&[KR, KRENKO]);
        for tag in ["Copy A", "Copy B"].into_iter().take(copies) {
            let m = perm(&mut g, P, "Atraxa, Praetors' Voice");
            g.perm_mut(m).name = tag;
        }
        let elf = perm(&mut g, P, "Llanowar Elves");
        g.perm_mut(elf).plus = 1;
        settle(&mut g);
        g.active = Some(P);
        turn::end_step(&mut g, P).unwrap();
        settle(&mut g);
        assert_eq!(g.perm(elf).plus, 1 + copies as i32, "{copies} Atraxa: {:?}", g.log);
    }
}

/// the Army is a permanent like any other: one counter for each proliferate, from whatever source (the hand loops
/// that stood in for it gave a second one to a person, and one Atraxa none once its own loop is gone)
#[test]
fn an_army_gets_one_counter_for_each_proliferate() {
    for (name, spell) in [
        ("Flux Channeler", Some("Mind Stone")),
        ("Inexorable Tide", Some("Llanowar Elves")),
        ("Atraxa, Praetors' Voice", None),
    ] {
        let mut g = seats(&[KR, KRENKO]);
        perm(&mut g, P, name);
        settle(&mut g);
        zones::amass(&mut g, P, 2).unwrap();
        settle(&mut g);
        let army = |g: &Game| g.player(P).perms.iter().find(|&&m| g.perm(m).army).map(|&m| g.perm(m).plus);
        assert_eq!(army(&g), Some(2), "{:?}", g.log);
        g.active = Some(P);
        match spell {
            Some(s) => {
                let c = hand(&mut g, P, &[s])[0];
                lands(&mut g, P, "Forest", 3, false);
                assert!(sim_core::ai::brain::do_cast(&mut g, P, c, None).unwrap(), "{:?}", g.log);
            }
            None => turn::end_step(&mut g, P).unwrap(),
        }
        settle(&mut g);
        assert_eq!(army(&g), Some(3), "{name}: {:?}", g.log);
    }
}

/// a compiled search that puts its card onto the battlefield says so and counts as a tutor, as it did
#[test]
fn a_tinkered_artifact_is_logged_and_counted() {
    let mut g = seats(&[KR, KRENKO]);
    let c = take(&mut g, P, "Sol Ring");
    g.player_mut(P).library = vec![c];
    let was = g.player(P).stats.get("tutored").copied().unwrap_or(0);
    // "As an additional cost to cast this spell, sacrifice an artifact": with none it is not cast (CR 601.2h)
    perm(&mut g, P, "Mind Stone");
    resolve(&mut g, P, "Tinker", Ctx::default());
    assert!(g.player(P).perms.iter().any(|&m| &*g.perm(m).name == "Sol Ring"), "{:?}", g.log);
    assert_eq!(g.player(P).stats.get("tutored").copied().unwrap_or(0) - was, 1);
    assert!(g.log.iter().flatten().any(|l| l.contains("searches for Sol Ring")), "{:?}", g.log);
}

// ------------------------------------------------------------------ damage: one function, one event

/// P's life after `deal` against two of Q's Blood Artists: each sees both die when they die together (4 drains),
/// while one at a time gives 3
fn drains_when_both_artists_die(deal: impl FnOnce(&mut Game)) -> i32 {
    let mut g = seats(&[KR, KRENKO]);
    for _ in 0..2 {
        perm(&mut g, Q, "Blood Artist");
    }
    settle(&mut g);
    let life = g.player(P).life;
    deal(&mut g);
    settle(&mut g);
    assert!(g.player(Q).perms.iter().all(|&m| &*g.perm(m).name != "Blood Artist"), "{:?}", g.log);
    life - g.player(P).life
}

#[test]
fn divided_damage_kills_at_once() {
    let titan = drains_when_both_artists_die(|g| {
        let c = card(g, "Inferno Titan");
        zones::enter(g, P, c, zones::Enter::default()).unwrap();
    });
    assert_eq!(titan, 4, "Inferno Titan");
    let pyro = drains_when_both_artists_die(|g| resolve(g, P, "Pyrokinesis", Ctx::default()));
    assert_eq!(pyro, 4, "Pyrokinesis");
    let person = drains_when_both_artists_die(|g| {
        let mine: Vec<PermId> = g.player(Q).perms.clone();
        let names: Vec<String> = mine.iter().map(|&m| g.perm(m).name.to_string()).collect();
        let n = std::sync::atomic::AtomicUsize::new(0);
        let h = ScriptHuman::from_fn(move |r| match r.kind {
            "target" => {
                // one point to each Blood Artist, the third to the first again
                let artists: Vec<usize> = (0..r.choices.len()).filter(|&i| r.choices[i].contains(&names[0])).collect();
                Answer::Pick(artists[n.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % artists.len()])
            }
            "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
            _ => Answer::Pick(0),
        });
        g.humans.add(P, Arc::new(h));
        let c = card(g, "Inferno Titan");
        zones::enter(g, P, c, zones::Enter::default()).unwrap();
    });
    assert_eq!(person, 4, "a person's Inferno Titan");
}

/// a bite that doesn't kill stays marked, and a fight's two damages are both dealt and marked
#[test]
fn bite_and_fight_damage_is_marked() {
    let mut g = seats(&[KR, KRENKO]);
    let mine = token(&mut g, P, 2);
    let theirs = token(&mut g, Q, 4);
    let ctx = Ctx { host: Some(mine), target: Some(theirs), ..Ctx::default() };
    resolve(&mut g, P, "Bite Down", ctx);
    assert_eq!(life::marked(&g, theirs), 2, "{:?}", g.log);
    // Chelonian Tackle: +0/+10, then they fight
    let ctx = Ctx { host: Some(mine), target: Some(theirs), ..Ctx::default() };
    resolve(&mut g, P, "Chelonian Tackle", ctx);
    assert_eq!(life::marked(&g, mine), 4, "{:?}", g.log);
    assert!(!g.perm(theirs).on_bf, "2 marked and 2 more: {:?}", g.log);
}

/// a permanent's damage carries its deathtouch and infect, whoever aims it
#[test]
fn a_permanents_damage_has_its_keywords() {
    let ping = |set: fn(&mut Game, PermId)| {
        let mut g = seats(&[KR, KRENKO]);
        let src = perm(&mut g, P, "Walking Ballista");
        set(&mut g, src);
        let t = token(&mut g, Q, 5);
        settle(&mut g);
        let by = sim_core::human::choices::by(&g, Some(src));
        let t2 = sim_core::human::Target::Perm(t);
        sim_core::human::choices::apply_damage_by(&mut g, P, t2, 1, "a ping", "burn", by).unwrap();
        settle(&mut g);
        (g.perm(t).on_bf, g.perm(t).plus)
    };
    assert!(!ping(|g, m| g.perm_mut(m).dt = true).0, "deathtouch kills");
    assert_eq!(ping(|g, m| g.perm_mut(m).eot_kw.push("infect")), (true, -1), "infect is a -1/-1 counter");
}

/// "each commander creature you control deals damage": each is a source, with its own deathtouch
#[test]
fn judgment_of_alexanders_damage_has_the_commanders_keywords() {
    let mut g = seats(&[KR, KRENKO]);
    let cmd = token(&mut g, Q, 1);
    g.perm_mut(cmd).is_cmd = true;
    g.perm_mut(cmd).dt = true;
    let a = token(&mut g, P, 5);
    sim_core::impls::cloud::judgment_strike(&mut g, Q, &[a]).unwrap();
    settle(&mut g);
    assert!(!g.perm(a).on_bf, "{:?}", g.log);
}

/// Disintegrate for less than the toughness stays marked, and the creature is exiled if it dies later in the turn
#[test]
fn a_disintegrate_that_does_not_kill_still_counts() {
    let mut g = seats(&[KR, KRENKO]);
    let t = perm(&mut g, Q, "Blood Artist");
    g.perm_mut(t).plus = 3;
    settle(&mut g);
    let ctx = Ctx { x: 2, target: Some(t), ..Ctx::default() };
    resolve(&mut g, P, "Disintegrate", ctx);
    assert_eq!(life::marked(&g, t), 2, "{:?}", g.log);
    life::removal_damage(&mut g, P, None, t, 2, None).unwrap();
    settle(&mut g);
    assert!(g.player(Q).exile.iter().any(|&c| &*g.db.get(c).name == "Blood Artist"), "{:?}", g.log);
}

/// CR 701.23d: a search for "a card" (or "two cards") names no quality, so it can't fail to find: a person is never
/// offered "find nothing" by one
#[test]
fn a_search_for_a_card_must_find_one() {
    let names = cards_saying(&[
        "search your library for a card,",
        "search your library for a card.",
        "search your library for a card and",
        "search your library for two cards",
        "search your library for three cards",
    ]);
    assert!(names.len() >= 15, "{names:?}");
    let (mut wrong, mut silent) = (vec![], vec![]);
    for name in &names {
        let asked = Arc::new(std::sync::Mutex::new((0, false)));
        for from_hand in [false, true] {
            let seen = asked.clone();
            drive_with(name, "Sol Ring", true, TOP, from_hand, &mut |g| {
                let seen = seen.clone();
                let h = ScriptHuman::from_fn(move |r| match r.kind {
                    "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
                    "search" => {
                        let mut s = seen.lock().unwrap();
                        s.0 += 1;
                        s.1 |= r.choices.last().is_some_and(|c| c == "find nothing");
                        Answer::Pick(0)
                    }
                    _ if r.choices.is_empty() => Answer::Cancel,
                    _ => Answer::Pick(0),
                });
                g.humans.add(P, Arc::new(h));
            });
        }
        let (n, declined) = *asked.lock().unwrap();
        if declined {
            wrong.push(name.clone());
        }
        if n == 0 {
            silent.push(name.clone());
        }
    }
    println!("{names:?}\nnever asked: {silent:?}");
    assert!(wrong.is_empty(), "offered \"find nothing\": {wrong:?}");
}

/// Veyran and Harmonic Prodigy each add one more trigger, so two of them add two
#[test]
fn two_trigger_doublers_each_add_one() {
    for (doubler, copies) in [("Veyran, Voice of Duality", 2), ("Harmonic Prodigy", 2), ("Veyran, Voice of Duality", 1)]
    {
        let mut g = seats(&[KR, KRENKO]);
        perm(&mut g, P, "Young Pyromancer");
        for tag in ["Copy A", "Copy B"].into_iter().take(copies) {
            let m = perm(&mut g, P, doubler);
            g.perm_mut(m).name = tag;
        }
        settle(&mut g);
        let tokens = |g: &Game| g.player(P).perms.iter().filter(|&&m| g.perm(m).token).count();
        let before = tokens(&g);
        resolve(&mut g, P, "Lightning Bolt", Ctx { face: Some(Q), ..Ctx::default() });
        assert_eq!(tokens(&g) - before, 1 + copies, "{copies} {doubler}: {:?}", g.log);
    }
}

/// the spell may wait in exile or on top of the library: the shock land is paid for then too
#[test]
fn a_shock_land_is_paid_for_a_spell_cast_from_elsewhere() {
    let table = || {
        let mut g = seats(&[KR, KRENKO]);
        lands(&mut g, P, "Island", 1, false);
        g
    };
    // a creature on top of the library under Elven Chorus
    let mut g = table();
    lands(&mut g, P, "Island", 1, false);
    let elf = take(&mut g, P, "Llanowar Elves");
    g.player_mut(P).library.push(elf);
    let c = card(&g, "Stomping Ground");
    assert!(!turn::pays_for_land(&g, P, c, 2), "no permission: {:?}", g.log);
    perm(&mut g, P, "Elven Chorus");
    settle(&mut g);
    assert!(turn::pays_for_land(&g, P, c, 2), "the Elves on top");
}

/// the AI holds mana for a ninjutsu it can still use: a land that lets it cast and do that too is paid for
#[test]
fn a_shock_land_is_paid_for_a_spell_beside_a_ninjutsu() {
    let mut g = seats(&["yuriko-dimir-ninjas", KRENKO]);
    g.player_mut(P).cmd_in_zone = false;
    lands(&mut g, P, "Swamp", 1, false);
    lands(&mut g, P, "Island", 1, false);
    // Ingenious Infiltrator: four mana to cast, {U}{B} by ninjutsu
    hand(&mut g, P, &["Wingcrafter", "Ingenious Infiltrator"]);
    let c = card(&g, "Watery Grave");
    assert!(!turn::pays_for_land(&g, P, c, 2), "nothing attacks: Wingcrafter is castable without it");
    let m = perm(&mut g, P, "Tetsuko Umezawa, Fugitive");
    g.perm_mut(m).sick = false;
    settle(&mut g);
    assert!(turn::pays_for_land(&g, P, c, 2), "Wingcrafter and the ninjutsu");
}

/// a free mana card in hand helps: the land is paid for when the two together cast something
#[test]
fn a_shock_land_counts_the_free_mana_in_hand() {
    let mut g = seats(&["kinnan-bonder-mana-combo", KR]);
    let c = card(&g, "Breeding Pool");
    assert!(!turn::pays_for_land(&g, P, c, 2), "Kinnan needs two mana");
    hand(&mut g, P, &["Lotus Petal"]);
    assert!(turn::pays_for_land(&g, P, c, 2), "the Pool and the Petal cast Kinnan");
}

/// "each opponent blights 1": the counters are put at once, so what dies of them dies together
#[test]
fn creatures_blighted_to_death_die_together() {
    let mut g = seats(&["lathril-golgari-elves", KRENKO, KR]);
    perm(&mut g, Q, "Blood Artist");
    token(&mut g, PlayerId(2), 1);
    settle(&mut g);
    let life = g.player(Q).life;
    perm(&mut g, P, "High Perfect Morcant");
    settle(&mut g);
    // the Artist sees its own death and the other opponent's creature's
    assert_eq!(g.player(Q).life - life, 2, "{:?}", g.log);
}

// ------------------------------------------------------------------ a life total that can't change

/// a burn that kills nobody, and one chosen to kill, aim past the player whose life total can't change
#[test]
fn burn_skips_a_life_total_that_cannot_change() {
    let mut g = seats(&[KR, KRENKO, KR]);
    let other = PlayerId(2);
    g.player_mut(Q).life = 1;
    g.player_mut(Q).life_locked = true;
    g.player_mut(other).life = 10;
    cast::bolt_something(&mut g, P, 3).unwrap();
    assert_eq!((g.player(Q).life, g.player(other).life), (1, 7), "{:?}", g.log);
    let (t, kills) = sim_core::impls::yshtola::inheritance_target(&g, P);
    assert!(t == other || !kills, "the locked player can't be the kill: {t:?} {kills}");
    assert_eq!(life::lowest_face(&g, &[Q, other]), Some(other));
    assert_eq!(life::lowest_face(&g, &[Q]), Some(Q), "a spell still has to aim somewhere");
}

/// Fiery Emancipation triples what its controller's sources deal to anything, their own creatures too; a creature
/// Dovin's -1 chose takes and deals no damage, combat or not
#[test]
fn doubling_and_prevention_cover_noncombat_damage_to_any_creature() {
    let mut g = seats(&[KR, KRENKO]);
    perm(&mut g, P, "Fiery Emancipation");
    let own = perm(&mut g, P, "Serra Angel");
    let src = token(&mut g, P, 1);
    settle(&mut g);
    assert_eq!(life::creature_damage(&g, P, Some(src), own, 2), 6);

    let locked = perm(&mut g, Q, "Serra Angel");
    let turns = g.player(P).turns as i64;
    g.perm_mut(locked).data.set(DataKey::Dovin, Val::List(vec![Val::Player(P), Val::Int(turns)]));
    assert_eq!(life::creature_damage(&g, P, None, locked, 2), 0, "a spell's damage to it");
    assert_eq!(life::creature_damage(&g, P, Some(src), locked, 2), 0, "dealt to it");
    assert_eq!(life::creature_damage(&g, Q, Some(locked), own, 2), 0, "dealt by it");
}

/// combat already kept this rule (`prot_vs`): a blocker Dovin's -1 chose takes nothing and deals nothing
#[test]
fn a_blocker_dovin_locked_takes_and_deals_no_combat_damage() {
    // (the attacker still there, the toughness the blocker has left)
    let fought = |locked: bool| {
        let mut g = seats(&[KR, KRENKO]);
        let a = token(&mut g, P, 2);
        let b = perm(&mut g, Q, "Serra Angel");
        settle(&mut g);
        if locked {
            let turns = g.player(P).turns as i64;
            g.perm_mut(b).data.set(DataKey::Dovin, Val::List(vec![Val::Player(P), Val::Int(turns)]));
        }
        g.perm_mut(a).sick = false;
        g.step = Step::Combat;
        g.in_combat = vec![a];
        g.atk_targets = vec![(a, Q)];
        combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
        life::check_state(&mut g).unwrap();
        (g.perm(a).on_bf, life::toughness_left(&g, b))
    };
    assert_eq!(fought(false), (false, 2), "control");
    assert_eq!(fought(true), (true, 4), "nothing is dealt by it or to it");
}

// ------------------------------------------------------------------ the two named cards the sweep does not reach

/// Tormod's Crypt and Rousing Refrain say "target": a player with protection from everything is passed over
#[test]
fn tormods_crypt_and_rousing_refrain_skip_a_protected_player() {
    let other = PlayerId(2);
    let offered = |protected: bool| {
        let mut g = seats(&[KR, KRENKO, KR]);
        perm(&mut g, P, "Tormod's Crypt");
        let wurm = card(&g, "Massacre Wurm");
        g.player_mut(Q).gy = vec![wurm; 12];
        g.player_mut(Q).ring_prot = protected;
        sim_core::ai::brain::main_options(&mut g, P, false).unwrap().iter().any(|o| o.label.contains("Tormod"))
    };
    assert!(offered(false), "control: Q's graveyard is worth exiling");
    assert!(!offered(true), "Q's is the only graveyard, and Q can't be targeted");

    let red = |protected: bool| {
        let mut g = seats(&[KR, KRENKO, KR]);
        hand(&mut g, Q, &["Mountain", "Mountain", "Mountain", "Mountain", "Mountain"]);
        hand(&mut g, other, &["Island", "Island"]);
        g.player_mut(Q).ring_prot = protected;
        for _ in 0..6 {
            g.player_mut(P).pool.add('R', 1);
        }
        let c = hand(&mut g, P, &["Rousing Refrain"])[0];
        cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
        settle(&mut g);
        g.log.iter().flatten().find(|l| l.contains("Rousing Refrain adds")).cloned().unwrap_or_default()
    };
    assert!(red(false).contains("adds 5"), "control: {}", red(false));
    assert!(red(true).contains("adds 2"), "the other hand is counted: {}", red(true));
}

/// Scheming Symmetry "choose two target players": a protected opponent is not the other one. Pact of the Serpent's
/// AI names an opponent only when the life loss can kill them
#[test]
fn scheming_symmetry_and_pact_of_the_serpent_read_protection_and_a_locked_total() {
    let other = PlayerId(2);
    let mut g = seats(&[KR, KRENKO, KR]);
    for q in [P, Q, other] {
        g.player_mut(q).library = vec![card(&g, "Island"); 6];
    }
    g.player_mut(Q).ring_prot = true;
    g.player_mut(other).ring_prot = false;
    let c = hand(&mut g, P, &["Scheming Symmetry"])[0];
    g.player_mut(P).pool.add('B', 1);
    cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    settle(&mut g);
    let searched: Vec<&String> = g.log.iter().flatten().filter(|l| l.contains("also searches")).collect();
    assert_eq!(searched.len(), 1, "{:?}", g.log);
    assert!(!searched[0].contains("Krenko"), "Krenko is protected: {searched:?}");

    let pact_prio = |locked: bool| {
        let mut g = seats(&[KR, KRENKO]);
        for _ in 0..3 {
            perm(&mut g, Q, "Serra Angel");
        }
        g.player_mut(Q).life = 2;
        g.player_mut(Q).life_locked = locked;
        let c = hand(&mut g, P, &["Pact of the Serpent"])[0];
        g.registry.get(c).and_then(|i| i.prio).map(|f| f(&g, P, c))
    };
    assert_eq!(pact_prio(false), Some(80), "control: it kills");
    assert_eq!(pact_prio(true), Some(0), "a total that can't change is no kill");
}
