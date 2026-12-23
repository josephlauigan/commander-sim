//! Adversarial tests of the shared-cause fixes (Skullclamp, token doublers, the drain loop, Humans, mana sinks, Isochron
//! Scepter, the Yawgmoth line, undying / persist). A test marked `#[ignore = "adv: ..., open"]` fails for a real defect.
//! A test that could hang or overflow the stack runs in a child process with a time limit (`bounded`).

use sim_core::ai::act::perform;
use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::{cast, chars, life, repl, stack, turn, values, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::{combos, common, t4};
use sim_core::settings::{AiMode, Profile};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";
const OJER: &str = "Ojer Taq, Deepest Foundation // Temple of Civilization";
const SCEPTER_LINE: &str = "Isochron Scepter + Dramatic Reversal";
const MONOLITH_LINE: &str = "Power Artifact / Rings of Brighthearth + Monolith";
const BOND_LINE: &str = "Sanguine Bond + Exquisite Blood";
const VITO_LINE: &str =
    "Vito / Enduring Tenacity / Sanguine Bond / Marauding Blight-Priest + Exquisite Blood / Bloodthirsty Conqueror";
const YAWG_LINE: &str = "Yawgmoth + undying loop + a death payoff";

fn loose(mut g: Game) -> Game {
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g
}

fn game_for(key: &str) -> Game {
    loose(table(&[key, KRAUM]))
}

fn game() -> Game {
    game_for("arzakon")
}

fn four_for(key: &str) -> Game {
    loose(table(&[key, KRAUM, "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"]))
}

fn four() -> Game {
    four_for("arzakon")
}

/// a person who passes priority and picks the first choice holding one of `want`, else the first
fn person(g: &mut Game, p: PlayerId, want: &'static [&'static str]) {
    let h = ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(want.iter().find_map(|w| r.choices.iter().position(|c| c.contains(w))).unwrap_or(0))
    });
    g.humans.add(p, Arc::new(h));
}

/// a person who casts their first card in hand at the `nth` priority prompt holding `at`, and aims it at `aim`
fn responder(g: &mut Game, p: PlayerId, at: &'static str, nth: usize, aim: &'static str) -> Arc<ScriptHuman> {
    let mut seen = 0;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if r.prompt.contains(at) {
                seen += 1;
                if seen == nth {
                    return Answer::Action(serde_json::json!({"do":"cast", "card":0}));
                }
            }
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(r.choices.iter().position(|c| c.contains(aim)).unwrap_or(0))
    }));
    g.humans.add(p, h.clone());
    h
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    for c in mana.chars() {
        g.player_mut(p).pool.add(c, 1);
    }
}

fn use_perm(g: &mut Game, p: PlayerId, m: PermId) -> Option<String> {
    let index = g.player(p).perms.iter().position(|&x| x == m).unwrap();
    human::apply(g, p, &serde_json::json!({"do":"use", "perm":index})).unwrap()
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).copied().filter(|&m| g.perm(m).name.contains(name)).collect()
}

fn n_tokens(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).token).count()
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    g.player_mut(p).library = names.iter().map(|n| card(g, n)).collect();
}

fn line_ready(g: &Game, p: PlayerId, line: &str) -> bool {
    (combos::all().iter().find(|c| c.name == line).unwrap().ready)(g, p).0
}

