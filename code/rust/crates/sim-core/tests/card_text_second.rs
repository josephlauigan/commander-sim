//! Open faults the second review of the unread-text check found (`cardgen/src/unread.rs`): each test is ignored with its
//! reason, fails when it is run, and is named by the cards it speaks of in the unread baseline.
use sim_core::ai::{act, brain};
use sim_core::control::Answer;
use sim_core::dsl;
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::{combat, life, mana, repl, stack, turn, zones};
use sim_core::hooks::{Call, Event};
use sim_core::human::{abilities, human, script::ScriptHuman};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::rules::transform_away;
use sim_core::settings::Profile;
use sim_core::state::{DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::{Arc, OnceLock};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game_of(p: &str, q: &str) -> Game {
    let mut g = table(&[p, q]);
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

fn game() -> Game {
    game_of("arzakon", "kraum-tymna-blue-breach-midrange")
}

fn says(name: &str, clause: &str) {
    static CACHE: OnceLock<serde_json::Value> = OnceLock::new();
    let c = CACHE.get_or_init(|| {
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap()
    });
    let e = &c[name.to_lowercase()];
    let front = &e["card_faces"][0]["oracle_text"];
    let text = e["oracle_text"].as_str().or_else(|| front.as_str()).unwrap_or_else(|| panic!("no text for {name}"));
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
    for (upkeeps, want) in [(2, 0), (3, 1)] {
        let mut g = game();
        person(&mut g, P, "");
        let m = perm(&mut g, P, "Mycologist");
        for _ in 0..upkeeps {
            turn::upkeep(&mut g, P).unwrap();
            stack::settle_stack(&mut g).unwrap();
        }
        // every ability a person is offered, tried twice: three counters make one Saproling
        for _ in 0..2 {
            for a in abilities::permanent_abilities(&g, P, m) {
                (a.act)(&mut g, P, m).unwrap();
                stack::settle_stack(&mut g).unwrap();
            }
            for (_, i) in dsl::human_abilities(&g, P, m) {
                dsl::activate(&mut g, P, m, i).unwrap();
                stack::settle_stack(&mut g).unwrap();
            }
        }
        let tokens: Vec<PermId> = g.player(P).perms.iter().copied().filter(|&t| g.perm(t).token).collect();
        assert_eq!(tokens.len(), want, "Saprolings after {upkeeps} upkeeps");
        for t in tokens {
            assert_eq!((g.perm(t).pow, g.perm(t).tgh), (1, 1));
            assert!(g.perm(t).ttypes.contains(&"saproling"));
        }
    }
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

// ------------------------------------------------------------------ the other spells tagged `rean = "evil"`
#[test]
#[ignore = "card-text: a person's Defy Death gives two counters to a creature that is no Angel, open"]
fn a_persons_defy_death_gives_counters_to_an_angel_only() {
    says("Defy Death", "If it's an Angel, put two +1/+1 counters on it");
    assert_eq!(returned("Defy Death", "Serra Angel").2, 2, "control: an Angel");
    assert_eq!(returned("Defy Death", "Llanowar Elves").2, 0, "Llanowar Elves is no Angel");
}

/// what a person's `spell` puts onto the battlefield from a graveyard holding one card of each kind
fn after_casting(spell: &str) -> Vec<String> {
    on_battlefield(&cast_over_graveyard(spell))
}

fn on_battlefield(g: &Game) -> Vec<String> {
    let mut on: Vec<String> = names(g, &g.player(P).perms);
    on.extend(names(g, &g.player(P).lands));
    on.sort();
    on
}

/// a person casts `spell` with a creature, an artifact, an enchantment and two lands in the graveyard
fn cast_over_graveyard(spell: &str) -> Game {
    let mut g = game();
    person(&mut g, P, "");
    for n in ["Serra Angel", "Sol Ring", "Ajani's Welcome", "Forest", "Forest"] {
        let c = card(&g, n);
        g.player_mut(P).gy.push(c);
    }
    pool(&mut g, P, "WWWWWGGGGG");
    cast_person(&mut g, spell);
    g
}

#[test]
#[ignore = "card-text: a person's Splendid Reclamation returns a creature card, not the land cards, open"]
fn a_persons_splendid_reclamation_returns_the_lands() {
    says("Splendid Reclamation", "Return all land cards from your graveyard to the battlefield tapped");
    let g = cast_over_graveyard("Splendid Reclamation");
    assert_eq!(on_battlefield(&g), ["Forest", "Forest"]);
    assert!(g.player(P).lands.iter().all(|&l| g.perm(l).tapped), "they enter tapped");
}

#[test]
#[ignore = "card-text: a person's Brilliant Restoration returns one creature card, not artifacts and enchantments, open"]
fn a_persons_brilliant_restoration_returns_artifacts_and_enchantments() {
    says("Brilliant Restoration", "Return all artifact and enchantment cards from your graveyard to the battlefield");
    assert_eq!(after_casting("Brilliant Restoration"), ["Ajani's Welcome", "Sol Ring"]);
}

// ================================================================== faults the sweeps of the causes found
#[test]
#[ignore = "card-text: a person casting Dismember or Gut Shot can't pay a Phyrexian symbol with life, open"]
fn a_person_can_pay_life_for_a_targeted_phyrexian_spell() {
    let mut refused = vec![];
    for (name, clause) in [
        ("Dismember", "({B/P} can be paid with either {B} or 2 life.)"),
        ("Gut Shot", "({R/P} can be paid with either {R} or 2 life.)"),
    ] {
        says(name, clause);
        let mut g = game();
        person(&mut g, P, "");
        perm(&mut g, Q, "Llanowar Elves");
        hand(&mut g, P, &[name]);
        pool(&mut g, P, "C");
        if let Some(why) = human::apply(&mut g, P, &serde_json::json!({"do":"cast","card":0})).unwrap() {
            refused.push(format!("{name}: {why}"));
        }
    }
    assert!(refused.is_empty(), "a person is refused: {refused:?}");
}

#[test]
#[ignore = "card-text: Ajani's {G/W/P} is paid with {G} only, not with {W} or 2 life, open"]
fn ajanis_hybrid_phyrexian_pip_takes_white() {
    says("Ajani, Sleeper Agent", "({G/W/P} can be paid with {G}, {W}, or 2 life.");
    let mut g = game();
    person(&mut g, P, "");
    hand(&mut g, P, &["Ajani, Sleeper Agent"]);
    pool(&mut g, P, "GWCW"); // {1} C, {G} G, {G/W/P} W, {W} W
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast","card":0})).unwrap(), None);
}

#[test]
#[ignore = "card-text: a compleated planeswalker paid for with life keeps all its loyalty, open"]
fn a_compleated_walker_paid_with_life_enters_with_two_fewer_loyalty() {
    says("Vraska, Betrayal's Sting", "this planeswalker enters with two fewer loyalty counters");
    let mut g = game();
    person(&mut g, P, "life");
    pool(&mut g, P, "BCCCC");
    let life = g.player(P).life;
    cast_person(&mut g, "Vraska, Betrayal's Sting");
    assert_eq!(g.player(P).life, life - 2, "control: {{B/P}} was paid with life");
    let v = g.player(P).perms[0];
    assert_eq!(g.perm(v).loyalty, Some(4), "6 printed, two fewer");
}

#[test]
#[ignore = "card-text: Metallic Mimic names Orcs and Goblins for its controller, open"]
fn metallic_mimic_chooses_its_creature_type() {
    says("Metallic Mimic", "As this creature enters, choose a creature type.");
    let mut g = game();
    person(&mut g, P, "Elf");
    perm(&mut g, P, "Llanowar Elves");
    perm(&mut g, P, "Metallic Mimic");
    let elf = perm(&mut g, P, "Llanowar Elves");
    assert_eq!(g.perm(elf).plus, 1, "an Elf of the chosen type enters with a counter");
}

#[test]
#[ignore = "card-text: compiled filters do not see Urza's Factory's Assembly-Worker token as an artifact, open"]
fn urzas_factory_makes_an_artifact_creature() {
    says("Urza's Factory", "Assembly-Worker artifact creature token");
    let mut g = game();
    let f = lands(&mut g, P, "Urza's Factory", 1, false)[0];
    lands(&mut g, P, "Wastes", 7, false);
    let i = dsl::human_abilities(&g, P, f).last().unwrap().1;
    assert!(dsl::activate(&mut g, P, f, i).unwrap());
    stack::settle_stack(&mut g).unwrap();
    let t = g.player(P).perms[0];
    assert!(g.perm(t).token && g.perm(t).ttypes.contains(&"artifact"), "control: its own type line says artifact");
    let artifact: dsl::model::Filter = serde_json::from_value(serde_json::json!({"type":"artifact"})).unwrap();
    assert!(dsl::matches(&g, P, t, Some(&artifact), None), "a compiled \"artifact\" filter does not see the token");
    assert!(sim_core::engine::chars::card_types(&g, t).has(sim_core::cards::Types::ARTIFACT), "nor do card types");
}

#[test]
#[ignore = "card-text: Earthquake Dragon can't be returned from the graveyard, open"]
fn earthquake_dragon_returns_from_the_graveyard() {
    says("Earthquake Dragon", "{2}{G}, Sacrifice a land: Return this card from your graveyard to your hand.");
    let mut g = game();
    person(&mut g, P, "");
    lands(&mut g, P, "Forest", 1, false);
    let c = card(&g, "Earthquake Dragon");
    g.player_mut(P).gy.push(c);
    pool(&mut g, P, "GCC");
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast","zone":"gy","card":0})).unwrap(), None);
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P).hand.contains(&c));
}

#[test]
#[ignore = "card-text: the AI sacrifices Mardu Ascendancy in its main phase for nothing, open"]
fn the_ai_keeps_mardu_ascendancy_until_it_needs_the_toughness() {
    says("Mardu Ascendancy", "Sacrifice this enchantment: Creatures you control get +0/+3 until end of turn.");
    let mut g = game();
    perm(&mut g, P, "Mardu Ascendancy");
    perm(&mut g, P, "Llanowar Elves");
    brain::main(&mut g, P, false).unwrap(); // nothing threatens anything
    assert!(names(&g, &g.player(P).perms).contains(&"Mardu Ascendancy".to_string()), "sacrificed for nothing");

    // and it is used when the toughness saves the creature: Q's Blasphemous Act deals 13, so take a 3 damage Pyroclasm
    let board = |ascendancy: bool| {
        let mut g = game();
        if ascendancy {
            perm(&mut g, P, "Mardu Ascendancy");
        }
        let elf = perm(&mut g, P, "Llanowar Elves");
        (g, elf)
    };
    // control: 2 damage to the Elves (1/1) kills them, and not with +0/+3
    for (bonus, lives) in [(0, false), (3, true)] {
        let (mut g, elf) = board(false);
        g.perm_mut(elf).eot_pt.1 = bonus;
        deluge(&mut g);
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.perm(elf).on_bf, lives, "control: -2/-2 against +0/+{bonus}");
    }
    let (mut g, elf) = board(true);
    deluge(&mut g);
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(elf).on_bf, "the Elves die with Mardu Ascendancy still unused");
}

