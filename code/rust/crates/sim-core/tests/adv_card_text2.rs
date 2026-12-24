//! Second adversarial review of the unread-text check, the engine side: the verdicts written in its third round (four
//! cards "read", 36 decked and six undecked "faulty") against the cached Oracle text, and what its filters take for
//! granted. By a reviewer who wrote none of it. An open fault is ignored with its reason and fails when it is run.
use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::dsl;
use sim_core::engine::{life, stack, turn, values, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::Game;
use sim_core::testkit::*;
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

fn says(name: &str, clause: &str) {
    static CACHE: OnceLock<serde_json::Value> = OnceLock::new();
    let c = CACHE.get_or_init(|| {
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap()
    });
    let text = c[name.to_lowercase()]["oracle_text"].as_str().unwrap_or_else(|| panic!("no text for {name}"));
    assert!(text.contains(clause), "{name} prints {text:?}, not {clause:?}");
}

/// a person at seat s who passes priority, says yes and picks the first choice holding `want` (else the first)
fn person(g: &mut Game, s: PlayerId, want: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| !want.is_empty() && c.contains(want)).unwrap_or(0))
        }
    }));
    g.humans.add(s, h.clone());
    h
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    for c in mana.chars() {
        g.player_mut(p).pool.add(c, 1);
    }
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    g.player_mut(p).library = names.iter().map(|n| card(g, n)).collect(); // the last is the top
}

fn cast_person(g: &mut Game, name: &str) {
    let c = hand(g, P, &[name])[0];
    assert_eq!(human::cast(g, P, c, "hand").unwrap(), None, "the person casts {name}");
    stack::settle_stack(g).unwrap();
}

fn names(g: &Game, ps: &[PermId]) -> Vec<String> {
    ps.iter().map(|&m| g.perm(m).name.to_string()).collect()
}

/// uses m's last compiled activated ability; false when it is refused
fn activate_last(g: &mut Game, m: PermId) -> bool {
    let i = dsl::human_abilities(g, P, m).last().unwrap().1;
    dsl::activate(g, P, m, i).unwrap()
}

// ================================================================== the four cards marked "read"
#[test]
#[ignore = "advt: Open the Armory is marked read, but a person's search with it is not seen as one (F16), open"]
fn open_the_armory_is_a_search_for_a_person() {
    says("Open the Armory", "Search your library for an Aura or Equipment card");
    says("Archivist of Oghma", "searches their library");
    let mut g = game();
    perm(&mut g, Q, "Archivist of Oghma");
    library(&mut g, P, &["Swiftfoot Boots", "Forest", "Sol Ring"]);
    person(&mut g, P, "");
    pool(&mut g, P, "WC");
    let n = (g.player(Q).life, g.player(Q).hand.len());
    cast_person(&mut g, "Open the Armory");
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).hand.contains(&card(&g, "Swiftfoot Boots")), "control: the search found it");
    assert_eq!((g.player(Q).life, g.player(Q).hand.len()), (n.0 + 1, n.1 + 1), "Archivist of Oghma triggers");
}

