//! Phase 4 deck plans (`data/plans/<deck>.toml`, `ai/plan_data.rs`): every plan file loads, names only cards of its
//! deck (`data/decks.json`, or a retired deck's import list), names catalogue combos the deck can assemble, and
//! matches the Commander Spellbook variants it cites. A deck list change that strands a plan line fails here.
//!
//! Combo data by Commander Spellbook, https://commanderspellbook.com.

use serde_json::Value;
use sim_core::ai::plan_data;
use sim_core::testkit::data_dir;
use std::collections::BTreeSet;
use std::fs;

/// the deck's cards (commanders included): decks.json, or for a retired deck its import list
fn deck_cards(key: &str, retired: bool) -> BTreeSet<String> {
    if retired {
        // the retired guides of the `thrasios`, `cloud`, `yshtola`, `yoshimaru`, `sheoldred`, `gix` and `karn_gilded`
        // keys have their own file names
        let file = match key {
            "emet_selch_retired" => "emet_selch_spells_retired",
            "noctis_retired" => "noctis_edicts_retired",
            "tymna_thrasios_retired" => "tymna-thrasios-artifact-combo",
            "thrasios" => "tymna-thrasios-doomsday",
            "cloud" => "cloud-midgar-equipment",
            "yshtola" => "yshtola-esper-drain",
            "yoshimaru" => "yoshimaru-tymna-blink",
            "sheoldred" => "sheoldred_drain",
            "gix" => "gix_discard",
            "karn_gilded" => "karn_gilded_artifacts",
            _ => key,
        };
        let p = sim_core::layout::decklists(&sim_core::layout::code_root_of_data(&data_dir()))
            .join(format!("pool/retired/{file}.md"));
        let text = fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let list = text.split("## Import list").nth(1).unwrap_or_else(|| panic!("{key}: no import list"));
        return list
            .lines()
            .filter_map(|l| l.trim().split_once(' ').filter(|(n, _)| n.parse::<u32>().is_ok()).map(|x| x.1))
            .map(|n| n.trim().to_string())
            .collect();
    }
    let v: Value = serde_json::from_str(&fs::read_to_string(data_dir().join("decks.json")).unwrap()).unwrap();
    let d = v["pool"]
        .as_array()
        .unwrap()
        .iter()
        .chain(v["mine"].as_array().into_iter().flatten())
        .find(|d| d["key"] == key)
        .unwrap_or_else(|| panic!("plan file for {key:?}, which is not in data/decks.json (retired = true?)"));
    let mut s: BTreeSet<String> = d["cards"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().into()).collect();
    match &d["commander"] {
        Value::String(c) => {
            s.insert(c.clone());
        }
        Value::Array(cs) => s.extend(cs.iter().map(|c| c.as_str().unwrap().to_string())),
        _ => {}
    }
    s
}

/// a Spellbook variant's card names, from the deck's Spellbook file (any list)
fn spellbook_cards(key: &str, id: &str) -> Option<BTreeSet<String>> {
    let v: Value =
        serde_json::from_str(&fs::read_to_string(data_dir().join(format!("spellbook/{key}.json"))).ok()?).ok()?;
    v.as_object()?
        .values()
        .filter_map(|x| x.as_array())
        .flatten()
        .find(|x| x["id"] == id)
        .map(|x| x["cards"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap().to_string()).collect())
}

