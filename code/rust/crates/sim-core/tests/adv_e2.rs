//! Adversarial probes for lists-engine2: Grim Servant, Unsummon, Pawn of Ulamog (and the cardgen tag change), the
//! Darksteel Forge plan row. Written by an independent reviewer, not the author of the code under test. Expected
//! results come from the Oracle text and the comprehensive rules, not from what the engine does. A test marked
//! `#[ignore = "BUG: ..."]` reproduces a real bug (run with `--ignored` to see it fail).

mod play_common;
use play_common::*;
use sim_core::ai::{brain, plan_data};
use sim_core::engine::control::{self, Duration};
use sim_core::engine::{cast, removal, turn, zones};
use sim_core::hooks::Action;
use sim_core::impls::grim_servant::devotion_to_black;
use sim_core::state::{Ctx, DataKey, Val};
use std::sync::Arc;

const GS: &str = "Grim Servant";
const PAWN: &str = "Pawn of Ulamog";
const UNSUMMON: &str = "Unsummon";
const ELESH: &str = "Elesh Norn, Mother of Machines";

fn tbl() -> Game {
    table(&["emet_selch_retired", "yshtola", "sauron"])
}

fn has_card(g: &Game, name: &str) -> bool {
    g.db.id(name).is_some()
}

fn lib(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs: Vec<_> = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cs;
}

fn hand_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).hand.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn gy_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).gy.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn lib_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).library.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn servant(g: &mut Game, library: &[&str]) -> PermId {
    lib(g, P0, library);
    perm(g, P0, GS)
}

/// P0 casts Unsummon on m
fn unsummon(g: &mut Game, m: PermId) {
    let c = hand(g, P0, &[UNSUMMON])[0];
    assert!(
        cast::cast_card(g, P0, c, "hand".into(), Ctx { target: Some(m), ..Ctx::default() })
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
}

/// a person at P0: `f` answers first; then the search gets its first choice, priority passes, anything else declines
fn person(g: &mut Game, f: impl FnMut(&Request) -> Option<Answer> + Send + 'static) -> Arc<ScriptHuman> {
    let mut f = f;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if let Some(a) = f(r) {
            return a;
        }
        match &*r.kind {
            "priority" => Answer::Action(json!({"do":"pass"})),
            "search" => Answer::Pick(0),
            _ if r.prompt.contains("Pawn of Ulamog") => Answer::Pick(0),
            _ => Answer::Decline,
        }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    h
}

/// a person who casts hand card 0 the first time they get priority and aims it at the first choice containing `word`
fn responder(g: &mut Game, word: &'static str) -> Arc<ScriptHuman> {
    let mut cast_it = false;
    person(g, move |r| {
        if &*r.kind == "priority" && !cast_it {
            cast_it = true;
            return Some(Answer::Action(json!({"do":"cast","card":0})));
        }
        if &*r.kind == "target" {
            return Some(Answer::Pick(r.choices.iter().position(|c| c.contains(word)).unwrap_or(0)));
        }
        None
    })
}

fn spawns(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).ttypes.contains(&"spawn")).count()
}

fn kill(g: &mut Game, m: PermId) {
    zones::die(g, m, "destroy").unwrap();
}

fn wipe(g: &mut Game, p: PlayerId, kind: &'static str, name: &str) {
    let c = card(g, name);
    removal::apply_wipe(g, p, kind, Some(c), &Ctx::default()).unwrap();
}

