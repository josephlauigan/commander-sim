//! Third adversarial review of the unread-text check, the engine side: cards the baseline calls "read" or "faulty", their
//! text against what the engine does. A test that fails for an open defect is ignored with its reason and states what
//! should happen; the others are attacks that held.
use sim_core::control::Answer;
use sim_core::dsl;
use sim_core::engine::{combat, life, mana, stack, turn, values};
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

/// a attacks Q and b blocks it: is b still there
fn blocker_survives(g: &mut Game, a: PermId, b: PermId) -> bool {
    life::check_state(g).unwrap();
    combat::resolve_blocks(g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
    g.perm(b).on_bf
}

// ================================================================== cards marked "read"
#[test]
#[ignore = "advt: Alpharael is marked read, but combat never sees the deathtouch of its controller's turn, open"]
fn alpharaels_deathtouch_kills_in_combat() {
    says("Alpharael, Dreaming Acolyte", "During your turn, Alpharael has deathtouch.");
    let mut g = game();
    let (a, b) = (perm(&mut g, P, "Baleful Strix"), perm(&mut g, Q, "Serra Angel"));
    assert!(!blocker_survives(&mut g, a, b), "control: a printed deathtouch");
    let mut g = game();
    let (a, b) = (perm(&mut g, P, "Alpharael, Dreaming Acolyte"), perm(&mut g, Q, "Serra Angel"));
    assert!(combat::kw(&g, a, "deathtouch"), "control: it is P's turn");
    assert!(!blocker_survives(&mut g, a, b), "Serra Angel lives through deathtouch damage");
}

#[test]
#[ignore = "advt: Faeburrow Elder is marked read, but with haste it can't tap for mana the turn it enters, open"]
fn a_hasty_faeburrow_elder_taps_for_mana() {
    says("Faeburrow Elder", "{T}: For each color among permanents you control, add one mana of that color.");
    for (name, want) in [("Birds of Paradise", 1), ("Faeburrow Elder", 2)] {
        let mut g = game();
        let m = perm(&mut g, P, name);
        g.perm_mut(m).sick = true;
        assert_eq!(mana::total_mana(&g, P, false), 0, "control: {name} is summoning sick");
        g.perm_mut(m).eot_kw.push("haste");
        assert_eq!(mana::total_mana(&g, P, false), want, "{name} with haste");
    }
}

#[test]
#[ignore = "advt: Dragon Tempest is marked read, but its two abilities are one trigger for a flying Dragon, open"]
fn dragon_tempest_triggers_twice_for_a_flying_dragon() {
    says("Dragon Tempest", "Whenever a creature you control with flying enters, it gains haste until end of turn.");
    says("Dragon Tempest", "Whenever a Dragon you control enters, it deals X damage to any target");
    let mut g = game();
    let h = person(&mut g, Q);
    lands(&mut g, Q, "Island", 4, false);
    hand(&mut g, Q, &["Counterspell"]);
    perm(&mut g, P, "Dragon Tempest");
    perm(&mut g, P, "Dragonlord Dromoka");
    stack::settle_stack(&mut g).unwrap();
    let asked = h.asked_kind("priority");
    let n = asked.iter().filter(|r| r.prompt.contains("trigger: Dragon Tempest")).count();
    assert!(n > 0, "control: Q gets priority with the trigger on the stack");
    assert_eq!(n, 2, "haste and damage are answered together");
}

// ================================================================== reasons that are missing
#[test]
#[ignore = "advt: Sorin's +1 gives deathtouch that combat never sees; not in its entry, open"]
fn sorins_deathtouch_kills_in_combat() {
    says("Sorin, Imperious Bloodlord", "+1: Target creature you control gains deathtouch and lifelink");
    let mut g = game();
    let s = perm(&mut g, P, "Sorin, Imperious Bloodlord");
    let (a, b) = (perm(&mut g, P, "Llanowar Elves"), perm(&mut g, Q, "Serra Angel"));
    let options = {
        let cd = g.perm(s).cd.unwrap();
        g.registry.get(cd).unwrap().options.unwrap()(&mut g, s, P, Some(false)).unwrap()
    };
    let plus = options.into_iter().next().expect("control: the +1 is offered"); // the first ability
    assert!(sim_core::ai::act::perform(&mut g, P, &plus.act.unwrap()).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(combat::kw(&g, a, "deathtouch"), "control: it resolved");
    assert!(!blocker_survives(&mut g, a, b), "Serra Angel lives through deathtouch damage");
}

#[test]
#[ignore = "advt: the AI never sacrifices to Krark-Clan Ironworks; its entry has no AI reason, open"]
fn the_ai_counts_or_is_offered_krark_clan_ironworks_mana() {
    says("Krark-Clan Ironworks", "Sacrifice an artifact: Add {C}{C}.");
    let mut g = game();
    perm(&mut g, P, "Krark-Clan Ironworks");
    let r = perm(&mut g, P, "Sol Ring");
    g.perm_mut(r).tapped = true;
    let offered = dsl::ability_options(&mut g, P, true).unwrap().len();
    let recorded = review("Krark-Clan Ironworks")["why"].as_array().unwrap();
    let recorded = recorded.iter().any(|w| w.as_str().unwrap().contains(" ai: "));
    assert!(recorded || offered > 0 || mana::total_mana(&g, P, false) > 0, "no use of it, and no reason says so");
}

#[test]
#[ignore = "advt: Thundering Falls is recorded with \"an AI fetch ... no surveil\", which is false, open"]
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