/// Q's creature is Eroded; its controller searches
fn erode(human: bool, lib: &[&str]) -> (Game, i32) {
    let mut g = game();
    if human {
        person(&mut g, Q, "");
    }
    let v = perm(&mut g, Q, "Serra Angel");
    perm(&mut g, P, "Archivist of Oghma");
    library(&mut g, Q, lib);
    lands(&mut g, P, "Plains", 1, false);
    let c = hand(&mut g, P, &["Erode"])[0];
    let life = g.player(P).life;
    assert!(brain::cast_removal(&mut g, P, c, &[v], 0, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.perm(v).on_bf);
    let gained = g.player(P).life - life;
    (g, gained)
}

#[test]
#[ignore = "advt: Erode is marked read, but the search it gives is not seen as one (AI and person), open"]
fn erodes_search_is_a_search() {
    says("Erode", "may search their library for a basic land card");
    for human in [false, true] {
        let (g, gained) = erode(human, &["Sol Ring", "Plains"]);
        assert_eq!(names(&g, &g.player(Q).lands), ["Plains"], "control: it searched");
        assert_eq!(gained, 1, "person: {human}: Archivist of Oghma triggers");
    }
}

#[test]
#[ignore = "advt: Erode and Entish Restoration are marked read, but find no snow-covered basic land, open"]
fn a_snow_covered_basic_is_a_basic_land_card() {
    says("Entish Restoration", "up to two basic land cards");
    // the Dack list, which plays Erode, has a Snow-Covered Plains
    assert!(deck("dack-fayden-white-stax").cards.iter().any(|c| c == "Snow-Covered Plains"));
    let mut bad = vec![];
    for human in [false, true] {
        let (g, _) = erode(human, &["Sol Ring", "Snow-Covered Plains"]);
        if g.player(Q).lands.is_empty() {
            bad.push(("Erode", human));
        }
        let mut g = game();
        lands(&mut g, P, "Forest", 3, false);
        library(&mut g, P, &["Sol Ring", "Snow-Covered Forest", "Snow-Covered Forest"]);
        if human {
            person(&mut g, P, "");
            pool(&mut g, P, "GGG");
            cast_person(&mut g, "Entish Restoration");
        } else {
            let c = hand(&mut g, P, &["Entish Restoration"])[0];
            assert!(brain::do_cast(&mut g, P, c, None).unwrap());
            stack::settle_stack(&mut g).unwrap();
        }
        if g.player(P).lands.len() != 4 {
            bad.push(("Entish Restoration", human));
        }
    }
    assert!(bad.is_empty(), "(card, person): {bad:?}");
}

#[test]
fn lyra_gives_other_angels_her_bonus_and_loses_it_with_her_abilities() {
    says("Lyra Dawnbringer", "Other Angels you control get +1/+1 and have lifelink");
    let mut g = game();
    let lyra = perm(&mut g, P, "Lyra Dawnbringer");
    let (mine, theirs) = (perm(&mut g, P, "Serra Angel"), perm(&mut g, Q, "Serra Angel"));
    let made =
        zones::make_tokens(&mut g, P, zones::Tokens { types: vec!["angel"], ..zones::Tokens::new(1, 4) }).unwrap();
    let size = |g: &Game, m| (values::epow(g, m), values::etgh(g, m), dsl::has_kw(g, m, "lifelink"));
    let all = |g: &Game| [lyra, mine, theirs, made[0]].map(|m| size(g, m));
    assert_eq!(all(&g), [(5, 5, true), (5, 5, true), (4, 4, false), (5, 5, true)]);
    assert!(["flying", "first strike"].iter().all(|k| dsl::has_kw(&g, lyra, k)));
    sim_core::impls::rules::transform_away(&mut g, lyra, "elk").unwrap();
    assert_eq!(all(&g), [(3, 3, false), (4, 4, false), (4, 4, false), (4, 4, false)]);
}

// ================================================================== reasons of the new "faulty" cards that are wrong
/// what a person's return spell brings back: (the choices asked, name, +1/+1 counters, tokens)
fn returned(spell: &str, want: &'static str) -> (usize, String, i32, usize) {
    let mut g = game();
    let h = person(&mut g, P, want);
    for n in ["Llanowar Elves", "Serra Angel", "Captain America, Living Legend"] {
        let c = card(&g, n);
        g.player_mut(P).gy.push(c);
    }
    pool(&mut g, P, "BBBBBWWWWW");
    cast_person(&mut g, spell);
    let (tokens, cards): (Vec<PermId>, Vec<PermId>) = g.player(P).perms.iter().partition(|&&m| g.perm(m).token);
    assert_eq!(cards.len(), 1, "{:?}", names(&g, &cards));
    (h.asked_kind("target").len(), g.perm(cards[0]).name.to_string(), g.perm(cards[0]).plus, tokens.len())
}

/// "the card is picked for the person": Heroic Return's only reason, and one of Return Upon the Tide's two
#[test]
fn a_person_does_pick_the_creature_these_two_return() {
    for spell in ["Heroic Return", "Return Upon the Tide"] {
        says(spell, "Return target creature card from your graveyard to the battlefield");
        for want in ["Llanowar Elves", "Serra Angel"] {
            let (asked, name, ..) = returned(spell, want);
            assert_eq!((asked, name.as_str()), (1, want), "{spell}");
        }
    }
}

#[test]
#[ignore = "advt: a person's Heroic Return puts two counters on any creature; the entry names a wrong fault, open"]
fn a_persons_heroic_return_gives_counters_to_a_hero_only() {
    says("Heroic Return", "If a Hero enters this way, it enters with two additional +1/+1 counters");
    assert_eq!(returned("Heroic Return", "Captain America").2, 2, "control: a Hero");
    assert_eq!(returned("Heroic Return", "Serra Angel").2, 0, "Serra Angel is no Hero");
}

#[test]
#[ignore = "advt: a person's Return Upon the Tide gives two counters and no Elf tokens; not in its entry, open"]
fn a_persons_return_upon_the_tide_makes_elves_and_no_counters() {
    says("Return Upon the Tide", "If it's an Elf, create two 1/1 green Elf Warrior creature tokens");
    let (_, _, counters, tokens) = returned("Return Upon the Tide", "Llanowar Elves");
    assert_eq!((counters, tokens), (0, 2), "(+1/+1 counters, tokens)");
}

/// "the AI is offered it in neither main phase" (Demon), "the AI never activates it" (Behemoth): both are offered, at a
/// low value, as soon as the other enchantment is one the AI would give up
#[test]
fn the_ai_is_offered_the_demons_and_the_behemoths_sacrifice() {
    for name in ["Demon of Fate's Design", "Nyxborn Behemoth"] {
        let mut g = game();
        lands(&mut g, P, "Swamp", 4, false);
        lands(&mut g, P, "Forest", 4, false);
        perm(&mut g, P, name);
        perm(&mut g, P, "Ajani's Welcome");
        g.player_mut(P).hand.clear();
        for post in [false, true] {
            let labels: Vec<String> =
                brain::main_options(&mut g, P, post).unwrap().into_iter().map(|o| o.label).collect();
            assert!(labels.contains(&format!("{name} ability")), "after combat: {post}: {labels:?}");
        }
    }
}

// ================================================================== faults the new entries leave out
#[test]
#[ignore = "advt: a person can't cast March of Otherworldly Light at all; its entry names only the targets, open"]
fn a_person_can_cast_march_of_otherworldly_light() {
    says("March of Otherworldly Light", "you may exile any number of white cards");
    let mut g = game();
    perm(&mut g, Q, "Llanowar Elves");
    person(&mut g, P, "");
    pool(&mut g, P, "WCCC");
    let c = hand(&mut g, P, &["March of Otherworldly Light"])[0];
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
}

#[test]
#[ignore = "advt: the AI's March of Otherworldly Light exiles any creature for {W}, X = 0; not in its entry, open"]
fn march_of_otherworldly_light_needs_x() {
    says("March of Otherworldly Light", "with mana value X or less");
    let mut g = game();
    let v = perm(&mut g, Q, "Wurmcoil Engine");
    lands(&mut g, P, "Plains", 1, false); // {W}: X is 0
    let c = hand(&mut g, P, &["March of Otherworldly Light"])[0];
    brain::cast_removal(&mut g, P, c, &[v], 0, None).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(v).on_bf, "mana value 6 exiled with X = 0");
}