// ====================================================================== Grim Servant: data
fn scryfall() -> serde_json::Value {
    let p = data_dir().join("scryfall_cache.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn black_symbols(cost: &str) -> usize {
    cost.split('{').filter(|s| !s.is_empty()).filter(|s| s.trim_end_matches('}').split('/').any(|x| x == "B")).count()
}

/// the cards of the Scryfall cache the engine knows (all of them, or `only`): where the engine's devotion count or mana
/// value differs from the printed one
fn audit_rows(only: Option<&std::collections::HashSet<String>>) -> (Vec<String>, Vec<String>) {
    let g = tbl();
    let cache = scryfall();
    let (mut bad_dev, mut bad_mv) = (vec![], vec![]);
    for (_, v) in cache.as_object().unwrap() {
        let name = v["name"].as_str().unwrap();
        if only.is_some_and(|s| !s.contains(name)) {
            continue;
        }
        let Some(id) = g.db.id(name) else { continue };
        let layout = v["layout"].as_str().unwrap_or("");
        let cost = if let Some(f) = v["card_faces"].as_array() {
            f[0]["mana_cost"].as_str().unwrap_or("").to_string()
        } else {
            v["mana_cost"].as_str().unwrap_or("").split(" // ").next().unwrap().to_string()
        };
        let got = g.db.get(id).devotion_to("B");
        if got != black_symbols(&cost) && layout != "split" {
            bad_dev.push(format!("{name} [{layout}] cost {cost}: engine {got}, printed {}", black_symbols(&cost)));
        }
        let (want_mv, got_mv) = (v["cmc"].as_f64().unwrap() as u32, g.db.get(id).cmc as u32);
        if got_mv != want_mv {
            bad_mv.push(format!("{name} [{layout}]: engine mana value {got_mv}, library mana value {want_mv}"));
        }
    }
    (bad_dev, bad_mv)
}

/// every card of the Marchesa deck: devotion and mana value agree with the printed card (the only libraries Grim
/// Servant searches in that deck's own games)
#[test]
fn marchesas_cards_have_the_printed_mana_value_and_black_symbols() {
    let names: std::collections::HashSet<String> =
        deck("emet_selch_retired").cards.iter().map(|s| s.to_string()).collect();
    let (d, m) = audit_rows(Some(&names));
    assert!(d.is_empty() && m.is_empty(), "devotion {d:?}, mana value {m:?}");
}

#[test]
fn live_kicker_cards_have_the_printed_mana_value_and_black_symbols() {
    let decks: Value = serde_json::from_slice(&std::fs::read(data_dir().join("decks.json")).unwrap()).unwrap();
    let cache = scryfall();
    let names = ["mine", "pool"]
        .into_iter()
        .flat_map(|key| decks[key].as_array().unwrap())
        .flat_map(|deck| deck["cards"].as_array().unwrap())
        .filter_map(Value::as_str)
        .filter(|name| {
            cache[name.to_lowercase()]["oracle_text"].as_str().is_some_and(|t| t.to_lowercase().contains("kicker"))
        })
        .map(str::to_string)
        .collect();
    let (d, m) = audit_rows(Some(&names));
    assert!(d.is_empty() && m.is_empty(), "devotion {d:?}, mana value {m:?}");
}

/// Grim Servant searches for "mana value less than or equal to your devotion": a library card's mana value is its printed
/// one (CR 202.3; a split card in the library has the combined value, CR 708.4). The engine's `cmc` is wrong for a few
/// cards (kicker and alternative-cost cards read as the sum, Phyrexian-only and split cards as less)
#[test]
#[ignore = "BUG (pre-existing card data, not this diff): CardDef::cmc differs from the printed mana value for 9 cards (Spite // Malice 4 not 8, Wear // Tear 2 not 3, Gitaxian Probe 0 not 1 ...); none is in the Marchesa deck, so the Servant is wrong only in a library holding one"]
fn every_card_has_its_printed_mana_value_and_black_symbols() {
    let (d, m) = audit_rows(None);
    assert!(d.is_empty() && m.is_empty(), "devotion {d:?}, mana value {m:?}");
}

// ====================================================================== Grim Servant: devotion
#[test]
fn a_token_copy_of_the_servant_counts_its_black_symbol_and_triggers_the_search() {
    let mut g = tbl();
    let before = g.player(P0).life;
    let s = servant(&mut g, &["Swamp", "Swamp", "Swamp", "Swamp"]);
    let t = zones::token_copy_of(&mut g, P0, s, &[]).unwrap()[0];
    assert!(g.perm(t).token && g.perm(t).on_bf);
    assert_eq!(
        devotion_to_black(&g, P0),
        2,
        "the Servant and its token copy: {{B}} each (CR 707.2: copies the mana cost)"
    );
    assert_eq!(hand_names(&g, P0).len(), 2, "each entry searched once");
    assert_eq!(g.player(P0).life, before - 6);
}

#[test]
fn a_spark_double_copy_of_the_servant_has_its_mana_cost_and_triggers() {
    let mut g = tbl();
    let before = g.player(P0).life;
    servant(&mut g, &["Swamp", "Swamp", "Swamp"]);
    let c = take(&mut g, P0, "Spark Double");
    let m = zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    assert_eq!(g.perm(m).name, GS, "Spark Double entered as a copy of Grim Servant");
    assert_eq!(devotion_to_black(&g, P0), 2, "the copy has the Servant's {{3}}{{B}} (CR 707.2)");
    assert_eq!(hand_names(&g, P0).len(), 2, "the copy's enters trigger searched");
    assert_eq!(g.player(P0).life, before - 6);
}

#[test]
fn a_face_down_permanent_has_no_mana_cost_and_adds_no_devotion() {
    let mut g = tbl();
    let a = perm(&mut g, P0, "Phyrexian Arena");
    g.perm_mut(a).data.set(DataKey::Facedown, Val::Bool(true));
    perm(&mut g, P0, GS);
    assert_eq!(devotion_to_black(&g, P0), 1);
}

#[test]
fn basic_lands_add_no_devotion() {
    let mut g = tbl();
    lands(&mut g, P0, "Swamp", 2, false);
    perm(&mut g, P0, GS);
    assert_eq!(devotion_to_black(&g, P0), 1);
}

#[test]
fn noncreature_black_permanents_count_toward_devotion() {
    let mut g = tbl();
    perm(&mut g, P0, "Phyrexian Arena"); // {1}{B}{B}
    if has_card(&g, "Bitterblossom") {
        perm(&mut g, P0, "Bitterblossom"); // {1}{B}
        perm(&mut g, P0, GS);
        assert_eq!(devotion_to_black(&g, P0), 4);
    }
}

#[test]
fn an_opponents_devotion_does_not_leak_into_the_search() {
    let mut g = tbl();
    perm(&mut g, P1, "Phyrexian Arena");
    perm(&mut g, P2, "Phyrexian Arena");
    servant(&mut g, &["Demonic Tutor", "Swamp"]);
    assert_eq!(hand_names(&g, P0), ["Swamp"], "devotion 1: Demonic Tutor (2) is out of reach");
}

// ====================================================================== Grim Servant: search
#[test]
fn a_mana_value_zero_nonland_card_is_in_reach_of_devotion_one() {
    for name in ["Mana Crypt", "Black Lotus", "Walking Ballista"] {
        let mut g = tbl();
        if !has_card(&g, name) {
            continue;
        }
        servant(&mut g, &[name]);
        assert_eq!(hand_names(&g, P0), [name], "{name} has mana value 0 in the library (X counts as 0)");
    }
}

#[test]
fn only_lands_in_the_library_finds_one_of_them() {
    let mut g = tbl();
    servant(&mut g, &["Swamp", "Island", "Mountain"]);
    assert_eq!(hand_names(&g, P0).len(), 1);
    assert_eq!(lib_names(&g, P0).len(), 2);
}

#[test]
fn only_cards_above_the_devotion_in_the_library_finds_nothing_and_loses_no_card() {
    let mut g = tbl();
    servant(&mut g, &["Grave Titan", "Blasphemous Act", "Black Market Connections", "Toxic Deluge"]);
    assert!(g.player(P0).hand.is_empty());
    assert_eq!(g.player(P0).library.len(), 4);
}

#[test]
fn the_shuffle_is_deterministic_for_equal_games_and_for_a_clone_taken_before() {
    let build = || table_with(&["emet_selch_retired", "yshtola", "sauron"], 7, 40);
    let (mut a, mut b) = (build(), build());
    assert!(a.player(P0).library.len() > 20);
    perm(&mut a, P0, GS);
    perm(&mut b, P0, GS);
    assert_eq!(a.player(P0).library, b.player(P0).library, "same seed, same shuffle");
    assert_eq!(a.player(P0).hand, b.player(P0).hand, "same pick");
    let mut c = build();
    let mut d = c.clone();
    perm(&mut c, P0, GS);
    perm(&mut d, P0, GS);
    assert_eq!(c.player(P0).library, d.player(P0).library, "a look-ahead clone shuffles the same way");
    assert_eq!(c.player(P0).hand, d.player(P0).hand);
}

#[test]
fn the_search_shuffles_even_when_it_finds_nothing() {
    let mut g = table_with(&["emet_selch_retired", "yshtola", "sauron"], 11, 40);
    let keep: Vec<_> = g.player(P0).library.iter().copied().filter(|&c| g.db.get(c).cmc > 3).collect();
    g.player_mut(P0).library = keep;
    let before = g.player(P0).library.clone();
    assert!(before.len() > 4, "{}", before.len());
    perm(&mut g, P0, GS);
    assert!(g.player(P0).hand.is_empty());
    assert_ne!(g.player(P0).library, before, "reordered");
}

// ====================================================================== Grim Servant: life
#[test]
fn at_three_life_the_trigger_kills_its_controller_without_a_loop_or_panic() {
    let mut g = tbl();
    g.player_mut(P0).life = 3;
    servant(&mut g, &["Swamp", "Swamp"]);
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!(g.player(P0).life, 0);
    assert!(!g.player(P0).alive, "a player at 0 life loses");
}

#[test]
fn at_four_life_the_player_survives_at_one() {
    let mut g = tbl();
    g.player_mut(P0).life = 4;
    servant(&mut g, &["Swamp"]);
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!((g.player(P0).life, g.player(P0).alive), (1, true));
}

/// at 3 life or less the Servant's own trigger is lethal ("You lose 3 life"): casting it is suicide. The AI offers it
/// and casts it
fn ai_casts_servant_at(life: i32) -> (bool, bool) {
    let mut g = tbl();
    g.player_mut(P0).turns = 6;
    g.round = 6;
    g.player_mut(P0).life = life;
    lands(&mut g, P0, "Swamp", 4, false);
    let s = hand(&mut g, P0, &[GS])[0];
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    let offered = opts.iter().any(|o| matches!(o.act, Some(Action::Cast { card, .. }) if card == s));
    brain::main(&mut g, P0, false).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    (offered, !g.player(P0).alive)
}

#[test]
fn the_ai_does_not_cast_the_servant_at_three_life_or_less() {
    for life in [1, 2, 3] {
        let (offered, died) = ai_casts_servant_at(life);
        assert!(!offered && !died, "life {life}: offered {offered}, died {died}");
    }
}

#[test]
fn the_ai_does_cast_the_servant_at_healthy_life() {
    let mut g = tbl();
    g.player_mut(P0).turns = 6;
    g.round = 6;
    lands(&mut g, P0, "Swamp", 4, false);
    let s = hand(&mut g, P0, &[GS])[0];
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    assert!(opts.iter().any(|o| matches!(o.act, Some(Action::Cast { card, .. }) if card == s)), "a 4-mana 3/2 menace");
}

// ====================================================================== Grim Servant: responses
/// devotion is counted as the trigger resolves: the Servant bounced in response leaves no {B} to count
#[test]
fn the_servant_bounced_in_response_counts_no_devotion_of_its_own() {
    let mut g = tbl();
    lib(&mut g, P0, &["Reanimate", "Swamp"]);
    hand(&mut g, P0, &[UNSUMMON]);
    pool(&mut g, P0, &[('U', 1)]);
    let h = responder(&mut g, "Grim Servant");
    let before = g.player(P0).life;
    let s = perm(&mut g, P0, GS);
    assert!(!g.perm(s).on_bf, "Unsummon resolved first");
    assert!(hand_names(&g, P0).contains(&GS.to_string()));
    assert!(!hand_names(&g, P0).contains(&"Reanimate".to_string()), "devotion 0: Reanimate (1) is out of reach");
    assert!(hand_names(&g, P0).contains(&"Swamp".to_string()), "the land (0) is: {:?}", hand_names(&g, P0));
    assert_eq!(g.player(P0).life, before - 3, "the trigger still resolves");
    for r in h.asked().iter().filter(|r| &*r.kind == "search") {
        assert!(r.choices.iter().all(|c| !c.contains("Reanimate")), "{:?}", r.choices);
    }
}

#[test]
fn another_black_permanent_bounced_in_response_lowers_the_devotion() {
    let mut g = tbl();
    perm(&mut g, P0, "Blood Artist"); // {1}{B}
    lib(&mut g, P0, &["Demonic Tutor", "Swamp"]);
    hand(&mut g, P0, &[UNSUMMON]);
    pool(&mut g, P0, &[('U', 1)]);
    let h = responder(&mut g, "Blood Artist");
    perm(&mut g, P0, GS);
    assert!(h.asked().iter().any(|r| &*r.kind == "target"), "the person cast Unsummon");
    assert!(!hand_names(&g, P0).contains(&"Demonic Tutor".to_string()), "devotion fell to 1 before it resolved");
}

#[test]
fn the_person_is_asked_to_search_once_per_trigger_and_twice_under_your_elesh_norn() {
    let mut g = tbl();
    let h = person(&mut g, |_| None);
    servant(&mut g, &["Swamp", "Swamp", "Swamp"]);
    assert_eq!(h.asked_kind("search").len(), 1);
    let mut g = tbl();
    perm(&mut g, P0, ELESH);
    let h = person(&mut g, |_| None);
    servant(&mut g, &["Swamp", "Swamp", "Swamp"]);
    assert_eq!(h.asked_kind("search").len(), 2, "two instances of the trigger, two searches");
}

#[test]
fn panharmonicon_doubles_it_because_the_servant_is_a_creature_entering() {
    if !has_card(&tbl(), "Panharmonicon") {
        return;
    }
    let mut g = tbl();
    perm(&mut g, P0, "Panharmonicon");
    let before = g.player(P0).life;
    servant(&mut g, &["Swamp", "Swamp", "Swamp"]);
    assert_eq!(hand_names(&g, P0).len(), 2);
    assert_eq!(g.player(P0).life, before - 6);
}

#[test]
fn torpor_orb_blanks_it() {
    if !has_card(&tbl(), "Torpor Orb") {
        return;
    }
    let mut g = tbl();
    perm(&mut g, P1, "Torpor Orb");
    let before = g.player(P0).life;
    servant(&mut g, &["Swamp", "Swamp"]);
    assert!(g.player(P0).hand.is_empty());
    assert_eq!(g.player(P0).life, before);
}

#[test]
#[ignore = "BUG: same root as the Pawn wipe tests: Mikaeus and the Servant die together under Damnation, but Mikaeus is removed first, so the Servant no longer has undying when it dies (CR 603.10a: it had it as it left); it should come back with a +1/+1 counter and search again"]
fn undying_after_a_wipe_searches_again() {
    let mut g = tbl();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let before = g.player(P0).life;
    servant(&mut g, &["Swamp", "Swamp", "Swamp", "Swamp"]);
    wipe(&mut g, P1, "destroy", "Damnation");
    let back = perms_named(&g, P0, GS);
    assert_eq!(back.len(), 1, "undying: back");
    assert_eq!(hand_names(&g, P0).len(), 2);
    assert_eq!(g.player(P0).life, before - 6);
}

// ====================================================================== Unsummon
#[test]
fn bouncing_an_opponents_copy_of_a_card_both_decks_play_leaves_your_own_copy_alone() {
    // CardId is shared between players: the class of the cross-player `forget` bug
    let mut g = tbl();
    let n = "Gravecrawler";
    let c = card(&g, n);
    g.player_mut(P1).library.push(c); // P1's deck holds the same definition
    let a = perm(&mut g, P0, n);
    let b = perm(&mut g, P1, n);
    unsummon(&mut g, b);
    assert!(g.perm(a).on_bf, "P0's own copy stays");
    assert!(!g.perm(b).on_bf);
    assert_eq!(hand_names(&g, P1), [n]);
    assert!(hand_names(&g, P0).is_empty(), "nothing lands in the caster's hand");
    assert!(gy_names(&g, P1).is_empty() && !gy_names(&g, P0).contains(&n.to_string()));
    // and the other way round
    let b2 = perm(&mut g, P1, n);
    let a2 = perm(&mut g, P0, n);
    let _ = b2;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    zones::bounce(&mut g, a2).unwrap();
    assert_eq!(hand_names(&g, P0), [n]);
    assert!(hand_names(&g, P1).is_empty());
}

#[test]
fn bouncing_a_noncommander_copy_of_an_opponents_commander_card_goes_to_hand_not_the_command_zone() {
    let mut g = tbl();
    set_commander(&mut g, P1, "Gravecrawler");
    let a = perm(&mut g, P0, "Gravecrawler"); // P0's own, not P1's commander
    assert!(!g.perm(a).is_cmd);
    let tax = g.player(P1).tax;
    unsummon(&mut g, a);
    assert!(g.player(P1).cmd_in_zone, "P1's commander never left the command zone");
    assert_eq!(hand_names(&g, P0), ["Gravecrawler"], "P0's card goes to P0's hand");
    assert_eq!(g.player(P1).tax, tax);
}

#[test]
fn a_bounced_token_copy_of_a_card_leaves_no_card_behind() {
    let mut g = tbl();
    let o = perm(&mut g, P0, "Gravecrawler");
    let t = zones::token_copy_of(&mut g, P0, o, &[]).unwrap()[0];
    assert!(g.perm(t).token);
    unsummon(&mut g, t);
    assert!(!g.perm(t).on_bf);
    assert!(hand_names(&g, P0).is_empty(), "a token that leaves the battlefield ceases to exist: no card in hand");
    assert!(!gy_names(&g, P0).contains(&"Gravecrawler".to_string()), "nor in the graveyard");
    assert!(g.perm(o).on_bf, "the original stays");
}

#[test]
fn a_bounced_token_copy_does_not_make_the_pawn_pay_off() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let o = perm(&mut g, P0, "Gravecrawler");
    let t = zones::token_copy_of(&mut g, P0, o, &[]).unwrap()[0];
    unsummon(&mut g, t);
    assert_eq!(spawns(&g, P0), 0);
}

