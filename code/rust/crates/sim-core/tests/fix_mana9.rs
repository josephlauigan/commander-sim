//! The eighth mana repair (fix-mana-sources-2026-12-22): the brief's items 1 to 13. The first section is the mana half
//! of the card-text review (card_text_challenge.rs: F5 mana, F6, F7, F8), carried over with its assertions unchanged.

use sim_core::control::Answer;
use sim_core::engine::pool::Kind;
use sim_core::engine::zones::{self, Tokens};
use sim_core::engine::{mana, turn};
use sim_core::human::mana as human_mana;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::{Arc, OnceLock};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

// ================================================================== carried over from card_text_challenge.rs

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

/// P is five colours (the retired Arzakon list: the live `arzakon` key is gone), Q is Kraum and Tymna
fn game() -> Game {
    game_of("arzakon_retired", "kraum-tymna-blue-breach-midrange")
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

fn elk(g: &mut Game, m: PermId) {
    sim_core::impls::rules::transform_away(g, m, "elk").unwrap();
}

/// the mana permanents among the 177 that an Oko or a Kenrith's Transformation can turn into an Elk
const MANA: [&str; 33] = [
    "Arcane Signet",
    "Birds of Paradise",
    "Elvish Archdruid",
    "Elvish Mystic",
    "Faeburrow Elder",
    "Fyndhorn Elves",
    "Hedron Archive",
    "Ignoble Hierarch",
    "Llanowar Elves",
    "Mana Crypt",
    "Metalworker",
    "Mind Stone",
    "Mox Diamond",
    "Mox Opal",
    "Noble Hierarch",
    "Paradise Druid",
    "Priest of Titania",
    "Relic of Sauron",
    "Sol Ring",
    "Talisman of Conviction",
    "Talisman of Curiosity",
    "Talisman of Dominance",
    "Talisman of Hierarchy",
    "Talisman of Progress",
    "Talisman of Unity",
    "The Mightstone and Weakstone",
    "Thought Vessel",
    "Thran Dynamo",
    "Ur-Golem's Eye",
    "Worn Powerstone",
    "Solemn Simulacrum",
    "Wurmcoil Engine",
    "Steel Hellkite",
];

fn elk_mana(human: bool) -> Vec<&'static str> {
    MANA.into_iter()
        .filter(|name| {
            let mut g = game();
            if human {
                person(&mut g, P, "");
            }
            hand(&mut g, P, &["Sol Ring", "Sol Ring", "Badlands"]);
            let m = perm(&mut g, P, name);
            g.perm_mut(m).tapped = false;
            elk(&mut g, m);
            if human { !human_mana::sources(&g, P).is_empty() } else { mana::total_mana(&g, P, false) > 0 }
        })
        .collect()
}

#[test]
fn elk_makes_no_mana_ai() {
    assert_eq!(elk_mana(false), Vec::<&str>::new(), "these lost all abilities and still make mana for the AI");
}

#[test]
fn elk_makes_no_mana_person() {
    assert_eq!(elk_mana(true), Vec::<&str>::new(), "these lost all abilities and still make mana for a person");
}

/// {T}: Add {C} is a separate ability of the painland and of every Talisman: it pays a {C} cost
#[test]
fn colourless_pip_from_a_painland_or_talisman_ai() {
    let mut bad = vec![];
    for name in [
        "Underground River",
        "Talisman of Conviction",
        "Talisman of Curiosity",
        "Talisman of Dominance",
        "Talisman of Hierarchy",
        "Talisman of Progress",
        "Talisman of Unity",
    ] {
        says(name, "{T}: Add {C}.");
        let mut g = game();
        if name == "Underground River" {
            lands(&mut g, P, name, 1, false);
        } else {
            perm(&mut g, P, name);
        }
        if !mana::can_pay(&g, P, 0, "C", false) {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<&str>::new(), "these add {{C}} by their own ability and can't pay a {{C}} pip for the AI");
}

const ANY: [&str; 6] = [
    "Birds of Paradise",
    "Mox Diamond",
    "Mox Opal",
    "Paradise Druid",
    "Vivid Meadow",
    "Treasure (Dockside Extortionist)",
];

/// "one mana of any color" is not limited to the commander's colours
fn any_colour(human: bool) -> Vec<&'static str> {
    ANY.into_iter()
        .filter(|name| {
            let mut g = game_of("krenko-mono-red-goblins", "kraum-tymna-blue-breach-midrange");
            if human {
                person(&mut g, P, "");
            }
            hand(&mut g, P, &["Mountain"]);
            match *name {
                "Vivid Meadow" => {
                    lands(&mut g, P, name, 1, false);
                }
                "Mox Opal" => {
                    perm(&mut g, P, name);
                    for _ in 0..2 {
                        let m = perm(&mut g, P, "Endless Atlas");
                        g.perm_mut(m).tapped = true;
                    }
                }
                n if n.starts_with("Treasure") => zones::add_treasure(&mut g, P, 1).unwrap(),
                n => {
                    perm(&mut g, P, n);
                }
            }
            if human {
                !human_mana::sources(&g, P).iter().any(|s| s.colours.contains('U'))
            } else {
                !mana::can_pay(&g, P, 0, "U", false)
            }
        })
        .collect()
}

#[test]
fn any_colour_outside_the_identity_ai() {
    assert_eq!(any_colour(false), Vec::<&str>::new(), "these add one mana of ANY color (a stolen blue spell)");
}

#[test]
fn any_colour_outside_the_identity_person() {
    assert_eq!(any_colour(true), Vec::<&str>::new(), "these add one mana of ANY color (a stolen blue spell)");
}

#[test]
fn relic_of_sauron_makes_any_combination() {
    for (pips, ok) in [("UU", true), ("UB", true), ("RB", true), ("RR", true), ("UW", false), ("UBR", false)] {
        let mut g = game();
        perm(&mut g, P, "Relic of Sauron");
        assert_eq!(mana::can_pay(&g, P, 0, pips, false), ok, "{pips}");
    }
}

#[test]
fn faeburrow_elder_makes_one_of_each_colour() {
    let mut g = game();
    let m = perm(&mut g, P, "Faeburrow Elder");
    assert_eq!(sim_core::engine::values::epow(&g, m), 2);
    perm(&mut g, P, "Baleful Strix");
    assert_eq!(sim_core::engine::values::epow(&g, m), 4);
    assert!(mana::can_pay(&g, P, 0, "WUBG", false));
    assert!(!mana::can_pay(&g, P, 0, "WW", false) && !mana::can_pay(&g, P, 0, "R", false));
}