fn go(g: &mut Game, p: PlayerId, line: &str) -> bool {
    let i = combos::all().iter().position(|c| c.name == line).unwrap();
    let r = combos::attempt(g, p, i as i64).unwrap();
    settle(g);
    r
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

fn offered(g: &mut Game, p: PlayerId, label: &str) -> Option<sim_core::hooks::Opt> {
    brain::main_options(g, p, false).unwrap().into_iter().find(|o| o.label.contains(label))
}

fn hand_n(g: &Game, p: PlayerId) -> usize {
    g.player(p).hand.len()
}

/// run the test `name` in a child process: Err when it fails, crashes or takes longer than `secs`
fn bounded(name: &str, secs: u64) -> Result<(), String> {
    let mut c = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--include-ignored"])
        .env("ADV_FIX_SHARED_CHILD", name)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let t = Instant::now();
    loop {
        if let Some(s) = c.try_wait().unwrap() {
            return if s.success() { Ok(()) } else { Err(format!("{name}: {s} after {:?}", t.elapsed())) };
        }
        if t.elapsed() > Duration::from_secs(secs) {
            c.kill().unwrap();
            c.wait().unwrap();
            return Err(format!("{name}: still running after {secs} s"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// run f on a thread with the practice server's stack (crates/practice/src/session/mod.rs: 64 MB)
fn big_stack(f: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, f).unwrap().join().unwrap();
    });
}

fn in_child(name: &str) -> bool {
    std::env::var("ADV_FIX_SHARED_CHILD").is_ok_and(|v| v == name)
}

// ================================================================== 1. Skullclamp
fn clamp_on(g: &mut Game, p: PlayerId, m: PermId) -> PermId {
    let c = perm(g, p, "Skullclamp");
    g.perm_mut(c).attached = Some(m);
    c
}

#[test]
fn clamp_two_clamps_draw_four() {
    let mut g = game();
    let t = token(&mut g, P, 4);
    clamp_on(&mut g, P, t);
    clamp_on(&mut g, P, t);
    let n = hand_n(&g, P);
    zones::die(&mut g, t, "destroy").unwrap();
    settle(&mut g);
    assert_eq!(hand_n(&g, P), n + 4);
}

#[test]
fn clamp_controller_draws_when_the_creature_was_stolen() {
    let mut g = game();
    let t = token(&mut g, Q, 4);
    let c = clamp_on(&mut g, P, t);
    let (n, k) = (hand_n(&g, P), hand_n(&g, Q));
    zones::die(&mut g, t, "destroy").unwrap();
    settle(&mut g);
    assert_eq!((hand_n(&g, P), hand_n(&g, Q)), (n + 2, k));
    assert!(g.perm(c).on_bf);
}

#[test]
fn clamp_moves_and_only_the_second_creature_counts() {
    let mut g = game();
    person(&mut g, P, &[]);
    let a = token(&mut g, P, 4);
    let c = clamp_on(&mut g, P, a);
    let b = perm(&mut g, P, "Grave Titan");
    person(&mut g, P, &["Grave Titan"]);
    pool(&mut g, P, "C");
    assert_eq!(use_perm(&mut g, P, c), None);
    assert_eq!(g.perm(c).attached, Some(b));
    let n = hand_n(&g, P);
    zones::die(&mut g, a, "destroy").unwrap();
    settle(&mut g);
    assert_eq!(hand_n(&g, P), n, "the clamp had left it");
    zones::die(&mut g, b, "destroy").unwrap();
    settle(&mut g);
    assert_eq!(hand_n(&g, P), n + 2);
}

#[test]
fn clamp_kills_an_indestructible_x1() {
    let mut g = game();
    person(&mut g, P, &[]);
    let t = token(&mut g, P, 1);
    g.perm_mut(t).data.set(DataKey::Indestr, Val::Bool(true));
    let c = perm(&mut g, P, "Skullclamp");
    pool(&mut g, P, "C");
    let n = hand_n(&g, P);
    assert_eq!(use_perm(&mut g, P, c), None);
    assert!(!g.perm(t).on_bf, "toughness 0 is no destruction");
    assert_eq!(hand_n(&g, P), n + 2);
}

#[test]
fn clamp_draws_nothing_with_a_finality_counter_or_rest_in_peace_or_hushbringer() {
    for how in ["finality", "Rest in Peace", "Hushbringer"] {
        let mut g = game();
        let t = token(&mut g, P, 4);
        clamp_on(&mut g, P, t);
        if how == "finality" {
            g.perm_mut(t).data.set(DataKey::Finality, Val::Bool(true));
        } else {
            perm(&mut g, Q, how);
        }
        let n = hand_n(&g, P);
        zones::die(&mut g, t, "destroy").unwrap();
        settle(&mut g);
        assert_eq!(hand_n(&g, P), n, "{how}");
    }
}

#[test]
fn clamp_draws_for_a_commander_that_goes_to_the_command_zone() {
    let mut g = game();
    set_commander(&mut g, P, "Mikaeus, the Unhallowed");
    let c = card(&g, "Mikaeus, the Unhallowed");
    g.player_mut(P).cmd_in_zone = false;
    let m = zones::enter(&mut g, P, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    clamp_on(&mut g, P, m);
    let n = hand_n(&g, P);
    zones::die(&mut g, m, "destroy").unwrap();
    settle(&mut g);
    assert_eq!(hand_n(&g, P), n + 2);
}

#[test]
fn clamp_teysa_karlov_draws_four() {
    let mut g = game();
    perm(&mut g, P, "Teysa Karlov");
    let t = token(&mut g, P, 4);
    clamp_on(&mut g, P, t);
    let n = hand_n(&g, P);
    zones::die(&mut g, t, "destroy").unwrap();
    settle(&mut g);
    assert_eq!(hand_n(&g, P), n + 4);
}

#[test]
fn clamp_phased_or_blanked_draws_nothing() {
    for blank in [true, false] {
        let mut g = game();
        let t = token(&mut g, P, 4);
        let c = clamp_on(&mut g, P, t);
        g.perm_mut(c).neutered = blank;
        g.perm_mut(c).phased = !blank;
        let n = hand_n(&g, P);
        zones::die(&mut g, t, "destroy").unwrap();
        settle(&mut g);
        assert_eq!(hand_n(&g, P), n, "blank {blank}");
    }
}

#[test]
fn clamp_draws_nothing_for_a_permanent_that_is_no_creature_any_more() {
    let mut g = game();
    let t = perm(&mut g, P, "Enduring Tenacity");
    clamp_on(&mut g, P, t);
    g.perm_mut(t).data.set(DataKey::NotCreature, Val::Bool(true));
    let n = hand_n(&g, P);
    zones::die(&mut g, t, "destroy").unwrap();
    settle(&mut g);
    assert_eq!(hand_n(&g, P), n);
}

#[test]
fn clamp_draws_when_an_undying_creature_dies_and_returns() {
    let mut g = game();
    let w = perm(&mut g, P, "Young Wolf");
    let c = clamp_on(&mut g, P, w);
    let n = hand_n(&g, P);
    zones::die(&mut g, w, "sac").unwrap();
    settle(&mut g);
    assert_eq!(hand_n(&g, P), n + 2);
    assert_eq!(named(&g, P, "Young Wolf").len(), 1);
    assert!(g.perm(c).attached.is_none(), "the new object is not equipped");
}

fn clamp_and_disk(clamp_first: bool) -> i64 {
    let mut g = game();
    person(&mut g, P, &[]);
    let c = clamp_first.then(|| perm(&mut g, P, "Skullclamp"));
    let t = token(&mut g, P, 4);
    let c = c.unwrap_or_else(|| perm(&mut g, P, "Skullclamp"));
    g.perm_mut(c).attached = Some(t);
    let d = perm(&mut g, P, "Nevinyrral's Disk");
    g.perm_mut(d).tapped = false;
    pool(&mut g, P, "C");
    let n = hand_n(&g, P) as i64;
    assert_eq!(use_perm(&mut g, P, d), None);
    settle(&mut g);
    assert!(!g.perm(t).on_bf && !g.perm(c).on_bf, "both were destroyed");
    hand_n(&g, P) as i64 - n
}

#[test]
fn clamp_destroyed_together_with_its_creature_still_draws_creature_first() {
    assert_eq!(clamp_and_disk(false), 2);
}

#[test]
#[ignore = "adv: Skullclamp destroyed just before its creature in the same wipe draws nothing, open"]
fn clamp_destroyed_together_with_its_creature_still_draws_clamp_first() {
    assert_eq!(clamp_and_disk(true), 2);
}

#[test]
#[ignore = "adv: the AI clamps an X/1 to death under Rest in Peace or Hushbringer and draws nothing, open"]
fn ai_does_not_clamp_a_creature_to_death_for_nothing() {
    let mut bad = vec![];
    for stop in ["Rest in Peace", "Hushbringer"] {
        let mut g = game_for("lurrus");
        lands(&mut g, P, "Plains", 1, false);
        perm(&mut g, P, "Skullclamp");
        token(&mut g, P, 1);
        assert!(offered(&mut g, P, "Skullclamp").is_some(), "control");
        perm(&mut g, Q, stop);
        if offered(&mut g, P, "Skullclamp").is_some() {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "the X/1 is lost and nothing is drawn under {bad:?}");
}

#[test]
#[ignore = "adv: the AI clamps Blood Artist to death (older choice), open"]
fn ai_does_not_clamp_its_death_payoff() {
    // `common::is_payoff`: "a creature whose own presence is the point of the sacrifice engine: never fodder"
    let mut g = game_for("yawgmoth-mono-black-aristocrats");
    lands(&mut g, P, "Swamp", 1, false);
    perm(&mut g, P, "Skullclamp");
    let a = perm(&mut g, P, "Blood Artist");
    assert!(common::is_payoff(&g, a));
    if let Some(o) = offered(&mut g, P, "Skullclamp") {
        perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        settle(&mut g);
    }
    assert!(g.perm(a).on_bf, "Blood Artist was clamped to death for two cards");
}

#[test]
fn ai_does_not_clamp_the_only_payoff_of_its_ready_combo() {
    let mut g = game_for("yawgmoth-mono-black-aristocrats");
    lands(&mut g, P, "Swamp", 1, false);
    perm(&mut g, P, "Skullclamp");
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, P, "Blood Artist");
    let o = offered(&mut g, P, "Skullclamp");
    if let Some(o) = o {
        perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        settle(&mut g);
        // (Blood Artist sees its own death: with both halves out the kill starts the loop, which wins)
        assert!(g.over && g.winner == Some(P));
    }
}

#[test]
#[ignore = "adv: the AI never clamps an indestructible X/1, though toughness 0 kills it, open"]
fn ai_clamps_an_indestructible_x1() {
    let mut g = game_for("lurrus");
    lands(&mut g, P, "Plains", 1, false);
    perm(&mut g, P, "Skullclamp");
    let t = token(&mut g, P, 1);
    g.perm_mut(t).data.set(DataKey::Indestr, Val::Bool(true));
    assert!(offered(&mut g, P, "Skullclamp").is_some(), "it dies of the -1 and draws two");
}

#[test]
fn ai_does_not_move_the_clamp_without_a_reason() {
    let mut g = game_for("lurrus");
    lands(&mut g, P, "Plains", 6, false);
    perm(&mut g, P, "Skullclamp");
    token(&mut g, P, 2);
    token(&mut g, P, 2);
    let o = offered(&mut g, P, "Skullclamp").expect("onto a 2/2");
    assert!(perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    settle(&mut g);
    assert!(offered(&mut g, P, "Skullclamp").is_none(), "it stays where it is");
}

// ================================================================== 2. token doublers
#[test]
fn doublers_multiply_together() {
    for (names, want) in [
        (vec!["Mondrak, Glory Dominus", "Elspeth, Storm Slayer"], 4),
        (vec!["Mondrak, Glory Dominus", "Doubling Season"], 4),
        (vec!["Mondrak, Glory Dominus", "Elspeth, Storm Slayer", "Doubling Season", OJER], 24),
    ] {
        let mut g = game();
        for n in &names {
            perm(&mut g, P, n);
        }
        token(&mut g, P, 1);
        assert_eq!(n_tokens(&g, P), want, "{names:?}");
        token(&mut g, Q, 1);
        assert_eq!(n_tokens(&g, Q), 1, "only for their controller");
    }
}

#[test]
fn doublers_two_mondraks_quadruple_and_the_legend_rule_leaves_one() {
    let mut g = game();
    perm(&mut g, P, "Mondrak, Glory Dominus");
    perm(&mut g, P, "Mondrak, Glory Dominus");
    assert_eq!(repl::token_mult(&g, P), 4);
    life::check_state(&mut g).unwrap();
    assert_eq!(repl::token_mult(&g, P), 2);
}

#[test]
fn doublers_phased_or_blanked_do_nothing() {
    for name in ["Mondrak, Glory Dominus", "Elspeth, Storm Slayer", OJER] {
        for blank in [true, false] {
            let mut g = game();
            let m = perm(&mut g, P, name);
            g.perm_mut(m).neutered = blank;
            g.perm_mut(m).phased = !blank;
            token(&mut g, P, 1);
            assert_eq!(n_tokens(&g, P), 1, "{name} blank {blank}");
        }
    }
}

#[test]
fn doublers_stay_under_the_token_cap() {
    let mut g = game();
    for n in ["Mondrak, Glory Dominus", "Elspeth, Storm Slayer", "Doubling Season", OJER] {
        perm(&mut g, P, n);
    }
    zones::make_tokens(&mut g, P, zones::Tokens::new(u32::MAX, 1)).unwrap();
    assert_eq!(n_tokens(&g, P), zones::TOKEN_CAP);
}

#[test]
fn doublers_powerstones_and_clues_are_doubled_not_tripled() {
    let mut g = game();
    perm(&mut g, P, "Mondrak, Glory Dominus");
    perm(&mut g, P, OJER);
    common::make_powerstone(&mut g, P, 1, true).unwrap();
    assert_eq!(n_tokens(&g, P), 2);
    zones::make_artifact_tokens(&mut g, P, "Clue", 1).unwrap();
    assert_eq!(g.player(P).clues, 2);
}

#[test]
fn doublers_copy_tokens_are_doubled() {
    let mut g = game();
    let t = perm(&mut g, P, "Llanowar Elves");
    perm(&mut g, P, "Mondrak, Glory Dominus");
    perm(&mut g, P, OJER);
    zones::token_copy_of(&mut g, P, t, &[]).unwrap();
    assert_eq!(n_tokens(&g, P), 6);
}

#[test]
#[ignore = "adv: token copies made one at a time skip every doubler (the author's open question 1), open"]
fn doublers_kiki_jiki_copies_are_doubled() {
    let mut g = game();
    perm(&mut g, P, "Mondrak, Glory Dominus");
    let k = perm(&mut g, P, "Kiki-Jiki, Mirror Breaker");
    perm(&mut g, P, "Llanowar Elves");
    person(&mut g, P, &["Llanowar"]);
    assert_eq!(use_perm(&mut g, P, k), None);
    settle(&mut g);
    assert_eq!(n_tokens(&g, P), 2);
}

#[test]
fn mondrak_needs_two_others_and_counts_treasures() {
    let mut g = game();
    person(&mut g, P, &[]);
    let m = perm(&mut g, P, "Mondrak, Glory Dominus");
    perm(&mut g, P, "Sol Ring");
    pool(&mut g, P, "CWW");
    let has = |g: &mut Game| human::abilities_of(g, P, m).unwrap().iter().any(|a| a.0.contains("indestructible"));
    assert!(!has(&mut g), "Mondrak itself is not one of the two");
    g.player_mut(P).treasures = 1;
    assert!(has(&mut g), "a Treasure is an artifact");
}

#[test]
fn mondrak_a_treasure_pays_once() {
    let mut g = game();
    person(&mut g, P, &["Treasure"]);
    let m = perm(&mut g, P, "Mondrak, Glory Dominus");
    g.player_mut(P).treasures = 2;
    // no other mana: {1} can only come from a Treasure (2 life pays each {W/P}), and then one Treasure is left to sacrifice
    let _ = use_perm(&mut g, P, m);
    settle(&mut g);
    assert!(
        !values::indestructible(&g, m),
        "two Treasures paid {{1}} and were both sacrificed: {} left, life {}",
        g.player(P).treasures,
        g.player(P).life
    );
}

fn ojer_to_gy(g: &mut Game, m: PermId) {
    zones::die(g, m, "destroy").unwrap();
    settle(g);
}

#[test]
fn ojer_taq_returns_to_its_owner_and_a_token_copy_does_not() {
    let mut g = game();
    let o = perm(&mut g, P, OJER);
    g.perm_mut(o).orig = Q;
    ojer_to_gy(&mut g, o);
    assert_eq!(named(&g, Q, "Ojer Taq").len(), 1, "under its owner's control");
    assert!(named(&g, P, "Ojer Taq").is_empty());

    let mut g = game();
    let o = perm(&mut g, P, OJER);
    g.perm_mut(o).token = true;
    ojer_to_gy(&mut g, o);
    assert!(named(&g, P, "Ojer Taq").is_empty());
}

#[test]
fn ojer_taq_exiled_does_not_return_and_the_dying_land_stays_dead() {
    let mut g = game();
    let o = perm(&mut g, P, OJER);
    zones::exile_perm(&mut g, o).unwrap();
    settle(&mut g);
    assert!(named(&g, P, "Ojer Taq").is_empty());

    let mut g = game();
    let o = perm(&mut g, P, OJER);
    ojer_to_gy(&mut g, o);
    let l = named(&g, P, "Ojer Taq")[0];
    assert!(g.perm(l).tapped, "it returns tapped");
    turn::remove_land(&mut g, P, l, Some(zones::Zone::Gy));
    settle(&mut g);
    assert!(named(&g, P, "Ojer Taq").is_empty(), "a land that is destroyed does not return");
    assert!(g.player(P).gy.contains(&card(&g, OJER)));
}

#[test]
fn ojer_taq_transformed_back_dies_and_returns_again() {
    let mut g = game();
    let o = perm(&mut g, P, OJER);
    ojer_to_gy(&mut g, o);
    let t = named(&g, P, "Ojer Taq")[0];
    g.perm_mut(t).tapped = false;
    lands(&mut g, P, "Plains", 3, false);
    let st = g.turn_stamp();
    g.player_mut(P).atk_count = (Some(st), 2);
    assert!(offered(&mut g, P, "Temple of Civilization").is_none(), "two attackers are not enough");
    g.player_mut(P).atk_count = (Some(st), 3);
    let o = offered(&mut g, P, "Temple of Civilization").unwrap();
    perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
    settle(&mut g);
    assert!(g.is_creature(t) && g.perm(t).tapped);
    assert_eq!((values::epow(&g, t), values::etgh(&g, t)), (6, 6));
    ojer_to_gy(&mut g, t);
    let l = named(&g, P, "Ojer Taq");
    assert!(l.len() == 1 && g.player(P).lands.contains(&l[0]));
}

#[test]
#[ignore = "adv: Ojer Taq as a commander never returns as the Temple, open"]
fn ojer_taq_as_a_commander_may_return_as_the_temple() {
    let mut g = game();
    set_commander(&mut g, P, OJER);
    g.player_mut(P).cmd_in_zone = false;
    let o = perm(&mut g, P, OJER);
    g.perm_mut(o).is_cmd = true;
    person(&mut g, P, &["Temple", "battlefield", "graveyard"]);
    ojer_to_gy(&mut g, o);
    assert_eq!(named(&g, P, "Ojer Taq").len(), 1, "the trigger can return it from the graveyard");
}

#[test]
#[ignore = "adv: a dying clone of Ojer Taq returns a real one from the graveyard, open"]
fn ojer_taq_clone_does_not_return_the_real_one() {
    let mut g = game();
    perm(&mut g, Q, OJER);
    let i = perm(&mut g, P, "Phantasmal Image");
    let real = card(&g, OJER);
    assert_eq!(g.perm(i).cd, Some(real), "the Image copies Ojer Taq");
    g.player_mut(P).gy.push(real); // another Ojer Taq is already in the graveyard
    ojer_to_gy(&mut g, i);
    assert!(named(&g, P, "Ojer Taq").is_empty(), "\"return it\" is the Image, which can't transform");
    assert!(g.player(P).gy.contains(&real));
}

// ================================================================== 3. the drain loop
#[test]
fn loop_every_pair_kills_every_opponent() {
    for d in t4::DRAINERS {
        for f in ["Exquisite Blood", "Bloodthirsty Conqueror"] {
            for start in ["gain", "drain"] {
                let mut g = four();
                perm(&mut g, P, d);
                perm(&mut g, P, f);
                if start == "gain" {
                    life::gain(&mut g, P, 1).unwrap();
                } else {
                    life::lose_life(&mut g, R, 1, Some(P), "drain", None).unwrap();
                }
                settle(&mut g);
                assert!(g.over && g.winner == Some(P), "{d} + {f} from a {start}");
                assert!(g.player(P).life > 0);
            }
        }
    }
}

#[test]
fn loop_person_kills_every_opponent_in_the_order_they_name() {
    let mut g = four();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    let name = g.player(S).name;
    let h = ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        Answer::Pick(r.choices.iter().position(|c| c.contains(name)).unwrap_or(0))
    });
    g.humans.add(P, Arc::new(h));
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(g.over && g.winner == Some(P));
    assert_eq!(g.elim[0].0, S, "the named opponent dies first");
}

#[test]
fn loop_ten_thousand_life_dies_in_good_time() {
    for d in ["Marauding Blight-Priest", "Starscape Cleric", "South Wind Avatar", "Vito, Thorn of the Dusk Rose"] {
        let mut g = game();
        perm(&mut g, P, d);
        perm(&mut g, P, "Exquisite Blood");
        g.player_mut(Q).life = 10_000;
        let t = Instant::now();
        big_stack(|| {
            life::gain(&mut g, P, 1).unwrap();
            settle(&mut g);
        });
        assert!(g.winner == Some(P), "{d}");
        assert!(t.elapsed() < Duration::from_secs(20), "{d}: {:?}", t.elapsed());
    }
}

#[test]
fn child_loop_a_million_life_with_a_one_point_drain() {
    if !in_child("child_loop_a_million_life_with_a_one_point_drain") {
        return;
    }
    let mut g = game();
    perm(&mut g, P, "Marauding Blight-Priest");
    perm(&mut g, P, "Exquisite Blood");
    g.player_mut(Q).life = 1_000_000;
    big_stack(|| {
        life::gain(&mut g, P, 1).unwrap();
        settle(&mut g);
    });
    assert!(g.winner == Some(P));
}

#[test]
#[ignore = "adv: an each-opponent drain nests once per life point: stack overflow at a large life total, open"]
fn loop_a_million_life_with_a_one_point_drain() {
    bounded("child_loop_a_million_life_with_a_one_point_drain", 60).unwrap();
}

/// "each opponent loses 1 life" (Blight-Priest, Starscape Cleric, South Wind Avatar) with an opponent who can't lose and
/// is first in seat order: the loop runs inside that opponent's loss, and the others are never reached
#[test]
fn child_loop_each_opponent_drain_past_one_who_cannot_lose() {
    if !in_child("child_loop_each_opponent_drain_past_one_who_cannot_lose") {
        return;
    }
    let mut g = four();
    perm(&mut g, P, "Marauding Blight-Priest");
    perm(&mut g, P, "Bloodthirsty Conqueror");
    perm(&mut g, Q, "Herald of Eternal Dawn");
    big_stack(|| {
        life::gain(&mut g, P, 1).unwrap();
        settle(&mut g);
    });
    assert!(g.player(Q).alive && !g.player(R).alive && !g.player(S).alive);
}

#[test]
#[ignore = "adv: an each-opponent drain nests its loop: endless (stack overflow) past an opponent who can't lose, open"]
fn loop_each_opponent_drain_past_one_who_cannot_lose() {
    bounded("child_loop_each_opponent_drain_past_one_who_cannot_lose", 60).unwrap();
}

/// a person names the opponent who can't lose while another opponent can die
#[test]
fn child_loop_person_names_an_opponent_who_cannot_lose() {
    if !in_child("child_loop_person_names_an_opponent_who_cannot_lose") {
        return;
    }
    let mut g = four();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, Q, "Herald of Eternal Dawn");
    person(&mut g, P, &[]); // the first opponent: the one with the Herald
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(g.player(Q).alive);
}

#[test]
#[ignore = "adv: the named opponent can't lose while another can: the loop never ends, open"]
fn loop_person_names_an_opponent_who_cannot_lose() {
    bounded("child_loop_person_names_an_opponent_who_cannot_lose", 60).unwrap();
}

/// the only legal target can't lose; the opponents who can die have hexproof
#[test]
fn child_loop_ai_only_target_cannot_lose() {
    if !in_child("child_loop_ai_only_target_cannot_lose") {
        return;
    }
    let mut g = four();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, Q, "Herald of Eternal Dawn");
    perm(&mut g, R, "Shalai, Voice of Plenty");
    perm(&mut g, S, "Shalai, Voice of Plenty");
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(g.player(Q).alive && g.player(R).alive && g.player(S).alive);
}

#[test]
#[ignore = "adv: the only legal target can't lose while a hexproof opponent can: the loop never ends, open"]
fn loop_ai_only_target_cannot_lose() {
    bounded("child_loop_ai_only_target_cannot_lose", 60).unwrap();
}

#[test]
fn loop_hexproof_opponent_is_not_drained_by_a_targeted_drain() {
    for (d, dies) in [("Sanguine Bond", false), ("Marauding Blight-Priest", true)] {
        let mut g = game();
        perm(&mut g, P, d);
        perm(&mut g, P, "Exquisite Blood");
        perm(&mut g, Q, "Shalai, Voice of Plenty");
        life::gain(&mut g, P, 1).unwrap();
        settle(&mut g);
        assert_eq!(g.player(Q).alive, !dies, "{d}");
    }
}

#[test]
fn loop_stops_when_a_half_is_removed_in_response() {
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    let b = perm(&mut g, P, "Exquisite Blood");
    hand(&mut g, Q, &["Disenchant"]);
    g.player_mut(Q).hand.rotate_right(1);
    pool(&mut g, Q, "CW");
    let h = responder(&mut g, Q, "Sanguine Bond", 3, "Exquisite Blood");
    let life = g.player(Q).life;
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(!g.perm(b).on_bf, "{:?}", h.told());
    assert_eq!(g.player(Q).life, life - 3, "two drains, and the one on the stack");
}

#[test]
#[ignore = "adv: the one-hit shortcut is decided before responses and kills through a broken loop, open"]
fn loop_shortcut_does_not_kill_once_the_loop_is_broken() {
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    let b = perm(&mut g, P, "Exquisite Blood");
    hand(&mut g, Q, &["Disenchant"]);
    g.player_mut(Q).hand.rotate_right(1);
    pool(&mut g, Q, "CW");
    g.player_mut(Q).life = 1000;
    // the 21st drain: 40 steps are behind it
    responder(&mut g, Q, "Sanguine Bond", 21, "Exquisite Blood");
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(!g.perm(b).on_bf);
    assert!(g.player(Q).alive, "the drain on the stack is one life, and nothing follows it");
    assert_eq!(g.player(Q).life, 1000 - 21);
}

#[test]
fn loop_owner_whose_life_is_locked_has_no_loop() {
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    g.player_mut(P).life_locked = true;
    let life = g.player(Q).life;
    life::lose_life(&mut g, Q, 1, Some(P), "drain", None).unwrap();
    settle(&mut g);
    assert_eq!(g.player(Q).life, life - 1);
}

#[test]
fn loop_two_players_each_with_one() {
    let mut g = game();
    for p in [P, Q] {
        perm(&mut g, p, "Sanguine Bond");
        perm(&mut g, p, "Exquisite Blood");
    }
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(g.over && g.winner == Some(P), "Q gains nothing while P drains");
}

/// P's loop named Q and was broken; Q's own loop later that turn must still find P
#[test]
#[ignore = "adv: the opponent a person named is reused for another player's loop, which then does nothing, open"]
fn loop_named_target_is_not_carried_to_another_players_loop() {
    // control: the same loop of Q's in a turn in which P had none
    let mut g = game();
    person(&mut g, P, &[]);
    responder(&mut g, Q, "nothing", 1, "");
    perm(&mut g, Q, "Sanguine Bond");
    perm(&mut g, Q, "Exquisite Blood");
    life::gain(&mut g, Q, 1).unwrap();
    settle(&mut g);
    assert!(!g.player(P).alive, "control");

    let mut g = game();
    let bond = perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    person(&mut g, P, &[]);
    hand(&mut g, Q, &["Disenchant"]);
    g.player_mut(Q).hand.rotate_right(1);
    pool(&mut g, Q, "CW");
    responder(&mut g, Q, "Sanguine Bond", 3, "Sanguine Bond");
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(!g.perm(bond).on_bf && g.player(Q).alive);
    perm(&mut g, Q, "Sanguine Bond");
    perm(&mut g, Q, "Exquisite Blood");
    life::gain(&mut g, Q, 1).unwrap();
    settle(&mut g);
    assert!(!g.player(P).alive, "Q's loop kills P");
}

#[test]
fn loop_steps_do_not_change_a_lone_drain_later() {
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    let h = perm(&mut g, Q, "Herald of Eternal Dawn");
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(g.drain_loop.1 >= 40, "{:?}", g.drain_loop);
    let b = named(&g, P, "Exquisite Blood")[0];
    zones::leave(&mut g, b).unwrap();
    g.player_mut(Q).life = 40;
    zones::leave(&mut g, h).unwrap();
    let life = g.player(Q).life;
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert_eq!(g.player(Q).life, life - 1, "a lone Bond is no loop, whatever the steps of the turn");
}

#[test]
fn loop_doubled_halves_end() {
    let mut g = four();
    for _ in 0..2 {
        perm(&mut g, P, "Sanguine Bond");
        perm(&mut g, P, "Exquisite Blood");
    }
    perm(&mut g, P, "Marauding Blight-Priest");
    perm(&mut g, Q, "Herald of Eternal Dawn");
    g.player_mut(R).life_locked = true;
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(g.player(Q).alive && g.player(R).alive && !g.player(S).alive);
}

// ------------------------------------------------------------------ the AI's line
/// the line is not ready, or it wins
fn ready_means_win(mut g: Game, line: &str) -> bool {
    if !line_ready(&g, P, line) {
        return true;
    }
    go(&mut g, P, line);
    g.over && g.winner == Some(P)
}

#[test]
fn line_starters_really_win() {
    for start in ["ballista", "gary", "bombardment", "artist"] {
        let mut g = game_for("yawgmoth-mono-black-aristocrats");
        lands(&mut g, P, "Swamp", 6, false);
        perm(&mut g, P, "Sanguine Bond");
        perm(&mut g, P, "Exquisite Blood");
        match start {
            "ballista" => {
                let c = card(&g, "Walking Ballista");
                let e = zones::Enter { sick: false, plus: 1, ..Default::default() };
                zones::enter(&mut g, P, c, e).unwrap();
            }
            "gary" => {
                hand(&mut g, P, &["Gray Merchant of Asphodel"]);
            }
            "bombardment" => {
                perm(&mut g, P, "Goblin Bombardment");
                token(&mut g, P, 1);
            }
            _ => {
                perm(&mut g, P, "Blood Artist");
                perm(&mut g, P, "Ashnod's Altar");
                token(&mut g, P, 1);
            }
        }
        assert!(line_ready(&g, P, BOND_LINE), "{start}");
        assert!(ready_means_win(g, BOND_LINE), "{start}");
    }
}

#[test]
#[ignore = "adv: the drain line sacrifices one of its own halves to start (Goblin Bombardment), open"]
fn line_does_not_sacrifice_half_of_its_own_loop() {
    let mut g = game_for("yawgmoth-mono-black-aristocrats");
    perm(&mut g, P, "Vito, Thorn of the Dusk Rose");
    perm(&mut g, P, "Bloodthirsty Conqueror");
    perm(&mut g, P, "Goblin Bombardment");
    assert!(ready_means_win(g, VITO_LINE), "it threw a half of the loop at the opponent");
}

#[test]
#[ignore = "adv: the drain line sacrifices one of its own halves to start (altar), open"]
fn line_does_not_sacrifice_half_of_its_own_loop_to_an_altar() {
    let mut g = game_for("yawgmoth-mono-black-aristocrats");
    perm(&mut g, P, "Vito, Thorn of the Dusk Rose");
    perm(&mut g, P, "Bloodthirsty Conqueror");
    perm(&mut g, P, "Blood Artist");
    perm(&mut g, P, "Ashnod's Altar");
    assert!(ready_means_win(g, VITO_LINE), "it sacrificed a half of the loop");
}

#[test]
#[ignore = "adv: the AI's line leaves out Starscape Cleric and South Wind Avatar (older), open"]
fn line_knows_every_drain_of_the_loop() {
    let mut missing = vec![];
    for d in t4::DRAINERS {
        let mut g = game_for("yawgmoth-mono-black-aristocrats");
        lands(&mut g, P, "Swamp", 5, false);
        perm(&mut g, P, d);
        perm(&mut g, P, "Blood Artist");
        perm(&mut g, P, "Ashnod's Altar");
        token(&mut g, P, 1);
        hand(&mut g, P, &["Exquisite Blood"]);
        if !line_ready(&g, P, BOND_LINE) && !line_ready(&g, P, VITO_LINE) {
            missing.push(d);
        }
    }
    assert!(missing.is_empty(), "a win is missed with {missing:?}");
}

#[test]
#[ignore = "adv: the drain line starts a loop that can't target anyone, open"]
fn line_is_not_ready_when_the_only_opponent_has_hexproof() {
    let mut g = game_for("yawgmoth-mono-black-aristocrats");
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, P, "Goblin Bombardment");
    token(&mut g, P, 1);
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    assert!(ready_means_win(g, BOND_LINE), "Sanguine Bond can't target them");
}