#[test]
fn the_ai_never_aims_unsummon_at_its_own_creature() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 1, false);
    hand(&mut g, P0, &[UNSUMMON]);
    perm(&mut g, P0, "Serra Angel");
    token(&mut g, P0, 3);
    let s = brain::Situation::new(&g, P0);
    let opts = brain::removal_options(&g, P0, &s);
    assert!(
        opts.iter().all(|o| !o.label.starts_with("Unsummon")),
        "{:?}",
        opts.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
}

#[test]
fn a_stolen_creature_bounced_goes_to_its_owner_and_the_thief_gets_nothing() {
    let mut g = tbl();
    let k = perm(&mut g, P1, "Kaervek the Merciless");
    assert!(control::gain_control(&mut g, P2, k, Duration::Permanent));
    unsummon(&mut g, k);
    assert_eq!(hand_names(&g, P1), ["Kaervek the Merciless"], "its owner gets it");
    assert!(hand_names(&g, P2).is_empty());
    assert!(perms_named(&g, P2, "Kaervek the Merciless").is_empty());
}

#[test]
fn a_creature_with_counters_and_equipment_returns_clean() {
    let mut g = tbl();
    let c = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(c).plus = 2;
    let clamp = perm(&mut g, P1, "Skullclamp");
    g.perm_mut(clamp).attached = Some(c);
    unsummon(&mut g, c);
    assert_eq!(g.perm(clamp).attached, None);
    assert_eq!(hand_names(&g, P1), ["Serra Angel"]);
    let again = perm(&mut g, P1, "Serra Angel");
    assert_eq!(g.perm(again).plus, 0, "a new object without the old counters");
}