#[test]
fn priest_and_archdruid_count_tokens_and_opponents() {
    let mut g = game();
    perm(&mut g, P, "Priest of Titania");
    perm(&mut g, Q, "Llanowar Elves");
    zones::make_tokens(&mut g, P, Tokens { types: vec!["elf"], ..Tokens::new(2, 1) }).unwrap();
    assert_eq!(mana::total_mana(&g, P, false), 4);
    let mut g = game();
    let a = perm(&mut g, P, "Elvish Archdruid");
    perm(&mut g, Q, "Llanowar Elves");
    let t = zones::make_tokens(&mut g, P, Tokens { types: vec!["elf"], ..Tokens::new(2, 1) }).unwrap();
    assert_eq!(mana::total_mana(&g, P, false), 3);
    assert_eq!((sim_core::engine::values::epow(&g, a), sim_core::engine::values::epow(&g, t[0])), (2, 2));
}

#[test]
fn mightstone_mana_casts_no_nonartifact_spell_for_a_person() {
    says("The Mightstone and Weakstone", "This mana can't be spent to cast nonartifact spells");
    let mut g = game();
    let m = perm(&mut g, P, "The Mightstone and Weakstone");
    person(&mut g, P, "");
    let i = human_mana::sources(&g, P).iter().find(|s| s.name.contains("Mightstone")).expect("a mana source").id as i64;
    assert_eq!(human_mana::tap(&mut g, P, i, None).unwrap(), None);
    assert!(g.perm(m).tapped);
    let pool = &g.player(P).pool;
    assert_eq!((pool.art, pool.m[5]), (2, 0), "{{C}}{{C}} kept apart from mana that casts anything");
}

#[test]
fn vivid_meadow_makes_other_colours_twice() {
    let mut g = game();
    let c = hand(&mut g, P, &["Vivid Meadow"])[0];
    turn::play_land_card(&mut g, P, c, "hand").unwrap();
    let l = *g.player(P).lands.last().unwrap();
    assert!(g.perm(l).tapped);
    for want in [true, true, false] {
        g.perm_mut(l).tapped = false;
        assert_eq!(mana::can_pay(&g, P, 0, "R", false), want, "a charge counter for each red mana");
        if want {
            assert!(mana::pay(&mut g, P, 0, "R", false).unwrap().ok());
        }
    }
    assert!(mana::can_pay(&g, P, 0, "W", false), "white needs no counter");
}

// ================================================================== item 6: "may pay" is offered to a person

/// hooks the dispatchers run for the AI's seats only (`cardcode::defend_hooks` and `hand_attack`, `engine::cast`)
const AI_DISPATCHED: [&str; 5] = ["hand_blocks", "hand_defend", "hand_attack", "hand_cast", "hand_opp_cast"];

/// hook functions that may ask the pool without looking at who the player is, and why
const ALLOWED: [(&str, &str); 5] = [
    ("gy_hate", "the cost is nothing"),
    ("transmute", "the AI's pick of a card; the difference is asked with may_pay"),
    ("winds", "the AI's: a person's Winds of Abandon resolves in human::cloud"),
    ("ai_score", "Snapcaster Mage's AI target; a person is asked by target_window"),
    ("rebuy_value", "Cloudstone Curio's valuing of what to return"),
];

/// does `code` call `name(g, ...)`?
fn calls(code: &str, name: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(name).any(|(i, _)| {
        let rest = &code[i + name.len()..];
        !code[..i].ends_with(word)
            && rest.strip_prefix('(').is_some_and(|r| {
                let r = r.trim_start().trim_start_matches("&mut ").trim_start_matches('&');
                r.starts_with("g,")
            })
    })
}

/// the top-level functions of a source file, comments taken out: (name, body)
fn functions(src: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let mut open: Option<(String, String)> = None;
    for line in src.lines() {
        let line = line.split("//").next().unwrap_or("");
        let head = ["fn ", "pub fn ", "pub(crate) fn ", "pub(super) fn "].iter().find_map(|h| line.strip_prefix(h));
        if let Some(head) = head {
            let name = head.split(['(', '<']).next().unwrap().to_string();
            open = Some((name, String::new()));
        }
        if let Some((_, body)) = &mut open {
            body.push_str(line);
            body.push('\n');
            if (line == "}" || head.is_some() && line.trim_end().ends_with('}'))
                && let Some((n, b)) = open.take()
            {
                out.insert(n, b);
            }
        }
    }
    out
}

/// The functions of a rule hook that ask the pool, or pay from it, without looking at who the player is: a person with
/// untapped lands and an empty pool would never be offered what they do
fn gates_on_the_pool(rule_slots: &[String], files: &[String]) -> Vec<String> {
    const PAY: [&str; 8] = [
        "can_pay",
        "pay",
        "can_pay_spell",
        "pay_spell",
        "can_pay_without",
        "pay_without",
        "can_pay_phyrexian",
        "pay_phyrexian",
    ];
    let guarded = |code: &str| ["is_human", "human_of", ".humans"].iter().any(|w| code.contains(w));
    let mut found = std::collections::BTreeSet::new();
    for src in files {
        let fns = functions(src);
        let mut todo: Vec<String> = vec![];
        for line in src.lines() {
            let Some((at, value)) = line.split_once(" = Some(") else { continue };
            let slot = at.rsplit('.').next().unwrap_or("").to_string();
            if rule_slots.contains(&slot) && !AI_DISPATCHED.contains(&slot.as_str()) {
                let name = value.split(')').next().unwrap_or("");
                todo.push(name.rsplit("::").next().unwrap().to_string());
            }
        }
        let mut seen = std::collections::HashSet::new();
        while let Some(f) = todo.pop() {
            let Some(body) = fns.get(&f) else { continue };
            if !seen.insert(f.clone()) || guarded(body) {
                continue;
            }
            if PAY.iter().any(|p| calls(body, p)) {
                found.insert(f.clone());
            }
            todo.extend(fns.keys().filter(|n| **n != f && calls(body, n)).cloned());
        }
    }
    found.into_iter().collect()
}

fn rule_slots() -> Vec<String> {
    include_str!("../src/hooks.rs")
        .split("(\"")
        .skip(1)
        .filter_map(|x| x.split_once("\", SlotClass::Rule)").map(|y| y.0.to_string()))
        .filter(|n| n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
        .collect()
}

#[test]
fn no_rule_hook_gates_a_person_on_the_pool() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/impls");
    let files: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()).collect();
    let slots = rule_slots();
    assert!(slots.len() > 20 && slots.iter().any(|s| s == "etb"), "{slots:?}");
    let found = gates_on_the_pool(&slots, &files);
    let new: Vec<&String> = found.iter().filter(|f| !ALLOWED.iter().any(|a| a.0 == *f)).collect();
    assert!(new.is_empty(), "these hooks gate a person on their pool (use human::mana::may_pay): {new:?}");
}