/// Q casts Toxic Deluge for X = 2; P's AI has priority with it on the stack
fn deluge(g: &mut Game) {
    g.active = Some(Q);
    person(g, Q, "2");
    let c = hand(g, Q, &["Toxic Deluge"])[0];
    pool(g, Q, "BBB");
    assert_eq!(human::cast(g, Q, c, "hand").unwrap(), None, "Q casts Toxic Deluge");
}

/// Q's Archivist of Oghma watches P search with `name`; what Q gained
fn archivist_sees(name: &str, is_person: bool) -> i32 {
    let mut g = game();
    if is_person {
        person(&mut g, P, "Sol Ring");
    }
    perm(&mut g, Q, "Archivist of Oghma");
    library(&mut g, P, &["Sol Ring", "Forest", "Island"]);
    let life = g.player(Q).life;
    match name {
        "Imperial Recruiter" => {
            library(&mut g, P, &["Llanowar Elves", "Island"]);
            perm(&mut g, P, name);
        }
        _ => {
            let m = perm(&mut g, P, name);
            perm(&mut g, P, "Serra Angel");
            lands(&mut g, P, "Wastes", 3, false);
            if is_person {
                pool(&mut g, P, "CCC");
            }
            assert!(activate_last(&mut g, m), "{name} searches");
        }
    }
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    g.player(Q).life - life
}

#[test]
#[ignore = "card-text: a compiled search neither shuffles nor counts as a search, open"]
fn a_compiled_search_is_a_search() {
    says("Moonsilver Key", "then shuffle");
    says("Wight of the Reliquary", "then shuffle");
    assert_eq!(archivist_sees("Moonsilver Key", false), 1, "AI");
    assert_eq!(archivist_sees("Moonsilver Key", true), 1, "person");
}

#[test]
#[ignore = "card-text: a person's tutor does not count as a search, open"]
fn a_persons_tutor_is_a_search() {
    says("Imperial Recruiter", "then shuffle");
    assert_eq!(archivist_sees("Imperial Recruiter", false), 1, "control: the AI's is seen");
    assert_eq!(archivist_sees("Imperial Recruiter", true), 1, "person");
}

#[test]
#[ignore = "card-text: a person may use a sorcery-speed ability outside their main phase, open"]
fn fiend_artisans_search_is_a_sorcery_for_a_person() {
    says("Fiend Artisan", "Activate only as a sorcery.");
    let mut g = game();
    person(&mut g, P, "Serra");
    let m = perm(&mut g, P, "Fiend Artisan");
    perm(&mut g, P, "Serra Angel");
    library(&mut g, P, &["Llanowar Elves", "Forest"]);
    g.step = sim_core::state::Step::End;
    pool(&mut g, P, "BBCC");
    human::apply(&mut g, P, &serde_json::json!({"do":"use","perm":0})).unwrap();
    assert!(g.perm(m).on_bf && !g.perm(m).tapped, "refused at the end step");
    assert!(names(&g, &g.player(P).perms).contains(&"Serra Angel".to_string()));
}

#[test]
#[ignore = "card-text: Get Lost destroys something else when its target is gone, open"]
fn get_lost_does_nothing_when_its_target_is_gone() {
    says("Get Lost", "Destroy target creature, enchantment, or planeswalker.");
    let mut g = game();
    let gone = perm(&mut g, Q, "Llanowar Elves");
    let kept = perm(&mut g, Q, "Ajani's Welcome");
    zones::leave(&mut g, gone).unwrap();
    let c = hand(&mut g, P, &["Get Lost"])[0];
    let ctx = sim_core::state::Ctx { target: Some(gone), ..Default::default() };
    sim_core::engine::cast::cast_card(&mut g, P, c, "hand", ctx).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(kept).on_bf, "the enchantment was never its target");
}