#[test]
fn an_opponents_creature_with_a_counter_does_not_come_back_through_marchesa() {
    let mut g = tbl();
    perm(&mut g, P0, "Marchesa, the Black Rose");
    let c = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(c).plus = 1;
    unsummon(&mut g, c);
    turn::end_step(&mut g, P1).unwrap();
    assert!(perms_named(&g, P1, "Serra Angel").is_empty() && perms_named(&g, P0, "Serra Angel").is_empty());
    assert_eq!(hand_names(&g, P1), ["Serra Angel"]);
}

// ====================================================================== Pawn of Ulamog
#[test]
#[ignore = "BUG: creatures destroyed together do not die simultaneously for leaves-the-battlefield look-back (CR 603.10a): zones::die runs one death at a time and `leave` removes a Pawn from the hooks before the later deaths, so the Pawn sees only what died before it (Pawn first of 3: 1 Spawn not 3; two Pawns: 3 not 4). Blood Artist has the same limit (1 drain not 3 under Damnation); not caused by this diff"]
fn a_wipe_gives_one_spawn_per_nontoken_creature_dying_with_the_pawn() {
    // Damnation: the Pawn and two other nontoken creatures die at the same time, so the Pawn sees all three deaths
    // (leaves-the-battlefield abilities look back), whatever order the engine kills them in
    for pawn_first in [true, false] {
        let mut g = tbl();
        if pawn_first {
            perm(&mut g, P0, PAWN);
        }
        perm(&mut g, P0, "Gravecrawler");
        perm(&mut g, P0, "Snapcaster Mage");
        if !pawn_first {
            perm(&mut g, P0, PAWN);
        }
        wipe(&mut g, P1, "destroy", "Damnation");
        assert_eq!(spawns(&g, P0), 3, "pawn_first={pawn_first}");
    }
}