#[test]
fn the_scan_sees_a_new_hook_that_gates_a_person_on_the_pool() {
    let src = "fn helper(g: &mut Game, p: PlayerId) -> Res {\n    if can_pay(g, p, 1, \"\", false) {\n        \
               pay(g, p, 1, \"\", false)?;\n    }\n    Ok(())\n}\nfn bad(g: &mut Game, p: PlayerId) -> Res {\n    \
               helper(g, p)\n}\npub fn register(r: &mut Registry) {\n    c.etb = Some(bad);\n}\n";
    assert_eq!(gates_on_the_pool(&["etb".into()], &[src.into()]), vec!["helper".to_string()]);
}

// (a person's Kor Haven and Talon Gates are their own abilities at their own priority in the declare blockers step
// (`human::defense::kor_haven`, `t6_lands::gates_person`), not questions the attack asks: they tap for the price as they
// would at the table, then activate)

#[test]
fn a_person_uses_kor_haven_with_untapped_lands() {
    for yes in [true, false] {
        let mut g = game();
        g.active = Some(Q);
        let haven = lands(&mut g, P, "Kor Haven", 1, false)[0];
        let w = lands(&mut g, P, "Plains", 2, false);
        let big = perm(&mut g, Q, "Grave Titan");
        g.in_combat = vec![big];
        person(&mut g, P, if yes { "Grave Titan" } else { "cancel" });
        g.perm_mut(haven).tapped = true; // (it can't pay its own {1}{W})
        assert!(human_mana::tap_to_pay(&mut g, P, 1, "W").unwrap());
        g.perm_mut(haven).tapped = false;
        assert!(w.iter().all(|&l| g.perm(l).tapped));
        assert_eq!(sim_core::human::defense::kor_haven(&mut g, P, haven).unwrap(), None);
        assert_eq!(g.perm(haven).tapped, yes);
        assert_eq!(g.player(P).pool.total(), if yes { 0 } else { 2 });
        let prevented = g.perm(big).eot_kw.contains(&sim_core::engine::repl::NO_COMBAT_DAMAGE);
        assert_eq!(prevented, yes, "the attacker's damage is prevented");
    }
}

#[test]
fn a_person_puts_talon_gates_in_from_hand_and_their_other_cards_stay() {
    let mut g = game();
    g.active = Some(Q);
    let w = lands(&mut g, P, "Forest", 4, false);
    let held = hand(&mut g, P, &["Talon Gates of Madara", "Eiganjo, Seat of the Empire"]);
    let big = perm(&mut g, Q, "Grave Titan");
    person(&mut g, P, "Grave Titan");
    assert!(human_mana::tap_to_pay(&mut g, P, 4, "").unwrap());
    assert!(w.iter().all(|&l| g.perm(l).tapped));
    assert_eq!(sim_core::impls::t6_lands::gates_person(&mut g, P, held[0]).unwrap(), None);
    sim_core::engine::stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(big).phased);
    assert_eq!(g.player(P).hand, vec![held[1]], "Eiganjo is the person's to channel, not the AI's hook's");
}

#[test]
fn a_person_chooses_the_x_of_well_of_lost_dreams() {
    let mut g = game();
    perm(&mut g, P, "Well of Lost Dreams");
    let w = lands(&mut g, P, "Forest", 3, false);
    person(&mut g, P, "X = 2");
    sim_core::engine::life::gain(&mut g, P, 3).unwrap();
    assert_eq!(g.player(P).hand.len(), 2);
    assert_eq!(w.iter().filter(|&&l| g.perm(l).tapped).count(), 2);
}

// ================================================================== item 3: a refused activation changes nothing