// ================================================================== found by the third review
/// a attacks Q and b blocks it: is b still there
fn blocker_survives(g: &mut Game, a: PermId, b: PermId) -> bool {
    life::check_state(g).unwrap();
    combat::resolve_blocks(g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
    g.perm(b).on_bf
}

#[test]
#[ignore = "advt: Alpharael: combat never sees the deathtouch of its controller's turn, open"]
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
#[ignore = "advt: Faeburrow Elder: with haste it can't tap for mana the turn it enters, open"]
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
#[ignore = "advt: Dragon Tempest: its two abilities are one trigger for a flying Dragon, open"]
fn dragon_tempest_triggers_twice_for_a_flying_dragon() {
    says("Dragon Tempest", "Whenever a creature you control with flying enters, it gains haste until end of turn.");
    says("Dragon Tempest", "Whenever a Dragon you control enters, it deals X damage to any target");
    let mut g = game();
    let h = person(&mut g, Q, "");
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

#[test]
#[ignore = "advt: Sorin's +1 gives deathtouch that combat never sees, open"]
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
#[ignore = "advt: the AI never sacrifices to Krark-Clan Ironworks, open"]
fn the_ai_counts_or_is_offered_krark_clan_ironworks_mana() {
    says("Krark-Clan Ironworks", "Sacrifice an artifact: Add {C}{C}.");
    let mut g = game();
    perm(&mut g, P, "Krark-Clan Ironworks");
    let r = perm(&mut g, P, "Sol Ring");
    g.perm_mut(r).tapped = true;
    let offered = dsl::ability_options(&mut g, P, true).unwrap().len();
    assert!(offered > 0 || mana::total_mana(&g, P, false) > 0, "the AI has no use of it");
}

// ================================================================== the causes swept over every card, fifth round
/// across these seeds, does the AI at `life` use Force of Will on Q's Craterhoof Behemoth, and does it live
fn forced(seed: u64, life: i32) -> (bool, bool) {
    let mut g = game();
    g.rng = sim_core::rng::Rng::named(&format!("fow:{seed}"));
    g.active = Some(Q);
    hand(&mut g, P, &["Force of Will", "Ponder"]);
    g.player_mut(P).life = life;
    for _ in 0..2 {
        perm(&mut g, Q, "Serra Angel");
    }
    lands(&mut g, Q, "Forest", 12, false);
    let big = hand(&mut g, Q, &["Craterhoof Behemoth"])[0];
    assert!(brain::do_cast(&mut g, Q, big, None).unwrap(), "control: Q casts it");
    stack::settle_stack(&mut g).unwrap();
    (g.player(P).hand.len() < 2, g.player(P).alive)
}

#[test]
#[ignore = "advt: Force of Will: the AI pays its last life for it and loses, open"]
fn the_ai_does_not_pay_its_last_life_for_force_of_will() {
    says("Force of Will", "You may pay 1 life and exile a blue card from your hand");
    assert!((1..40).any(|s| forced(s, 40).0), "control: the AI uses it on this spell");
    let died: Vec<u64> = (1..40).filter(|&s| !forced(s, 1).1).collect();
    assert!(died.is_empty(), "the AI paid its last life for Force of Will at seeds {died:?}");
}

/// the AI's first main phase holding `name` with five Swamps at `life`: is it still in hand, and is P alive
fn main_phase_with(name: &str, life: i32) -> (bool, bool) {
    let mut g = game();
    lands(&mut g, P, "Swamp", 5, false);
    let c = hand(&mut g, P, &[name])[0];
    g.player_mut(P).life = life;
    brain::main(&mut g, P, false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    (g.player(P).hand.contains(&c), g.player(P).alive)
}

#[test]
#[ignore = "advt: Read the Bones: the AI casts it at 2 life and dies, open"]
fn the_ai_does_not_cast_read_the_bones_to_die() {
    says("Read the Bones", "You lose 2 life.");
    assert_eq!(main_phase_with("Read the Bones", 40), (false, true), "control: the AI casts it");
    assert!(main_phase_with("Read the Bones", 2).1, "the AI cast it at 2 life and lost");
}

#[test]
#[ignore = "advt: Bitterblossom and Phyrexian Arena: the AI casts them at 1 life, open"]
fn the_ai_does_not_cast_an_upkeep_life_loss_at_one_life() {
    says("Bitterblossom", "At the beginning of your upkeep, you lose 1 life");
    says("Phyrexian Arena", "At the beginning of your upkeep, you draw a card and lose 1 life.");
    let mut bad = vec![];
    for n in ["Bitterblossom", "Phyrexian Arena"] {
        assert!(!main_phase_with(n, 40).0, "control: the AI casts {n}");
        if !main_phase_with(n, 1).0 {
            bad.push(n);
        }
    }
    assert!(bad.is_empty(), "cast at 1 life, so the next upkeep loses the game: {bad:?}");
}

/// is Liliana, the Last Hope's -2 offered to the AI with this many cards in its library
fn minus_two_offered(cards: usize) -> bool {
    let mut g = game();
    let lib = card(&g, "Island");
    g.player_mut(P).library = vec![lib; cards];
    let titan = card(&g, "Grave Titan");
    g.player_mut(P).gy.push(titan);
    let s = perm(&mut g, P, "Liliana, the Last Hope");
    g.perm_mut(s).loyalty = Some(5);
    let cd = g.perm(s).cd.unwrap();
    let options = g.registry.get(cd).unwrap().options.unwrap()(&mut g, s, P, Some(false)).unwrap();
    options
        .iter()
        .any(|o| o.label.contains("-2") || o.label.contains("−2") || o.label.to_lowercase().contains("return"))
}

#[test]
#[ignore = "advt: Liliana, the Last Hope: the AI won't use the -2 with 25 cards in its library, open"]
fn the_ai_uses_the_last_hopes_minus_two_with_25_cards() {
    says("Liliana, the Last Hope", "Mill two cards, then you may return a creature card from your graveyard");
    assert!(minus_two_offered(40), "control: the -2 is offered");
    assert!(minus_two_offered(25), "milling 2 of 25 cards is safe, but the -2 is not offered");
}

#[test]
#[ignore = "advt: Akroma's Will: the flying it gives does not let a creature block a flyer, open"]
fn akromas_will_flyers_block_flyers() {
    says("Akroma's Will", "Creatures you control gain flying, vigilance, and double strike until end of turn.");
    let mut g = game();
    person(&mut g, P, "flying");
    let (b, a) = (perm(&mut g, P, "Llanowar Elves"), perm(&mut g, Q, "Serra Angel"));
    pool(&mut g, P, "WWWW");
    cast_person(&mut g, "Akroma's Will");
    assert!(combat::kw(&g, b, "flying"), "control: it resolved");
    assert!(combat::can_block(&g, b, a), "a flying Llanowar Elves can't block Serra Angel");
}

#[test]
#[ignore = "advt: Arasta of the Endless Web: the Spider token has no reach, open"]
fn arastas_spiders_have_reach() {
    says("Arasta of the Endless Web", "create a 1/2 green Spider creature token with reach");
    let mut g = game();
    let arasta = perm(&mut g, P, "Arasta of the Endless Web");
    let a = perm(&mut g, Q, "Serra Angel");
    assert!(combat::can_block(&g, arasta, a), "control: Arasta's own reach");
    lands(&mut g, Q, "Island", 1, false);
    let c = hand(&mut g, Q, &["Ponder"])[0];
    g.active = Some(Q);
    assert!(brain::do_cast(&mut g, Q, c, None).unwrap(), "control: Q casts a sorcery");
    stack::settle_stack(&mut g).unwrap();
    let spider = g.player(P).perms.iter().copied().find(|&m| g.perm(m).token).expect("control: a Spider is made");
    assert!(combat::can_block(&g, spider, a), "the Spider can't block Serra Angel");
}

/// whether the AI is offered an ability of `name`'s while it wears Swiftfoot Boots, summoning sick or not
fn offered_in_boots(name: &str, sick: bool) -> bool {
    let mut g = game();
    let m = perm(&mut g, P, name);
    g.perm_mut(m).sick = sick;
    g.player_mut(P).turns = 6;
    let b = perm(&mut g, P, "Swiftfoot Boots");
    g.perm_mut(b).attached = Some(m);
    assert!(combat::has_haste(&g, m), "control: the boots give haste");
    for n in ["Llanowar Elves", "Elvish Mystic", "Grave Titan", "Goblin Matron", "Sol Ring", "Bloodghast"] {
        perm(&mut g, P, n);
    }
    for n in ["Llanowar Elves", "Serra Angel", "Sol Ring", "Goblin Matron"] {
        perm(&mut g, Q, n);
    }
    lands(&mut g, P, "Command Tower", 12, false);
    lands(&mut g, P, "Forest", 3, true);
    hand(&mut g, P, &["Forest", "Island", "Grave Titan", "Craterhoof Behemoth", "Ponder"]);
    for n in ["Grave Titan", "Sol Ring", "Forest", "Ponder", "Counterspell"] {
        let c = card(&g, n);
        g.player_mut(P).gy.push(c);
    }
    let cd = g.perm(m).cd.unwrap();
    let f = g.registry.get(cd).unwrap().options.unwrap();
    [Some(false), Some(true), None].into_iter().any(|post| !f(&mut g.clone(), m, P, post).unwrap().is_empty())
}

#[test]
#[ignore = "advt: with Swiftfoot Boots on a new creature the AI still treats it as sick, open"]
fn the_ai_uses_a_creature_the_boots_made_hasty() {
    says("Swiftfoot Boots", "has hexproof and haste");
    let cards = [
        "Bloodline Keeper // Lord of Lineage",
        "Deathrite Shaman",
        "Eladamri, Korvecdal",
        "Emry, Lurker of the Loch",
        "Garth One-Eye",
        "Hawkeye, Avenging Archer",
        "Ioreth of the Healing House",
        "Krenko, Mob Boss",
        "Loot, Exuberant Explorer",
        "Loran of the Third Path",
        "Patriot, Shield Wielder",
        "Priest of Forgotten Gods",
        "Skrelv, Defector Mite",
        "Timberwatch Elf",
    ];
    let refused: Vec<&str> = cards
        .into_iter()
        .filter(|c| {
            assert!(offered_in_boots(c, false), "control: {c}'s ability is offered");
            !offered_in_boots(c, true)
        })
        .collect();
    assert!(refused.is_empty(), "haste from the boots, and no ability offered: {refused:?}");
}

#[test]
#[ignore = "advt: Mavren Fein: a token is made when it enters and not by its attack trigger, open"]
fn mavren_fein_makes_no_token_on_entering() {
    says("Mavren Fein, Dusk Apostle", "Whenever one or more nontoken Vampires you control attack");
    let mut g = game();
    pool(&mut g, P, "WWWW");
    cast_person_as_is(&mut g, "Mavren Fein, Dusk Apostle");
    assert!(
        g.player(P).perms.iter().any(|&m| g.perm(m).name.starts_with("Mavren")),
        "control: it is on the battlefield"
    );
    let tokens = |g: &Game| g.player(P).perms.iter().filter(|&&m| g.perm(m).token).count();
    assert_eq!(tokens(&g), 0, "a Vampire token without an attack");
    for m in g.player(P).perms.clone() {
        g.perm_mut(m).sick = false;
    }
    combat::combat(&mut g, P).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(tokens(&g), 1, "no Vampire token from its attack");
}

fn cast_person_as_is(g: &mut Game, name: &str) {
    person(g, P, "");
    cast_person(g, name);
}

#[test]
#[ignore = "advt: Doubling Season: a loyalty counter Brokers Ascendancy puts is not doubled, open"]
fn doubling_season_doubles_brokers_ascendancys_loyalty_counter() {
    says("Doubling Season", "If an effect would put one or more counters on a permanent you control");
    says("Brokers Ascendancy", "a loyalty counter on each planeswalker you control");
    let mut g = game();
    perm(&mut g, P, "Doubling Season");
    perm(&mut g, P, "Brokers Ascendancy");
    let elves = perm(&mut g, P, "Llanowar Elves");
    let walker = perm(&mut g, P, "Elspeth, Sun's Champion");
    g.perm_mut(walker).loyalty = Some(4);
    turn::end_step(&mut g, P).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.perm(elves).plus, 2, "control: the +1/+1 counter is doubled");
    assert_eq!(g.perm(walker).loyalty, Some(6), "the loyalty counter is not doubled");
}

/// does Q's Swords to Plowshares answer P's combo piece on P's turn at some seed, with or without Dromoka
fn answered(dromoka: bool) -> bool {
    (1..30).any(|seed| {
        let mut g = game();
        g.rng = sim_core::rng::Rng::named(&format!("combo:{seed}"));
        if dromoka {
            perm(&mut g, P, "Dragonlord Dromoka");
        }
        let key = perm(&mut g, P, "Llanowar Elves");
        lands(&mut g, Q, "Plains", 2, false);
        hand(&mut g, Q, &["Swords to Plowshares"]);
        sim_core::ai::combo_interrupted(&mut g, P, "basalt", &[key]).unwrap();
        stack::settle_stack(&mut g).unwrap();
        !g.perm(key).on_bf
    })
}

#[test]
#[ignore = "advt: Dragonlord Dromoka: an opponent still answers a combo on her controller's turn, open"]
fn dromoka_stops_the_answer_to_a_combo() {
    says("Dragonlord Dromoka", "Your opponents can't cast spells during your turn.");
    assert!(answered(false), "control: without Dromoka the piece is answered");
    assert!(!answered(true), "Swords to Plowshares was cast during Dromoka's controller's turn");
}

// ================================================================== the ten owned cards still unread, fifth round

#[test]
#[ignore = "card-text: a person's Flare of Fortitude resolves and does nothing, open"]
fn flare_of_fortitude_does_its_work_for_a_person() {
    says("Flare of Fortitude", "your life total can't change, and permanents you control gain hexproof");
    let mut g = game();
    person(&mut g, P, "");
    let m = perm(&mut g, P, "Spirited Companion");
    pool(&mut g, P, "WWWW");
    cast_person(&mut g, "Flare of Fortitude");
    assert!(g.player(P).life_locked, "the life total can't change");
    assert!(dsl::has_kw(&g, m, "hexproof") && dsl::has_kw(&g, m, "indestructible"), "the creature is protected");
}

#[test]
#[ignore = "card-text: Flare of Fortitude gives lands neither hexproof nor indestructible, open"]
fn flare_of_fortitude_protects_lands() {
    says("Flare of Fortitude", "permanents you control gain hexproof and indestructible");
    let mut g = game();
    lands(&mut g, P, "Plains", 4, false);
    let l = lands(&mut g, P, "Wastes", 1, false)[0];
    let m = perm(&mut g, P, "Serra Angel");
    hand(&mut g, P, &["Flare of Fortitude"]);
    assert!(zones::last_chance(&mut g, P).unwrap(), "control: the AI casts it");
    assert!(dsl::has_kw(&g, m, "indestructible"), "control: the creature gets it");
    assert!(dsl::has_kw(&g, l, "hexproof") && dsl::has_kw(&g, l, "indestructible"), "a land is a permanent");
}

#[test]
#[ignore = "card-text: Teferi's Protection taps lands instead of phasing them out, open"]
fn teferis_protection_phases_lands_out() {
    says("Teferi's Protection", "All permanents you control phase out.");
    let mut g = game();
    let l = lands(&mut g, P, "Wastes", 1, false)[0];
    let m = perm(&mut g, P, "Serra Angel");
    zones::teferis_protection(&mut g, P);
    assert!(g.perm(m).phased, "control: a creature phases out");
    assert!(g.perm(l).phased, "a land is a permanent: it phases out");
}

#[test]
#[ignore = "card-text: Vedalken Orrery grants no flash, open"]
fn vedalken_orrery_grants_flash() {
    says("Vedalken Orrery", "You may cast spells as though they had flash.");
    let mut g = game();
    perm(&mut g, P, "Vedalken Orrery");
    let c = hand(&mut g, P, &["Damnation"])[0];
    assert!(sim_core::engine::cast::grants_flash(&g, P, c), "a sorcery may be cast as though it had flash");
    // and a real cast, on an opponent's turn
    let angel = perm(&mut g, Q, "Serra Angel");
    person(&mut g, P, "");
    pool(&mut g, P, "BBBB");
    g.active = Some(Q);
    let cast = serde_json::json!({"do": "cast", "card": 0});
    assert_eq!(human::apply(&mut g, P, &cast).unwrap(), None, "the person casts it on an opponent's turn");
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(angel).on_bf, "it resolves");
}

#[test]
#[ignore = "card-text: a person is never offered Emergence Zone's sacrifice ability, open"]
fn a_person_can_activate_emergence_zone() {
    says("Emergence Zone", "Sacrifice this land: You may cast spells this turn as though they had flash.");
    let mut g = game();
    person(&mut g, P, "");
    let z = lands(&mut g, P, "Emergence Zone", 1, false)[0];
    lands(&mut g, P, "Wastes", 2, false);
    pool(&mut g, P, "CC");
    g.active = Some(Q);
    assert!(!sim_core::human::alt::land_alts(&mut g, P, z).unwrap().is_empty(), "offered on an opponent's turn");
}

#[test]
#[ignore = "card-text: the AI gets Necropotence's cards at the end step it pays in, a turn early, open"]
fn necropotence_gives_the_ai_its_cards_at_the_next_end_step() {
    says("Necropotence", "Put that card into your hand at the beginning of your next end step.");
    let mut g = game();
    perm(&mut g, P, "Necropotence");
    let life = g.player(P).life;
    turn::end_step(&mut g, P).unwrap();
    assert!(g.player(P).life < life, "control: the AI pays at its end step");
    assert_eq!(g.player(P).hand.len(), 0, "the cards wait, exiled face down, for the next end step");
}

/// the cards Q holds after P casts `name`, Q having an Archivist of Oghma
fn archivist_draws_on(name: &str, mana: &str) -> usize {
    let mut g = game();
    perm(&mut g, Q, "Archivist of Oghma");
    lands(&mut g, P, "Island", 2, false);
    lands(&mut g, P, "Swamp", 3, false);
    let c = hand(&mut g, P, &[name])[0];
    pool(&mut g, P, mana);
    assert!(brain::do_cast(&mut g, P, c, None).unwrap(), "control: {name} is cast");
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    g.player(Q).hand.len()
}

/// the cards Q's Archivist of Oghma gives Q when `name` shuffles P's library without searching it, less the seven a
/// wheel deals Q
fn extra_cards_on_a_shuffle(name: &str) -> usize {
    if name == "Timetwister" {
        return archivist_draws_on(name, "UUU") - 7;
    }
    let mut g = game();
    perm(&mut g, Q, "Archivist of Oghma");
    g.log = Some(Default::default());
    let wheel = name == "Arzakon";
    match name {
        "Ponder" | "Lim-Dûl's Vault" => {
            lands(&mut g, P, "Island", 10, false);
            lands(&mut g, P, "Swamp", 4, false);
            let c = hand(&mut g, P, &[name])[0];
            assert!(brain::do_cast(&mut g, P, c, None).unwrap(), "control: {name} is cast");
        }
        "Finale of Revelation" => {
            lands(&mut g, P, "Island", 14, false);
            hand(&mut g, P, &[name]);
            let o = brain::main_options(&mut g, P, false).unwrap();
            let o = o.iter().find(|o| o.label.starts_with(name)).expect("control: the AI offers it");
            assert!(act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap(), "control: {name} is cast");
            stack::settle_stack(&mut g).unwrap();
            assert!(g.player(P).hand.len() >= 10, "control: cast with X of 10 or more, so it shuffles");
        }
        "Midnight Clock" => {
            let m = perm(&mut g, P, name);
            g.perm_mut(m).data.set(DataKey::T0Stella, Val::Int(11));
            turn::upkeep(&mut g, P).unwrap();
        }
        "The Mending of Dominaria" => {
            let c = card(&g, name);
            let m = zones::enter(&mut g, P, c, zones::Enter::default()).unwrap();
            stack::settle_stack(&mut g).unwrap();
            g.perm_mut(m).data.set(DataKey::Lore, Val::Int(2));
            let gy = card(&g, "Sol Ring");
            g.player_mut(P).gy.push(gy);
            fire_trigger(&mut g, Event::Main1, Call::Player { p: P }).unwrap();
            stack::settle_stack(&mut g).unwrap();
            assert!(g.player(P).gy.iter().all(|&c| c != gy), "control: chapter III shuffles the graveyard away");
        }
        "Urza, Lord High Artificer" => {
            let m = perm(&mut g, P, name);
            sim_core::impls::t5::urza_top(&mut g, m, P).unwrap();
        }
        _ => {
            let m = perm(&mut g, P, name);
            g.perm_mut(m).loyalty = Some(20);
            lands(&mut g, P, "Island", 4, false);
            hand(&mut g, Q, &["Sol Ring"; 4]); // the AI wheels only when it is three cards behind
            let o = brain::main_options(&mut g, P, false).unwrap();
            let o = o.iter().find(|o| o.label == "Arzakon -7").expect("control: the wheel");
            assert!(act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap(), "control: the wheel is used");
        }
    }
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let got = g.player(Q).hand.len();
    if wheel {
        assert!(got >= 7, "control: the wheel deals seven");
        got - 7
    } else {
        got
    }
}

#[test]
#[ignore = "card-text: a shuffle without a search counts as a search (Archivist of Oghma, Wan Shi Tong), open"]
fn a_wheel_is_not_a_search() {
    says("Timetwister", "Each player shuffles their hand and graveyard into their library, then draws seven cards.");
    let cards = [
        "Timetwister",
        "Arzakon",
        "Finale of Revelation",
        "Lim-Dûl's Vault",
        "Midnight Clock",
        "Ponder",
        "The Mending of Dominaria",
        "Urza, Lord High Artificer",
    ];
    let seen: Vec<&str> = cards.into_iter().filter(|c| extra_cards_on_a_shuffle(c) != 0).collect();
    assert!(seen.is_empty(), "the Archivist takes these shuffles for searches: {seen:?}");
}

#[test]
#[ignore = "card-text: Doomsday's search of library and graveyard is no search to Archivist of Oghma, open"]
fn doomsday_is_a_search() {
    says("Doomsday", "Search your library and graveyard for five cards");
    assert_eq!(archivist_draws_on("Doomsday", "BBB"), 1, "the Archivist sees the search");
}

#[test]
#[ignore = "card-text: Yawgmoth's Bargain does not skip the draw step, open"]
fn yawgmoths_bargain_skips_the_draw_step() {
    says("Yawgmoth's Bargain", "Skip your draw step.");
    let drawn = |bargain: bool| {
        let mut g = game();
        if bargain {
            perm(&mut g, P, "Yawgmoth's Bargain");
        }
        g.player_mut(P).turns = 5;
        let cards = g.player(P).library.len();
        turn::step_start(&mut g, P).unwrap();
        cards - g.player(P).library.len()
    };
    assert_eq!(drawn(false), 1, "control: the draw step draws");
    assert_eq!(drawn(true), 0, "skipped");
}

/// Q's creatures left after P's AI casts the wipe `name`, Q's AI holding Teferi's Protection with the mana for it
fn board_after_a_wipe(name: &str) -> usize {
    let mut g = game();
    for n in ["Serra Angel", "Lyra Dawnbringer", "Elesh Norn, Mother of Machines", "Baleful Strix"] {
        perm(&mut g, Q, n);
    }
    lands(&mut g, Q, "Plains", 3, false);
    hand(&mut g, Q, &["Teferi's Protection"]);
    lands(&mut g, P, "Plains", 7, false);
    let c = hand(&mut g, P, &[name])[0];
    assert!(brain::do_cast(&mut g, P, c, None).unwrap(), "control: {name} is cast");
    stack::settle_stack(&mut g).unwrap();
    g.player(Q).perms.len()
}

#[test]
#[ignore = "card-text: the AI never answers All Is Dust with Teferi's Protection, open"]
fn the_ai_phases_out_against_all_is_dust() {
    says("Teferi's Protection", "All permanents you control phase out.");
    assert_eq!(board_after_a_wipe("Wrath of God"), 4, "control: it phases out against a destroying wipe");
    assert_eq!(board_after_a_wipe("All Is Dust"), 4, "and against the sacrifice");
}

/// whether `card` puts an Arcane Sanctum onto P's battlefield tapped
fn sanctum_put_by(card_name: &str) -> bool {
    let mut g = game();
    let sanctum = card(&g, "Arcane Sanctum");
    lands(&mut g, P, "Forest", 1, false);
    lands(&mut g, P, "Island", 1, false);
    match card_name {
        "Coiling Oracle" => {
            library(&mut g, P, &["Island", "Arcane Sanctum"]);
            let c = hand(&mut g, P, &[card_name])[0];
            assert!(brain::do_cast(&mut g, P, c, None).unwrap(), "control: cast");
        }
        "Chaos Warp" => {
            let x = perm(&mut g, P, "Sol Ring");
            g.player_mut(P).library = vec![sanctum; 30];
            lands(&mut g, Q, "Mountain", 3, false);
            let c = hand(&mut g, Q, &[card_name])[0];
            assert!(brain::cast_removal(&mut g, Q, c, &[x], 0, None).unwrap(), "control: cast");
        }
        "The Mending of Dominaria" => {
            let c = card(&g, card_name);
            let m = zones::enter(&mut g, P, c, zones::Enter::default()).unwrap();
            stack::settle_stack(&mut g).unwrap();
            g.player_mut(P).gy = vec![sanctum];
            g.perm_mut(m).data.set(DataKey::Lore, Val::Int(2));
            fire_trigger(&mut g, Event::Main1, Call::Player { p: P }).unwrap();
        }
        _ => {
            let m = perm(&mut g, P, card_name);
            g.perm_mut(m).loyalty = Some(20);
            g.player_mut(P).gy = vec![sanctum, sanctum];
            let cd = g.perm(m).cd.unwrap();
            let f = g.registry.get(cd).unwrap().options.unwrap();
            let n = f(&mut g.clone(), m, P, Some(false)).unwrap().len();
            for k in 0..n {
                let mut h = g.clone();
                let o = f(&mut h, m, P, Some(false)).unwrap().remove(k);
                act::perform(&mut h, P, o.act.as_ref().unwrap()).unwrap();
                stack::settle_stack(&mut h).unwrap();
                if h.player(P).lands.iter().any(|&l| h.perm(l).name == "Arcane Sanctum") {
                    g = h;
                    break;
                }
            }
        }
    }
    stack::settle_stack(&mut g).unwrap();
    let l = g.player(P).lands.iter().find(|&&l| g.perm(l).name == "Arcane Sanctum");
    g.perm(*l.unwrap_or_else(|| panic!("control: {card_name} puts the land"))).tapped
}

#[test]
#[ignore = "card-text: a land put onto the battlefield by an effect ignores that it enters tapped, open"]
fn a_land_put_onto_the_battlefield_keeps_its_enters_tapped() {
    says("Arcane Sanctum", "This land enters tapped.");
    says("Coiling Oracle", "If it's a land card, put it onto the battlefield.");
    let cards = ["Coiling Oracle", "Chaos Warp", "Lord Windgrace", "The Mending of Dominaria"];
    let untapped: Vec<&str> = cards.into_iter().filter(|c| !sanctum_put_by(c)).collect();
    assert!(untapped.is_empty(), "these put a land that enters tapped onto the battlefield untapped: {untapped:?}");
}

// ================================================================== "if" clauses asked too late
/// P's upkeep on a board `setup` builds: whether P has won
fn won_in_upkeep(human: bool, setup: impl Fn(&mut Game)) -> bool {
    let mut g = game();
    if human {
        person(&mut g, P, "");
    }
    setup(&mut g);
    turn::upkeep(&mut g, P).unwrap();
    stack::settle_stack(&mut g).unwrap();
    g.winner == Some(P)
}

#[test]
#[ignore = "advt: Near-Death Experience: it wins from 2 life when a compiled upkeep trigger costs 1 first, open"]
fn near_death_experience_asks_the_life_total_as_the_upkeep_begins() {
    says("Near-Death Experience", "At the beginning of your upkeep, if you have exactly 1 life, you win the game.");
    says("Bitterblossom", "At the beginning of your upkeep, you lose 1 life");
    let mut wrong = vec![];
    for human in [false, true] {
        let won = won_in_upkeep(human, |g| {
            perm(g, P, "Near-Death Experience");
            perm(g, P, "Bitterblossom");
            g.player_mut(P).life = 2;
        });
        if won {
            wrong.push(if human { "person" } else { "AI" });
        }
    }
    assert!(wrong.is_empty(), "the life was 2 as the upkeep began, so it never triggers (CR 603.4): {wrong:?} won");
}

#[test]
#[ignore = "advt: Test of Endurance: a compiled upkeep trigger always resolves before it, open"]
fn test_of_endurance_wins_at_fifty_life_beside_bitterblossom() {
    says("Test of Endurance", "At the beginning of your upkeep, if you have 50 or more life, you win the game.");
    says("Bitterblossom", "At the beginning of your upkeep, you lose 1 life");
    for human in [false, true] {
        let win = |blossom: bool| {
            won_in_upkeep(human, |g| {
                perm(g, P, "Test of Endurance");
                if blossom {
                    perm(g, P, "Bitterblossom");
                }
                g.player_mut(P).life = 50;
            })
        };
        assert!(win(false), "control: it wins at 50 life");
        assert!(win(true), "person {human}: its controller orders the two triggers, and it resolves first at 50 life");
    }
}

/// whether Hellkite Tyrant or Revel in Riches wins when the twentieth artifact, or the tenth Treasure, is Smaug's
fn smaug_wins_with(name: &str, have: usize) -> bool {
    won_in_upkeep(false, |g| {
        perm(g, P, "Smaug the Magnificent");
        perm(g, P, name);
        if name == "Hellkite Tyrant" {
            for _ in 0..have {
                perm(g, P, "Sol Ring");
            }
        } else {
            g.player_mut(P).treasures = have as u32;
        }
    })
}

/// whether Padeem draws when Reya Dawnbringer returns the biggest artifact during the upkeep
fn padeem_draws(reya: bool, bigger: bool) -> bool {
    let mut g = game();
    if reya {
        perm(&mut g, P, "Reya Dawnbringer");
    }
    perm(&mut g, P, "Padeem, Consul of Innovation");
    perm(&mut g, P, "Sol Ring");
    if bigger {
        perm(&mut g, Q, "The One Ring");
    }
    let c = card(&g, "Wurmcoil Engine");
    g.player_mut(P).gy.push(c);
    turn::upkeep(&mut g, P).unwrap();
    stack::settle_stack(&mut g).unwrap();
    !g.player(P).hand.is_empty()
}

/// whether Growing Rites transforms at P's end step with `elves` creatures, beside Sandwurm Convergence or not
fn rites_transform(elves: usize, sandwurm: bool) -> bool {
    let mut g = game();
    if sandwurm {
        perm(&mut g, P, "Sandwurm Convergence");
    }
    perm(&mut g, P, "Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun");
    for _ in 0..elves {
        perm(&mut g, P, "Llanowar Elves");
    }
    turn::end_step(&mut g, P).unwrap();
    stack::settle_stack(&mut g).unwrap();
    !g.player(P).lands.is_empty()
}

/// Knight of the Ebon Legion's counters after an end step, Q having lost `lost` life before it
fn knight_counters(lost: i32, daemogoth: bool) -> i32 {
    let mut g = game();
    if daemogoth {
        perm(&mut g, P, "Defiling Daemogoth");
        life::gain(&mut g, P, 2).unwrap();
    }
    let k = perm(&mut g, P, "Knight of the Ebon Legion");
    life::lose_life(&mut g, Q, lost, Some(P), "drain", None).unwrap();
    turn::end_step(&mut g, P).unwrap();
    stack::settle_stack(&mut g).unwrap();
    g.perm(k).plus
}

/// the cards P draws from Breena attacking Q (`q` life) with a third player at `r`, Firemane Avenger's 3 damage aimed at
/// the third player or not attacking at all
fn breena_draws(q: i32, r: i32, firemane: bool) -> usize {
    let mut g = table(&["arzakon", "kraum-tymna-blue-breach-midrange", "noctis"]);
    let third = PlayerId(2);
    for s in [P, Q, third] {
        let lib = card(&g, "Island");
        g.player_mut(s).library = vec![lib; 30];
        g.player_mut(s).hand.clear();
    }
    g.active = Some(P);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains("Noctis")).unwrap_or(0))
        }
    }));
    g.humans.add(P, h);
    perm(&mut g, P, "Breena, the Demagogue");
    let a = perm(&mut g, P, "Grave Titan");
    let b = perm(&mut g, P, "Llanowar Elves");
    let c = perm(&mut g, P, if firemane { "Firemane Avenger" } else { "Serra Angel" });
    g.player_mut(Q).life = q;
    g.player_mut(third).life = r;
    combat::attack_triggers(&mut g, P, &[a, b, c], Q).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!firemane || g.player(third).life == r - 3, "control: Firemane Avenger's damage hits the third player");
    g.player(P).hand.len()
}