#[test]
#[ignore = "BUG: creatures destroyed together do not die simultaneously for leaves-the-battlefield look-back (CR 603.10a): zones::die runs one death at a time and `leave` removes a Pawn from the hooks before the later deaths, so the Pawn sees only what died before it (Pawn first of 3: 1 Spawn not 3; two Pawns: 3 not 4). Blood Artist has the same limit (1 drain not 3 under Damnation); not caused by this diff"]
fn two_pawns_dying_in_a_wipe_each_see_both_deaths() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    perm(&mut g, P0, PAWN);
    wipe(&mut g, P1, "destroy", "Damnation");
    assert_eq!(spawns(&g, P0), 4, "each Pawn triggers for itself and for the other");
}

#[test]
#[ignore = "BUG: creatures destroyed together do not die simultaneously for leaves-the-battlefield look-back (CR 603.10a): zones::die runs one death at a time and `leave` removes a Pawn from the hooks before the later deaths, so the Pawn sees only what died before it (Pawn first of 3: 1 Spawn not 3; two Pawns: 3 not 4). Blood Artist has the same limit (1 drain not 3 under Damnation); not caused by this diff"]
fn blasphemous_act_counts_the_same_as_damnation() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    perm(&mut g, P0, "Gravecrawler");
    wipe(&mut g, P1, "dmg13", "Blasphemous Act");
    assert_eq!(spawns(&g, P0), 2);
}

#[test]
fn a_wipe_does_not_kill_the_spawns_it_makes() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    wipe(&mut g, P1, "destroy", "Damnation");
    assert_eq!(spawns(&g, P0), 1, "the Spawn is created after the creatures died");
}