/// every card of `engine::activation`'s table
fn activation_cards() -> Vec<String> {
    let src = include_str!("../src/engine/activation.rs");
    let mut names: Vec<String> = src
        .split(['\n'])
        .filter(|l| !l.trim_start().starts_with("//"))
        .filter_map(|l| {
            let at =
                ["spec(\"", "any(\"", "pair(\"", "either(\""].iter().find_map(|f| l.find(f).map(|i| i + f.len()))?;
            l[at..].split('"').next().map(str::to_string)
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

#[test]
fn a_refused_activation_changes_nothing() {
    // (the table also names cards the data does not have)
    let db = game().db.clone();
    let cards: Vec<String> = activation_cards().into_iter().filter(|n| db.id(n).is_some()).collect();
    let (mut refused, mut missing) = (0, vec![]);
    for name in &cards {
        // with nothing floating (the cost can't be paid), then with mana floating and every choice cancelled
        for floating in [false, true] {
            let mut g = game();
            let c = card(&g, name);
            let m = if g.db.get(c).types.has(sim_core::cards::Types::LAND) {
                lands(&mut g, P, name, 1, false)[0]
            } else {
                perm(&mut g, P, name)
            };
            // (something for an untapper to untap, a creature to sacrifice, a card to discard)
            perm(&mut g, P, "Llanowar Elves");
            perm(&mut g, P, "Sol Ring");
            hand(&mut g, P, &["Island"]);
            if floating {
                for (letter, kind) in [('B', 1), ('G', 1), ('R', 1), ('U', 1), ('C', 3)] {
                    g.player_mut(P).pool.add(letter, kind);
                }
            }
            let h = Arc::new(ScriptHuman::from_fn(|r| if r.choices.is_empty() { Answer::No } else { Answer::Decline }));
            g.humans.add(P, h);
            let ids: Vec<usize> =
                human_mana::sources(&g, P).iter().filter(|s| s.name.contains(name.as_str())).map(|s| s.id).collect();
            if ids.is_empty() && floating {
                missing.push(name.clone());
            }
            for id in ids {
                for colour in [None, Some('W'), Some('U'), Some('B'), Some('R'), Some('G'), Some('C')] {
                    let mut h = g.clone();
                    let before = format!("{h:?}");
                    if human_mana::tap(&mut h, P, id as i64, colour).unwrap().is_some() {
                        refused += 1;
                        let after = format!("{h:?}");
                        let at = before.bytes().zip(after.bytes()).position(|(a, b)| a != b).unwrap_or(0);
                        assert!(
                            before == after,
                            "{name} {colour:?} floating={floating}, permanent {m:?}:\n{}\n{}",
                            &before[at.saturating_sub(200)..(at + 100).min(before.len())],
                            &after[at.saturating_sub(200)..(at + 100).min(after.len())]
                        );
                    }
                }
            }
        }
    }
    eprintln!("activation refusals checked: {refused} over {} cards; no source listed: {missing:?}", cards.len());
    assert!(cards.len() >= 30 && refused > 100, "{} cards, {refused} refusals", cards.len());
}

// ================================================================== items 4 and 11: restricted mana

/// (source, the type it names, the colour asked, a spell it may pay, one it may not, a permanent whose ability it may
/// pay (None: no ability), a permanent whose ability it may not)
type Restricted =
    (&'static str, Option<&'static str>, &'static str, &'static str, &'static str, Option<&'static str>, &'static str);

#[test]
fn restricted_mana_pays_what_its_text_names_and_nothing_else() {
    const HERO: &str = "Captain America, Team Leader";
    const ELF: &str = "Llanowar Elves";
    let table: [Restricted; 17] = [
        ("Cavern of Souls", Some("elf"), "G", ELF, "Cultivate", None, ELF),
        ("Unclaimed Territory", Some("elf"), "G", ELF, "Cultivate", None, ELF),
        ("Secluded Courtyard", Some("elf"), "G", ELF, "Cultivate", Some(ELF), "Spectral Sailor"),
        ("Avengers Tower", None, "W", HERO, "Baneslayer Angel", Some(HERO), ELF),
        ("Plaza of Heroes", None, "G", "Kinnan, Bonder Prodigy", ELF, None, ELF),
        ("Haven of the Spirit Dragon", None, "R", "Utvara Hellkite", ELF, None, ELF),
        ("Voldaren Estate", None, "B", "Vampire Nighthawk", ELF, None, ELF),
        ("Delighted Halfling", None, "G", "Kinnan, Bonder Prodigy", ELF, None, ELF),
        ("Giada, Font of Hope", None, "W", "Baneslayer Angel", HERO, None, ELF),
        ("Hydro-Channeler", None, "U", "Counterspell", "Spectral Sailor", None, ELF),
        ("Rivaz of the Claw", None, "B", "Utvara Hellkite", "Vampire Nighthawk", None, ELF),
        ("Herd Heirloom", None, "G", ELF, "Cultivate", None, ELF),
        ("Shang-Chi, Master of Kung Fu", None, "G", "", ELF, Some(ELF), "Sol Ring"),
        ("Eldrazi Temple", None, "CC", "Thought-Knot Seer", "Sol Ring", Some("Eldrazi Displacer"), ELF),
        ("Mishra's Workshop", None, "CCC", "Thran Dynamo", "Thought-Knot Seer", None, "Sol Ring"),
        ("The Mightstone and Weakstone", None, "CC", "Sol Ring", "Thought-Knot Seer", Some(ELF), ""),
        ("Castle Garenbrig", None, "G", ELF, "", None, ""),
    ];
    let mut wrong = vec![];
    for (source, ctype, pips, yes, no, may, may_not) in table {
        // (Castle Garenbrig's plain {G} is unrestricted: its six are tested in adv_fix_mana6)
        if source == "Castle Garenbrig" {
            continue;
        }
        let board = || {
            let mut g = game();
            let c = card(&g, source);
            let m = if g.db.get(c).types.has(sim_core::cards::Types::LAND) {
                lands(&mut g, P, source, 1, false)[0]
            } else {
                perm(&mut g, P, source)
            };
            if let Some(t) = ctype {
                g.perm_mut(m).data.set(DataKey::Ctype, Val::Str(t));
            }
            g
        };
        for (spell, want) in [(yes, true), (no, false)] {
            if spell.is_empty() {
                continue;
            }
            let mut g = board();
            let c = hand(&mut g, P, &[spell])[0];
            let (generic, pips) = if pips.starts_with('C') { (pips.len() as u32, "") } else { (0, pips) };
            let ai = sim_core::testkit::parts::can_pay_spell(&g, P, c, generic, pips, false);
            person(&mut g, P, "");
            let by_hand = sim_core::testkit::parts::can_tap_to_pay_for(&g, P, c, generic, pips);
            if (ai, by_hand) != (want, want) {
                wrong.push(format!("{source} -> spell {spell}: AI {ai}, person {by_hand}, want {want}"));
            }
        }
        for (name, want) in [(may.unwrap_or(""), true), (may_not, false)] {
            if name.is_empty() {
                continue;
            }
            let mut g = board();
            let m = perm(&mut g, P, name);
            // (the permanent asked for makes no such mana itself)
            g.perm_mut(m).tapped = true;
            g.paying_ability = Some((P, m));
            let (generic, pips) = if pips.starts_with('C') { (pips.len() as u32, "") } else { (0, pips) };
            let got = mana::can_pay(&g, P, generic, pips, false);
            if got != want {
                wrong.push(format!("{source} -> ability of {name}: {got}, want {want}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// ================================================================== item 1: {C} counts where something asks for it

/// every card in the data whose activated ability has {C} in its cost is one the leftover measure knows
#[test]
fn the_cards_with_a_colourless_pip_in_a_cost_are_all_listed() {
    let cache: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    let g = game();
    let mut found: Vec<String> = vec![];
    for i in 0..g.db.len() {
        let name = g.db.get(sim_core::ids::CardId(i as u16)).name.to_string();
        let Some(text) = cache[name.to_lowercase()]["oracle_text"].as_str() else { continue };
        let asks = text.lines().any(|l| l.split_once(": ").is_some_and(|(cost, _)| cost.contains("{C}")));
        if asks {
            found.push(name);
        }
    }
    found.sort();
    found.dedup();
    let missing: Vec<&String> = found.iter().filter(|n| !mana::C_ABILITY_CARDS.contains(&n.as_str())).collect();
    assert!(missing.is_empty(), "add to C_ABILITY_CARDS: {missing:?} (found {found:?})");
}

/// only a card whose text limits its mana to the commander's colour identity is limited
#[test]
fn only_cards_that_name_the_colour_identity_are_limited_to_it() {
    let cache: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    let g = game();
    let (mut wrong, mut named) = (vec![], 0);
    for i in 0..g.db.len() {
        let d = g.db.get(sim_core::ids::CardId(i as u16));
        let Some(text) = cache[d.name.to_lowercase()]["oracle_text"].as_str() else { continue };
        let says = text.lines().any(|l| l.contains("Add ") && l.contains("commander's color identity"));
        let tagged = d.tags.str(sim_core::tag::Tag::C).is_some_and(|c| c.contains('I'))
            || d.tags.str(sim_core::tag::Tag::Rock).is_some_and(|c| c.contains('I'))
            || d.tags.str(sim_core::tag::Tag::Dork).is_some_and(|c| c.contains('I'));
        named += usize::from(says);
        if says != tagged {
            wrong.push(format!("{}: text {says}, tagged {tagged}", d.name));
        }
    }
    assert!(named >= 4 && wrong.is_empty(), "{named} cards: {wrong:#?}");
}

// ================================================================== item 1: what a payment leaves

#[test]
fn a_city_of_brass_is_kept_over_an_underground_river_at_six_life() {
    let mut g = game();
    lands(&mut g, P, "Ancient Tomb", 2, false);
    let city = lands(&mut g, P, "City of Brass", 1, false)[0];
    lands(&mut g, P, "Underground River", 1, false);
    g.player_mut(P).treasures = 1;
    g.player_mut(P).life = 6;
    assert!(mana::pay(&mut g, P, 0, "WU", false).unwrap().ok());
    assert!(!g.perm(city).tapped);
}

#[test]
fn kinnans_treasure_is_two_of_one_colour_when_the_rest_is_weighed() {
    let mut g = game();
    perm(&mut g, P, "Kinnan, Bonder Prodigy");
    perm(&mut g, P, "Sol Ring");
    lands(&mut g, P, "Azorius Chancery", 1, false);
    g.player_mut(P).treasures = 1;
    let river = lands(&mut g, P, "Underground River", 1, false)[0];
    g.player_mut(P).life = 6;
    assert!(mana::pay(&mut g, P, 1, "", false).unwrap().ok());
    // (keeping the River pays more costs than keeping the Ring: {U}{B} and the like)
    assert!(!g.perm(river).tapped);
}

// ================================================================== item 13

#[test]
fn nykthos_of_one_colour_under_damping_sphere() {
    // devotion 1: it makes one {G}, which the Sphere leaves alone; devotion 2: two mana, so one {C}
    for (devotion, want) in [(1, true), (2, false)] {
        let mut g = game();
        perm(&mut g, Q, "Damping Sphere");
        lands(&mut g, P, "Nykthos, Shrine to Nyx", 1, false);
        lands(&mut g, P, "Forest", 1, false);
        lands(&mut g, P, "Wastes", 2, false);
        for _ in 0..devotion {
            perm(&mut g, P, "Sylvan Library");
        }
        assert_eq!(mana::can_pay(&g, P, 0, "GG", false), want, "devotion {devotion}");
    }
}

#[test]
fn an_incubator_token_counts_toward_the_citys_blessing_which_comes_as_soon_as_there_are_ten() {
    let mut g = game();
    perm(&mut g, P, "Tendershoot Dryad");
    lands(&mut g, P, "Forest", 8, false);
    sim_core::engine::life::check_state(&mut g).unwrap();
    let has = |g: &Game| g.player(P).stats.iter().any(|(k, &n)| *k == sim_core::sym::intern("city_blessing") && n > 0);
    assert!(!has(&g), "nine permanents");
    g.player_mut(P).incubator = 3;
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(has(&g));
}

#[test]
fn shang_chi_taps_for_two_of_one_colour_for_creature_abilities_only() {
    says("Shang-Chi, Master of Kung Fu", "Add two mana of any one color");
    let mut g = game();
    perm(&mut g, P, "Shang-Chi, Master of Kung Fu");
    let elf = perm(&mut g, P, "Llanowar Elves");
    g.perm_mut(elf).tapped = true;
    g.paying_ability = Some((P, elf));
    assert!(mana::can_pay(&g, P, 0, "UU", false));
    assert!(!mana::can_pay(&g, P, 0, "UB", false) && !mana::can_pay(&g, P, 3, "", false));
}

#[test]
fn at_two_life_the_river_and_the_gates_are_left_over_the_swamp_and_the_gates() {
    // {2} taps the Swamp and one Underground River for {C}: the other River still makes {U} or feeds Talon Gates
    let mut g = game();
    g.player_mut(P).life = 2;
    let swamp = lands(&mut g, P, "Swamp", 1, false)[0];
    let gates = lands(&mut g, P, "Talon Gates of Madara", 1, false)[0];
    let rivers = lands(&mut g, P, "Underground River", 2, false);
    assert!(mana::pay(&mut g, P, 2, "", false).unwrap().ok());
    assert_eq!(g.player(P).life, 2);
    assert!(g.perm(swamp).tapped && !g.perm(gates).tapped);
    assert_eq!(rivers.iter().filter(|&&l| g.perm(l).tapped).count(), 1);
}

#[test]
fn master_of_dark_rites_sacrifices_a_creature_for_vampire_cleric_and_demon_spells() {
    says("Master of Dark Rites", "Sacrifice another creature: Add {B}{B}{B}");
    for by_hand in [false, true] {
        let mut g = game();
        perm(&mut g, P, "Master of Dark Rites");
        let vampire = hand(&mut g, P, &["Vampire Nighthawk"])[0];
        let other = hand(&mut g, P, &["Sign in Blood"])[0];
        let pays = |g: &mut Game, c| {
            if by_hand {
                person(g, P, "");
                sim_core::testkit::parts::can_tap_to_pay_for(g, P, c, 1, "BB")
            } else {
                sim_core::testkit::parts::can_pay_spell(g, P, c, 1, "BB", false)
            }
        };
        assert!(!pays(&mut g, vampire), "nothing to sacrifice (by hand: {by_hand})");
        let token = sim_core::testkit::token(&mut g, P, 1);
        assert!(pays(&mut g, vampire), "by hand: {by_hand}");
        assert!(!pays(&mut g, other), "not a Vampire, Cleric or Demon spell (by hand: {by_hand})");
        if !by_hand {
            assert!(!mana::can_pay(&g, P, 0, "B", false), "no ability, no tax");
            assert!(sim_core::testkit::parts::pay_spell(&mut g, P, vampire, 1, "BB", false).unwrap());
            assert!(!g.perm(token).on_bf, "the token was sacrificed");
        }
    }
}

#[test]
fn a_person_taps_for_tinder_walls_damage() {
    let mut g = game();
    g.active = Some(Q);
    let wall = perm(&mut g, P, "Tinder Wall");
    let mountain = lands(&mut g, P, "Mountain", 1, false)[0];
    let big = perm(&mut g, Q, "Grave Titan");
    person(&mut g, P, "yes");
    let mut assign: sim_core::hooks::Assign = vec![(big, wall)];
    let f = g.registry.get(card(&g, "Tinder Wall")).unwrap().blocks.unwrap();
    f(&mut g, wall, Q, &[big], P, &mut assign).unwrap();
    assert!(g.perm(mountain).tapped && !g.perm(wall).on_bf);
}

// ================================================================== item 1: the colours left floating

/// W U B R G C of p's floating mana, the AI's or a person's
fn left_floating(g: &Game, by_hand: bool) -> [u32; 6] {
    let kinds = [Kind::W, Kind::U, Kind::B, Kind::R, Kind::G, Kind::C];
    let mut out = [0; 6];
    if by_hand {
        out.copy_from_slice(&g.player(P).pool.m[..6]);
    } else {
        for m in g.player(P).mana.iter() {
            out[kinds.iter().position(|&k| k == m.key.kind).expect("a colour or {C}")] += m.amt;
        }
    }
    out
}

/// pays, by the AI's payment or a person's automatic one, and returns what floats
fn floats_after(board: &dyn Fn(&mut Game), by_hand: bool, generic: u32, pips: &str) -> [u32; 6] {
    let mut g = game();
    board(&mut g);
    if by_hand {
        person(&mut g, P, "");
        assert!(human_mana::tap_to_pay(&mut g, P, generic, pips).unwrap(), "{{{generic}}}{pips} by hand");
        assert_eq!(human_mana::pay_from_pool(&mut g, P, generic, pips), None, "{{{generic}}}{pips} from the pool");
    } else {
        assert!(mana::pay(&mut g, P, generic, pips, false).unwrap().ok(), "{{{generic}}}{pips}");
    }
    left_floating(&g, by_hand)
}

/// City of Brass's three and Skycloud Expanse's {W}{W}{W}{U}{U}{U} under Nyxbloom Ancient: {1}{W}{W}{U}{U} leaves one
/// mana each of three colours, not two {W}
#[test]
fn the_colours_left_floating_are_chosen_for_the_whole_payment() {
    says("Nyxbloom Ancient", "it produces three times as much of that mana instead");
    says("Skycloud Expanse", "{1}, {T}: Add {W}{U}");
    let board = |g: &mut Game| {
        perm(g, P, "Nyxbloom Ancient");
        lands(g, P, "City of Brass", 1, false);
        lands(g, P, "Skycloud Expanse", 1, false);
    };
    for by_hand in [false, true] {
        let left = floats_after(&board, by_hand, 1, "WWUU");
        let [w, u, ..] = left;
        assert_eq!((w, u, left.iter().sum::<u32>(), left[5]), (1, 1, 3, 0), "by hand {by_hand}: {left:?}");
    }
}

/// each of the two mana a filter land makes is one colour, three times over under Nyxbloom Ancient: six {B}, six {R} or
/// three of each. What is spent of them and what floats add to one of those
#[test]
fn a_filter_lands_mana_under_nyxbloom_comes_in_threes() {
    says("Graven Cairns", "Add {B}{B}, {B}{R}, or {R}{R}");
    let board = |g: &mut Game| {
        perm(g, P, "Nyxbloom Ancient");
        lands(g, P, "Graven Cairns", 1, false);
        // (one of its three {R} pays the Cairns: two are left to spend or float)
        lands(g, P, "Mountain", 1, false);
    };
    for by_hand in [false, true] {
        for pips in ["B", "BR", "BB", "BBR", "BBBB", "BRRRR", "BBBBRR"] {
            let left = floats_after(&board, by_hand, 0, pips);
            let spent = |c: char| pips.matches(c).count() as u32;
            let made = (left[2] + spent('B'), (left[3] + spent('R')).wrapping_sub(2));
            assert!([(6, 0), (3, 3), (0, 6)].contains(&made), "{pips}, by hand {by_hand}: made {made:?} {left:?}");
        }
    }
}

/// Ancient Tomb with Wild Growth and a Plains: {2}{W} floats the {G}, not a {C}
#[test]
fn an_auras_colour_is_what_floats_beside_colourless_mana() {
    says("Wild Growth", "adds an additional {G}");
    let board = |g: &mut Game| {
        let tomb = lands(g, P, "Ancient Tomb", 1, false)[0];
        let growth = perm(g, P, "Wild Growth");
        g.perm_mut(growth).attached = Some(tomb);
        if !g.auras.contains(&growth) {
            g.auras.push(growth);
        }
        lands(g, P, "Plains", 1, false);
    };
    for by_hand in [false, true] {
        assert_eq!(floats_after(&board, by_hand, 2, "W"), [0, 0, 0, 0, 1, 0], "by hand {by_hand}");
    }
}

// ================================================================== found by replaying same-seed games

fn tapped(g: &Game, m: PermId) -> bool {
    g.perm(m).tapped
}

/// A creature that is only lent its mana (Rishkar's counters, Enduring Vitality) pays after the other sources, though
/// keeping the dual land instead would leave a {U} too: tapped, it does not attack
#[test]
fn a_creature_lent_its_mana_is_kept_for_the_attack() {
    says("Rishkar, Peema Renegade", "has \"{T}: Add {G}.\"");
    let mut g = game();
    let rishkar = perm(&mut g, P, "Rishkar, Peema Renegade");
    let body = token(&mut g, P, 3);
    if g.perm(body).plus == 0 {
        sim_core::engine::repl::put_plus(&mut g, body, 1);
    }
    let duals = lands(&mut g, P, "Tropical Island", 2, false);
    for (generic, pips) in [(0, "G"), (1, ""), (0, "GG"), (1, "G"), (2, "")] {
        let mut h = g.clone();
        assert!(mana::pay(&mut h, P, generic, pips, false).unwrap().ok(), "{generic} {pips}");
        assert!(!tapped(&h, rishkar) && !tapped(&h, body), "{generic} {pips}: a creature was tapped for two Islands");
        assert_eq!(duals.iter().filter(|&&l| tapped(&h, l)).count() as u32, generic + pips.len() as u32);
    }
    // the creatures still pay what the lands can't
    let mut h = g.clone();
    assert!(mana::pay(&mut h, P, 3, "", false).unwrap().ok());
    assert!(duals.iter().all(|&l| tapped(&h, l)) && (tapped(&h, rishkar) != tapped(&h, body)));
}

/// Springleaf Drum's tap takes a creature with it (Gene Pollinator's another permanent): where a land or a creature's
/// own mana pays as well, the Drum stays
#[test]
fn a_drum_is_not_tapped_where_another_source_pays_as_well() {
    says("Springleaf Drum", "Tap an untapped creature you control");
    says("Gene Pollinator", "Tap an untapped permanent you control");
    let cases = [
        ("City of Brass", "Incubation Druid", (1, "")),
        ("Tropical Island", "Llanowar Elves", (0, "G")),
        ("Tropical Island", "Llanowar Elves", (1, "U")),
    ];
    for source in ["Springleaf Drum", "Gene Pollinator"] {
        for (land, dork, cost) in cases {
            let mut g = game();
            lands(&mut g, P, land, 1, false);
            let drum = perm(&mut g, P, source);
            perm(&mut g, P, dork);
            assert!(mana::pay(&mut g, P, cost.0, cost.1, false).unwrap().ok(), "{source} {land} {dork} {cost:?}");
            assert!(!tapped(&g, drum), "{source} {land} {dork} {cost:?}: it was tapped");
        }
    }
}

/// One source of several mana stands for two taps: Bloom Tender pays {2} and leaves a land and a Mystic, which make two
/// mana in more ways than the Tender does
#[test]
fn one_source_of_two_mana_is_weighed_against_two_of_one() {
    let mut g = game();
    let harbor = lands(&mut g, P, "Hinterland Harbor", 1, false)[0];
    let mystic = perm(&mut g, P, "Elvish Mystic");
    perm(&mut g, P, "Coiling Oracle");
    let tender = perm(&mut g, P, "Bloom Tender");
    assert!(mana::pay(&mut g, P, 2, "", false).unwrap().ok());
    assert!(tapped(&g, tender) && !tapped(&g, harbor) && !tapped(&g, mystic));
}

/// Selvala makes any combination of colours, Sol Ring {C}{C}: a person's automatic payment of {2}{U}{B} leaves the {C}
/// floating (with the Chromatic Star it is any colour, or {C}), as the AI's does, and not one mana of any colour
#[test]
fn a_persons_payment_keeps_the_mana_the_plan_meant_to_leave() {
    says("Selvala, Heart of the Wilds", "in any combination of colors");
    let board = |g: &mut Game| {
        perm(g, P, "Sol Ring");
        perm(g, P, "Chromatic Star");
        perm(g, P, "Selvala, Heart of the Wilds");
        lands(g, P, "Swamp", 1, false);
        lands(g, P, "Twilight Mire", 1, false);
        g.player_mut(P).life = 7;
    };
    for by_hand in [false, true] {
        let mut g = game();
        board(&mut g);
        if by_hand {
            person(&mut g, P, "");
            assert!(human_mana::tap_to_pay(&mut g, P, 2, "UB").unwrap());
            assert_eq!(human_mana::pay_from_pool(&mut g, P, 2, "UB"), None);
            assert_eq!((g.player(P).pool.m[5], g.player(P).pool.m[6]), (1, 0), "{}", g.player(P).pool.m.len());
        } else {
            assert!(mana::pay(&mut g, P, 2, "UB", false).unwrap().ok());
            assert_eq!(left_floating(&g, false), [0, 0, 0, 0, 0, 1]);
        }
    }
}

/// The Mightstone's second {C} is what a person's automatic payment meant to leave: the pool does not spend it first
/// and leave the Signet's {B}, which the other Signet could make from that {C} anyway
#[test]
fn a_persons_pool_leaves_the_restricted_mana_the_plan_meant_to_leave() {
    says("The Mightstone and Weakstone", "can't be spent to cast nonartifact spells");
    let mut g = game();
    perm(&mut g, P, "Dimir Signet");
    perm(&mut g, P, "The Mightstone and Weakstone");
    let second = perm(&mut g, P, "Dimir Signet");
    person(&mut g, P, "");
    assert!(human_mana::tap_to_pay(&mut g, P, 1, "U").unwrap());
    assert_eq!(human_mana::pay_from_pool(&mut g, P, 1, "U"), None);
    assert!(!tapped(&g, second));
    let pool = &g.player(P).pool;
    assert_eq!((pool.m, pool.held.iter().map(|h| h.1).sum::<u32>()), ([0; 7], 1), "{:?}", pool.held);
}

/// Twilight Mire's {B}{B} under Nyxbloom Ancient is six {B}: one of them activates the Azorius Signet, and the Forest's
/// {G} that would have is left for the {1} (payments as good but for which source paid which activation)
#[test]
fn an_activation_is_paid_by_the_source_that_leaves_the_most() {
    says("Azorius Signet", "{1}, {T}: Add {W}{U}");
    says("Twilight Mire", "{B/G}, {T}");
    let board = |g: &mut Game| {
        perm(g, P, "Nyxbloom Ancient");
        lands(g, P, "Forest", 1, false);
        lands(g, P, "Ancient Tomb", 1, false);
        perm(g, P, "Azorius Signet");
        lands(g, P, "Twilight Mire", 1, false);
    };
    for by_hand in [false, true] {
        let mut left = floats_after(&board, by_hand, 1, "UUBB");
        left.sort_unstable();
        assert_eq!(left, [0, 0, 1, 2, 2, 3], "by hand {by_hand}");
    }
}

/// {2}{R} off Sol Ring and a Mountain with Wild Growth leaves the Ring's {C}, not the Growth's {G}: the Mana Cylix turns
/// either into any colour, and only the {C} can stay {C}
#[test]
fn an_auras_mana_pays_the_generic_where_that_leaves_more() {
    says("Wild Growth", "adds an additional {G}");
    says("Mana Cylix", "{1}, {T}: Add one mana of any color");
    let board = |g: &mut Game| {
        perm(g, P, "Mana Cylix");
        let land = lands(g, P, "Mountain", 1, false)[0];
        let growth = perm(g, P, "Wild Growth");
        g.perm_mut(growth).attached = Some(land);
        if !g.auras.contains(&growth) {
            g.auras.push(growth);
        }
        perm(g, P, "Sol Ring");
    };
    for by_hand in [false, true] {
        assert_eq!(floats_after(&board, by_hand, 2, "R"), [0, 0, 0, 0, 0, 1], "by hand {by_hand}");
    }
}

/// a Wild Growth on the land `land`
fn growth_on(g: &mut Game, land: PermId) {
    let growth = perm(g, P, "Wild Growth");
    g.perm_mut(growth).attached = Some(land);
    if !g.auras.contains(&growth) {
        g.auras.push(growth);
    }
}

/// Cabal Stronghold tapped for its Wild Growth's {G} alone floats the {B} Urborg lends it, not its own {C}
#[test]
fn a_land_tapped_for_its_auras_mana_floats_the_colour_lent_to_it() {
    says("Urborg, Tomb of Yawgmoth", "Each land is a Swamp");
    let board = |g: &mut Game| {
        lands(g, sim_core::ids::PlayerId(1), "Urborg, Tomb of Yawgmoth", 1, true);
        perm(g, P, "Sol Ring");
        let land = lands(g, P, "Cabal Stronghold", 1, false)[0];
        growth_on(g, land);
    };
    for by_hand in [false, true] {
        assert_eq!(floats_after(&board, by_hand, 0, "G"), [0, 0, 1, 0, 0, 0], "by hand {by_hand}");
    }
}

/// Two Signets and a Sungrass Prairie under Urborg pay {R}{R}: the Prairie's {B} activates the Boros Signet, whose {W}
/// activates the Izzet Signet, and the {U} floats (neither activation can move alone)
#[test]
fn two_signets_exchange_who_activates_whom() {
    says("Izzet Signet", "{1}, {T}: Add {U}{R}");
    let board = |g: &mut Game| {
        lands(g, sim_core::ids::PlayerId(1), "Urborg, Tomb of Yawgmoth", 1, true);
        lands(g, P, "City of Brass", 1, false);
        perm(g, P, "Izzet Signet");
        perm(g, P, "Boros Signet");
        lands(g, P, "Sungrass Prairie", 2, false);
        g.player_mut(P).life = 7;
    };
    for by_hand in [false, true] {
        assert_eq!(floats_after(&board, by_hand, 0, "RR"), [0, 1, 0, 0, 0, 0], "by hand {by_hand}");
    }
}

/// Two sources that each make one colour trade their pips where the other leftover is worth more: under Nyxbloom the
/// Treasure pays the {U} for {B}{B}{B} of Mana Cylix floating, and the {U}{U} for a Chromatic Star's {W}{W}{W}
#[test]
fn two_sources_of_one_colour_each_trade_their_pips() {
    let grove = |g: &mut Game| {
        perm(g, P, "Nyxbloom Ancient");
        g.player_mut(P).treasures += 1;
        lands(g, P, "Flooded Grove", 1, false);
        perm(g, P, "Mana Cylix");
        lands(g, P, "Rugged Prairie", 1, false);
    };
    let prairie = |g: &mut Game| {
        perm(g, P, "Nyxbloom Ancient");
        lands(g, P, "Forest", 1, false);
        let land = lands(g, P, "Rugged Prairie", 1, false)[0];
        growth_on(g, land);
        perm(g, P, "Chromatic Star");
        g.player_mut(P).treasures += 1;
        g.player_mut(P).life = 2;
    };
    for by_hand in [false, true] {
        assert_eq!(floats_after(&grove, by_hand, 0, "UB"), [0, 1, 2, 0, 0, 0], "by hand {by_hand}");
        assert_eq!(floats_after(&prairie, by_hand, 0, "WWUU"), [1, 0, 0, 0, 0, 0], "by hand {by_hand}");
    }
}

/// Gene Pollinator's tap takes another permanent with it, so a source that taps alone and keeps as much colour is not
/// "as good to tap" as it: the second tap decides
#[test]
fn a_second_tap_is_not_overlooked_among_sources_of_the_same_colours() {
    says("Gene Pollinator", "Tap an untapped permanent you control");
    says("Birds of Paradise", "Add one mana of any color");
    let mut g = game();
    lands(&mut g, P, "Tropical Island", 1, false);
    let pollinator = perm(&mut g, P, "Gene Pollinator");
    let birds = perm(&mut g, P, "Birds of Paradise");
    assert!(mana::pay(&mut g, P, 1, "G", false).unwrap().ok());
    assert!(!tapped(&g, pollinator) && tapped(&g, birds));
}

/// Mana Vault stays tapped, so it is not tapped to use part of its mana. With all three used it is weighed as any other
/// source: the lands left then pay two colours (Taiga or Boseiju for {G}, Relic of Legends for another)
#[test]
fn a_mana_vault_used_in_full_is_weighed_by_what_is_left() {
    says("Mana Vault", "doesn't untap during your untap step");
    let mut g = game();
    let taiga = lands(&mut g, P, "Taiga", 1, false)[0];
    let boseiju = lands(&mut g, P, "Boseiju, Who Endures", 1, false)[0];
    let badlands = lands(&mut g, P, "Badlands", 1, false)[0];
    let vault = perm(&mut g, P, "Mana Vault");
    assert!(mana::pay(&mut g, P, 3, "", false).unwrap().ok());
    assert!(tapped(&g, vault) && !tapped(&g, taiga) && !tapped(&g, boseiju) && !tapped(&g, badlands));
    for cost in [1, 2] {
        let mut g = game();
        lands(&mut g, P, "Taiga", 2, false);
        let vault = perm(&mut g, P, "Mana Vault");
        assert!(mana::pay(&mut g, P, cost, "", false).unwrap().ok());
        assert!(!tapped(&g, vault), "{{{cost}}}: part of the Vault's mana would be left over");
    }
}

/// On a board too large for every set of sources to be weighed, the taps of the best found are still exchanged one by
/// one: Azorius Chancery's two mana stand for two lands
#[test]
fn a_large_board_takes_two_taps_of_a_bounce_land_in_one() {
    says("Azorius Chancery", "Add {W}{U}");
    let mut g = game();
    let mut all = vec![];
    for name in [
        "Command Tower",
        "Yavimaya Coast",
        "Island",
        "Island",
        "Sunpetal Grove",
        "Rejuvenating Springs",
        "Reliquary Tower",
        "Plains",
        "Azorius Chancery",
        "Spara's Headquarters",
    ] {
        all.push(lands(&mut g, P, name, 1, false)[0]);
    }
    // (their Cradle makes every land a Forest too)
    lands(&mut g, Q, "Yavimaya, Cradle of Growth", 1, false);
    all.push(perm(&mut g, P, "Arbor Elf"));
    all.push(perm(&mut g, P, "Arcane Signet"));
    assert!(mana::pay(&mut g, P, 5, "GGG", false).unwrap().ok());
    assert!(tapped(&g, all[8]), "Azorius Chancery");
    assert_eq!(all.iter().filter(|&&m| tapped(&g, m)).count(), 7, "eight mana from seven taps");
}

/// A card in hand with a {C} pip makes {C} one more colour: a land that makes it is not "covered" by a coloured one, and
/// of two Forests and Reliquary Tower one Forest pays {1}
#[test]
fn a_colourless_land_is_kept_where_a_card_in_hand_asks_for_c() {
    says("Reliquary Tower", "{T}: Add {C}");
    let mut g = game();
    let c = card(&g, "Thought-Knot Seer");
    g.player_mut(P).hand.push(c);
    lands(&mut g, P, "Forest", 2, false);
    let tower = lands(&mut g, P, "Reliquary Tower", 1, false)[0];
    assert!(mana::pay(&mut g, P, 1, "", false).unwrap().ok());
    assert!(!tapped(&g, tower));
}

/// "add one mana of any type that land produced" (Mirari's Wake) and "that permanent produced" (Kinnan): the added mana
/// is of a colour the tap made, never another one the source could have made (which would leave two colours floating)
#[test]
fn added_mana_is_of_a_type_the_tap_produced() {
    for (bonus, source, clause) in [
        ("Mirari's Wake", "Lotus Field", "any type that land produced"),
        ("Kinnan, Bonder Prodigy", "Gilded Lotus", "any type that permanent produced"),
    ] {
        says(bonus, clause);
        says(source, "three mana of any one color");
        for (pip, k) in [("U", 1), ("B", 2)] {
            let mut g = game();
            perm(&mut g, P, bonus);
            if g.db.get(card(&g, source)).land {
                lands(&mut g, P, source, 1, false);
            } else {
                perm(&mut g, P, source);
            }
            assert!(human_mana::tap_to_pay(&mut g, P, 0, pip).unwrap(), "{source} under {bonus} pays {pip}");
            let mut floating = [0; 7];
            floating[k] = 4;
            assert_eq!(g.player(P).pool.m, floating, "{source} under {bonus} made only {pip}");
        }
    }
}