#[test]
#[ignore = "advt: a compiled trigger of the same step resolves before an intervening if is asked, open"]
fn an_intervening_if_is_asked_as_the_ability_triggers() {
    says("Hellkite Tyrant", "if you control twenty or more artifacts, you win the game");
    says("Revel in Riches", "if you control ten or more Treasures, you win the game");
    says("Padeem, Consul of Innovation", "if you control the artifact with the greatest mana value");
    says("Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun", "if you control four or more creatures");
    says("Knight of the Ebon Legion", "if a player lost 4 or more life this turn");
    says("Breena, the Demagogue", "if that opponent has more life than another of your opponents");
    assert!(smaug_wins_with("Hellkite Tyrant", 20), "control: twenty artifacts win");
    assert!(smaug_wins_with("Revel in Riches", 10), "control: ten Treasures win");
    assert!(padeem_draws(false, false), "control: Padeem draws");
    assert!(rites_transform(4, false), "control: four creatures transform it");
    assert_eq!(knight_counters(4, false), 1, "control: four life lost gives a counter");
    assert_eq!(breena_draws(40, 38, false), 1, "control: Breena draws");
    assert_eq!(breena_draws(38, 40, false), 0, "control: no draw against the lower life total");
    let wrong: Vec<&str> = [
        ("Hellkite Tyrant", smaug_wins_with("Hellkite Tyrant", 19)),
        ("Revel in Riches", smaug_wins_with("Revel in Riches", 9)),
        ("Padeem, Consul of Innovation", padeem_draws(true, true)),
        ("Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun", rites_transform(3, true)),
        ("Knight of the Ebon Legion", knight_counters(3, true) > 0),
        ("Breena, the Demagogue", breena_draws(38, 40, true) > 0),
    ]
    .into_iter()
    .filter_map(|(name, happened)| happened.then_some(name))
    .collect();
    assert!(wrong.is_empty(), "false as it would have triggered, and it did: {wrong:?}");
}