fn pawn_questions(h: &ScriptHuman) -> usize {
    h.asked_kind("choose").iter().filter(|r| r.prompt.contains("Pawn of Ulamog")).count()
}

#[test]
fn a_person_is_asked_once_per_pawn_trigger() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let c = perm(&mut g, P0, "Gravecrawler");
    let h = person(&mut g, |_| None);
    kill(&mut g, c);
    assert_eq!(pawn_questions(&h), 1);
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    perm(&mut g, P0, PAWN);
    let c = perm(&mut g, P0, "Gravecrawler");
    let h = person(&mut g, |_| None);
    kill(&mut g, c);
    assert_eq!(pawn_questions(&h), 2, "one question for each Pawn's trigger");
    assert_eq!(spawns(&g, P0), 2);
}

#[test]
fn the_pawns_own_death_asks_once() {
    let mut g = tbl();
    let p = perm(&mut g, P0, PAWN);
    let h = person(&mut g, |_| None);
    kill(&mut g, p);
    assert_eq!(pawn_questions(&h), 1);
    assert_eq!(spawns(&g, P0), 1);
}

#[test]
fn elesh_norn_doubles_enters_only_not_dies_triggers() {
    let mut g = tbl();
    perm(&mut g, P0, ELESH);
    let p = perm(&mut g, P0, PAWN);
    let c = perm(&mut g, P0, "Gravecrawler");
    kill(&mut g, c);
    assert_eq!(spawns(&g, P0), 1, "a dying creature is not an entering permanent");
    kill(&mut g, p);
    assert_eq!(spawns(&g, P0), 2);
}

#[test]
fn the_pawn_exiled_or_bounced_makes_no_spawn() {
    let mut g = tbl();
    let a = perm(&mut g, P0, PAWN);
    zones::bounce(&mut g, a).unwrap();
    let b = perm(&mut g, P0, PAWN);
    zones::exile_perm(&mut g, b).unwrap();
    assert_eq!(spawns(&g, P0), 0);
}

#[test]
fn a_token_copy_of_the_pawn_dying_makes_a_spawn() {
    // "this creature ... dies": a token copy is still a Pawn of Ulamog when it dies
    let mut g = tbl();
    let p = perm(&mut g, P0, PAWN);
    let t = zones::token_copy_of(&mut g, P0, p, &[]).unwrap()[0];
    kill(&mut g, t);
    assert_eq!(spawns(&g, P0), 1, "the token Pawn's own trigger; the other Pawn does not trigger for a token");
}

#[test]
fn the_pawn_with_undying_makes_a_spawn_each_time_it_dies() {
    let mut g = tbl();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let p = perm(&mut g, P0, PAWN);
    kill(&mut g, p);
    assert_eq!(spawns(&g, P0), 1);
    let back = perms_named(&g, P0, PAWN);
    assert_eq!(back.len(), 1, "undying: back with a +1/+1 counter");
    kill(&mut g, back[0]);
    assert_eq!(spawns(&g, P0), 2, "second death: no undying (it has a counter), another Spawn");
    assert!(perms_named(&g, P0, PAWN).is_empty());
}

#[test]
fn marchesas_return_makes_no_second_spawn() {
    let mut g = tbl();
    perm(&mut g, P0, "Marchesa, the Black Rose");
    let p = perm(&mut g, P0, PAWN);
    g.perm_mut(p).plus = 1;
    kill(&mut g, p);
    assert_eq!(spawns(&g, P0), 1);
    turn::end_step(&mut g, P1).unwrap();
    assert_eq!(perms_named(&g, P0, PAWN).len(), 1, "returned");
    assert_eq!(spawns(&g, P0), 1, "entering makes no Spawn");
}

#[test]
fn teysa_karlov_doubles_the_pawns_dies_trigger() {
    if !has_card(&tbl(), "Teysa Karlov") {
        return;
    }
    let mut g = tbl();
    perm(&mut g, P0, "Teysa Karlov");
    perm(&mut g, P0, PAWN);
    let c = perm(&mut g, P0, "Gravecrawler");
    kill(&mut g, c);
    assert_eq!(spawns(&g, P0), 2, "a creature dying causes the Pawn to trigger an additional time");
}

#[test]
fn teysa_karlov_doubles_the_pawns_own_death_trigger() {
    if !has_card(&tbl(), "Teysa Karlov") {
        return;
    }
    let mut g = tbl();
    perm(&mut g, P0, "Teysa Karlov");
    let p = perm(&mut g, P0, PAWN);
    kill(&mut g, p);
    assert_eq!(spawns(&g, P0), 2);
}

#[test]
fn a_stolen_pawn_pays_off_for_its_new_controller_only() {
    let mut g = tbl();
    let p = perm(&mut g, P0, PAWN);
    assert!(control::gain_control(&mut g, P1, p, Duration::Permanent));
    let mine = perm(&mut g, P0, "Gravecrawler");
    kill(&mut g, mine);
    assert_eq!((spawns(&g, P0), spawns(&g, P1)), (0, 0), "P1 does not control the dying creature");
    let theirs = perm(&mut g, P1, "Serra Angel");
    kill(&mut g, theirs);
    assert_eq!((spawns(&g, P0), spawns(&g, P1)), (0, 1));
}

#[test]
fn a_creature_stolen_from_the_pawns_owner_does_not_pay_off_when_it_dies() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let c = perm(&mut g, P0, "Gravecrawler");
    assert!(control::gain_control(&mut g, P1, c, Duration::Permanent));
    kill(&mut g, c);
    assert_eq!(spawns(&g, P0), 0, "P0 did not control it as it died");
    assert_eq!(spawns(&g, P1), 0);
}

