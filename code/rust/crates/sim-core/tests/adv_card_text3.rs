//! Third adversarial review of the unread-text check, the engine side: cards the baseline calls "read" or "faulty", their
//! text against what the engine does. A test that fails for an open defect is ignored with its reason and states what
//! should happen; the others are attacks that held.
use sim_core::control::Answer;
use sim_core::dsl;
use sim_core::engine::{combat, life, stack, turn, values};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::Game;
use sim_core::testkit::*;
use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["arzakon", "kraum-tymna-blue-breach-midrange"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    for s in [P, Q] {
        let lib = card(&g, "Island");
        g.player_mut(s).library = vec![lib; 30];
        g.player_mut(s).hand.clear();
    }
    g.active = Some(P);
    g
}

fn json(file: std::path::PathBuf) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

fn cache() -> &'static serde_json::Value {
    static C: OnceLock<serde_json::Value> = OnceLock::new();
    C.get_or_init(|| json(data_dir().join("scryfall_cache.json")))
}

fn review(name: &str) -> &'static serde_json::Value {
    static B: OnceLock<serde_json::Value> = OnceLock::new();
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../cardgen/tests/fixtures/unread_known.json");
    &B.get_or_init(|| json(file.into()))["cards"][name]
}

fn says(name: &str, clause: &str) {
    let text = cache()[name.to_lowercase()]["oracle_text"].as_str().unwrap_or_else(|| panic!("no text for {name}"));
    assert!(text.contains(clause), "{name} prints {text:?}, not {clause:?}");
}

/// a person at seat s who passes priority, says yes and picks the first choice
fn person(g: &mut Game, s: PlayerId) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(s, h.clone());
    h
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    g.player_mut(p).library = names.iter().map(|n| card(g, n)).collect(); // the last is the top
}

fn play(g: &mut Game, name: &str) -> PermId {
    let c = hand(g, P, &[name])[0];
    turn::play_land_card(g, P, c, "hand").unwrap();
    stack::settle_stack(g).unwrap();
    *g.player(P).lands.last().unwrap()
}

// ================================================================== reasons that were false
#[test]
fn thundering_falls_has_no_false_reason() {
    // the AI fetches a compiled surveil land: the surveil runs (`an_ai_fetch_of_a_surveil_land_surveils`)
    let why = review("Thundering Falls")["why"].as_array().unwrap();
    let wrong: Vec<_> = why.iter().filter(|w| w.as_str().unwrap().contains("no enter triggers")).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

// ================================================================== attacks that held
#[test]
fn an_ai_fetch_of_a_surveil_land_surveils() {
    says("Undercity Sewers", "When this land enters, surveil 1.");
    let mut g = game();
    lands(&mut g, P, "Swamp", 9, false); // with nine lands the AI bins a Forest
    library(&mut g, P, &["Undercity Sewers", "Forest", "Forest", "Forest"]);
    let c = card(&g, "Polluted Delta");
    let l = g.add_land(P, c, false);
    turn::crack_fetch(&mut g, P, l).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.perm(*g.player(P).lands.last().unwrap()).name.to_string(), "Undercity Sewers");
    assert!(g.player(P).gy.contains(&card(&g, "Forest")), "surveil 1");
}

/// every keyword a decked creature prints alone on a line, against what combat and targeting see
#[test]
fn no_card_marked_read_misses_a_printed_keyword() {
    let mut names: BTreeSet<&String> = decks().iter().flat_map(|d| d.cards.iter().chain([&d.commander])).collect();
    names.retain(|n| review(n)["state"] == "read" || review(n)["state"] == "faulty" || review(n)["state"] == "unread");
    let (mut checked, mut bad) = (0, vec![]);
    for name in names {
        let front = name.split(" // ").next().unwrap().to_lowercase();
        let Some(c) = cache().get(name.to_lowercase()).or_else(|| cache().get(front)) else { continue };
        let f = if c["oracle_text"].is_string() { c } else { &c["card_faces"][0] };
        let creature = f["type_line"].as_str().unwrap_or("").split(" // ").next().unwrap().contains("Creature");
        let lines =
            f["oracle_text"].as_str().unwrap_or("").lines().map(|l| l.split('(').next().unwrap().to_lowercase());
        let lines: Vec<String> = lines.filter(|l| creature && !l.contains(['.', ':'])).collect();
        let printed = lines.iter().flat_map(|l| l.split([',', ';'])).map(str::trim);
        for k in printed {
            let mut g = game();
            let m = perm(&mut g, P, name);
            let other = perm(&mut g, Q, if k == "reach" { "Serra Angel" } else { "Llanowar Elves" });
            let has = match k {
                "flying" => !combat::can_block(&g, other, m),
                "reach" => combat::can_block(&g, m, other),
                "deathtouch" => g.perm(m).dt,
                "lifelink" => life::has_lifelink(&g, m),
                "first strike" => combat::first_strike(&g, m),
                "haste" => combat::has_haste(&g, m),
                "indestructible" => values::indestructible(&g, m),
                "hexproof" | "shroud" => values::untargetable(&g, m),
                "vigilance" => g.perm(m).vig || combat::kw(&g, m, k),
                "menace" | "double strike" | "infect" | "shadow" | "prowess" | "intimidate" | "fear" | "skulk" => {
                    combat::kw(&g, m, k)
                }
                _ => continue,
            };
            checked += 1;
            if !has {
                let e = review(name);
                let said = e["why"]
                    .as_array()
                    .is_some_and(|w| w.iter().any(|w| w.as_str().unwrap().to_lowercase().contains(k)));
                if e["state"] == "read" || e["state"] == "faulty" && !said {
                    bad.push((name, k.to_string()));
                }
            }
        }
    }
    assert!(checked > 300, "{checked}");
    assert!(bad.is_empty(), "a missing keyword no entry names: {bad:?}");
}