// ================================================================== a permanent that lost its abilities still triggers
#[test]
#[ignore = "advt: Conclave Mentor: it still gains life on dying after it lost all abilities, open"]
fn conclave_mentor_without_abilities_gains_no_life() {
    says("Conclave Mentor", "When this creature dies, you gain life equal to its power.");
    let mut g = game();
    let m = perm(&mut g, P, "Conclave Mentor");
    let elf = perm(&mut g, P, "Llanowar Elves");
    transform_away(&mut g, m, "elk").unwrap();
    repl::put_plus(&mut g, elf, 2);
    assert_eq!(g.perm(elf).plus, 2, "control: the counters part is off");
    let life = g.player(P).life;
    zones::die(&mut g, m, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).life, life, "it has no abilities");
}

/// a board for `name`, having lost its abilities or not; `event` happens; what each seat then has
fn after_event(name: &str, elk: bool, other: &str, event: &str) -> String {
    let mut g = game();
    g.player_mut(P).turns = 6;
    let titan = card(&g, "Grave Titan");
    let island = card(&g, "Island");
    let angel = card(&g, "Serra Angel");
    for s in [P, Q] {
        let mut library = vec![titan; 20];
        library.extend(vec![island; 10]);
        g.player_mut(s).library = library;
        g.player_mut(s).gy = vec![angel, island];
    }
    lands(&mut g, P, "Command Tower", 10, false);
    lands(&mut g, Q, "Command Tower", 10, false);
    let o = perm(&mut g, P, other);
    let v = perm(&mut g, Q, "Serra Angel");
    perm(&mut g, Q, "Sol Ring");
    perm(&mut g, Q, "Amrou Seekers"); // something small for an exile on entering to take
    let x = perm(&mut g, P, name);
    stack::settle_stack(&mut g).unwrap();
    if elk {
        transform_away(&mut g, x, "elk").unwrap();
    }
    if name == "Bone Devourer" {
        g.perm_mut(x).plus = 2;
    }
    let count = |g: &Game, p: PlayerId| {
        let pl = g.player(p);
        [
            pl.life as i64,
            pl.hand.len() as i64,
            pl.library.len() as i64,
            pl.gy.len() as i64,
            pl.exile.len() as i64,
            pl.treasures as i64,
            pl.clues as i64,
            pl.lands.len() as i64,
            pl.perms.iter().filter(|&&m| g.perm(m).on_bf).count() as i64,
            pl.perms.iter().filter(|&&m| g.perm(m).on_bf).map(|&m| g.perm(m).plus as i64).sum(),
        ]
    };
    let before = [count(&g, P), count(&g, Q)];
    match event {
        "it dies" => zones::die(&mut g, x, "destroy").unwrap(),
        "it is sacrificed" => zones::die(&mut g, x, "sac").unwrap(),
        "another of yours dies" => zones::die(&mut g, o, "destroy").unwrap(),
        "an opponent's creature dies" => zones::die(&mut g, v, "destroy").unwrap(),
        "upkeep" => turn::upkeep(&mut g, P).unwrap(),
        "end step" => turn::end_step(&mut g, P).unwrap(),
        "land" => {
            let c = hand(&mut g, P, &["Forest"])[0];
            g.player_mut(P).hand.retain(|&y| y != c);
            turn::play_land_card(&mut g, P, c, "plays").unwrap();
        }
        "enters" => {
            zones::enter(&mut g, P, titan, zones::Enter::default()).unwrap();
        }
        "creature spell" | "instant" | "artifact spell" => {
            let n = match event {
                "creature spell" => "Elvish Mystic",
                "instant" => "Brainstorm",
                _ => "Sol Ring",
            };
            let c = hand(&mut g, P, &[n])[0];
            assert!(brain::do_cast(&mut g, P, c, None).unwrap(), "control: {n} is cast");
        }
        "draw" => zones::draw(&mut g, P, 2, false).unwrap(),
        "gain" => life::gain(&mut g, P, 3).unwrap(),
        _ => unreachable!("{event}"),
    }
    stack::settle_stack(&mut g).unwrap();
    // what comes back at the end of the turn counts too
    if event.starts_with("it ") {
        turn::end_step(&mut g, P).unwrap();
        stack::settle_stack(&mut g).unwrap();
    }
    life::check_state(&mut g).unwrap();
    let after = [count(&g, P), count(&g, Q)];
    let mut change = vec![];
    for (a, b) in after.iter().flatten().zip(before.iter().flatten()) {
        change.push(a - b);
    }
    format!("{change:?} stays {}", g.perm(x).on_bf)
}

