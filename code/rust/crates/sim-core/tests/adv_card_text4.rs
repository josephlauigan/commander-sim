//! Fourth adversarial review of the unread-text check, the engine side: the reasons and "read" marks of its fifth round,
//! against what the engine does. A test that fails for an open defect is ignored with its reason and states what should
//! happen; the others are attacks that held.
use sim_core::ai::brain;
use sim_core::cards::Colors;
use sim_core::control::Answer;
use sim_core::dsl;
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::{chars, combat, life, mana, repl, stack, turn, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{DataKey, Game, Val};
use sim_core::testkit::*;
use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game_of(seats: &[&str]) -> Game {
    let mut g = table(seats);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    for s in 0..seats.len() {
        let lib = card(&g, "Island");
        g.player_mut(PlayerId(s as u8)).library = vec![lib; 30];
        g.player_mut(PlayerId(s as u8)).hand.clear();
    }
    g.active = Some(P);
    g
}

fn game() -> Game {
    game_of(&["arzakon", "kraum-tymna-blue-breach-midrange"])
}

fn json(file: std::path::PathBuf) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

fn cache() -> &'static serde_json::Value {
    static C: OnceLock<serde_json::Value> = OnceLock::new();
    C.get_or_init(|| json(data_dir().join("scryfall_cache.json")))
}

fn reviews() -> &'static serde_json::Value {
    static B: OnceLock<serde_json::Value> = OnceLock::new();
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../cardgen/tests/fixtures/unread_known.json");
    &B.get_or_init(|| json(file.into()))["cards"]
}

fn reasons(name: &str) -> Vec<&'static str> {
    reviews()[name]["why"].as_array().map_or(vec![], |w| w.iter().map(|x| x.as_str().unwrap()).collect())
}

fn text(name: &str) -> &'static str {
    cache()[name.to_lowercase()]["oracle_text"].as_str().unwrap_or("")
}