#[test]
fn line_lifelink_attack_or_a_gain_land_starts_the_real_loop() {
    // no line is needed for these: the event itself runs the loop
    let mut g = game_for("yawgmoth-mono-black-aristocrats");
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    let t = token(&mut g, P, 2);
    g.perm_mut(t).lifelink = true;
    let l = life::has_lifelink(&g, t);
    life::lifelink(&mut g, t, l, 2).unwrap();
    settle(&mut g);
    assert!(g.winner == Some(P));
}

#[test]
fn line_ai_still_casts_the_second_half_with_a_lifelinker_out() {
    let mut g = game_for("yawgmoth-mono-black-aristocrats");
    lands(&mut g, P, "Swamp", 5, false);
    perm(&mut g, P, "Sanguine Bond");
    let t = token(&mut g, P, 2);
    g.perm_mut(t).lifelink = true;
    g.player_mut(P).hand.clear();
    hand(&mut g, P, &["Exquisite Blood"]);
    assert!(offered(&mut g, P, "Exquisite Blood").is_some(), "cast before combat, the lifelink attack wins");
}

// ================================================================== 4. Humans
#[test]
fn human_changelings_tokens_and_maskwood() {
    let mut g = game();
    let c = perm(&mut g, P, "Changeling Outcast");
    assert!(chars::is_human_creature(&g, c));
    let elf = perm(&mut g, P, "Llanowar Elves");
    assert!(!chars::is_human_creature(&g, elf));
    let spec = zones::Tokens { types: vec!["human"], ..zones::Tokens::new(1, 1) };
    let t = zones::make_tokens(&mut g, P, spec).unwrap()[0];
    assert!(chars::is_human_creature(&g, t));
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    assert_eq!(values::epow(&g, t), 1, "a Human token is not pumped");
    perm(&mut g, P, "Maskwood Nexus");
    assert!(chars::is_human_creature(&g, elf));
}