/// the (card, another permanent of yours, event) cases where a card that lost its abilities does not behave like a
/// vanilla creature that lost them; each case first shows that the card with its abilities behaves differently
fn still_triggers(cases: &[(&'static str, &str, &str)]) -> Vec<String> {
    let mut wrong = vec![];
    for &(name, other, event) in cases {
        let vanilla = after_event("Amrou Seekers", true, other, event);
        assert_ne!(after_event(name, false, other, event), vanilla, "control: {name}, {event}");
        if after_event(name, true, other, event) != vanilla {
            wrong.push(format!("{name}: {event}"));
        }
    }
    wrong
}

#[test]
#[ignore = "advt: a permanent that lost its abilities still has its dies, leaves and return abilities, open"]
fn a_permanent_without_abilities_has_no_dies_or_leaves_trigger() {
    let elf = "Llanowar Elves";
    let mut cases: Vec<(&str, &str, &str)> = [
        "Angel of Serenity",
        "Atsushi, the Blazing Sky",
        "Avacyn, Angel of Horror",
        "Bone Devourer",
        "Butcher Ghoul",
        "Butcher of Malakir",
        "Conclave Mentor",
        "Cryogen Relic",
        "Doomed Traveler",
        "Edgar, Charmed Groom // Edgar Markov's Coffin",
        "Elenda, the Dusk Rose",
        "Enduring Tenacity",
        "Enduring Vitality",
        "Falkenrath Noble",
        "Fiend Hunter",
        "Geralf's Messenger",
        "Hallowed Spiritkeeper",
        "Hancock, Ghoulish Mayor",
        "Haywire Mite",
        "Hunted Witness",
        "Impulsive Pilferer",
        "Indebted Spirit",
        "Infestation Sage",
        "Kura, the Boundless Sky",
        "Merchant of Truth",
        "Miara, Thorn of the Glade",
        "Ministrant of Obligation",
        "Orzhov Enforcer",
        "Pawn of Ulamog",
        "Putrid Goblin",
        "Rundvelt Hordemaster",
        "Skithiryx, the Blight Dragon",
        "Skyclave Apparition",
        "Solemn Simulacrum",
        "Stitcher's Supplier",
        "The Mind Stone",
        "The Soul Stone",
        "Tithe Taker",
        "Vengeful Bloodwitch",
        "World Shaper",
        "Wurmcoil Engine",
    ]
    .into_iter()
    .map(|n| (n, elf, "it dies"))
    .collect();
    cases.push(("Chromatic Star", elf, "it is sacrificed"));
    for n in [
        "Butcher of Malakir",
        "Cauldron of Essence",
        "Deathgreeter",
        "Elas il-Kor, Sadistic Pilgrim",
        "Elenda, the Dusk Rose",
        "Falkenrath Noble",
        "Pitiless Plunderer",
        "Poison-Tip Archer",
        "Vengeful Bloodwitch",
    ] {
        cases.push((n, elf, "another of yours dies"));
    }
    cases.push(("Plague Belcher", "Gravecrawler", "another of yours dies"));
    cases.push(("Rundvelt Hordemaster", "Goblin Matron", "another of yours dies"));
    for n in ["Cordial Vampire", "Sangromancer", "Yahenni, Undying Partisan"] {
        cases.push((n, elf, "an opponent's creature dies"));
    }
    let wrong = still_triggers(&cases);
    assert!(wrong.is_empty(), "these lost all abilities and still have this one: {wrong:?}");
}

#[test]
#[ignore = "advt: a permanent that lost its abilities still has its other compiled triggers, open"]
fn a_permanent_without_abilities_has_no_compiled_trigger() {
    let cases: Vec<(&str, &str, &str)> = [
        ("Archangel of Thune", "gain"),
        ("Beast Whisperer", "creature spell"),
        ("Champions of the Perfect", "creature spell"),
        ("Dazzling Angel", "enters"),
        ("Deadpool, Trading Card", "upkeep"),
        ("Dragon's Rage Channeler", "instant"),
        ("Emeria Angel", "land"),
        ("General Kreat, the Boltbringer", "enters"),
        ("Icetill Explorer", "land"),
        ("Koma, Cosmos Serpent", "upkeep"),
        ("Manaform Hellkite", "instant"),
        ("Mindwrack Harpy", "upkeep"),
        ("Niv-Mizzet, Parun", "draw"),
        ("Niv-Mizzet, Parun", "instant"),
        ("Nyx Weaver", "upkeep"),
        ("Ob Nixilis, the Fallen", "land"),
        ("Rampaging Baloths", "land"),
        ("Reya Dawnbringer", "upkeep"),
        ("Sheoldred, Whispering One", "upkeep"),
        ("Spawnbed Protector", "end step"),
        ("Sporemound", "land"),
        ("Tatyova, Benthic Druid", "land"),
        ("Tidespout Tyrant", "artifact spell"),
        ("Wolverine Riders", "upkeep"),
    ]
    .into_iter()
    .map(|(n, e)| (n, "Llanowar Elves", e))
    .collect();
    let wrong = still_triggers(&cases);
    assert!(wrong.is_empty(), "these lost all abilities and still trigger: {wrong:?}");
}

// ================================================================== Dark Ritual with nothing to spend it on
#[test]
#[ignore = "advt: Dark Ritual: the AI casts it with nothing to spend the mana on, open"]
fn the_ai_keeps_dark_ritual_with_nothing_to_spend_it_on() {
    says("Dark Ritual", "Add {B}{B}{B}.");
    let kept = |deck: &str, rest: &[&str]| {
        let mut g = game_of(deck, "kraum-tymna-blue-breach-midrange");
        lands(&mut g, P, "Swamp", 1, false);
        let c = hand(&mut g, P, &["Dark Ritual"])[0];
        hand(&mut g, P, rest);
        brain::main(&mut g, P, false).unwrap();
        stack::settle_stack(&mut g).unwrap();
        g.player(P).hand.contains(&c)
    };
    assert!(!kept("arzakon", &["Phyrexian Arena"]), "control: it is cast when the mana has a use");
    let mut wasted = vec![];
    for deck in ["arzakon", "mikaeus"] {
        for rest in [&[] as &[&str], &["Serra Angel"]] {
            if !kept(deck, rest) {
                wasted.push(format!("{deck} holding {rest:?}"));
            }
        }
    }
    assert!(wasted.is_empty(), "cast, and the mana lost: {wasted:?}");
}