#[test]
fn elesh_norn_doubles_and_stops_what_a_land_sets_off() {
    says("Elesh Norn, Mother of Machines", "that ability triggers an additional time");
    for is_person in [false, true] {
        for (norn, want) in [(None, 1), (Some(P), 2), (Some(Q), 0)] {
            let mut g = game();
            if is_person {
                person(&mut g, P);
            }
            if let Some(s) = norn {
                perm(&mut g, s, "Elesh Norn, Mother of Machines");
            }
            perm(&mut g, P, "Tireless Tracker");
            let life = g.player(P).life;
            play(&mut g, "Foot Headquarters");
            let got = (g.player(P).life - life, g.player(P).clues as i32);
            assert_eq!(got, (want, want), "person {is_person}, Elesh Norn {norn:?}");
        }
    }
}

#[test]
fn scion_of_draco_gives_each_colour_its_keyword() {
    let on = |name: &str| {
        let mut g = game();
        perm(&mut g, P, "Scion of Draco");
        let m = perm(&mut g, P, name);
        (g, m)
    };
    let (g, m) = on("Serra Angel");
    assert!(combat::kw(&g, m, "vigilance"));
    let (g, m) = on("Baleful Strix");
    assert!(values::untargetable(&g, m) && life::has_lifelink(&g, m));
    let (g, m) = on("Goblin Guide");
    assert!(combat::first_strike(&g, m));
    let (g, m) = on("Llanowar Elves");
    assert!(combat::kw(&g, m, "trample") && !combat::first_strike(&g, m));
}

#[test]
fn a_reveal_land_asks_and_enters_untapped_only_with_the_card() {
    for (name, shown) in [("Port Town", "Plains"), ("Furycalm Snarl", "Mountain")] {
        for is_person in [false, true] {
            for with in [false, true] {
                let mut g = game();
                if is_person {
                    person(&mut g, P);
                }
                if with {
                    hand(&mut g, P, &[shown]);
                }
                let l = play(&mut g, name);
                assert_eq!(g.perm(l).tapped, !with, "{name}, person {is_person}, {shown} in hand {with}");
            }
        }
    }
}

#[test]
fn both_wheels_take_every_hand() {
    for (name, want) in [("Windfall", 3), ("Timetwister", 7)] {
        let mut g = game();
        person(&mut g, P);
        hand(&mut g, Q, &["Sol Ring", "Sol Ring", "Sol Ring"]);
        for _ in 0..3 {
            g.player_mut(P).pool.add('U', 1);
        }
        let c = hand(&mut g, P, &[name, "Forest"])[0];
        assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
        stack::settle_stack(&mut g).unwrap();
        assert_eq!((g.player(P).hand.len(), g.player(Q).hand.len()), (want, want), "{name}");
    }
}

#[test]
fn a_token_an_opponents_spell_gives_you_is_doubled() {
    says("Parallel Lives", "it creates twice that many of those tokens instead");
    let mut g = game();
    perm(&mut g, P, "Parallel Lives");
    let v = perm(&mut g, P, "Serra Angel");
    lands(&mut g, Q, "Forest", 3, false);
    g.active = Some(Q);
    let c = hand(&mut g, Q, &["Beast Within"])[0];
    assert!(sim_core::ai::brain::cast_removal(&mut g, Q, c, &[v], 0, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).perms.iter().filter(|&&m| g.perm(m).token).count(), 2);
}
