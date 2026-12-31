//! Port of tests/test_play_catalog.py at the HTTP level (/api/options): your decks with commander, bracket, Game
//! Changers and simulation win rates, and the five tiers with their decks. (Python's win-rate parser test feeds it
//! a temp markdown file; here a controlled fixture proves a parsed row reaches the response, and the live decks are
//! checked to have none.)
mod common;
use common::*;
use practice::server::{self, Config};
use serde_json::Value;
use std::path::PathBuf;

macro_rules! srv {
    () => {
        match server() {
            Some(s) => s,
            None => return,
        }
    };
}

#[test]
fn test_your_decks() {
    let s = srv!();
    let o = s.client().get("/api/options").json();
    let d: std::collections::BTreeMap<&str, &serde_json::Value> =
        o["decks"].as_array().unwrap().iter().map(|x| (x["key"].as_str().unwrap(), x)).collect();
    assert_eq!(
        d.keys().copied().collect::<Vec<_>>(),
        ["captain_sisay", "korvold", "lurrus", "molecule_man", "noctis", "tymna_esior", "vren"]
    );
    assert_eq!(d["noctis"]["name"], "Noctis Prince of Lucis"); // the deck file's commander line
    assert_eq!(d["noctis"]["commander"], "Noctis, Prince of Lucis"); // the card the engine (and image) uses
    assert_eq!(d["noctis"]["bracket"], 4);
    assert_eq!(d["vren"]["bracket"], 3);
    assert_eq!(d["lurrus"]["bracket"], 5);
    assert_eq!(d["tymna_esior"]["bracket"], 5);
    assert_eq!(d["korvold"]["bracket"], 4);
    assert_eq!(d["molecule_man"]["bracket"], 4);
    assert_eq!(d["captain_sisay"]["bracket"], 3);
    assert!(d["lurrus"]["game_changers"].as_array().unwrap().len() > 6); // Bracket 5: above the six of Bracket 4
    for x in d.values() {
        for k in ["key", "commander", "name", "bracket", "game_changers", "win_rates"] {
            assert!(x.get(k).is_some(), "{} lacks {k}", x["key"]);
        }
    }
}

#[test]
fn test_live_decks_have_no_win_rates() {
    // the only row section 0d of pool-results.md has is Sheoldred's, and that deck left the registry on 2026-12-11, so
    // no deck of yours has simulation win rates today; this fails when a row for a live deck is added (and the
    // parser learns its key), which is the day the fixture test below should also name that deck
    let s = srv!();
    let o = s.client().get("/api/options").json();
    for d in o["decks"].as_array().unwrap() {
        let key = d["key"].as_str().unwrap();
        assert!(d["win_rates"].is_null(), "{key} has win rates: {}", d["win_rates"]);
        assert!(d["average"].is_null(), "{key} has an average: {}", d["average"]);
    }
}