fn says(name: &str, clause: &str) {
    assert!(text(name).contains(clause), "{name} prints {:?}, not {clause:?}", text(name));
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

fn offered(g: &mut Game, src: PermId, post: Option<bool>) -> Vec<String> {
    let cd = g.perm(src).cd.unwrap();
    let Some(f) = g.registry.get(cd).and_then(|i| i.options) else { return vec![] };
    f(g, src, P, post).unwrap().into_iter().map(|o| o.label).collect()
}

/// what the AI is offered with `name` on the battlefield wearing Swiftfoot Boots, summoning sick or not
fn uses(name: &str, sick: bool) -> Vec<String> {
    let mut g = game();
    let m = perm(&mut g, P, name);
    g.perm_mut(m).sick = sick;
    let b = perm(&mut g, P, "Swiftfoot Boots");
    g.perm_mut(b).attached = Some(m);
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
    let mut out = vec![];
    for post in [Some(false), Some(true), None] {
        out.extend(offered(&mut g, m, post).into_iter().map(|l| format!("{post:?} {l}")));
    }
    out.extend(dsl::ability_options(&mut g, P, true).unwrap().into_iter().map(|o| format!("dsl {}", o.label)));
    out.push(format!("mana {}", mana::total_mana(&g, P, false)));
    out
}

// ================================================================== reasons that are false or name the wrong seat
#[test]
#[ignore = "advt: Tireless Tracker's reason says the AI never cracks a Clue at the end of a turn, and it does, open"]
fn tireless_trackers_reason_is_true() {
    let mut g = game();
    g.active = Some(Q);
    g.player_mut(P).clues = 1;
    lands(&mut g, P, "Island", 4, false);
    brain::end_of_turn_window(&mut g, P).unwrap();
    assert_eq!((g.player(P).clues, g.player(P).hand.len()), (0, 1), "control: cracked at the end of Q's turn");
    let wrong: Vec<_> =
        reasons("Tireless Tracker").into_iter().filter(|w| w.contains("never at the end of a turn")).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "advt: Yawgmoth's Bargain is refused to a person at 6 life too, and its reason names the AI alone, open"]
fn yawgmoths_bargains_life_floor_is_recorded_for_a_person() {
    says("Yawgmoth's Bargain", "Pay 1 life: Draw a card.");
    let pays = |life: i32| {
        let mut g = game();
        person(&mut g, P);
        let b = perm(&mut g, P, "Yawgmoth's Bargain");
        g.player_mut(P).life = life;
        let i = dsl::human_abilities(&g, P, b).last().unwrap().1;
        dsl::activate(&mut g, P, b, i).unwrap()
    };
    assert_eq!([40, 7, 6].map(pays), [true, true, false], "control: a person is refused at 6 life");
    let named = reasons("Yawgmoth's Bargain").into_iter().any(|w| !w.contains(", ai:") && w.contains("6 life"));
    assert!(named, "no reason for the person: {:?}", reasons("Yawgmoth's Bargain"));
}

/// is the Kiki-Jiki line ready for P with this permanent, summoning sick and without any other haste
fn copies_while_sick(name: &str) -> bool {
    let mut g = game();
    let k = perm(&mut g, P, name);
    g.perm_mut(k).sick = true;
    g.player_mut(P).turns = 6;
    g.perm_mut(k).data.set(DataKey::Reflection, Val::Bool(true)); // Fable: on its back face since an earlier turn
    g.perm_mut(k).data.set(DataKey::Flipped, Val::Int(4));
    perm(&mut g, P, "Zealous Conscripts");
    combos::ready(&g, P, combos::combo_index("Kiki").unwrap())
}

#[test]
#[ignore = "advt: Kiki-Jiki, Kaza and Fable are never stopped by sickness, and their reasons say they are, open"]
fn a_card_that_sickness_never_stops_has_no_reason_that_says_so() {
    says("Kiki-Jiki, Mirror Breaker", "Haste");
    says("Kaza, Roil Chaser", "Flying, haste");
    let fable = "Fable of the Mirror-Breaker // Reflection of Kiki-Jiki"; // the line asks no sickness of it
    assert!(copies_while_sick("Kiki-Jiki, Mirror Breaker") && copies_while_sick(fable), "control: ready while sick");
    let mut g = game();
    let kaza = perm(&mut g, P, "Kaza, Roil Chaser");
    g.perm_mut(kaza).sick = true;
    assert!(dsl::has_kw(&g, kaza, "haste"), "control: its own haste is the keyword that is asked");
    let said = |n: &&str| reasons(n).iter().any(|w| w.contains("sickness is lifted only by a haste keyword"));
    let wrong: Vec<_> = ["Kiki-Jiki, Mirror Breaker", "Kaza, Roil Chaser", fable].into_iter().filter(said).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "advt: Scourge of Valkas's reason names Dragon Tempest, which clears the sickness, open"]
fn scourge_of_valkass_reason_names_a_card_that_shows_the_fault() {
    let mut g = game();
    perm(&mut g, P, "Dragon Tempest");
    lands(&mut g, P, "Mountain", 12, false);
    let c = hand(&mut g, P, &["Scourge of Valkas"])[0];
    assert!(brain::do_cast(&mut g, P, c, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    let m = *g.player(P).perms.iter().find(|&&m| g.perm(m).cd == Some(c)).unwrap();
    assert_eq!(offered(&mut g, m, Some(false)).len(), 1, "control: with Dragon Tempest the pump is offered");
    let wrong: Vec<_> = reasons("Scourge of Valkas").into_iter().filter(|w| w.contains("Dragon Tempest")).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// P's hand after its main phase, from `n` Swamps with these cards in hand (JD's `deck`)
fn after_main(deck: &str, n: usize, names: &[&str]) -> Vec<String> {
    let mut g = game_of(&[deck, "arzakon"]);
    lands(&mut g, P, "Swamp", n, false);
    hand(&mut g, P, names);
    brain::main(&mut g, P, false).unwrap();
    g.player(P).hand.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

#[test]
#[ignore = "advt: Dark Ritual's reason says a 5.0 floor holds it, but in JD's decks it is cast with nothing to spend it on, open"]
fn dark_rituals_reason_is_true() {
    let bargain = ["Yawgmoth's Bargain", "Dark Ritual"]; // the Bargain is rated 4.1 here
    assert!(!after_main("arzakon", 4, &bargain).contains(&bargain[0].to_string()), "control: cast through the ritual");
    for deck in ["arzakon", "mikaeus"] {
        assert!(after_main(deck, 1, &["Dark Ritual"]).is_empty(), "control: {deck} casts it alone, the mana is lost");
    }
    let wrong: Vec<_> = reasons("Dark Ritual").into_iter().filter(|w| w.contains("casts it only to enable")).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_bargain_held_with_cabal_ritual_is_recorded() {
    // five Swamps and the ritual pay for it, but it is rated 4.4, under the 5.0 floor (ai/brain.rs:515)
    let held = |n: usize| {
        let names = ["Yawgmoth's Bargain", "Cabal Ritual"];
        after_main("arzakon", n, &names).contains(&names[0].to_string())
    };
    assert!(!held(6), "control: cast from six Swamps");
    let recorded = reasons("Cabal Ritual").iter().any(|w| w.contains("casts it only to enable"));
    assert_eq!(held(5), recorded);
}

// ================================================================== cards the sweeps missed
/// does Stella Lee copy the third spell of the turn
fn stella_copies(sick: bool) -> bool {
    let mut g = game();
    let m = perm(&mut g, P, "Stella Lee, Wild Card");
    g.perm_mut(m).sick = sick;
    let b = perm(&mut g, P, "Swiftfoot Boots");
    g.perm_mut(b).attached = Some(m);
    lands(&mut g, P, "Island", 14, false);
    for _ in 0..3 {
        let c = hand(&mut g, P, &["Fact or Fiction"])[0];
        assert!(brain::do_cast(&mut g, P, c, None).unwrap());
        stack::settle_stack(&mut g).unwrap();
    }
    g.perm(m).tapped
}

#[test]
#[ignore = "advt: Eladamri, Ioreth and Stella Lee are refused with Swiftfoot Boots on and no reason says so, open"]
fn every_creature_refused_with_the_boots_on_is_recorded() {
    let recorded = |n: &str| reasons(n).iter().any(|w| w.contains("sick") || w.contains("haste"));
    let mut missed = vec![];
    let mut seen = 0;
    for name in reviews().as_object().unwrap().keys() {
        let c = &cache()[name.to_lowercase()];
        if !c["type_line"].as_str().unwrap_or("").contains("Creature") || !c.to_string().contains("{T}") {
            continue;
        }
        let refused = uses(name, false).into_iter().any(|o| !uses(name, true).contains(&o));
        seen += usize::from(refused);
        if refused && !recorded(name) {
            missed.push(name.clone());
        }
    }
    assert!(seen >= 10, "control: the board offers {seen} abilities");
    assert!(stella_copies(false), "control: Stella Lee copies the third spell");
    if !stella_copies(true) && !recorded("Stella Lee, Wild Card") {
        missed.push("Stella Lee, Wild Card".into());
    }
    assert!(missed.is_empty(), "{missed:?}");
}

/// Q's graveyard after Bojuka Bog arrives by `how`
fn bog(how: &str) -> usize {
    let mut g = game();
    let titan = card(&g, "Grave Titan");
    g.player_mut(Q).gy = vec![titan; 4];
    match how {
        "played" => {
            let c = hand(&mut g, P, &["Bojuka Bog"])[0];
            turn::play_land_card(&mut g, P, c, "hand").unwrap();
        }
        "Coiling Oracle" => {
            library(&mut g, P, &["Island", "Bojuka Bog"]);
            lands(&mut g, P, "Tropical Island", 2, false);
            let c = hand(&mut g, P, &[how])[0];
            assert!(brain::do_cast(&mut g, P, c, None).unwrap());
        }
        _ => {
            let w = perm(&mut g, P, how);
            g.perm_mut(w).loyalty = Some(5);
            let c = card(&g, "Bojuka Bog");
            g.player_mut(P).gy = vec![c];
            let f = g.registry.get(g.perm(w).cd.unwrap()).unwrap().options.unwrap();
            let o = f(&mut g, w, P, Some(false)).unwrap().into_iter().find(|o| o.label.ends_with("-3")).unwrap();
            sim_core::ai::act::perform(&mut g, P, &o.act.unwrap()).unwrap();
        }
    }
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P).lands.iter().any(|&l| g.perm(l).name == "Bojuka Bog"), "control: it arrived");
    g.player(Q).gy.len()
}

#[test]
#[ignore = "advt: Coiling Oracle and Lord Windgrace: the land's own enters trigger does not run and no reason says so, open"]
fn a_land_put_onto_the_battlefield_whose_own_trigger_is_lost_is_recorded() {
    says("Bojuka Bog", "When this land enters, exile target player's graveyard.");
    assert_eq!(bog("played"), 0, "control");
    let recorded = |n: &str| reasons(n).iter().any(|w| w.contains("trigger") || w.contains("enters effect"));
    let missed: Vec<_> =
        ["Coiling Oracle", "Lord Windgrace"].into_iter().filter(|n| bog(n) == 4 && !recorded(n)).collect();
    assert!(missed.is_empty(), "{missed:?}");
}

// ================================================================== cards marked "read" that are not right
#[test]
#[ignore = "advt: Near-Death Experience is marked read, but it wins from 2 life when a compiled upkeep trigger costs 1 first, open"]
fn near_death_experience_asks_the_life_total_as_the_upkeep_begins() {
    says("Near-Death Experience", "At the beginning of your upkeep, if you have exactly 1 life, you win the game.");
    says("Bitterblossom", "At the beginning of your upkeep, you lose 1 life");
    let mut wrong = vec![];
    for human in [false, true] {
        let mut g = game();
        if human {
            person(&mut g, P);
        }
        perm(&mut g, P, "Near-Death Experience");
        perm(&mut g, P, "Bitterblossom");
        g.player_mut(P).life = 2;
        turn::upkeep(&mut g, P).unwrap();
        assert_eq!(g.player(P).life, 1, "control: Bitterblossom's trigger resolved");
        if g.winner == Some(P) {
            wrong.push(if human { "person" } else { "AI" });
        }
    }
    assert!(wrong.is_empty(), "the life was 2 as the upkeep began, so it never triggers (CR 603.4): {wrong:?} won");
}

#[test]
#[ignore = "advt: Conclave Mentor is marked read, but it still gains life on dying after it lost all abilities, open"]
fn conclave_mentor_without_abilities_gains_no_life() {
    says("Conclave Mentor", "When this creature dies, you gain life equal to its power.");
    let mut g = game();
    let m = perm(&mut g, P, "Conclave Mentor");
    let elf = perm(&mut g, P, "Llanowar Elves");
    elk(&mut g, m);
    repl::put_plus(&mut g, elf, 2);
    assert_eq!(g.perm(elf).plus, 2, "control: the counters part is off");
    let life = g.player(P).life;
    zones::die(&mut g, m, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).life, life, "it has no abilities");
}

// ================================================================== sweeps that held
/// the creatures of P's whose keyword the lookups see and the flag does not
fn unflagged(g: &Game, out: &mut BTreeSet<&'static str>) {
    for &m in &g.player(P).perms {
        let x = g.perm(m);
        if !x.on_bf || !g.is_creature(m) {
            continue;
        }
        for (k, flag) in [("flying", x.fly), ("vigilance", x.vig), ("deathtouch", x.dt)] {
            if combat::kw(g, m, k) && !flag {
                out.insert(k);
            }
        }
    }
}

/// `name` entering, worn, used and through an upkeep, beside a green, a white and a black creature
fn grants(name: &str) -> BTreeSet<&'static str> {
    let mut g = game();
    let mut out = BTreeSet::new();
    let beside = ["Llanowar Elves", "Lyra Dawnbringer", "Grave Titan"].map(|n| perm(&mut g, P, n));
    lands(&mut g, P, "Command Tower", 20, false);
    let c = hand(&mut g, P, &[name])[0];
    let cast = brain::do_cast(&mut g, P, c, None).unwrap_or(false);
    stack::settle_stack(&mut g).unwrap();
    unflagged(&g, &mut out);
    if !g.db.get(c).perm {
        return out;
    }
    if !cast {
        perm(&mut g, P, name);
    }
    let Some(&me) = g.player(P).perms.iter().find(|&&m| g.perm(m).cd == Some(c)) else { return out };
    let ty = cache()[name.to_lowercase()]["type_line"].as_str().unwrap();
    if ty.contains("Equipment") || ty.contains("Aura") {
        g.perm_mut(me).attached = Some(beside[0]);
        unflagged(&g, &mut out);
    }
    if let Some(f) = g.registry.get(c).and_then(|i| i.options) {
        for o in f(&mut g, me, P, Some(false)).unwrap() {
            let mut h = g.clone();
            sim_core::ai::act::perform(&mut h, P, &o.act.unwrap()).unwrap();
            stack::settle_stack(&mut h).unwrap();
            unflagged(&h, &mut out);
        }
    }
    turn::upkeep(&mut g, P).unwrap();
    unflagged(&g, &mut out);
    out
}

#[test]
fn every_keyword_a_flag_misses_is_recorded() {
    // the readers of the flags alone: engine/combat.rs:150-156 (flying), :1084 (deathtouch), ai/brain.rs:2079 (vigilance)
    let (mut missed, mut found) = (vec![], 0);
    for name in reviews().as_object().unwrap().keys() {
        let c = &cache()[name.to_lowercase()];
        let ty = c["type_line"].as_str().unwrap_or("Land");
        let words = c.to_string().to_lowercase();
        if ty.contains("Land") || !["flying", "vigilance", "deathtouch"].iter().any(|k| words.contains(k)) {
            continue;
        }
        for k in grants(name) {
            found += 1;
            let site = match k {
                "flying" => "engine/combat.rs:15",
                "vigilance" => "ai/brain.rs:2079",
                _ => "deathtouch flag",
            };
            if !reasons(name).iter().any(|w| w.contains(site)) {
                missed.push(format!("{name}: {k}"));
            }
        }
    }
    assert!(found >= 20, "control: {found} grants found");
    assert!(missed.is_empty(), "{missed:?}");
}

// ================================================================== "read" cards: attacks that held
fn tapped_on_entry(g: &mut Game, name: &str, human: bool) -> bool {
    if human {
        person(g, P);
    }
    let c = hand(g, P, &[name])[0];
    turn::play_land_card(g, P, c, "hand").unwrap();
    stack::settle_stack(g).unwrap();
    let l = *g.player(P).lands.last().unwrap();
    assert_eq!(&*g.perm(l).name, name);
    g.perm(l).tapped
}

fn colours(g: &Game, l: PermId) -> String {
    let c = mana::land_colors_now(g, P, l);
    "WUBRG".chars().filter(|&x| c.intersects(Colors::from_letters(&x.to_string()))).collect()
}

const DUALS: [(&str, &str); 10] = [
    ("Badlands", "BR"),
    ("Bayou", "BG"),
    ("Plateau", "WR"),
    ("Savannah", "WG"),
    ("Scrubland", "WB"),
    ("Taiga", "RG"),
    ("Tropical Island", "UG"),
    ("Tundra", "WU"),
    ("Underground Sea", "UB"),
    ("Volcanic Island", "UR"),
];
const CHECKS: [(&str, &str); 5] = [
    ("Clifftop Retreat", "WR"),
    ("Drowned Catacomb", "UB"),
    ("Glacial Fortress", "WU"),
    ("Isolated Chapel", "WB"),
    ("Sunpetal Grove", "WG"),
];
const FASTS: [(&str, &str); 5] = [
    ("Botanical Sanctum", "UG"),
    ("Concealed Courtyard", "WB"),
    ("Darkslick Shores", "UB"),
    ("Inspiring Vantage", "WR"),
    ("Seachrome Coast", "WU"),
];
const BONDS: [(&str, &str); 3] = [("Morphic Pool", "UB"), ("Rejuvenating Springs", "UG"), ("Sea of Clouds", "WU")];
const BASIC: [(char, &str); 5] = [('W', "Plains"), ('U', "Island"), ('B', "Swamp"), ('R', "Mountain"), ('G', "Forest")];

#[test]
fn duals_have_both_types_and_colours_and_enter_untapped() {
    for human in [false, true] {
        for (n, cs) in DUALS {
            let mut g = game();
            assert!(!tapped_on_entry(&mut g, n, human), "{n}");
            let l = *g.player(P).lands.last().unwrap();
            assert_eq!(colours(&g, l), cs, "{n}");
            assert_eq!(chars::land_types(&g, l), Colors::from_letters(cs), "{n}: its land types");
            let u = mana::human_sources(&g, P);
            assert!(u.len() == 1 && u[0].amt == 1, "{n}: one mana");
        }
    }
}

#[test]
fn check_lands_look_for_the_land_type() {
    for human in [false, true] {
        for (n, cs) in CHECKS {
            for (c, basic) in BASIC {
                let mut g = game();
                lands(&mut g, P, basic, 1, false);
                lands(&mut g, Q, basic, 1, false);
                assert_eq!(tapped_on_entry(&mut g, n, human), !cs.contains(c), "{n} beside {basic}");
            }
            for (d, ds) in DUALS {
                let mut g = game();
                lands(&mut g, P, d, 1, true); // a tapped one counts
                assert_eq!(tapped_on_entry(&mut g, n, human), !ds.chars().any(|c| cs.contains(c)), "{n} beside {d}");
            }
            let mut g = game();
            lands(&mut g, P, "Command Tower", 3, false);
            lands(&mut g, Q, "Tundra", 2, false);
            lands(&mut g, Q, "Savannah", 2, false);
            assert!(tapped_on_entry(&mut g, n, human), "{n}: only an opponent has the type");
            let l = *g.player(P).lands.last().unwrap();
            assert_eq!(colours(&g, l), cs, "{n}");
        }
    }
}

#[test]
fn fast_lands_count_the_other_lands() {
    for human in [false, true] {
        for (n, cs) in FASTS {
            for k in 0..5 {
                let mut g = game();
                lands(&mut g, P, "Island", k, false);
                lands(&mut g, Q, "Island", 4, false);
                assert_eq!(tapped_on_entry(&mut g, n, human), k > 2, "{n} as land number {}", k + 1);
                let l = *g.player(P).lands.last().unwrap();
                assert_eq!(colours(&g, l), cs, "{n}");
            }
        }
    }
}

#[test]
fn bond_lands_count_the_opponents_still_in_the_game() {
    let three = ["arzakon", "kraum-tymna-blue-breach-midrange", "kinnan-bonder-mana-combo"];
    for human in [false, true] {
        for (n, cs) in BONDS {
            assert!(tapped_on_entry(&mut game(), n, human), "{n}: one opponent");
            assert!(!tapped_on_entry(&mut game_of(&three), n, human), "{n}: two opponents");
            let mut g = game_of(&three);
            life::eliminate(&mut g, PlayerId(2));
            assert!(tapped_on_entry(&mut g, n, human), "{n}: one of the two has lost");
            let l = *g.player(P).lands.last().unwrap();
            assert_eq!(colours(&g, l), cs, "{n}");
        }
    }
}

#[test]
fn treno_and_arcane_sanctum_enter_tapped() {
    for human in [false, true] {
        for (n, cs) in [("Treno, Dark City", "UB"), ("Arcane Sanctum", "WUB")] {
            let mut g = game();
            assert!(tapped_on_entry(&mut g, n, human), "{n}");
            assert_eq!(colours(&g, *g.player(P).lands.last().unwrap()), cs, "{n}");
        }
    }
}

#[test]
fn command_tower_makes_the_commanders_colours_only() {
    says("Command Tower", "any color in your commander's color identity");
    for (deck, cs) in [("arzakon", "WUBRG"), ("kraum-tymna-blue-breach-midrange", "WUBR"), ("mikaeus", "B")] {
        for human in [false, true] {
            let mut g = game_of(&[deck, "arzakon"]);
            if human {
                person(&mut g, P);
            }
            let l = lands(&mut g, P, "Command Tower", 1, false)[0];
            assert_eq!(colours(&g, l), cs, "{deck}");
        }
    }
}

#[test]
fn wastes_is_a_basic_land_card_to_a_search_and_makes_no_colour() {
    let mut g = game();
    library(&mut g, P, &["Sol Ring", "Wastes", "Tundra"]);
    let c = hand(&mut g, P, &["Prismatic Vista"])[0];
    turn::play_land_card(&mut g, P, c, "hand").unwrap();
    stack::settle_stack(&mut g).unwrap();
    let names: Vec<_> = g.player(P).lands.iter().map(|&l| g.perm(l).name.to_string()).collect();
    assert_eq!(names, ["Wastes"], "the AI's Prismatic Vista");
    assert_eq!(colours(&g, g.player(P).lands[0]), "");
}

#[test]
fn kraum_counts_every_spell_of_the_turn_and_only_opponents() {
    says("Kraum, Ludevic's Opus", "Whenever an opponent casts their second spell each turn, draw a card.");
    let cast = |g: &mut Game, p: PlayerId| {
        lands(g, p, "Wastes", 1, false);
        let c = hand(g, p, &["Sol Ring"])[0];
        assert!(brain::do_cast(g, p, c, None).unwrap());
        stack::settle_stack(g).unwrap();
    };
    for before in [0, 1, 2] {
        let mut g = game();
        g.active = Some(Q);
        for _ in 0..before {
            cast(&mut g, Q);
        }
        perm(&mut g, P, "Kraum, Ludevic's Opus");
        for _ in 0..4 - before {
            cast(&mut g, Q);
        }
        assert_eq!(g.player(P).hand.len(), usize::from(before < 2), "{before} spells before Kraum");
        assert_eq!(g.player(Q).hand.len(), 0);
    }
    let mut g = game();
    perm(&mut g, P, "Kraum, Ludevic's Opus");
    for _ in 0..3 {
        cast(&mut g, P);
    }
    assert_eq!(g.player(P).hand.len(), 0, "your own spells");
    let mut g = game();
    let k = perm(&mut g, P, "Kraum, Ludevic's Opus");
    elk(&mut g, k);
    for _ in 0..3 {
        cast(&mut g, Q);
    }
    assert_eq!(g.player(P).hand.len(), 0, "without abilities");
}

fn elk(g: &mut Game, m: PermId) {
    sim_core::impls::rules::transform_away(g, m, "elk").unwrap();
}

#[test]
fn near_death_experience_wins_at_exactly_one_life_on_your_upkeep() {
    says("Near-Death Experience", "if you have exactly 1 life, you win the game");
    for human in [false, true] {
        for (life, turn_of, wins) in [(1, P, true), (2, P, false), (40, P, false), (1, Q, false)] {
            let mut g = game();
            if human {
                person(&mut g, P);
            }
            perm(&mut g, P, "Near-Death Experience");
            g.player_mut(P).life = life;
            g.active = Some(turn_of);
            turn::upkeep(&mut g, turn_of).unwrap();
            assert_eq!(g.winner == Some(P), wins, "at {life} life on {turn_of:?}'s upkeep, person {human}");
        }
    }
}

#[test]
fn all_is_dust_takes_every_coloured_permanent_and_no_other() {
    says("All Is Dust", "sacrifices all permanents they control that are one or more colors");
    for human in [false, true] {
        let mut g = game();
        if human {
            person(&mut g, P);
        }
        let stay = ["Sol Ring", "Ulamog, the Infinite Gyre", "Sowing Mycospawn", "Solemn Simulacrum"];
        let go = [
            "Baleful Strix",
            "Rhystic Study",
            "Elspeth, Sun's Champion",
            "Avacyn, Angel of Hope",
            "Privileged Position",
            "Heliod, God of the Sun",
        ];
        let mut ids = vec![];
        for s in [P, Q] {
            for n in stay {
                let m = perm(&mut g, s, n);
                g.perm_mut(m).plus = 2;
                ids.push((m, true));
            }
            for n in go {
                ids.push((perm(&mut g, s, n), false));
            }
        }
        let t = zones::Tokens { color: Some(Colors::from_letters("G")), ..zones::Tokens::new(1, 3) };
        for m in zones::make_tokens(&mut g, Q, t).unwrap() {
            ids.push((m, false));
        }
        for m in zones::make_tokens(&mut g, Q, zones::Tokens::new(1, 3)).unwrap() {
            ids.push((m, true));
        }
        let ph = perm(&mut g, Q, "Serra Angel");
        g.perm_mut(ph).phased = true;
        let land = lands(&mut g, P, "Tundra", 1, false)[0];
        let c = hand(&mut g, P, &["All Is Dust"])[0];
        if human {
            g.player_mut(P).pool.add('C', 7);
            assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
        } else {
            lands(&mut g, P, "Wastes", 7, false);
            assert!(brain::do_cast(&mut g, P, c, None).unwrap());
        }
        stack::settle_stack(&mut g).unwrap();
        for (m, stays) in ids {
            assert_eq!(g.perm(m).on_bf, stays, "{} of {:?}", g.perm(m).name, g.perm(m).owner);
        }
        assert!(g.perm(ph).on_bf && g.perm(land).on_bf, "a phased-out creature and a land");
    }
}

#[test]
fn court_of_grace_asks_who_is_the_monarch() {
    says("Court of Grace", "If you're the monarch, create a 4/4 white Angel creature token with flying instead.");
    let tokens = |g: &Game| -> Vec<(i32, i32, bool)> {
        let t = g.player(P).perms.iter().filter(|&&m| g.perm(m).token);
        t.map(|&m| (epow(g, m), etgh(g, m), g.perm(m).fly)).collect()
    };
    let mut g = game();
    lands(&mut g, P, "Plains", 4, false);
    let c = hand(&mut g, P, &["Court of Grace"])[0];
    assert!(brain::do_cast(&mut g, P, c, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.monarch, Some(P));
    turn::upkeep(&mut g, Q).unwrap();
    assert_eq!(tokens(&g), [], "an opponent's upkeep");
    turn::upkeep(&mut g, P).unwrap();
    assert_eq!(tokens(&g), [(4, 4, true)]);
    g.monarch = Some(Q);
    turn::upkeep(&mut g, P).unwrap();
    assert_eq!(tokens(&g), [(4, 4, true), (1, 1, true)]);
}

#[test]
fn conclave_mentor_adds_one_and_pays_its_last_power() {
    says("Conclave Mentor", "that many plus one +1/+1 counters are put on that creature instead");
    let mut g = game();
    let m = perm(&mut g, P, "Conclave Mentor");
    let (elf, theirs) = (perm(&mut g, P, "Llanowar Elves"), perm(&mut g, Q, "Llanowar Elves"));
    for x in [m, elf, theirs] {
        repl::put_plus(&mut g, x, 2);
    }
    assert_eq!([m, elf, theirs].map(|x| g.perm(x).plus), [3, 3, 2]);
    let life = g.player(P).life;
    zones::die(&mut g, m, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).life, life + 5, "2 power and three counters");
}

#[test]
fn lyra_helps_other_angels_only_while_she_has_abilities() {
    let mut g = game();
    let (l, a, e) =
        (perm(&mut g, P, "Lyra Dawnbringer"), perm(&mut g, P, "Serra Angel"), perm(&mut g, P, "Llanowar Elves"));
    let q = perm(&mut g, Q, "Serra Angel");
    let pw = |g: &Game| [l, a, e, q].map(|m| epow(g, m));
    assert_eq!(pw(&g), [5, 5, 1, 4]);
    assert!(combat::kw(&g, a, "lifelink") && !combat::kw(&g, q, "lifelink"));
    elk(&mut g, l);
    assert_eq!(pw(&g), [3, 4, 1, 4]);
    assert!(!combat::kw(&g, a, "lifelink"));
}
