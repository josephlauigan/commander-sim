//! The mulligan hint names the rule that decided (the plan file's keep-table row), the cards it counted, the colours,
//! the speed; and it never changes the verdict (`keeps_hand`).

#[path = "session_common/mod.rs"]
mod common;
use common::*;
use practice::advisor;
use serde_json::{Value, json};
use sim_core::control::Request;
use sim_core::engine::turn::keeps_hand;
use sim_core::ids::PlayerId;
use sim_core::run::settings;
use sim_core::state::Game;

/// a game whose seat 0 is `deck`, with exactly this hand (taken from the library; the rest stays shuffled). The decks
/// retired on 2026-12-11 (`sheoldred`, `gix`, `karn_gilded`) are not offered by the practice setup any more: their seat
/// is the retired test seat (`testkit::retired_decks`, its real list), built the way the engine tests build theirs
fn game_with(deck: &str, hand: &[&str]) -> (Game, PlayerId) {
    let e = engine();
    let others = ["noctis", "zirda", "tymna_esior", "karn_reforged"];
    let mut seats: Vec<String> = vec![deck.to_string()];
    seats.extend(others.iter().filter(|k| **k != deck).take(3).map(|s| s.to_string()));
    let mut g = if ["sheoldred", "gix", "karn_gilded", "scion_dragons_retired"].contains(&deck) {
        sim_core::testkit::table(&[deck, "cloud", "zirda", "tymna_esior"])
    } else {
        practice::session::setup::build_game(&e, settings("loose", "adaptive", 1.0).unwrap(), 77, &seats, &[])
            .unwrap()
            .0
    };
    let p = PlayerId(0);
    let back = std::mem::take(&mut g.player_mut(p).hand);
    g.player_mut(p).library.extend(back);
    for n in hand {
        let i = g
            .player(p)
            .library
            .iter()
            .position(|&c| &*g.db.get(c).name == *n)
            .unwrap_or_else(|| panic!("{deck}: no {n} in the library"));
        let c = g.player_mut(p).library.remove(i);
        g.player_mut(p).hand.push(c);
    }
    (g, p)
}

fn req(prompt: &str) -> Request {
    Request {
        kind: sim_core::sym::intern("mulligan"),
        prompt: prompt.into(),
        choices: vec!["keep".into(), "mulligan".into()],
        data: json!({}),
    }
}

fn hint(g: &mut Game, p: PlayerId) -> Value {
    advisor::hint(g, p, &req("Your opening hand (7 to keep)."))
}