#[test]
#[ignore = "advt: Ghave enters with no counters and dies, and his first ability is always refused; not in his entry, open"]
fn ghave_enters_with_five_counters_and_makes_a_saproling() {
    says("Ghave, Guru of Spores", "enters with five +1/+1 counters");
    says("Ghave, Guru of Spores", "{1}, Remove a +1/+1 counter from a creature you control");
    let mut bad = vec![];
    let mut g = game();
    let m = perm(&mut g, P, "Ghave, Guru of Spores");
    life::check_state(&mut g).unwrap();
    if !g.perm(m).on_bf || g.perm(m).plus != 5 {
        bad.push(format!("on the battlefield: {}, {} counters", g.perm(m).on_bf, g.perm(m).plus));
    }
    let mut g = game();
    perm(&mut g, P, "Always Watching"); // +1/+1 for nontoken creatures: he stays alive
    person(&mut g, P, "");
    let m = perm(&mut g, P, "Ghave, Guru of Spores");
    g.perm_mut(m).plus = 5;
    assert!(g.perm(m).on_bf);
    pool(&mut g, P, "C");
    let first = dsl::human_abilities(&g, P, m)[0].1;
    if !dsl::activate(&mut g, P, m, first).unwrap() {
        bad.push("the Saproling ability is refused".into());
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "advt: Dockside Chef and Krark-Clan Ironworks can't sacrifice a Treasure or Clue; not in their entries, open"]
fn an_artifact_token_kept_as_a_count_can_be_sacrificed() {
    let mut bad = vec![];
    for (name, clause) in [
        ("Dockside Chef", "Sacrifice an artifact or creature"),
        ("Krark-Clan Ironworks", "Sacrifice an artifact"),
        ("Skullport Merchant", "Sacrifice another creature or a Treasure"), // its entry does say so
    ] {
        says(name, clause);
        for (kind, treasures, clues) in [("Treasure", 1, 0), ("Clue", 0, 1)] {
            if kind == "Clue" && name == "Skullport Merchant" {
                continue;
            }
            let mut g = game();
            person(&mut g, P, "");
            let m = perm(&mut g, P, name);
            (g.player_mut(P).treasures, g.player_mut(P).clues) = (treasures, clues);
            pool(&mut g, P, "BC");
            if !activate_last(&mut g, m) {
                bad.push((name, kind));
            }
        }
    }
    assert!(bad.is_empty(), "refused: {bad:?}");
}

#[test]
#[ignore = "advt: Mycologist gets no spore counters and has no Saproling ability; not in its entry, open"]
fn mycologist_grows_spores() {
    says("Mycologist", "At the beginning of your upkeep, put a spore counter on this creature");
    says("Mycologist", "Remove three spore counters from this creature: Create a 1/1 green Saproling");
    let mut g = game();
    let m = perm(&mut g, P, "Mycologist");
    let before = format!("{:?}", g.perm(m).data);
    turn::upkeep(&mut g, P).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let abilities = dsl::human_abilities(&g, P, m).len();
    assert!(format!("{:?}", g.perm(m).data) != before && abilities == 2, "no counter; abilities: {abilities}");
}

#[test]
#[ignore = "advt: Fiend Artisan's {B/G} can't be paid with green; not in its entry, open"]
fn fiend_artisans_hybrid_mana_takes_green() {
    says("Fiend Artisan", "{X}{B/G}, {T}, Sacrifice another creature");
    let run = |mana: &str| {
        let mut g = game();
        person(&mut g, P, "");
        let m = perm(&mut g, P, "Fiend Artisan");
        g.perm_mut(m).sick = false;
        perm(&mut g, P, "Llanowar Elves");
        library(&mut g, P, &["Llanowar Elves"]);
        pool(&mut g, P, mana);
        activate_last(&mut g, m)
    };
    assert!(run("BC"), "control: black");
    assert!(run("GC"), "green");
}

/// control for the witness `a_person_may_use_every_planeswalker`: set up its way, a planeswalker with an entry in
/// `human::walkers` does offer all three, so the witness passes once its three planeswalkers have theirs
#[test]
fn a_listed_planeswalker_offers_a_person_each_ability() {
    for name in ["Karn Liberated", "Wrenn and Six"] {
        let mut g = game();
        person(&mut g, P, "");
        perm(&mut g, Q, "Wurmcoil Engine");
        let land = card(&g, "Forest");
        g.player_mut(P).gy.push(land);
        token(&mut g, P, 1);
        let m = perm(&mut g, P, name);
        g.perm_mut(m).loyalty = Some(20);
        assert_eq!(human::abilities_of(&mut g, P, m).unwrap().len(), 3, "{name}");
    }
}

// ================================================================== what the check's filters take for granted
#[test]
#[ignore = "advt: a \"Sacrifice a land\" cost can never be paid, and the check calls it read, open"]
fn a_land_can_be_sacrificed_for_a_compiled_cost() {
    let mut bad = vec![];
    for name in ["Zuran Orb", "Sylvan Safekeeper"] {
        says(name, "Sacrifice a land:");
        for human in [false, true] {
            let mut g = game();
            if human {
                person(&mut g, P, "");
            }
            lands(&mut g, P, "Forest", 2, false);
            let m = perm(&mut g, P, name);
            if !activate_last(&mut g, m) {
                bad.push((name, human));
            }
        }
    }
    assert!(bad.is_empty(), "refused (card, person): {bad:?}");
}

/// the check drops "another" from a sacrifice cost because "the source is never offered"; that is true of the compiled
/// cost, but the AI's own path for ten outlets offers a token copy of the outlet to itself
#[test]
#[ignore = "advt: the AI sacrifices a token copy of Yahenni or Woe Strider to its own \"Sacrifice another creature\", open"]
fn a_copy_of_an_outlet_is_not_sacrificed_to_itself() {
    let mut bad = vec![];
    for name in ["Yahenni, Undying Partisan", "Woe Strider", "Cartel Aristocrat"] {
        says(name, "Sacrifice another creature");
        let mut g = game();
        perm(&mut g, P, "Bastion of Remembrance");
        for m in g.player(P).perms.clone() {
            if g.perm(m).token {
                zones::die(&mut g, m, "sba").unwrap();
            }
        }
        let m = perm(&mut g, P, name);
        for t in g.player(P).perms.clone() {
            if t != m && g.perm(t).token {
                zones::die(&mut g, t, "sba").unwrap();
            }
        }
        g.perm_mut(m).token = true; // a copy of the card
        g.player_mut(Q).life = 1; // the drain wins: worth any creature
        let options = sim_core::impls::common::aristocrat_options(&mut g, P, Some(false)).unwrap();
        if !options.is_empty() {
            bad.push((name, options.into_iter().map(|o| o.label).collect::<Vec<_>>()));
        }
    }
    assert!(bad.is_empty(), "no other creature is there: {bad:?}");
}