#[test]
#[ignore = "adv: an Elk from Kenrith's Transformation still counts as a Human, open"]
fn human_that_became_an_elk_is_no_human() {
    let mut bad = vec![];
    for tagged in ["Drannith Magistrate", "Priest of Gix"] {
        let mut g = game();
        let m = perm(&mut g, P, tagged);
        assert!(chars::is_human_creature(&g, m), "{tagged}");
        let c = hand(&mut g, Q, &["Kenrith's Transformation"])[0];
        cast::cast_card(&mut g, Q, c, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
        settle(&mut g);
        assert_eq!(g.perm(m).pow, 3, "{tagged} is a 3/3 Elk");
        perm(&mut g, P, "Mikaeus, the Unhallowed");
        if values::epow(&g, m) != 4 {
            bad.push((tagged, values::epow(&g, m)));
        }
    }
    assert!(bad.is_empty(), "a 3/3 Elk is pumped to 4 by Mikaeus: {bad:?}");
}

#[test]
#[ignore = "adv: a face-down creature still counts as a Human, open"]
fn human_face_down_is_no_human() {
    let mut g = game();
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    let c = take(&mut g, P, "Whipcorder"); // a Human Soldier with morph
    let m = sim_core::impls::galadriel::enter_face_down(&mut g, P, c).unwrap();
    assert_eq!(values::epow(&g, m), 3, "a face-down 2/2 has no creature types, so Mikaeus pumps it");
}

#[test]
fn human_copy_of_a_human_is_one() {
    let mut g = game();
    let m = perm(&mut g, P, "Drannith Magistrate");
    let t = zones::token_copy_of(&mut g, P, m, &[]).unwrap()[0];
    assert!(chars::is_human_creature(&g, t));
}

// ================================================================== 5. mana sinks
fn rings(g: &mut Game, islands: usize) {
    perm(g, P, "Rings of Brighthearth");
    perm(g, P, "Basalt Monolith");
    lands(g, P, "Island", islands, false);
    library(g, P, &["Island"; 10]);
}

#[test]
#[ignore = "adv: the blue mana for the sink is the mana that starts the loop, open"]
fn sink_stroke_needs_blue_mana_left_after_the_first_loop() {
    // Rings + Basalt start with Basalt's three and two more: both Islands go into the first loop
    let mut g = game_for("jin_gitaxias");
    rings(&mut g, 3);
    hand(&mut g, P, &["Stroke of Genius"]);
    assert!(line_ready(&g, P, MONOLITH_LINE), "control: the third Island pays for it");
    let mut g = game_for("jin_gitaxias");
    rings(&mut g, 2);
    hand(&mut g, P, &["Stroke of Genius"]);
    assert!(!line_ready(&g, P, MONOLITH_LINE), "no blue mana is left for Stroke of Genius");
}

#[test]
#[ignore = "adv: Stroke of Genius counted as a win against hexproof, can't-lose, our own Narset or Notion Thief, open"]
fn sink_stroke_cannot_make_a_protected_opponent_draw() {
    let mut bad = vec![];
    for (who, stop) in [
        (Q, "Shalai, Voice of Plenty"), // hexproof: no target
        (Q, "Herald of Eternal Dawn"),  // can't lose
        (P, "Narset, Parter of Veils"), // our own Narset: they draw one card
        (P, "Notion Thief"),            // our own Thief: we draw instead
    ] {
        let mut g = game_for("jin_gitaxias");
        rings(&mut g, 5);
        hand(&mut g, P, &["Stroke of Genius"]);
        assert!(line_ready(&g, P, MONOLITH_LINE), "control");
        perm(&mut g, who, stop);
        if line_ready(&g, P, MONOLITH_LINE) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "Stroke of Genius does not win against {bad:?}");
}

#[test]
#[ignore = "adv: Staff and Stroke counted as drawing the library under Narset or Notion Thief, open"]
fn sink_staff_and_stroke_cannot_draw_past_a_draw_stopper() {
    let mut bad = vec![];
    for sink in ["Staff of Domination", "Stroke of Genius"] {
        for stop in ["Narset, Parter of Veils", "Notion Thief"] {
            let mut g = four_for("jin_gitaxias");
            rings(&mut g, 5);
            library(&mut g, P, &["Walking Ballista", "Island", "Island", "Island"]); // the bottom card
            if sink == "Staff of Domination" {
                perm(&mut g, P, sink);
            } else {
                hand(&mut g, P, &[sink]);
            }
            assert!(line_ready(&g, P, MONOLITH_LINE), "control {sink}");
            perm(&mut g, Q, stop);
            if line_ready(&g, P, MONOLITH_LINE) {
                bad.push((sink, stop));
            }
        }
    }
    assert!(bad.is_empty(), "the library can't be drawn: {bad:?}");
}

#[test]
#[ignore = "adv: Walking Ballista counted as a win against prevented damage (older), open"]
fn sink_ballista_does_nothing_to_an_opponent_whose_damage_is_prevented() {
    let mut g = game_for("jin_gitaxias");
    rings(&mut g, 5);
    perm(&mut g, Q, "Solitary Confinement");
    hand(&mut g, P, &["Walking Ballista"]);
    assert!(!line_ready(&g, P, MONOLITH_LINE), "shroud, and all damage to them is prevented");
}

#[test]
#[ignore = "adv: the Gravecrawler line ignores a one-spell lock (older), open"]
fn gravecrawler_loop_is_no_loop_under_a_one_spell_lock() {
    let line = "Gravecrawler + Phyrexian Altar + a Zombie + a death payoff";
    let mut g = game_for("yawgmoth-mono-black-aristocrats");
    for n in ["Gravecrawler", "Phyrexian Altar", "Butcher Ghoul", "Blood Artist"] {
        perm(&mut g, P, n);
    }
    assert!(line_ready(&g, P, line), "control");
    perm(&mut g, Q, "Rule of Law");
    assert!(!line_ready(&g, P, line), "Gravecrawler is cast each time");
}

#[test]
#[ignore = "adv: Staff from hand and the finisher are two spells under Rule of Law, open"]
fn sink_staff_from_hand_and_the_ballista_are_two_spells() {
    let mut g = game_for("jin_gitaxias");
    rings(&mut g, 5);
    library(&mut g, P, &["Walking Ballista", "Island"]);
    hand(&mut g, P, &["Staff of Domination"]);
    assert!(line_ready(&g, P, MONOLITH_LINE), "control");
    perm(&mut g, Q, "Rule of Law");
    assert!(!line_ready(&g, P, MONOLITH_LINE), "Rule of Law allows one of the two");
}

#[test]
fn sink_staff_with_the_oracle_in_hand_library_or_graveyard() {
    let mut g = game_for("jin_gitaxias");
    rings(&mut g, 5);
    perm(&mut g, P, "Staff of Domination");
    g.player_mut(P).hand.clear();
    let o = card(&g, "Thassa's Oracle");
    g.player_mut(P).gy.push(o);
    assert!(!line_ready(&g, P, MONOLITH_LINE), "in the graveyard");
    g.player_mut(P).hand.push(o);
    assert!(line_ready(&g, P, MONOLITH_LINE), "in hand");
    g.player_mut(P).library.clear();
    assert!(line_ready(&g, P, MONOLITH_LINE), "in hand with an empty library");
}

#[test]
#[ignore = "adv: Rocket Launcher counted as a win against prevented damage, open"]
fn sink_launcher_does_nothing_to_an_opponent_whose_damage_is_prevented() {
    let mut g = game_for("jin_gitaxias");
    rings(&mut g, 5);
    perm(&mut g, P, "Rocket Launcher");
    assert!(line_ready(&g, P, MONOLITH_LINE), "control");
    perm(&mut g, Q, "Solitary Confinement");
    assert!(!line_ready(&g, P, MONOLITH_LINE), "shroud, and all damage to them is prevented");
}

#[test]
fn sink_launcher_stolen_this_turn_or_needled_is_not_ready() {
    let mut g = game_for("jin_gitaxias");
    rings(&mut g, 5);
    let r = perm(&mut g, Q, "Rocket Launcher");
    assert!(!line_ready(&g, P, MONOLITH_LINE), "an opponent's");
    assert!(sim_core::engine::control::steal(&mut g, P, r, sim_core::engine::control::Duration::Permanent).unwrap());
    assert!(g.player(P).perms.contains(&r));
    assert!(!line_ready(&g, P, MONOLITH_LINE), "gained control of this turn");
}

// ================================================================== 6. Isochron Scepter
fn scepter_with(g: &mut Game, imprint: &str) -> PermId {
    let s = perm(g, P, "Isochron Scepter");
    let c = take(g, P, imprint);
    g.player_mut(P).exile.push(c);
    g.perm_mut(s).data.set(DataKey::Imprint, Val::Card(c));
    s
}

fn scepter_ready_board() -> (Game, PermId) {
    let mut g = game_for("jin_gitaxias");
    let s = scepter_with(&mut g, "Dramatic Reversal");
    perm(&mut g, P, "Sol Ring");
    hand(&mut g, P, &["Walking Ballista"]);
    (g, s)
}

#[test]
fn scepter_needs_three_nonland_mana_and_an_imprint() {
    let (mut g, s) = scepter_ready_board();
    lands(&mut g, P, "Island", 5, false);
    assert!(!line_ready(&g, P, SCEPTER_LINE), "a Sol Ring alone only pays for the next activation");
    perm(&mut g, P, "Mind Stone");
    assert!(line_ready(&g, P, SCEPTER_LINE));
    g.perm_mut(s).data.remove(DataKey::Imprint);
    assert!(!line_ready(&g, P, SCEPTER_LINE), "nothing imprinted");
}

#[test]
#[ignore = "adv: the Scepter line ignores a one-spell lock (older), open"]
fn scepter_loop_is_no_loop_under_a_one_spell_lock() {
    let (mut g, _) = scepter_ready_board();
    perm(&mut g, P, "Mind Stone");
    assert!(line_ready(&g, P, SCEPTER_LINE), "control");
    perm(&mut g, Q, "Rule of Law");
    assert!(!line_ready(&g, P, SCEPTER_LINE), "each copy is a spell cast");
}

#[test]
#[ignore = "adv: a person's Scepter copy ignores cast locks (Rule of Law), open"]
fn scepter_person_can_cast_one_copy_under_rule_of_law() {
    let mut g = game();
    person(&mut g, P, &[]);
    let s = scepter_with(&mut g, "Dramatic Reversal");
    let ring = perm(&mut g, P, "Sol Ring");
    perm(&mut g, Q, "Rule of Law");
    pool(&mut g, P, "CCCC");
    let mut untaps = 0;
    for _ in 0..2 {
        g.perm_mut(ring).tapped = true;
        g.perm_mut(s).tapped = false;
        let _ = use_perm(&mut g, P, s);
        settle(&mut g);
        untaps += u32::from(!g.perm(ring).tapped);
    }
    assert_eq!(untaps, 1);
}

#[test]
#[ignore = "adv: a person's Scepter copy ignores cast locks (Drannith Magistrate), open"]
fn scepter_person_cannot_cast_the_copy_under_drannith_magistrate() {
    let mut g = game();
    person(&mut g, P, &[]);
    let s = scepter_with(&mut g, "Dramatic Reversal");
    let ring = perm(&mut g, P, "Sol Ring");
    perm(&mut g, Q, "Drannith Magistrate");
    pool(&mut g, P, "CC");
    g.perm_mut(ring).tapped = true;
    let _ = use_perm(&mut g, P, s);
    settle(&mut g);
    assert!(g.perm(ring).tapped, "the copy would be cast from exile");
}

#[test]
#[ignore = "adv: a Scepter copy hit by Memory Lapse becomes a card in the library, open"]
fn scepter_countered_copy_ceases_to_exist() {
    for ctr in ["Counterspell", "Memory Lapse"] {
        let mut g = game();
        person(&mut g, P, &[]);
        let s = scepter_with(&mut g, "Dramatic Reversal");
        let ring = perm(&mut g, P, "Sol Ring");
        pool(&mut g, P, "CC");
        g.perm_mut(ring).tapped = true;
        hand(&mut g, Q, &[ctr]);
        g.player_mut(Q).hand.rotate_right(1);
        pool(&mut g, Q, "UU");
        let h = responder(&mut g, Q, "casts Dramatic Reversal", 1, "Dramatic Reversal");
        let c = card(&g, "Dramatic Reversal");
        g.player_mut(P).library.retain(|&x| x != c);
        let _ = use_perm(&mut g, P, s);
        settle(&mut g);
        assert!(
            g.perm(ring).tapped,
            "{ctr} countered it: {:?}",
            h.asked().iter().map(|r| &r.prompt).collect::<Vec<_>>()
        );
        let pl = g.player(P);
        let n = |z: &[sim_core::ids::CardId]| z.iter().filter(|&&x| x == c).count();
        assert_eq!((n(&pl.gy), n(&pl.hand), n(&pl.library), n(&pl.exile)), (0, 0, 0, 1), "{ctr}");
    }
}

#[test]
fn scepter_mental_misstep_reads_the_copys_mana_value() {
    for (imprint, hit) in [("Dramatic Reversal", false), ("Swords to Plowshares", true)] {
        let mut g = game();
        let t = perm(&mut g, Q, "Grave Titan");
        person(&mut g, P, &["Grave Titan"]);
        let s = scepter_with(&mut g, imprint);
        let ring = perm(&mut g, P, "Sol Ring");
        g.perm_mut(ring).tapped = true;
        pool(&mut g, P, "CC");
        hand(&mut g, Q, &["Mental Misstep"]);
        g.player_mut(Q).hand.rotate_right(1);
        pool(&mut g, Q, "U");
        responder(&mut g, Q, imprint, 2, imprint);
        let _ = use_perm(&mut g, P, s);
        settle(&mut g);
        if hit {
            assert!(g.perm(t).on_bf, "the copy of Swords (mana value 1) was countered");
            assert!(!g.player(P).gy.contains(&card(&g, imprint)), "and ceased to exist");
        } else {
            assert!(!g.perm(ring).tapped, "Dramatic Reversal has mana value 2");
        }
    }
}

#[test]
fn scepter_reversal_leaves_lands_and_opponents_tapped() {
    let mut g = game();
    person(&mut g, P, &[]);
    let s = scepter_with(&mut g, "Dramatic Reversal");
    let mine = perm(&mut g, P, "Llanowar Elves");
    let theirs = perm(&mut g, Q, "Llanowar Elves");
    let phased = perm(&mut g, P, "Mind Stone");
    let land = lands(&mut g, P, "Island", 1, true)[0];
    for m in [mine, theirs, phased] {
        g.perm_mut(m).tapped = true;
    }
    g.perm_mut(phased).phased = true;
    pool(&mut g, P, "CC");
    assert_eq!(use_perm(&mut g, P, s), None);
    settle(&mut g);
    let t = |m: PermId| g.perm(m).tapped;
    assert_eq!((t(mine), t(theirs), t(phased), t(land)), (false, true, true, true));
}

// ================================================================== 7. the Yawgmoth line
fn yawg(g: &mut Game, loopers: &[&str], payoffs: &[&str], lib: usize) {
    perm(g, P, "Yawgmoth, Thran Physician");
    for n in loopers.iter().chain(payoffs) {
        perm(g, P, n);
    }
    let c = card(g, "Swamp");
    g.player_mut(P).library = vec![c; lib];
}

#[test]
fn yawg_blood_artist_exact_library() {
    // one drain a card, and one more sacrifice after the last card
    for (lib, want) in [(38, false), (39, true)] {
        let mut g = game();
        g.player_mut(Q).life = 40;
        yawg(&mut g, &["Butcher Ghoul", "Young Wolf"], &["Blood Artist"], lib);
        assert_eq!(line_ready(&g, P, YAWG_LINE), want, "library {lib}");
    }
}

#[test]
fn yawg_a_payoff_with_no_life_gain_is_bounded_by_life() {
    for (life, want) in [(40, false), (41, true)] {
        let mut g = game();
        g.player_mut(Q).life = 40;
        g.player_mut(P).life = life;
        yawg(&mut g, &["Butcher Ghoul", "Young Wolf"], &["Poison-Tip Archer"], 200);
        assert_eq!(line_ready(&g, P, YAWG_LINE), want, "life {life}");
    }
}

#[test]
fn yawg_geralfs_messenger_exact_library() {
    // every other sacrifice returns the Messenger for 2: 40 life take 39 sacrifices, the last after the 38th card
    for (lib, want) in [(37, false), (38, true)] {
        let mut g = game();
        g.player_mut(Q).life = 40;
        g.player_mut(P).life = 40;
        yawg(&mut g, &["Geralf's Messenger", "Butcher Ghoul"], &[], lib);
        g.player_mut(Q).life = 40; // the Messenger's first enters trigger
        assert_eq!(line_ready(&g, P, YAWG_LINE), want, "library {lib}");
    }
}

#[test]
#[ignore = "adv: yawg_kills counts a looper's own death for an \"another creature\" payoff, open"]
fn yawg_another_creature_payoff_that_is_a_looper_drains_half_the_time() {
    // under Mikaeus the Archer is one of the two creatures: "whenever another creature dies" misses its own death
    let mut g = game();
    g.player_mut(Q).life = 40;
    g.player_mut(P).life = 60;
    yawg(&mut g, &["Mikaeus, the Unhallowed", "Butcher Ghoul"], &["Poison-Tip Archer"], 200);
    assert!(!line_ready(&g, P, YAWG_LINE), "59 sacrifices, the Archer sees 30 of them");
}

#[test]
#[ignore = "adv: yawg_kills lets a targeted drain hit a hexproof opponent, open"]
fn yawg_blood_artist_cannot_target_a_hexproof_opponent() {
    let mut g = game();
    yawg(&mut g, &["Butcher Ghoul", "Young Wolf"], &["Blood Artist"], 200);
    assert!(line_ready(&g, P, YAWG_LINE), "control");
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    assert!(!line_ready(&g, P, YAWG_LINE), "\"target player\"");
}

#[test]
fn yawg_humans_are_no_loopers_under_mikaeus() {
    let mut g = game();
    yawg(
        &mut g,
        &["Mikaeus, the Unhallowed", "Priest of Gix", "Drannith Magistrate"],
        &["Bastion of Remembrance"],
        200,
    );
    assert!(!line_ready(&g, P, YAWG_LINE));
}

#[test]
#[ignore = "adv: the Yawgmoth line ignores Cursed Totem (older), open"]
fn yawg_needs_his_ability() {
    let mut g = game();
    yawg(&mut g, &["Butcher Ghoul", "Young Wolf"], &["Bastion of Remembrance"], 200);
    assert!(line_ready(&g, P, YAWG_LINE), "control");
    perm(&mut g, Q, "Cursed Totem");
    assert!(!line_ready(&g, P, YAWG_LINE));
}

// ================================================================== 8. undying and persist
#[test]
fn undying_a_token_does_not_return_and_a_commander_does() {
    let mut g = game();
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    let t = token(&mut g, P, 2);
    zones::die(&mut g, t, "sac").unwrap();
    settle(&mut g);
    assert_eq!(n_tokens(&g, P), 0);
}

#[test]
#[ignore = "adv: a stolen creature with undying does not return to its owner (older), open"]
fn undying_a_stolen_creature_returns_to_its_owner() {
    let mut g = game();
    let w = perm(&mut g, P, "Young Wolf");
    g.perm_mut(w).orig = Q;
    zones::die(&mut g, w, "sac").unwrap();
    settle(&mut g);
    assert_eq!(named(&g, Q, "Young Wolf").len(), 1);
}

#[test]
#[ignore = "adv: undying is lost when Mikaeus leaves first in the same wipe (older), open"]
fn undying_mikaeus_dying_in_the_same_wipe_still_gives_it() {
    let mut g = game();
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    perm(&mut g, P, "Llanowar Elves");
    let c = hand(&mut g, Q, &["Day of Judgment"])[0];
    cast::cast_card(&mut g, Q, c, "hand", Ctx::default()).unwrap();
    settle(&mut g);
    assert!(named(&g, P, "Mikaeus").is_empty());
    assert_eq!(named(&g, P, "Llanowar Elves").len(), 1, "it had undying as it died");
}

#[test]
fn undying_and_persist_together_loop_and_read_the_net_counter() {
    // Kitchen Finks under Mikaeus: undying with no +1/+1 counter, persist with one
    let mut g = game_for("mikaeus");
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    perm(&mut g, P, "Kitchen Finks");
    for i in 0..6 {
        let f = named(&g, P, "Kitchen Finks");
        assert_eq!(f.len(), 1, "return {i}");
        let plus = g.perm(f[0]).plus;
        zones::die(&mut g, f[0], "sac").unwrap();
        settle(&mut g);
        let f = named(&g, P, "Kitchen Finks");
        assert_eq!(f.len(), 1);
        assert_eq!(g.perm(f[0]).plus, if plus > 0 { -1 } else { 1 }, "return {i}");
    }
}

/// under Solemnity undying puts no counter on it, and an opposing Elesh Norn leaves it with no toughness: it returns for
/// ever, for the AI as for a person. The return cap is the guard
#[test]
fn child_undying_from_mikaeus_without_end() {
    if !in_child("child_undying_from_mikaeus_without_end") {
        return;
    }
    let mut g = game_for("mikaeus");
    perm(&mut g, P, "Solemnity");
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    perm(&mut g, Q, "Elesh Norn, Grand Cenobite");
    big_stack(|| {
        perm(&mut g, P, "Llanowar Elves");
        settle(&mut g);
    });
    assert!(named(&g, P, "Llanowar Elves").is_empty());
}

#[test]
#[ignore = "adv: undying from Mikaeus has no return cap: endless for the AI too, open"]
fn undying_from_mikaeus_without_end_stops() {
    bounded("child_undying_from_mikaeus_without_end", 60).unwrap();
}

/// whole AI turns with a free sacrifice outlet and a creature that always returns
#[test]
fn child_ai_turn_with_a_return_loop() {
    if !in_child("child_ai_turn_with_a_return_loop") {
        return;
    }
    for mode in [AiMode::Adaptive, AiMode::Lookahead] {
        for outlet in ["Viscera Seer", "Carrion Feeder", "Ashnod's Altar", "Goblin Bombardment"] {
            for extra in ["Blood Artist", "Skullclamp", "Swamp"] {
                let mut g = game_for("mikaeus");
                set_ai(&mut g, mode);
                lands(&mut g, P, "Swamp", 4, false);
                perm(&mut g, P, "Mikaeus, the Unhallowed");
                perm(&mut g, P, "Kitchen Finks");
                perm(&mut g, P, outlet);
                if extra != "Swamp" {
                    perm(&mut g, P, extra);
                }
                turn::take_turn(&mut g, P).unwrap();
            }
        }
    }
}

#[test]
fn undying_ai_turn_with_a_return_loop_ends() {
    bounded("child_ai_turn_with_a_return_loop", 120).unwrap();
}

/// whole AI turns, look-ahead on, with each of the changed pieces out
#[test]
fn child_ai_lookahead_turns() {
    if !in_child("child_ai_lookahead_turns") {
        return;
    }
    let boards: &[&[&str]] = &[
        &["Sanguine Bond", "Exquisite Blood", "Blood Artist", "Viscera Seer"],
        &["Vito, Thorn of the Dusk Rose", "Bloodthirsty Conqueror", "Goblin Bombardment"],
        &["Mondrak, Glory Dominus", OJER, "Doubling Season", "Skullclamp"],
        &["Rings of Brighthearth", "Basalt Monolith", "Staff of Domination", "Rocket Launcher"],
        &["Yawgmoth, Thran Physician", "Mikaeus, the Unhallowed", "Young Wolf", "Butcher Ghoul", "Blood Artist"],
    ];
    for b in boards {
        for protect in [false, true] {
            let mut g = four_for("yawgmoth-mono-black-aristocrats");
            set_ai(&mut g, AiMode::Lookahead);
            lands(&mut g, P, "Swamp", 6, false);
            for n in *b {
                perm(&mut g, P, n);
            }
            if protect {
                perm(&mut g, Q, "Herald of Eternal Dawn");
            }
            big_stack(|| turn::take_turn(&mut g, P).unwrap());
        }
    }
}

#[test]
fn ai_lookahead_turns_end() {
    bounded("child_ai_lookahead_turns", 240).unwrap();
}