#[test]
fn the_spawn_sacrifice_does_not_pay_off_the_pawn() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let p = perm(&mut g, P0, "Gravecrawler");
    kill(&mut g, p);
    let s: Vec<PermId> = g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).ttypes.contains(&"spawn")).collect();
    assert_eq!(s.len(), 1);
    zones::die(&mut g, s[0], "sac").unwrap();
    assert_eq!(spawns(&g, P0), 0, "a token creature dying makes no Spawn");
}

#[test]
fn carrier_thrall_with_the_pawn_makes_a_scion_and_a_spawn() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let t = perm(&mut g, P0, "Carrier Thrall");
    kill(&mut g, t);
    assert_eq!(spawns(&g, P0), 1);
    let scions = g.player(P0).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).ttypes.contains(&"scion")).count();
    assert_eq!(scions, 1);
}

/// the engine does not play the Altar line (named gap), but a board that holds all of it must not hang or panic
#[test]
fn the_pawn_gravecrawler_altar_blood_artist_board_runs_a_turn_without_looping() {
    let mut g = tbl();
    for n in [PAWN, "Gravecrawler", "Phyrexian Altar", "Blood Artist"] {
        perm(&mut g, P0, n);
    }
    lands(&mut g, P0, "Swamp", 4, false);
    perm(&mut g, P0, "Carrier Thrall");
    turn::take_turn(&mut g, P0).unwrap();
    assert!(g.player(P0).alive);
}

#[test]
fn whole_games_with_the_emet_selch_deck_finish() {
    for seed in [3u64, 5, 8, 13] {
        let g = play(&["emet_selch_retired", "yshtola", "sauron"], seed, false);
        assert!(g.players.iter().any(|p| p.alive), "seed {seed}");
    }
}

// ====================================================================== Darksteel Forge plan row
fn kd() -> Game {
    table(&["jin_gitaxias", "emet_selch_retired", "seph"])
}