/// A controlled fixture (never the repository's results): a scratch data folder whose registry holds one deck, `sheoldred`
/// (the key the parser knows), and a results table with a known row. The row must reach `/api/options` with exact values,
/// and a deck of a format other than Commander must carry none.
#[test]
fn test_win_rates_from_a_fixture_results_table_reach_the_response() {
    let real = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let tmp = std::env::temp_dir().join(format!("practice-winrates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let data = tmp.join("data");
    std::fs::create_dir_all(data.join("saves")).unwrap();
    std::fs::create_dir_all(data.join("images")).unwrap();
    std::fs::create_dir_all(tmp.join("decklists/pool")).unwrap();
    for e in std::fs::read_dir(&real).unwrap().flatten() {
        let n = e.file_name();
        if !["images", "saves", "decks.json", "my_decks.toml"].iter().any(|x| n == *x) {
            std::os::unix::fs::symlink(e.path(), data.join(&n)).unwrap();
        }
    }
    // the registry: one deck, a copy of a live Commander deck's record under the key `sheoldred`
    let mut doc: Value = serde_json::from_slice(&std::fs::read(real.join("decks.json")).unwrap()).unwrap();
    let mut deck = doc["mine"].as_array().unwrap().iter().find(|d| d["key"] == "korvold").unwrap().clone();
    deck["key"] = "sheoldred".into();
    doc["mine"] = Value::Array(vec![deck]);
    std::fs::write(data.join("decks.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
    std::fs::write(data.join("my_decks.toml"), "[sheoldred]\nfile = \"JD/sheoldred.md\"\n").unwrap();
    std::fs::write(
        tmp.join("decklists/pool/pool-results.md"),
        "### 0d. Look-ahead\n| Deck | T1 | T2 | T3 | T4 | T5 |\n|---|---|---|---|---|---|\n\
         | Sheoldred | 39.7% | 51.2% | 38.5% | 33.9% | 22.2% |\n| Sheoldred | 1% | 1% | 1% | 1% | 1% |\n\
         ### 1. next section\n| Sheoldred | 2% | 2% | 2% | 2% | 2% |\n",
    )
    .unwrap();
    // SAFETY: only stops the picture download of the setup screen; set before the fixture server starts
    unsafe { std::env::set_var("PRACTICE_NO_FETCH", "1") };
    let cfg = Config {
        saves: data.join("saves"),
        data: data.clone(),
        static_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("static"),
        lan: false,
        app: false,
        port: 0,
    };
    let h = server::start(cfg).expect("start the fixture server");
    let o = Client::new(&format!("127.0.0.1:{}", h.port)).get("/api/options").json();
    h.stop();
    let _ = std::fs::remove_dir_all(&tmp);
    let decks = o["decks"].as_array().unwrap();
    assert_eq!(decks.len(), 1, "{decks:?}");
    let w = &decks[0]["win_rates"];
    for (t, v) in [("t1", 39.7), ("t2", 51.2), ("t3", 38.5), ("t4", 33.9), ("t5", 22.2)] {
        assert_eq!(w[t].as_f64(), Some(v), "{t}: {w}"); // the first row wins; the later rows are ignored
    }
    assert_eq!(w.as_object().unwrap().len(), 5, "{w}");
    assert_eq!(decks[0]["average"].as_f64(), Some(37.1)); // 185.5 / 5, rounded to one decimal
}

#[test]
fn test_tiers() {
    let s = srv!();
    let o = s.client().get("/api/options").json();
    let tiers = o["tiers"].as_array().unwrap();
    assert_eq!(
        tiers.iter().map(|t| t["key"].as_str().unwrap()).collect::<Vec<_>>(),
        ["t0", "t1", "t2", "t3", "t4", "t5", "t6"]
    );
    assert!(tiers.iter().all(|t| t["decks"].as_array().unwrap().len() == if t["key"] == "t6" { 6 } else { 5 }));
    assert_eq!(tiers[0]["label"], "T0 · B2 Precons");
    assert_eq!(tiers[1]["label"], "T1 · High B2 / Low B3");
    for t in tiers {
        for d in t["decks"].as_array().unwrap() {
            for k in ["key", "commander", "name"] {
                assert!(d[k].is_string(), "{k}");
            }
        }
    }
}

#[test]
fn test_partner_pool_decks_have_both_names_and_commanders() {
    let s = srv!();
    let o = s.client().get("/api/options").json();
    let t6 = o["tiers"].as_array().unwrap().iter().find(|t| t["key"] == "t6").unwrap();
    let find = |k: &str| t6["decks"].as_array().unwrap().iter().find(|d| d["key"] == k).unwrap();
    let d = find("rograkh-silas-turbo-breach");
    assert_eq!(d["name"], "Rograkh and Silas Renn");
    assert_eq!(d["commander2"], "Silas Renn, Seeker Adept");
    assert_eq!(d["commanders"].as_array().unwrap().len(), 2);
    assert_eq!(find("rograkh-thrasios-creature-combo")["name"], "Rograkh and Thrasios");
    assert_eq!(find("kraum-tymna-blue-breach-midrange")["name"], "Kraum and Tymna the Weaver");
    let names: Vec<&str> = t6["decks"].as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap()).collect();
    assert_eq!(names.len(), names.iter().collect::<std::collections::BTreeSet<_>>().len(), "{names:?}");
}