#[test]
fn every_plan_file_fits_its_deck() {
    let all = plan_data::all();
    assert!(!all.is_empty(), "no plan files embedded");
    let db = sim_core::testkit::db();
    let mut errs = vec![];
    for (key, l) in all.iter() {
        let deck = deck_cards(key, l.plan.retired);
        errs.extend(plan_data::hold_problems(l, &db).into_iter().map(|e| format!("{key}: {e}")));
        for n in plan_data::named_cards(l) {
            // Approved models/plan rows precede the coordinator's list swaps in lists-engine3.
            // Keep the exception exact; the deck lists and fixtures are deliberately outside this worker's scope.
            let pending_model = matches!(
                (*key, n.as_str()),
                ("scion_dragons_retired", "Draconic Visitor" | "Ganax, Astral Hunter")
                    | ("jin_gitaxias_retired", "Mycosynth Golem")
            );
            if !deck.contains(&n) && !pending_model {
                errs.push(format!("{key}: {n:?} is not in the deck"));
            }
        }
        for (x, (groups, _)) in l.plan.line.iter().zip(&l.lines) {
            for grp in groups {
                if !grp.iter().any(|n| deck.contains(n)) {
                    errs.push(format!("{key}: line {:?}: no card of {grp:?} is in the deck", x.name));
                }
            }
            if let Some(id) = &x.spellbook {
                let want: BTreeSet<String> = x.pieces.iter().flatten().cloned().collect();
                match spellbook_cards(key, id) {
                    None => errs.push(format!("{key}: line {:?}: no Spellbook variant {id}", x.name)),
                    Some(s) if !s.is_subset(&want) => {
                        errs.push(format!("{key}: line {:?}: Spellbook {id} is {s:?}", x.name))
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(errs.is_empty(), "{}", errs.join("\n"));
}

#[test]
fn a_bad_plan_file_is_refused_with_its_reason() {
    let bad = |t: &str| plan_data::load("x", t).err().unwrap();
    assert!(bad("deck = \"y\"").contains("named for"));
    assert!(bad("deck = \"x\"\nfoo = 1").contains("unknown field"));
    assert!(bad("deck = \"x\"\n[[line]]\nname = \"a\"\ncombo = \"no such combo\"").contains("no catalogue combo"));
    assert!(bad("deck = \"x\"\n[[prio]]\nvalue = 3").contains("selects no card"));
    assert!(bad("deck = \"x\"\n[[prio]]\ncommander = true\nwhen = [\"moon > 3\"]\nvalue = 3").contains("unknown"));
    assert!(
        plan_data::load("x", "deck = \"x\"\n[[prio]]\ncards = [\"A\"]\nwhen = [\"creatures>=6 & lands<3\"]\nvalue = 1")
            .is_ok()
    );
}

/// `cargo test --release --test plans -- --ignored --nocapture catalogue_lines` (PLAN_DECKS=key,...): the catalogue
/// combos each deck can assemble, the `[[line]] combo = ...` candidates for its plan file
#[test]
#[ignore]
fn catalogue_lines_report() {
    let keys = std::env::var("PLAN_DECKS").unwrap_or_default();
    for key in keys.split(',').filter(|k| !k.is_empty()) {
        let deck = deck_cards(key, false);
        println!("{key}:");
        for c in sim_core::impls::combos::all() {
            if c.groups.iter().all(|g| g.iter().any(|n| deck.contains(*n))) {
                println!("  {:?}", c.name);
            }
        }
    }
}

// ------------------------------------------------------------------ phase4-cedh: the schema extensions
use sim_core::ids::PlayerId;
use sim_core::state::Game;
use sim_core::testkit::{card, hand, perm, table};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const YU: &str = "yuriko-dimir-ninjas";
const YA: &str = "yawgmoth-mono-black-aristocrats";
const KI: &str = "kinnan-bonder-mana-combo";

fn nm(g: &Game, c: sim_core::ids::CardId) -> String {
    g.db.get(c).name.to_string()
}

/// Yuriko: Scroll Rack counts as a put-back only on the battlefield (`bf:`), a tutor that puts its card on top is a
/// put-back (`?to-top`), and Rhystic Study goes ahead of the line while it is two or more steps away (`engines_ahead`)
#[test]
fn battlefield_only_groups_conditions_and_engines_ahead() {
    let l = plan_data::get(YU).unwrap();
    let mut g = table(&[YU, KI]);
    g.player_mut(P0).hand.clear();
    let first = |g: &Game| nm(g, plan_data::wish_for(l, g, P0)[0]);
    assert_eq!(first(&g), "Rhystic Study", "two steps away: the engine ahead first");
    hand(&mut g, P0, &["Scroll Rack"]);
    assert_eq!(first(&g), "Rhystic Study", "Scroll Rack in hand puts nothing back");
    g.player_mut(P0).hand.clear();
    perm(&mut g, P0, "Scroll Rack");
    assert_eq!(first(&g), "Dig Through Time", "Scroll Rack out: the big card next");
    let mut g = table(&[YU, KI]);
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).to_top = true;
    assert_eq!(first(&g), "Dig Through Time", "a tutor to the top is the put-back");
}

/// Yawgmoth: the undying line needs two undying creatures (`counts`), so one undying creature out leaves it as far as
/// the Mikaeus line (Mikaeus first, in file order), and two bring the payoff first; `bf:<set>` reads the count
#[test]
fn n_cards_of_a_group_and_battlefield_sets() {
    let l = plan_data::get(YA).unwrap();
    let mut g = table(&[YA, KI]);
    g.player_mut(P0).hand.clear();
    perm(&mut g, P0, "Yawgmoth, Thran Physician");
    perm(&mut g, P0, "Geralf's Messenger");
    assert_eq!(nm(&g, plan_data::wish_for(l, &g, P0)[0]), "Mikaeus, the Unhallowed");
    let bg = card(&g, "Butcher Ghoul");
    assert_eq!(plan_data::prio_for(l, &g, P0, bg), Some(78.0), "one undying out: the second at 78");
    perm(&mut g, P0, "Butcher Ghoul");
    let w = plan_data::wish_for(l, &g, P0);
    let payoffs = l.sets[1].clone();
    assert!(payoffs.contains(&nm(&g, w[0])), "the loop is out: a payoff first, got {}", nm(&g, w[0]));
    assert_eq!(plan_data::prio_for(l, &g, P0, card(&g, "Blood Artist")), Some(80.0));
    assert_eq!(plan_data::prio_for(l, &g, P0, card(&g, "Nether Traitor")), None, "the loop is there");
}

/// a card's value from the rest of the hand: `hand-max-mv` leaves the rated card out
#[test]
fn hand_conditions_read_the_rest_of_the_hand() {
    let t = "deck = \"x\"\n[[prio]]\ncards = [\"Brainstorm\"]\nwhen = [\"hand-max-mv>=5\"]\nvalue = 72\nelse = 45";
    let l = plan_data::load("x", t).unwrap();
    let mut g = table(&[YU, KI]);
    g.player_mut(P0).hand.clear();
    let bs = hand(&mut g, P0, &["Brainstorm", "Ponder"])[0];
    assert_eq!(plan_data::prio_for(&l, &g, P0, bs), Some(45.0));
    hand(&mut g, P0, &["Dig Through Time"]);
    assert_eq!(plan_data::prio_for(&l, &g, P0, bs), Some(72.0));
}

/// hold-up and go-now rules: the first rule that holds decides; a go-now rule without `go` leaves it to the table
#[test]
fn hold_up_and_go_now_rules() {
    let t = r#"deck = "x"
[sets]
free = ["Force of Will"]
[[hold_up]]
when = ["turn<=2"]
value = -2.0
[[hold_up]]
when = ["hand:free>=1"]
value = 1.0
[[go_now]]
combos = ["Kinnan + Basalt Monolith"]
when = ["round>=6"]
[[go_now]]
combos = ["Kinnan + Basalt Monolith"]
when = ["opp-out:Sol Ring"]
go = false
"#;
    let l = plan_data::load("x", t).unwrap();
    let mut g = table(&[KI, "dack-fayden-white-stax"]);
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).turns = 1;
    assert_eq!(plan_data::hold_up_for(&l, &g, P0), Some(-2.0));
    g.player_mut(P0).turns = 4;
    assert_eq!(plan_data::hold_up_for(&l, &g, P0), None);
    hand(&mut g, P0, &["Force of Will"]);
    assert_eq!(plan_data::hold_up_for(&l, &g, P0), Some(1.0));
    let k = "Kinnan + Basalt Monolith";
    assert_eq!(plan_data::go_now_for(&l, &g, P0, k), None);
    perm(&mut g, P1, "Sol Ring");
    assert_eq!(plan_data::go_now_for(&l, &g, P0, k), Some(false));
    assert_eq!(plan_data::go_now_for(&l, &g, P0, "Kinnan + Freed from the Real / Pemmin's Aura"), None);
    g.round = 6;
    assert_eq!(plan_data::go_now_for(&l, &g, P0, k), None, "late: the shared rule");
}

#[test]
fn the_extensions_are_validated() {
    let bad = |t: &str| plan_data::load("x", t).err().unwrap();
    let line = "deck = \"x\"\n[[line]]\nname = \"a\"\npieces = [[\"A\"], [\"B\"]]\n";
    assert!(bad(&format!("{line}counts = [1]")).contains("1 counts for 2 groups"));
    assert!(bad(&format!("{line}counts = [1, 0]")).contains("a count of 0"));
    assert!(bad("deck = \"x\"\n[[line]]\nname = \"a\"\npieces = [[\"?to-top\"]]").contains("no card"));
    assert!(bad("deck = \"x\"\n[[line]]\nname = \"a\"\npieces = [[\"A\", \"?moon\"]]").contains("unknown condition"));
    assert!(bad("deck = \"x\"\n[[hold_up]]\nwhen = [\"hand:free>=1\"]\nvalue = 1.0").contains("no set \"free\""));
    assert!(bad("deck = \"x\"\n[[go_now]]\ncombos = [\"No such\"]").contains("no catalogue combo matches"));
    assert!(bad("deck = \"x\"\n[[wish]]\ncards = []\nscore = 1.0").contains("no cards"));
    assert!(bad("deck = \"x\"\n[mulligan]\n[[mulligan.rule]]\nwhen = []\nkeep = true").contains("no when"));
    assert!(
        plan_data::load("x", "deck = \"x\"\n[[prio]]\ncommander = true\nwhen = [\"mana<one-lander\"]\nvalue = 1")
            .is_ok()
    );
}

#[test]
fn conditions_nest_and_sum() {
    let t = "deck = \"x\"\n[sets]\na = [\"Brainstorm\"]\nb = [\"Ponder\"]\n[[prio]]\ncards = [\"Brainstorm\"]\n\
             when = [\"hand:a+hand:b>=2 & (turn<=1 | turn>=9)\"]\nvalue = 72\nelse = 45";
    let l = plan_data::load("x", t).unwrap();
    let mut g = table(&[YU, KI]);
    g.player_mut(P0).hand.clear();
    let bs = hand(&mut g, P0, &["Brainstorm"])[0];
    g.player_mut(P0).turns = 1;
    assert_eq!(plan_data::prio_for(&l, &g, P0, bs), Some(45.0), "one card of a+b");
    hand(&mut g, P0, &["Ponder"]);
    assert_eq!(plan_data::prio_for(&l, &g, P0, bs), Some(72.0));
    g.player_mut(P0).turns = 5;
    assert_eq!(plan_data::prio_for(&l, &g, P0, bs), Some(45.0), "neither turn");
    assert!(
        plan_data::load("x", "deck = \"x\"\n[[prio]]\ncommander = true\nwhen = [\"(turn<=1\"]\nvalue = 1").is_err()
    );
}

/// a pool deck's plan file is read by the generic policy only: the Tier 6 slots have no opinion for it (they once
/// answered for Kaalia, Chulane and Yawgmoth too, bypassing their key cards and their wish list's mana step)
#[test]
fn the_tier_6_slots_ignore_pool_decks_with_plan_files() {
    use sim_core::impls::t6_plans;
    for key in ["kaalia-mardu-creature-cheat", YA, YU] {
        let g = table(&[key, KI]);
        assert!(plan_data::get(key).is_some());
        for &c in &g.player(P0).library {
            assert_eq!(t6_plans::prio(&g, P0, c), None, "{key}");
        }
        assert_eq!(t6_plans::wish(&g, P0), None, "{key}");
        assert_eq!(t6_plans::keep(&g, P0), None, "{key}");
        assert_eq!(t6_plans::hold_up(&g, P0), None, "{key}");
    }
}