fn karn_out(g: &mut Game) -> PermId {
    let cmd = g.player(P0).cmd;
    let m = zones::enter(g, P0, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    g.player_mut(P0).cmd_in_zone = false;
    m
}

#[test]
#[ignore = "the 2026-12-20 Jin-Gitaxias rebuild removed the Darksteel Forge row (and the Forge) from the jin_gitaxias plan; re-pin it if the Forge row returns (open for JD)"]
fn the_forge_bonus_is_ten_only_with_the_commander_on_the_battlefield() {
    let mut g = kd();
    let forge = card(&g, "Darksteel Forge");
    assert_eq!(plan_data::prio_add(&g, P0, forge), 0.0, "Karn in the command zone");
    let k = karn_out(&mut g);
    assert_eq!(plan_data::prio_add(&g, P0, forge), 10.0);
    let other = card(&g, "Sol Ring");
    assert_eq!(plan_data::prio_add(&g, P0, other), 0.0, "only the Forge");
    kill(&mut g, k);
    g.player_mut(P0).cmd_in_zone = true;
    assert_eq!(plan_data::prio_add(&g, P0, forge), 0.0, "Karn gone again");
}

#[test]
#[ignore = "the 2026-12-20 Jin-Gitaxias rebuild removed the Darksteel Forge row (and the Forge) from the jin_gitaxias plan; re-pin it if the Forge row returns (open for JD)"]
fn the_forge_bonus_is_ten_on_top_of_a_positive_base() {
    let mut g = kd();
    let forge = card(&g, "Darksteel Forge");
    let base = sim_core::ai::pool::generic_prio(&g, P0, forge);
    assert!(base > 0, "the bonus only applies on a positive priority; base {base}");
    karn_out(&mut g);
    assert_eq!(sim_core::ai::pool::generic_prio(&g, P0, forge), base + 10);
}

#[test]
fn another_deck_gets_no_forge_bonus_even_with_a_commander_out() {
    let mut g = table(&["emet_selch_retired", "jin_gitaxias", "seph"]);
    let cmd = g.player(P0).cmd;
    let m = zones::enter(&mut g, P0, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    let forge = card(&g, "Darksteel Forge");
    assert_eq!(plan_data::prio_add(&g, P0, forge), 0.0);
    perm(&mut g, P0, "Karn, Legacy Reforged"); // a Karn of its own on the battlefield (the old hook's trigger)
    assert_eq!(plan_data::prio_add(&g, P0, forge), 0.0);
}

/// "commander-out" is "a commander of p's on the battlefield": an opponent's commander that p took control of is not p's
#[test]
#[ignore = "BUG (plan_data Atom::CmdOut reads `perm.is_cmd` of any permanent p controls): a stolen opponent's commander turns the jin_gitaxias Forge bonus on"]
fn a_stolen_commander_is_not_my_commander() {
    let mut g = kd();
    let theirs = g.player(P1).cmd;
    let m = zones::enter(&mut g, P1, theirs, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    assert!(control::gain_control(&mut g, P0, m, Duration::Permanent));
    let forge = card(&g, "Darksteel Forge");
    assert_eq!(plan_data::prio_add(&g, P0, forge), 0.0, "Karn is in my command zone");
}

#[test]
fn karn_out_then_blightsteel_then_forge_at_every_mana_count() {
    // Blightsteel costs 12: from 12 mana on the finisher comes first; below that the Forge is cast
    for n in 9..=13usize {
        let mut g = kd();
        Arc::make_mut(&mut g.settings).temp_scale = 0.0;
        g.player_mut(P0).turns = 6;
        g.round = 6;
        karn_out(&mut g);
        lands(&mut g, P0, "Mountain", n, false);
        let forge = hand(&mut g, P0, &["Darksteel Forge", "Blightsteel Colossus"])[0];
        brain::main(&mut g, P0, false).unwrap();
        let on = |g: &Game, nm: &str| !perms_named(g, P0, nm).is_empty();
        if n >= 12 {
            assert!(on(&g, "Blightsteel Colossus"), "{n} mana: the finisher first");
        } else {
            assert!(on(&g, "Darksteel Forge") && !g.player(P0).hand.contains(&forge), "{n} mana: the Forge is cast");
        }
    }
}

#[test]
fn karn_is_cast_before_the_forge_at_every_mana_count() {
    for n in 5..=14usize {
        let mut g = kd();
        set_commander(&mut g, P0, "Karn, Legacy Reforged"); // the jin_gitaxias deck's commander is Jin-Gitaxias since 2026-12-20
        Arc::make_mut(&mut g.settings).temp_scale = 0.0;
        g.player_mut(P0).turns = 6;
        g.round = 6;
        lands(&mut g, P0, "Mountain", n, false);
        let forge = hand(&mut g, P0, &["Darksteel Forge"])[0];
        brain::main(&mut g, P0, false).unwrap();
        let karn_on = g.player(P0).perms.iter().any(|&m| g.perm(m).on_bf && g.perm(m).is_cmd);
        assert!(karn_on, "{n} mana: Karn is cast");
        if n < 14 {
            assert!(g.player(P0).hand.contains(&forge), "{n} mana: Karn (5) and the Forge (9) do not both fit");
        }
    }
}

// ====================================================================== more
#[test]
fn hushbringer_stops_the_pawns_own_death_trigger_too() {
    let mut g = tbl();
    let p = perm(&mut g, P0, PAWN);
    perm(&mut g, P1, "Hushbringer");
    kill(&mut g, p);
    assert_eq!(spawns(&g, P0), 0);
}

#[test]
fn a_creature_spawn_is_colourless_and_the_pawn_is_not_a_token_maker_on_enter_for_a_copy() {
    // a token copy of the Pawn entering makes no Spawn either
    let mut g = tbl();
    let p = perm(&mut g, P0, PAWN);
    zones::token_copy_of(&mut g, P0, p, &[]).unwrap();
    assert_eq!(spawns(&g, P0), 0);
}

#[test]
fn the_export_change_leaves_mystic_remora_hand_tags_and_strips_the_pawns_token_tags() {
    // sources.rs: pool_remove_tags now spares only `want.main && hand_tagged`. Remora (hand-tagged, in a deck) keeps its
    // tags; Pawn (in a deck, not hand-tagged) loses `tok` and `tokp`
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("cards.json")).unwrap()).unwrap();
    let tags = |n: &str| {
        raw["cards"].as_array().unwrap().iter().find(|c| c["name"] == n).unwrap()["tags"].as_object().unwrap().clone()
    };
    let r = tags("Mystic Remora");
    assert!(r.contains_key("eng") && r.contains_key("remora"), "{r:?}");
    let p = tags(PAWN);
    assert!(!p.contains_key("tok") && !p.contains_key("tokp"), "{p:?}");
}

#[test]
fn attack_response_does_not_waste_unsummon_on_a_harmless_token_or_a_protected_attacker() {
    for (name, tok) in [("", true), ("Goblin Piledriver", false)] {
        let mut g = tbl();
        lands(&mut g, P0, "Island", 1, false);
        hand(&mut g, P0, &[UNSUMMON]);
        let a = if tok { token(&mut g, P1, 1) } else { perm(&mut g, P1, name) };
        g.active = Some(P1);
        g.perm_mut(a).tapped = true;
        g.atk_targets = vec![(a, P0)];
        g.in_combat = vec![a];
        assert!(!brain::attack_response(&mut g, P0, P1, &[a]).unwrap(), "{name:?}: not worth an Unsummon");
        assert!(g.perm(a).on_bf);
    }
}

#[test]
#[ignore = "the 2026-12-20 Jin-Gitaxias rebuild removed the Darksteel Forge row (and the Forge) from the jin_gitaxias plan; re-pin it if the Forge row returns (open for JD)"]
fn the_forge_bonus_applies_in_any_seat() {
    let mut g = table(&["emet_selch_retired", "yshtola", "jin_gitaxias"]);
    let cmd = g.player(P2).cmd;
    let m = zones::enter(&mut g, P2, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    let forge = card(&g, "Darksteel Forge");
    assert_eq!(plan_data::prio_add(&g, P2, forge), 10.0);
    assert_eq!(plan_data::prio_add(&g, P0, forge), 0.0, "the other seats do not get it");
}

#[test]
#[ignore = "BUG: same root as the Pawn wipe tests: Blood Artist, first on the board, sees only its own death under Damnation (1 life lost by the opponent, not 3); the engine kills a wipe's creatures one at a time"]
fn blood_artist_sees_every_creature_that_dies_with_it_in_a_wipe() {
    let mut g = tbl();
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P0, "Gravecrawler");
    perm(&mut g, P0, "Snapcaster Mage");
    let before = g.player(P1).life + g.player(P2).life;
    wipe(&mut g, P1, "destroy", "Damnation");
    let lost = before - (g.player(P1).life + g.player(P2).life);
    assert!(lost >= 3, "three creatures died with Blood Artist; target player loses 1 each: lost {lost}");
}