fn lines(h: &Value) -> Vec<String> {
    h["detail"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

fn has(h: &Value, needle: &str) -> bool {
    lines(h).iter().any(|l| l.contains(needle)) || h["text"].as_str().unwrap().contains(needle)
}

/// the verdict in the hint is the one `keeps_hand` gives
fn verdict_unchanged(g: &mut Game, p: PlayerId, h: &Value) {
    let k = keeps_hand(g, p);
    assert_eq!(h["choice"], if k { "keep" } else { "mulligan" }, "{h}");
    assert!(h["text"].as_str().unwrap().starts_with(if k { "Keep" } else { "Mulligan" }), "{h}");
}

#[test]
fn kraum_one_lander_with_fast_mana_and_a_tutor_is_kept_by_row_2() {
    let (mut g, p) = game_with(
        "kraum-tymna-blue-breach-midrange",
        &[
            "Underground Sea",
            "Lotus Petal",
            "Sol Ring",
            "Chrome Mox",
            "Vampiric Tutor",
            "Demonic Consultation",
            "Thassa's Oracle",
        ],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "keep", "{h}");
    let rule = &lines(&h)[0];
    assert!(rule.contains("row 2 of") && rule.contains("Lands: exactly 1"), "{rule}");
    assert!(rule.contains("Mana as the keep rule counts it") && rule.contains("Action cards"), "{rule}");
    assert!(!has(&h, "keep a hand with 2 to 5 lands"), "the generic rule must not be described: {h}");
    // mana, key cards, colours and the line
    assert!(has(&h, "Mana on turn 2:"), "{h}");
    assert!(has(&h, "Key cards:"), "{h}");
    assert!(has(&h, "Black:"), "{h}");
}

/// turn-2 mana is what you can have then (two land drops at most), not the keep rule's count of every land in hand
#[test]
fn three_lands_and_sol_ring_make_four_mana_on_turn_2_not_five() {
    let (mut g, p) = game_with(
        "kraum-tymna-blue-breach-midrange",
        &["Tundra", "Scrubland", "Underground Sea", "Sol Ring", "Vampiric Tutor", "Thassa's Oracle", "Rhystic Study"],
    );
    let h = hint(&mut g, p);
    let d = lines(&h);
    assert!(d.iter().any(|l| l.starts_with("Mana on turn 2: 4 = 2 lands + Sol Ring 2 (cast turn 1)")), "{h}");
    assert!(!d.iter().any(|l| l.contains("Mana on turn 2: 5")), "{h}");
    assert!(d.iter().any(|l| l.starts_with("The keep rule counts this hand as 5 mana")), "{h}");
    // the speed line never has more lands than the turn number: Tymna (cost 3) needs turn 2 here (2 lands + Sol Ring)
    assert!(d.iter().any(|l| l.contains("Tymna the Weaver (cost 3) turn 2")), "{h}");
    // no rocks: a four-drop commander needs four turns, one land a turn
    let (mut g, p) = game_with("sheoldred", &["Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Demonic Tutor"]);
    let h = hint(&mut g, p);
    assert!(lines(&h).iter().any(|l| l.contains("Sheoldred, the Apocalypse (cost 4) turn 4")), "{h}");
    assert!(lines(&h).iter().any(|l| l.starts_with("Mana on turn 2: 2 = 2 lands.")), "{h}");
}

#[test]
fn kraum_six_lands_fit_no_row_and_are_sent_back() {
    let (mut g, p) = game_with(
        "kraum-tymna-blue-breach-midrange",
        &["Badlands", "Underground Sea", "Plateau", "Scrubland", "Volcanic Island", "Tundra", "Vampiric Tutor"],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "mulligan", "{h}");
    let rule = &lines(&h)[0];
    assert!(rule.contains("none of the 8 rows") && rule.contains("4 keep a hand, 4 send one back"), "{rule}");
    assert!(rule.contains("sent back"), "{rule}");
}

#[test]
fn tymna_zero_lander_is_sent_back_and_the_hint_says_what_it_holds() {
    let (mut g, p) = game_with(
        "tymna_esior",
        &[
            "Sol Ring",
            "Mana Vault",
            "Chrome Mox",
            "Demonic Tutor",
            "Restoration Angel",
            "Archangel of Thune",
            "Replenish",
        ],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "mulligan", "{h}");
    let rule = &lines(&h)[0];
    assert!(rule.contains("Lands: none"), "{rule}");
    assert!(has(&h, "Lands: none, 7 spells."), "{h}");
    assert!(has(&h, "Restoration Angel"), "{h}");
}

#[test]
fn kraum_colours_say_what_ad_nauseam_needs() {
    let (mut g, p) = game_with(
        "kraum-tymna-blue-breach-midrange",
        &[
            "Tundra",
            "Underground Sea",
            "Volcanic Island",
            "Ad Nauseam",
            "Necropotence",
            "Thassa's Oracle",
            "Rhystic Study",
        ],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    let black = lines(&h).into_iter().find(|l| l.starts_with("Black:")).unwrap_or_else(|| panic!("{h}"));
    assert!(black.contains("Necropotence {B}{B}{B}") && black.contains("Ad Nauseam {B}{B}"), "{black}");
    assert!(black.contains("1 black source") && black.contains("short"), "{black}");
}

#[test]
fn scion_one_lander_without_fast_mana_goes_back_by_its_row() {
    let (mut g, p) = game_with(
        "scion_dragons_retired",
        &[
            "Swamp",
            "Gamble",
            "Chaos Warp",
            "Summon: Bahamut",
            "Demonic Tutor",
            "Rhythm of the Wild",
            "Sneak Attack",
        ],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "mulligan", "{h}");
    let rule = &lines(&h)[0];
    assert!(
        rule.contains("row 3 of 8")
            && rule.contains("Lands: exactly 1")
            && rule.contains("\"fastmana\" set: none")
            && rule.contains("\"dorks\" set: at most 1"),
        "{rule}"
    );
    assert!(rule.contains("Swamp"), "{rule}");
    assert!(!has(&h, "2 to 5 lands"), "{h}");
    // The readiness detail names a line even though the land/fast-mana row still sends the hand back.
    assert!(has(&h, "Line: one piece short of \"Scion + a hasty Dragon\""), "{h}");
}

#[test]
fn tymna_one_lander_with_too_little_fast_mana_goes_back() {
    let (mut g, p) = game_with(
        "tymna_esior",
        &[
            "Command Tower",
            "Sol Ring",
            "Arcane Signet",
            "Vampiric Tutor",
            "Restoration Angel",
            "Archangel of Thune",
            "Replenish",
        ],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "mulligan", "{h}");
    let rule = &lines(&h)[0];
    assert!(
        rule.contains("row 3 of 5") && rule.contains("Lands: exactly 1") && rule.contains("fewer than 3"),
        "{rule}"
    );
    assert!(rule.contains("Sol Ring"), "the counted fast-mana piece is named: {rule}");
    assert!(has(&h, "Arcane Signet (needs two lands to cast it)"), "{h}");
    assert!(
        has(
            &h,
            "Line: one piece short of \"Replenish / Resurgent Belief returns Test of Endurance + Illusions of Grandeur\""
        ),
        "the readiness detail does not override the mulligan row: {h}"
    );
}

/// Cloud's retired test seat (`testkit::retired_decks`: its real list and its retired plan file): the practice setup no
/// longer offers the deck, so the seat is built the way the engine tests build theirs
fn cloud_game_with(hand: &[&str]) -> (Game, PlayerId) {
    let mut g = sim_core::testkit::table(&["cloud", "sheoldred", "zirda", "tymna_esior"]);
    let p = PlayerId(0);
    for n in hand {
        let i = g
            .player(p)
            .library
            .iter()
            .position(|&c| &*g.db.get(c).name == *n)
            .unwrap_or_else(|| panic!("cloud: no {n} in the library"));
        let c = g.player_mut(p).library.remove(i);
        g.player_mut(p).hand.push(c);
    }
    (g, p)
}

#[test]
fn cloud_three_lands_are_kept_by_the_land_row() {
    let (mut g, p) = cloud_game_with(&[
        "Plains",
        "Plains",
        "Plains",
        "Sword of Fire and Ice",
        "Swords to Plowshares",
        "Stoneforge Mystic",
        "Sol Ring",
    ]);
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "keep", "{h}");
    let rule = &lines(&h)[0];
    assert!(rule.contains("row 1 of 2") && rule.contains("Lands: 3 to 5") && rule.contains("you have 3"), "{rule}");
    assert!(has(&h, "Colours the plan needs") && has(&h, "White:"), "{h}");
    assert!(has(&h, "commander Cloud, Midgar Mercenary"), "{h}");
}

#[test]
fn cloud_two_lands_need_a_cheap_play_and_say_what_would_have_kept_it() {
    let (mut g, p) = cloud_game_with(&[
        "Plains",
        "Plains",
        "Wrath of God",
        "Fumigate",
        "Austere Command",
        "Elspeth, Sun's Champion",
        "Open the Armory",
    ]);
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "mulligan", "{h}");
    let rule = &lines(&h)[0];
    assert!(
        rule.contains("kinds of hand Cloud")
            && rule.contains("so mulligan it")
            && rule.contains("The table keeps:")
            && rule.contains("Lands: 3 to 5"),
        "{rule}"
    );
}

#[test]
fn karn_gilded_and_sheoldred_have_no_table_and_say_so() {
    let (mut g, p) = game_with(
        "karn_gilded",
        &[
            "Underground River",
            "Rhystic Study",
            "Counterspell",
            "Wrath of God",
            "Stroke of Genius",
            "Sphinx's Tutelage",
            "Brainstorm", // (Sword of Fire and Ice left the deck on 11-29; a seventh nonland card keeps the one-lander)
        ],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "mulligan", "{h}");
    assert!(lines(&h)[0].contains("no keep table of its own") && lines(&h)[0].contains("2 to 5 lands"), "{h}");
    let (mut g, p) = game_with(
        "sheoldred",
        &[
            "Swamp",
            "Swamp",
            "Demonic Tutor",
            "Dark Ritual",
            "Bloodthirsty Conqueror",
            "Phyrexian Arena",
            "Night's Whisper",
        ],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "keep", "{h}");
    assert!(lines(&h)[0].contains("no keep table of its own"), "{h}");
    assert!(has(&h, "tutors - Demonic Tutor"), "{h}");
}

/// the explanation never changes the verdict: over many dealt hands of every deck the hint's choice is `keeps_hand`
#[test]
fn the_verdict_is_keeps_hand_over_many_hands() {
    let e = engine();
    for deck in
        ["tymna_esior", "karn_reforged", "emiel", "noctis", "zirda", "kraum-tymna-blue-breach-midrange"]
    {
        let others = ["noctis", "zirda", "tymna_esior", "karn_reforged"];
        let mut seats: Vec<String> = vec![deck.to_string()];
        seats.extend(others.iter().filter(|k| **k != deck).take(3).map(|s| s.to_string()));
        for seed in 0..12u64 {
            let (mut g, _) = practice::session::setup::build_game(
                &e,
                settings("loose", "adaptive", 1.0).unwrap(),
                1000 + seed,
                &seats,
                &[],
            )
            .unwrap();
            let p = PlayerId(0);
            let pl = g.player_mut(p);
            let hand = std::mem::take(&mut pl.hand);
            pl.library.extend(hand);
            for _ in 0..7 {
                let c = pl.library.pop().unwrap();
                pl.hand.push(c);
            }
            // a Tier 6 seat's setup mulligan left its try count behind; this is a fresh first hand
            pl.stats.insert("mull_try", 0);
            // the plan file's reason and the table's verdict agree
            let why = sim_core::ai::plan_data::keeps_hand_why(&g, p);
            if let Some(w) = &why {
                assert_eq!(Some(w.keep), sim_core::ai::plan_data::keeps_hand(&g, p), "{deck} seed {seed}");
            }
            let h = hint(&mut g, p);
            verdict_unchanged(&mut g, p, &h);
            assert!(lines(&h).len() >= 4, "{h}");
        }
    }
}

#[test]
fn the_bottom_choice_says_why() {
    let (mut g, p) = game_with(
        "karn_gilded",
        &[
            "Sea of Clouds",
            "Battlefield Forge",
            "City of Brass",
            "Sol Ring",
            "Swords to Plowshares",
            "Wrath of God",
            "Consecrated Sphinx",
        ],
    );
    let r = req("Your opening hand (6 to keep). If you keep, you put 1 card(s) on the bottom.");
    let h = advisor::hint(&mut g, p, &r);
    let d = lines(&h);
    let line = d.iter().find(|l| l.contains("on the bottom")).unwrap_or_else(|| panic!("{h}"));
    assert!(line.contains("Why: it is the spell worth least") || line.contains("most expensive"), "{line}");
    let (mut g, p) = game_with(
        "kraum-tymna-blue-breach-midrange",
        &["Tundra", "Scrubland", "Underground Sea", "Plateau", "Sol Ring", "Vampiric Tutor", "Thassa's Oracle"],
    );
    let r = req("Your opening hand (6 to keep). If you keep, you put 1 card(s) on the bottom.");
    let h = advisor::hint(&mut g, p, &r);
    let line = lines(&h).into_iter().find(|l| l.contains("on the bottom")).unwrap_or_else(|| panic!("{h}"));
    assert!(line.contains("Why: it is the card this plan needs least"), "{line}");
    assert!(!has(&h, "Oracle, 40 goldfish"), "no oracle after a mulligan: {h}");
}

/// prints three example hints (run with `--ignored --nocapture`)
#[test]
#[ignore]
fn print_example_hints() {
    let cases: [(&str, &[&str]); 3] = [
        (
            "kraum-tymna-blue-breach-midrange",
            &[
                "Tundra",
                "Scrubland",
                "Underground Sea",
                "Sol Ring",
                "Vampiric Tutor",
                "Thassa's Oracle",
                "Demonic Consultation",
            ],
        ),
        ("karn_gilded", &["Tundra", "Plateau", "Bayou", "Sol Ring", "Path to Exile", "Solitude", "Baleful Strix"]),
        (
            "karn_gilded",
            &["Tundra", "Plateau", "Bayou", "Sol Ring", "Swords to Plowshares", "Baleful Strix", "Thought Vessel"],
        ),
    ];
    for (deck, hand) in cases {
        let (mut g, p) = game_with(deck, hand);
        let t = std::time::Instant::now();
        let h = hint(&mut g, p);
        println!("=== {deck} ({:.2}s)\n{}", t.elapsed().as_secs_f64(), h["text"].as_str().unwrap());
        for l in lines(&h) {
            println!("  - {l}");
        }
    }
}

/// a hand no row fits: the hint says what the rows are (reasons to mulligan, hands to keep, or both) and what that
/// means for the hand, not "the default decides"
#[test]
fn a_hand_no_row_fits_says_why_it_is_kept() {
    // The Ur-Dragon's rows are all reasons to mulligan: passing them all keeps the hand
    let (mut g, p) = game_with(
        "scion_dragons_retired",
        &[
            "Sulfur Falls",
            "Command Tower",
            "City of Brass",
            "Gamble",
            "Summon: Bahamut",
            "Arcane Signet",
            "Sneak Attack",
        ],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "keep", "{h}");
    let rule = &lines(&h)[0];
    assert!(rule.contains("reasons to mulligan fits this hand, so keep it"), "{rule}");
    assert!(!rule.contains("default"), "{rule}");
    // Rograkh/Silas's rows both keep and mulligan, and no row covers this hand: the hint counts them and keeps it
    let (mut g, p) = game_with(
        "rograkh-silas-turbo-breach",
        &[
            "Badlands",
            "Underground Sea",
            "Volcanic Island",
            "Sol Ring",
            "Demonic Tutor",
            "Rhystic Study",
            "Brain Freeze",
        ],
    );
    let h = hint(&mut g, p);
    verdict_unchanged(&mut g, p, &h);
    assert_eq!(h["choice"], "keep", "{h}");
    let rule = &lines(&h)[0];
    assert!(rule.contains("keep a hand,") && rule.contains("send one back") && rule.contains("so keep it"), "{rule}");
}

/// Mox Jasper makes mana only while you control a Dragon: with a Dragon the hand cannot cast (Scion of Draco, 9) it
/// makes nothing, so turn 2 has 2 lands and Mind Stone (cost 2) is cast on turn 2, not turn 1
#[test]
fn mox_jasper_makes_no_mana_without_a_dragon_the_hand_can_cast() {
    // the Miirym pool deck holds Mox Jasper (no deck of JD's plays it now); Utvara Hellkite is a Dragon the hand can't cast
    let (mut g, p) = game_with(
        "miirym-temur-dragons",
        &[
            "Steam Vents",
            "Stomping Ground",
            "Mox Jasper",
            "Arcane Signet",
            "Utvara Hellkite",
            "Worldly Tutor",
            "Dragon Tempest",
        ],
    );
    let h = hint(&mut g, p);
    let d = lines(&h);
    assert!(d.iter().any(|l| l.starts_with("Mana on turn 2: 2 = 2 lands")), "{h}");
    assert!(has(&h, "Mox Jasper (needs a Dragon you can cast first)"), "{h}");
    assert!(has(&h, "Arcane Signet (cast turn 2, makes mana from turn 3)"), "{h}");
    assert!(!d.iter().any(|l| l.contains("Arcane Signet 1 (cast turn 1)")), "{h}");
}
