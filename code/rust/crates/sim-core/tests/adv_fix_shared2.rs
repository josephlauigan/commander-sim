//! Second adversarial round on the shared-cause fixes: the repairs of `tests/adv_fix_shared.rs`' defects, the same mistakes
//! on other cards and paths, and the wins the stricter lines may now miss. A test marked `#[ignore = "adv: ..., open"]` fails for a real defect.
//! A test that could hang or overflow the stack runs in a child process with a time limit (`bounded`).

use sim_core::ai::act::perform;
use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::{cast, chars, life, stack, turn, values, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{combos, t4};
use sim_core::settings::Profile;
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
        .env("ADV_FIX_SHARED2_CHILD", name)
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
    std::env::var("ADV_FIX_SHARED2_CHILD").is_ok_and(|v| v == name)
}

fn count(g: &Game, z: &[CardId], name: &str) -> usize {
    let c = card(g, name);
    z.iter().filter(|&&x| x == c).count()
}

/// put `name` onto the battlefield as an artifact creature with `plus` counters (Walking Ballista)
fn ballista(g: &mut Game, p: PlayerId, plus: i32) -> PermId {
    let c = card(g, "Walking Ballista");
    zones::enter(g, p, c, zones::Enter { sick: false, plus, ..Default::default() }).unwrap()
}

/// the line can be paid for and is offered as `combo_options` offers it
fn line_goes(g: &Game, p: PlayerId, line: &str) -> bool {
    combos::ready_to_go(g, p, combos::all().iter().position(|c| c.name == line).unwrap())
}

fn hand_only(g: &mut Game, p: PlayerId, names: &[&str]) {
    g.player_mut(p).hand.clear();
    hand(g, p, names);
}

fn cast_now(g: &mut Game, p: PlayerId, name: &str, target: Option<PermId>) {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx { target, ..Ctx::default() }).unwrap();
    settle(g);
}

// ================================================================== 1. the drain loop
/// a lone "whenever you gain life" drain is an ordinary trigger: n life each, once, and what it triggers happens
#[test]
fn lone_drains_drain_once_and_feed_other_triggers() {
    for d in t4::DRAINERS {
        let mut g = four();
        perm(&mut g, P, d);
        let lives: Vec<i32> = [Q, R, S].iter().map(|&q| g.player(q).life).collect();
        life::gain(&mut g, P, 3).unwrap();
        settle(&mut g);
        let lost: Vec<i32> = [Q, R, S].iter().zip(&lives).map(|(&q, l)| l - g.player(q).life).collect();
        let each = ["Marauding Blight-Priest", "Starscape Cleric", "South Wind Avatar"].contains(&d);
        if each {
            assert_eq!(lost, [1, 1, 1], "{d}");
        } else {
            assert_eq!(lost.iter().sum::<i32>(), 3, "{d}: {lost:?}");
            assert_eq!(lost.iter().filter(|&&x| x > 0).count(), 1, "{d}");
        }
        assert_eq!(g.drain_loop.1, 0, "{d} is no loop");
        assert!(g.trig_queue.is_empty());
    }
}

/// a lone feeder with an ordinary drain of three opponents: each loss is a trigger of its own
#[test]
fn lone_feeder_gains_for_each_loss() {
    for f in t4::FEEDERS {
        let mut g = four();
        perm(&mut g, P, f);
        let l = g.player(P).life;
        for q in [Q, R, S] {
            life::lose_life(&mut g, q, 2, Some(P), "drain", None).unwrap();
        }
        settle(&mut g);
        assert_eq!(g.player(P).life, l + 6, "{f}");
    }
}

/// two drains and no feeder: one gain, one drain of each
#[test]
fn two_lone_drains_each_happen_once() {
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Marauding Blight-Priest");
    perm(&mut g, P, "Starscape Cleric");
    let l = g.player(Q).life;
    life::gain(&mut g, P, 4).unwrap();
    settle(&mut g);
    assert_eq!(g.player(Q).life, l - 6);
}

/// the drained player's own "whenever you lose life" (Vilis) counts the life they lost
#[test]
fn lone_drain_triggers_that_count_life_lost_read_the_amount() {
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, Q, "Vilis, Broker of Blood");
    let n = hand_n(&g, Q);
    life::gain(&mut g, P, 3).unwrap();
    settle(&mut g);
    assert_eq!(hand_n(&g, Q), n + 3);
}

#[test]
fn lone_drain_is_doubled_by_bloodletter_once() {
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Bloodletter of Aclazotz");
    let l = g.player(Q).life;
    life::gain(&mut g, P, 3).unwrap();
    settle(&mut g);
    assert_eq!(g.player(Q).life, l - 6);
}

/// a dying drainer: Blight-Priest leaves in response, the ability still resolves (CR 113.7a)
#[test]
fn lone_drain_resolves_without_its_source() {
    let mut g = game();
    let b = perm(&mut g, P, "Sanguine Bond");
    hand(&mut g, Q, &["Disenchant"]);
    g.player_mut(Q).hand.rotate_right(1);
    pool(&mut g, Q, "CW");
    responder(&mut g, Q, "Sanguine Bond", 1, "Sanguine Bond");
    let l = g.player(Q).life;
    life::gain(&mut g, P, 3).unwrap();
    settle(&mut g);
    assert!(!g.perm(b).on_bf);
    assert_eq!(g.player(Q).life, l - 3);
}

#[test]
fn child_loop_two_players_both_locked_in() {
    if !in_child("child_loop_two_players_both_locked_in") {
        return;
    }
    // both have a loop, neither can lose, and a third player can: he dies and the table goes on
    let mut g = four();
    for p in [P, Q] {
        perm(&mut g, p, "Marauding Blight-Priest");
        perm(&mut g, p, "Sanguine Bond");
        perm(&mut g, p, "Exquisite Blood");
        perm(&mut g, p, "Bloodthirsty Conqueror");
        perm(&mut g, p, "Herald of Eternal Dawn");
    }
    big_stack(|| {
        life::gain(&mut g, P, 1).unwrap();
        settle(&mut g);
    });
    assert!(g.player(P).alive && g.player(Q).alive && !g.player(R).alive && !g.player(S).alive);
    assert!(g.trig_queue.is_empty());
}

#[test]
fn loop_two_players_both_locked_in() {
    bounded("child_loop_two_players_both_locked_in", 60).unwrap();
}

/// every drain and both feeders at once, with a Bloodletter, a Herald and a life-locked player
#[test]
fn child_loop_every_piece_at_once() {
    if !in_child("child_loop_every_piece_at_once") {
        return;
    }
    let mut g = four();
    for n in t4::DRAINERS.iter().chain(&t4::FEEDERS).chain(&["Bloodletter of Aclazotz", "Teysa Karlov"]) {
        perm(&mut g, P, n);
    }
    perm(&mut g, Q, "Herald of Eternal Dawn");
    g.player_mut(R).life_locked = true;
    g.player_mut(S).life = 1_000_000;
    big_stack(|| {
        life::gain(&mut g, P, 1).unwrap();
        settle(&mut g);
    });
    assert!(g.player(Q).alive && g.player(R).alive && !g.player(S).alive);
    assert!(g.trig_queue.is_empty());
}

#[test]
fn loop_every_piece_at_once() {
    bounded("child_loop_every_piece_at_once", 60).unwrap();
}

/// Phyrexian Unlife: life loss does not take that player out, the others die
#[test]
fn child_loop_past_phyrexian_unlife() {
    if !in_child("child_loop_past_phyrexian_unlife") {
        return;
    }
    let mut g = four();
    perm(&mut g, P, "Starscape Cleric");
    perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, R, "Phyrexian Unlife");
    big_stack(|| {
        life::gain(&mut g, P, 1).unwrap();
        settle(&mut g);
    });
    assert!(!g.player(Q).alive && g.player(R).alive && !g.player(S).alive);
}

#[test]
fn loop_past_phyrexian_unlife() {
    bounded("child_loop_past_phyrexian_unlife", 60).unwrap();
}

/// a loop that starts while another ability is resolving (Gray Merchant's enters trigger: loss, then gain)
#[test]
fn loop_started_by_gray_merchant_wins() {
    let mut g = four();
    perm(&mut g, P, "Vito, Thorn of the Dusk Rose");
    perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, P, "Gray Merchant of Asphodel");
    settle(&mut g);
    assert!(g.over && g.winner == Some(P));
}

/// "can't gain life" (an opponent's Erebos): no loop, and no drain
#[test]
fn loop_is_none_when_its_owner_cannot_gain_life() {
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, Q, "Erebos, God of the Dead");
    let l = g.player(Q).life;
    life::lose_life(&mut g, Q, 1, Some(P), "drain", None).unwrap();
    settle(&mut g);
    assert_eq!(g.player(Q).life, l - 1);
}

/// the loop is broken after three drains, then closed again in the same turn: the person names a target again
#[test]
#[ignore = "adv: a loop closed again keeps the earlier target, open"]
fn loop_closed_again_asks_the_person_again() {
    let mut g = four();
    perm(&mut g, P, "Sanguine Bond");
    let b = perm(&mut g, P, "Exquisite Blood");
    let mut asked = 0;
    let name = g.player(R).name;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        asked += 1;
        // the first time R is named, afterwards the first opponent offered
        let want = if asked == 1 { r.choices.iter().position(|c| c.contains(name)) } else { None };
        Answer::Pick(want.unwrap_or(0))
    }));
    g.humans.add(P, h.clone());
    hand(&mut g, Q, &["Disenchant"]);
    g.player_mut(Q).hand.rotate_right(1);
    pool(&mut g, Q, "CW");
    responder(&mut g, Q, "Sanguine Bond", 3, "Exquisite Blood");
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    assert!(!g.perm(b).on_bf && g.player(R).alive);
    let n = h.asked().iter().filter(|r| r.prompt.contains("which opponent loses")).count();
    assert_eq!(n, 1, "asked once in the first loop");
    perm(&mut g, P, "Exquisite Blood");
    life::gain(&mut g, P, 1).unwrap();
    settle(&mut g);
    let first = g.elim.first().map(|e| e.0);
    assert_eq!(first, Some(Q), "a new loop asks for its target: the person now names the first opponent");
}

/// an AI's loop in a look-ahead copy leaves the real game's record alone
#[test]
fn loop_in_a_copy_of_the_game_leaves_the_game_alone() {
    let mut g = four();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    let mut c = g.clone();
    life::gain(&mut c, P, 1).unwrap();
    settle(&mut c);
    assert!(c.over && !g.over);
    assert_eq!(g.drain_loop.1, 0);
    assert!(g.player(Q).life > 0);
}

/// Kefka (draw for each life an opponent loses) with Psychosis Crawler (each opponent loses 1 for each draw): it ends with
/// the opponents or the library, and must not overflow
#[test]
fn child_loop_kefka_and_psychosis_crawler() {
    if !in_child("child_loop_kefka_and_psychosis_crawler") {
        return;
    }
    for lib in [20usize, 99] {
        let mut g = four();
        let k = perm(&mut g, P, "Kefka, Court Mage // Kefka, Ruler of Ruin");
        g.perm_mut(k).data.set(DataKey::Ruin, Val::Bool(true));
        perm(&mut g, P, "Psychosis Crawler");
        let c = card(&g, "Swamp");
        g.player_mut(P).library = vec![c; lib];
        big_stack(|| {
            life::lose_life(&mut g, Q, 1, Some(P), "drain", None).unwrap();
            settle(&mut g);
        });
    }
}

/// Sheoldred (gain 2 for each draw) with Lich's Mastery (draw for each life gained): bounded by the library
#[test]
fn child_loop_sheoldred_and_lichs_mastery() {
    if !in_child("child_loop_sheoldred_and_lichs_mastery") {
        return;
    }
    let mut g = game();
    perm(&mut g, P, "Sheoldred, the Apocalypse");
    perm(&mut g, P, "Lich's Mastery");
    big_stack(|| {
        life::gain(&mut g, P, 1).unwrap();
        settle(&mut g);
    });
}

#[test]
fn loop_other_life_pairs_end() {
    bounded("child_loop_sheoldred_and_lichs_mastery", 60).unwrap();
    bounded("child_loop_kefka_and_psychosis_crawler", 60).unwrap();
}

// ================================================================== 2. unearned wins
fn drain_board(key: &str) -> Game {
    let mut g = game_for(key);
    lands(&mut g, P, "Swamp", 6, false);
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    g
}

const YAWG_DECK: &str = "yawgmoth-mono-black-aristocrats";

/// the line is ready under `stop`: attempt it and report whether it won
fn won(mut g: Game, line: &str) -> Option<bool> {
    line_ready(&g, P, line).then(|| {
        go(&mut g, P, line);
        g.over && g.winner == Some(P)
    })
}

#[test]
#[ignore = "adv: the drain line is offered to a player who can't gain life, open"]
fn bond_line_when_p_cannot_gain_life() {
    let mut bad = vec![];
    for stop in ["Erebos, God of the Dead", "Archfiend of Despair", "The Lord of Pain"] {
        let mut g = drain_board(YAWG_DECK);
        perm(&mut g, P, "Goblin Bombardment");
        token(&mut g, P, 1);
        assert!(line_ready(&g, P, BOND_LINE), "control");
        perm(&mut g, Q, stop);
        if let Some(w) = won(g, BOND_LINE) {
            bad.push((stop, w));
        }
    }
    assert!(bad.is_empty(), "ready (won) though we can't gain life: {bad:?}");
}

#[test]
#[ignore = "adv: the drain line starts with a death that triggers nothing, open"]
fn bond_line_starter_dies_nowhere() {
    let mut bad = vec![];
    for stop in ["Rest in Peace", "Hushbringer"] {
        let mut g = drain_board(YAWG_DECK);
        perm(&mut g, P, "Blood Artist");
        perm(&mut g, P, "Ashnod's Altar");
        token(&mut g, P, 1);
        assert!(line_ready(&g, P, BOND_LINE), "control");
        perm(&mut g, Q, stop);
        if won(g, BOND_LINE) == Some(false) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "no death trigger, so nothing starts: {bad:?}");
}

#[test]
#[ignore = "adv: the drain line starts with a locked Ballista, open"]
fn bond_line_ballista_under_cursed_totem_or_ouphe() {
    let mut bad = vec![];
    for stop in ["Cursed Totem", "Collector Ouphe"] {
        let mut g = drain_board(YAWG_DECK);
        ballista(&mut g, P, 1);
        assert!(line_ready(&g, P, BOND_LINE), "control");
        perm(&mut g, Q, stop);
        if line_ready(&g, P, BOND_LINE) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "the Ballista's ability is stopped by {bad:?}");
}

/// a Blood Artist that became an Elk has no trigger (`loop_payoff` reads names only)
#[test]
fn bond_line_with_a_blanked_payoff() {
    let mut g = drain_board(YAWG_DECK);
    let a = perm(&mut g, P, "Blood Artist");
    perm(&mut g, P, "Ashnod's Altar");
    token(&mut g, P, 1);
    assert!(line_ready(&g, P, BOND_LINE), "control");
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(a));
    assert_ne!(won(g, BOND_LINE), Some(false), "the sacrifice starts nothing");
}

#[test]
#[ignore = "adv: the drain line starts with a Gray Merchant that does not trigger, open"]
fn bond_line_gray_merchant_under_hushbringer() {
    let mut g = drain_board(YAWG_DECK);
    hand_only(&mut g, P, &["Gray Merchant of Asphodel"]);
    assert!(line_ready(&g, P, BOND_LINE), "control");
    perm(&mut g, Q, "Hushbringer");
    assert_ne!(won(g, BOND_LINE), Some(false), "his enters trigger does not happen");
}

#[test]
#[ignore = "adv: Gravecrawler wins with nothing dying, open"]
fn gravecrawler_line_when_nothing_dies() {
    let line = "Gravecrawler + Phyrexian Altar + a Zombie + a death payoff";
    let mut bad = vec![];
    for stop in ["Rest in Peace", "Hushbringer", "Drannith Magistrate"] {
        let mut g = game_for(YAWG_DECK);
        for n in ["Gravecrawler", "Phyrexian Altar", "Butcher Ghoul", "Blood Artist"] {
            perm(&mut g, P, n);
        }
        assert!(line_ready(&g, P, line), "control");
        perm(&mut g, Q, stop);
        if line_ready(&g, P, line) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "ready under {bad:?}");
}

#[test]
#[ignore = "adv: Gravecrawler wins against opponents it can't take out, open"]
fn gravecrawler_line_against_opponents_it_cannot_kill() {
    let line = "Gravecrawler + Phyrexian Altar + a Zombie + a death payoff";
    let mut bad = vec![];
    for stop in ["Herald of Eternal Dawn", "Shalai, Voice of Plenty"] {
        let mut g = game_for(YAWG_DECK);
        for n in ["Gravecrawler", "Phyrexian Altar", "Butcher Ghoul", "Blood Artist"] {
            perm(&mut g, P, n);
        }
        perm(&mut g, Q, stop);
        if won(g, line) == Some(true) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "won although Blood Artist can't take out a player with {bad:?}");
}

#[test]
#[ignore = "adv: Yawgmoth's loop wins with nothing coming back, open"]
fn yawg_line_when_nothing_comes_back() {
    let mut bad = vec![];
    for stop in ["Rest in Peace", "Hushbringer"] {
        let mut g = game();
        yawg(&mut g, &["Butcher Ghoul", "Young Wolf"], &["Bastion of Remembrance"], 200);
        assert!(line_ready(&g, P, YAWG_LINE), "control");
        perm(&mut g, Q, stop);
        if line_ready(&g, P, YAWG_LINE) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "undying does not happen under {bad:?}");
}

fn yawg(g: &mut Game, loopers: &[&str], payoffs: &[&str], lib: usize) {
    perm(g, P, "Yawgmoth, Thran Physician");
    for n in loopers.iter().chain(payoffs) {
        perm(g, P, n);
    }
    let c = card(g, "Swamp");
    g.player_mut(P).library = vec![c; lib];
}

fn rings(g: &mut Game, islands: usize) {
    perm(g, P, "Rings of Brighthearth");
    perm(g, P, "Basalt Monolith");
    lands(g, P, "Island", islands, false);
    library(g, P, &["Island"; 10]);
}

#[test]
#[ignore = "adv: the Rings line ignores ability locks, open"]
fn rings_line_under_an_artifact_lock() {
    let mut bad = vec![];
    for stop in ["Collector Ouphe", "Karn, the Great Creator"] {
        let mut g = game_for("jin_gitaxias");
        rings(&mut g, 7);
        hand(&mut g, P, &["Stroke of Genius"]);
        assert!(line_ready(&g, P, MONOLITH_LINE), "control");
        perm(&mut g, Q, stop);
        if line_ready(&g, P, MONOLITH_LINE) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "Basalt Monolith's untap and Rings' payment are locked: {bad:?}");
}

/// Serra the Benevolent's emblem: with a creature, damage leaves its owner at 1 life. An indestructible creature stays
#[test]
#[ignore = "adv: unlimited damage wins past Serra's emblem, open"]
fn sink_damage_against_serras_emblem() {
    let mut bad = vec![];
    for sink in ["Walking Ballista", "Rocket Launcher"] {
        let mut g = game_for("jin_gitaxias");
        rings(&mut g, 5);
        if sink == "Rocket Launcher" {
            perm(&mut g, P, sink);
        } else {
            hand(&mut g, P, &[sink]);
        }
        let t = token(&mut g, Q, 2);
        g.perm_mut(t).data.set(DataKey::Indestr, Val::Bool(true));
        assert!(line_ready(&g, P, MONOLITH_LINE), "control");
        g.player_mut(Q).emblems.push("serra");
        life::lose_life(&mut g, Q, 1000, Some(P), "ping", Some(true)).unwrap();
        assert_eq!(g.player(Q).life, 1, "the engine keeps the emblem's rule");
        if line_ready(&g, P, MONOLITH_LINE) {
            bad.push(sink);
        }
    }
    assert!(bad.is_empty(), "no amount of damage takes that player out: {bad:?}");
}

#[test]
#[ignore = "adv: the Urza sink wins with nothing to win with, open"]
fn sink_urza_with_nothing_to_win_with() {
    let mut bad = vec![];
    for lib in [&["Island"; 10][..], &[][..], &["Island", "Counterspell", "Sol Ring", "Mind Stone"][..]] {
        let mut g = game_for("jin_gitaxias");
        rings(&mut g, 5);
        perm(&mut g, P, "Urza, Lord High Artificer");
        g.player_mut(P).hand.clear();
        library(&mut g, P, lib);
        if won(g, MONOLITH_LINE) == Some(true) {
            bad.push(lib.len());
        }
    }
    assert!(bad.is_empty(), "won with no way to win in the library (sizes {bad:?})");
}

#[test]
#[ignore = "adv: the Oracle sink wins without its trigger, open"]
fn sink_oracle_whose_trigger_is_stopped() {
    let mut bad = vec![];
    for stop in ["Hushbringer", "Elesh Norn, Mother of Machines"] {
        let mut g = game_for("jin_gitaxias");
        rings(&mut g, 5);
        perm(&mut g, P, "Staff of Domination");
        hand_only(&mut g, P, &["Thassa's Oracle"]);
        assert!(line_ready(&g, P, MONOLITH_LINE), "control");
        perm(&mut g, Q, stop);
        if line_ready(&g, P, MONOLITH_LINE) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "the Oracle's enters trigger does not happen under {bad:?}");
}

const TENDER_LINE: &str = "Freed from the Real / Pemmin's Aura + Bloom Tender";

/// the other unbounded-mana lines (t45_chulane_kinnan.rs `mana_outlet`) have their own test of the Ballista
#[test]
#[ignore = "adv: the Chulane and Kinnan lines have a second, unchecked sink test, open"]
fn chulane_kinnan_lines_check_the_ballista_too() {
    let mut bad = vec![];
    for stop in
        ["Solitary Confinement", "Shalai, Voice of Plenty", "Herald of Eternal Dawn", "Cursed Totem", "Solemnity"]
    {
        let mut g = game_for("kinnan-simic-mana-combo");
        let t = perm(&mut g, P, "Bloom Tender");
        g.attach_to = Some(t);
        perm(&mut g, P, "Freed from the Real");
        g.attach_to = None;
        hand_only(&mut g, P, &["Walking Ballista"]);
        assert!(line_ready(&g, P, TENDER_LINE), "control");
        perm(&mut g, Q, stop);
        if won(g, TENDER_LINE) == Some(true) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "the Ballista does not win against {bad:?}");
}

#[test]
#[ignore = "adv: two recast loops ignore the one-spell locks, open"]
fn horror_and_plunderer_loops_under_a_one_spell_lock() {
    let mut bad = vec![];
    // Hullbreaker Horror: each round casts two artifacts
    let line = "Hullbreaker Horror + Urza / Sol Ring + free artifacts";
    let mut g = game_for("jin_gitaxias");
    for n in ["Hullbreaker Horror", "Sol Ring"] {
        perm(&mut g, P, n);
    }
    ballista(&mut g, P, 1);
    hand_only(&mut g, P, &["Ornithopter"]);
    assert!(line_ready(&g, P, line), "control");
    perm(&mut g, Q, "Rule of Law");
    if line_ready(&g, P, line) {
        bad.push(line);
    }
    // Gravecrawler with Pitiless Plunderer: cast each round
    let line = "Reassembling Skeleton / Gravecrawler + Pitiless Plunderer + an altar + a death payoff";
    let mut g = game_for(YAWG_DECK);
    for n in ["Gravecrawler", "Pitiless Plunderer", "Ashnod's Altar", "Butcher Ghoul", "Bastion of Remembrance"] {
        perm(&mut g, P, n);
    }
    assert!(line_ready(&g, P, line), "control");
    perm(&mut g, Q, "Rule of Law");
    if line_ready(&g, P, line) {
        bad.push(line);
    }
    assert!(bad.is_empty(), "each round casts a spell: {bad:?}");
}

const ALUREN_LINE: &str = "Aluren + Chulane + a bouncing creature";

#[test]
#[ignore = "adv: Aluren ignores the one-spell locks, open"]
fn open_item_aluren_line_under_a_one_spell_lock() {
    let mut g = game_for("chulane-bant-value-combo");
    for n in ["Aluren", "Chulane, Teller of Tales"] {
        perm(&mut g, P, n);
    }
    hand_only(&mut g, P, &["Whitemane Lion"]);
    assert!(line_ready(&g, P, ALUREN_LINE), "control");
    perm(&mut g, Q, "Rule of Law");
    assert!(!line_ready(&g, P, ALUREN_LINE), "one creature a turn is no loop");
}

#[test]
#[ignore = "adv: a Scepter in hand is not checked for ability locks, open"]
fn scepter_from_hand_under_an_artifact_lock() {
    // Stroke of Genius is a sink no artifact lock stops
    let mut bad = vec![];
    for stop in ["Collector Ouphe", "Karn, the Great Creator"] {
        let mut g = game_for("jin_gitaxias");
        lands(&mut g, P, "Island", 6, false);
        for _ in 0..4 {
            perm(&mut g, P, "Llanowar Elves");
        }
        hand_only(&mut g, P, &["Isochron Scepter", "Dramatic Reversal", "Stroke of Genius"]);
        assert!(line_ready(&g, P, SCEPTER_LINE), "control");
        perm(&mut g, Q, stop);
        if line_ready(&g, P, SCEPTER_LINE) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "the Scepter's ability would be locked: {bad:?}");
}

#[test]
#[ignore = "adv: the free Scepter copy counts the Scepter's mana as its own, open"]
fn scepter_copy_that_is_countered_as_it_is_cast() {
    // the copy is cast for no mana: Boromir, Void Mirror and Lavinia counter it
    let (mut line_bad, mut copy_bad) = (vec![], vec![]);
    for stop in ["Boromir, Warden of the Tower", "Void Mirror", "Lavinia, Azorius Renegade"] {
        let mut g = game_for("jin_gitaxias");
        scepter_with(&mut g, "Dramatic Reversal");
        perm(&mut g, P, "Sol Ring");
        perm(&mut g, P, "Mind Stone");
        lands(&mut g, P, "Island", 3, false);
        hand_only(&mut g, P, &["Walking Ballista"]);
        assert!(line_ready(&g, P, SCEPTER_LINE), "control");
        perm(&mut g, Q, stop);
        if line_ready(&g, P, SCEPTER_LINE) {
            line_bad.push(stop);
        }
        let mut g = game();
        person(&mut g, P, &[]);
        lands(&mut g, P, "Island", 3, false);
        let s = scepter_with(&mut g, "Dramatic Reversal");
        let ring = perm(&mut g, P, "Sol Ring");
        perm(&mut g, Q, stop);
        pool(&mut g, P, "CC");
        g.perm_mut(ring).tapped = true;
        let _ = use_perm(&mut g, P, s);
        settle(&mut g);
        if !g.perm(ring).tapped {
            copy_bad.push(stop);
        }
        let c = card(&g, "Dramatic Reversal");
        assert_eq!(g.player(P).gy.iter().filter(|&&x| x == c).count(), 0, "{stop}: the copy is no card");
    }
    assert!(
        line_bad.is_empty() && copy_bad.is_empty(),
        "line ready: {line_bad:?}; a person's copy resolved: {copy_bad:?}"
    );
}

fn scepter_with(g: &mut Game, imprint: &str) -> PermId {
    let s = perm(g, P, "Isochron Scepter");
    let c = take(g, P, imprint);
    g.player_mut(P).exile.push(c);
    g.perm_mut(s).data.set(DataKey::Imprint, Val::Card(c));
    s
}

/// Teferi, Time Raveler: the copy is cast while the Scepter's ability resolves, never at sorcery speed
#[test]
#[ignore = "adv: the Scepter copy is cast under Teferi, Time Raveler, open"]
fn scepter_copy_under_every_cast_lock() {
    let mut bad = vec![];
    for (stop, imprint) in [
        ("Teferi, Time Raveler", "Dramatic Reversal"),
        ("Drannith Magistrate", "Dramatic Reversal"),
        ("Rule of Law", "Dramatic Reversal"),
        ("Deafening Silence", "Dramatic Reversal"),
        ("Ethersworn Canonist", "Dramatic Reversal"),
    ] {
        let mut g = game();
        person(&mut g, P, &[]);
        let s = scepter_with(&mut g, imprint);
        let ring = perm(&mut g, P, "Sol Ring");
        perm(&mut g, Q, stop);
        // one spell this turn already (a noncreature, nonartifact one)
        if stop != "Drannith Magistrate" && !stop.starts_with("Teferi") {
            let (st, c) = (g.turn_stamp(), card(&g, "Opt"));
            g.player_mut(P).turn_casts = Some((st, vec![c]));
        }
        pool(&mut g, P, "CC");
        g.perm_mut(ring).tapped = true;
        let _ = use_perm(&mut g, P, s);
        settle(&mut g);
        if !g.perm(ring).tapped {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "a person's copy was cast through {bad:?}");
}

// ================================================================== 2b. wins the AI must not miss
/// four players, no hate card, ordinary mana: each line is ready, payable and wins
#[test]
fn every_line_still_wins_at_a_normal_table() {
    let mut missed = vec![];
    let mut check = |g: Game, line: &str, what: &str| {
        let mut g = g;
        if !line_goes(&g, P, line) {
            missed.push(format!("{what}: not offered"));
            return;
        }
        go(&mut g, P, line);
        if !(g.over && g.winner == Some(P)) {
            missed.push(format!("{what}: offered, but no win"));
        }
    };
    for sink in ["ballista out", "ballista in hand", "urza", "staff", "staff in hand", "stroke", "launcher", "tutor"] {
        let mut g = four_for("jin_gitaxias");
        rings(&mut g, 5);
        lands(&mut g, P, "Swamp", 1, false);
        library(&mut g, P, &["Walking Ballista", "Island", "Counterspell", "Mind Stone", "Island"]);
        g.player_mut(P).hand.clear();
        match sink {
            "ballista out" => _ = ballista(&mut g, P, 1),
            "ballista in hand" => _ = hand(&mut g, P, &["Walking Ballista"]),
            "urza" => _ = perm(&mut g, P, "Urza, Lord High Artificer"),
            "staff" => _ = perm(&mut g, P, "Staff of Domination"),
            "staff in hand" => _ = hand(&mut g, P, &["Staff of Domination"]),
            "stroke" => _ = hand(&mut g, P, &["Stroke of Genius"]),
            "launcher" => _ = perm(&mut g, P, "Rocket Launcher"),
            _ => _ = hand(&mut g, P, &["Demonic Tutor"]),
        }
        check(g, MONOLITH_LINE, sink);
    }
    // the Oracle by way of the Staff
    let mut g = four_for("jin_gitaxias");
    rings(&mut g, 5);
    perm(&mut g, P, "Staff of Domination");
    hand_only(&mut g, P, &["Thassa's Oracle"]);
    check(g, MONOLITH_LINE, "staff and oracle");
    // Scepter
    for from_hand in [false, true] {
        let mut g = four_for("jin_gitaxias");
        g.player_mut(P).hand.clear();
        if from_hand {
            hand(&mut g, P, &["Isochron Scepter", "Dramatic Reversal"]);
        } else {
            scepter_with(&mut g, "Dramatic Reversal");
        }
        for n in ["Sol Ring", "Mind Stone", "Thought Vessel"] {
            perm(&mut g, P, n);
        }
        lands(&mut g, P, "Island", 2, false);
        hand(&mut g, P, &["Walking Ballista"]);
        check(g, SCEPTER_LINE, if from_hand { "scepter from hand" } else { "scepter out" });
    }
    // Kinnan
    let mut g = four_for("kinnan-simic-mana-combo");
    perm(&mut g, P, "Kinnan, Bonder Prodigy");
    perm(&mut g, P, "Basalt Monolith");
    hand_only(&mut g, P, &["Walking Ballista"]);
    check(g, "Kinnan + Basalt Monolith", "kinnan");
    // the drain lines: every pair, with every starter
    for d in t4::DRAINERS {
        for f in t4::FEEDERS {
            for start in ["ballista", "gary", "bombardment", "artist", "bastion"] {
                let mut g = four_for(YAWG_DECK);
                lands(&mut g, P, "Swamp", 5, false);
                g.player_mut(P).hand.clear();
                perm(&mut g, P, d);
                perm(&mut g, P, f);
                match start {
                    "ballista" => _ = ballista(&mut g, P, 1),
                    "gary" => _ = hand(&mut g, P, &["Gray Merchant of Asphodel"]),
                    "bombardment" => _ = perm(&mut g, P, "Goblin Bombardment"),
                    "artist" => {
                        perm(&mut g, P, "Blood Artist");
                        perm(&mut g, P, "Viscera Seer");
                    }
                    _ => {
                        perm(&mut g, P, "Bastion of Remembrance");
                        perm(&mut g, P, "Ashnod's Altar");
                    }
                }
                token(&mut g, P, 1);
                let line = if d == "Sanguine Bond" && f == "Exquisite Blood" { BOND_LINE } else { VITO_LINE };
                check(g, line, &format!("{d} + {f} from {start}"));
            }
        }
    }
    // Yawgmoth and Gravecrawler
    let mut g = four_for(YAWG_DECK);
    yawg(&mut g, &["Butcher Ghoul", "Young Wolf"], &["Bastion of Remembrance"], 60);
    check(g, YAWG_LINE, "yawgmoth");
    let mut g = four_for(YAWG_DECK);
    for n in ["Gravecrawler", "Phyrexian Altar", "Butcher Ghoul", "Blood Artist"] {
        perm(&mut g, P, n);
    }
    check(g, "Gravecrawler + Phyrexian Altar + a Zombie + a death payoff", "gravecrawler");
    assert!(missed.is_empty(), "{missed:#?}");
}

/// both halves of a loop are out, and another half is in hand with no mana to cast it
#[test]
#[ignore = "adv: only the first pair of loop halves is looked at, open"]
fn drain_line_with_a_spare_half_in_hand_and_no_mana() {
    let mut missed = vec![];
    for (d, f, spare) in [
        ("Marauding Blight-Priest", "Bloodthirsty Conqueror", "Exquisite Blood"),
        ("Vito, Thorn of the Dusk Rose", "Exquisite Blood", "Sanguine Bond"),
        ("Vito, Thorn of the Dusk Rose", "Bloodthirsty Conqueror", "Exquisite Blood"),
    ] {
        let mut g = four_for(YAWG_DECK);
        g.player_mut(P).hand.clear();
        perm(&mut g, P, d);
        perm(&mut g, P, f);
        perm(&mut g, P, "Goblin Bombardment");
        token(&mut g, P, 1);
        assert!(line_goes(&g, P, VITO_LINE), "control {d} + {f}");
        hand(&mut g, P, &[spare]);
        if !line_goes(&g, P, VITO_LINE) && !line_goes(&g, P, BOND_LINE) {
            missed.push((d, f, spare));
        }
    }
    assert!(missed.is_empty(), "the loop is out and wins, but the line wants to cast the spare half: {missed:?}");
}

#[test]
#[ignore = "adv: Elas il-Kor's life is not counted, open"]
fn yawg_line_counts_the_life_elas_il_kor_gains() {
    // Elas il-Kor: each returning creature gains 1, each death drains 1: 39 life loss at no net life
    let mut g = game();
    g.player_mut(Q).life = 40;
    g.player_mut(P).life = 20;
    yawg(&mut g, &["Butcher Ghoul", "Young Wolf"], &["Elas il-Kor, Sadistic Pilgrim"], 200);
    g.player_mut(P).life = 20;
    assert!(line_ready(&g, P, YAWG_LINE), "the life paid comes back with each creature that enters");
}

#[test]
#[ignore = "adv: an Oracle win is refused for a locked life total, open"]
fn oracle_sink_wins_past_teferis_protection() {
    // the Oracle's win asks nothing of the opponents' life totals (`ai::win` with through_life false)
    let mut g = game_for("jin_gitaxias");
    rings(&mut g, 5);
    perm(&mut g, P, "Staff of Domination");
    hand_only(&mut g, P, &["Thassa's Oracle"]);
    g.player_mut(Q).life_locked = true;
    assert!(line_ready(&g, P, MONOLITH_LINE), "a locked life total does not stop an alternate win");
}

// ================================================================== 3. taking out some of the opponents
/// a whole AI turn from this board; who is alive after it
fn after_turn(mut g: Game) -> Vec<bool> {
    big_stack(|| turn::take_turn(&mut g, P).unwrap());
    [Q, R, S].iter().map(|&q| g.player(q).alive).collect()
}

fn partial_drain(stop: &str) -> Game {
    let mut g = four_for(YAWG_DECK);
    g.player_mut(P).hand.clear();
    lands(&mut g, P, "Swamp", 3, false);
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, P, "Goblin Bombardment");
    token(&mut g, P, 1);
    if !stop.is_empty() {
        perm(&mut g, Q, stop);
    }
    g
}

#[test]
fn partial_drain_control_wins() {
    assert_eq!(after_turn(partial_drain("")), [false, false, false]);
}

#[test]
fn partial_drain_takes_out_the_two_it_can() {
    for stop in ["Herald of Eternal Dawn", "Shalai, Voice of Plenty"] {
        assert_eq!(after_turn(partial_drain(stop)), [true, false, false], "{stop}");
    }
}

#[test]
#[ignore = "adv: unlimited mana kills nobody when one opponent is safe, open"]
fn partial_mana_sink_takes_out_the_two_it_can() {
    for stop in ["Herald of Eternal Dawn", "Shalai, Voice of Plenty", "Solitary Confinement"] {
        let mut g = four_for("kinnan-simic-mana-combo");
        g.player_mut(P).hand.clear();
        perm(&mut g, P, "Kinnan, Bonder Prodigy");
        perm(&mut g, P, "Basalt Monolith");
        ballista(&mut g, P, 1);
        perm(&mut g, Q, stop);
        assert_eq!(after_turn(g), [true, false, false], "{stop}");
    }
}

#[test]
#[ignore = "adv: a payoff that can't finish stops the Yawgmoth loop, open"]
fn partial_yawgmoth_loop_still_wipes_and_draws() {
    // without a payoff the loop kills every opposing creature and draws ten; a payoff that can't finish must not cost that
    let board = |payoff: bool| {
        let mut g = four_for(YAWG_DECK);
        g.player_mut(P).hand.clear();
        yawg(&mut g, &["Butcher Ghoul", "Young Wolf"], if payoff { &["Blood Artist"] } else { &[] }, 60);
        perm(&mut g, Q, "Herald of Eternal Dawn");
        perm(&mut g, R, "Grave Titan");
        g
    };
    assert!(line_ready(&board(false), P, YAWG_LINE), "control");
    assert!(line_ready(&board(true), P, YAWG_LINE), "with Blood Artist out as well, the AI has no use for the loop");
}

#[test]
#[ignore = "adv: unlimited mana kills nobody when one opponent is safe, open"]
fn partial_mana_sink_past_a_locked_life_total() {
    // Teferi's Protection on one of three opponents: before the repair the line took the other two (`ai::win`)
    let mut g = four_for("kinnan-simic-mana-combo");
    g.player_mut(P).hand.clear();
    perm(&mut g, P, "Kinnan, Bonder Prodigy");
    perm(&mut g, P, "Basalt Monolith");
    ballista(&mut g, P, 1);
    g.player_mut(Q).life_locked = true;
    assert_eq!(after_turn(g), [true, false, false]);
}

/// the other starters of the drain loop, one opponent who can't lose
#[test]
#[ignore = "adv: Gray Merchant's kill of two of three is not taken, open"]
fn partial_drain_with_every_starter() {
    let mut missed = vec![];
    for start in ["ballista", "gary", "seer and artist", "altar and artist"] {
        let mut g = partial_drain("Herald of Eternal Dawn");
        let b = named(&g, P, "Goblin Bombardment")[0];
        zones::leave(&mut g, b).unwrap();
        lands(&mut g, P, "Swamp", 2, false);
        match start {
            "ballista" => _ = ballista(&mut g, P, 1),
            "gary" => _ = hand(&mut g, P, &["Gray Merchant of Asphodel"]),
            "seer and artist" => {
                perm(&mut g, P, "Viscera Seer");
                perm(&mut g, P, "Blood Artist");
            }
            _ => {
                perm(&mut g, P, "Ashnod's Altar");
                perm(&mut g, P, "Blood Artist");
            }
        }
        let a = after_turn(g);
        if a != [true, false, false] {
            missed.push((start, a));
        }
    }
    assert!(missed.is_empty(), "both others could be taken out: {missed:?}");
}

#[test]
#[ignore = "adv: a payoff that can't finish stops the Yawgmoth loop, open"]
fn yawg_line_with_a_payoff_at_a_four_player_table() {
    // Blood Artist at 40 life each: the loop can't finish three players, but it draws the deck and drains up to 60
    let board = |payoff: bool| {
        let mut g = four_for(YAWG_DECK);
        g.player_mut(P).hand.clear();
        yawg(&mut g, &["Butcher Ghoul", "Young Wolf"], if payoff { &["Blood Artist"] } else { &[] }, 60);
        perm(&mut g, R, "Grave Titan");
        g
    };
    assert!(line_ready(&board(false), P, YAWG_LINE), "control: wipe and draw ten");
    assert!(line_ready(&board(true), P, YAWG_LINE), "a payoff makes the loop unusable");
}

// ================================================================== 4. undying and persist
/// a copy of an undying creature: the card that returns is the copy's own card (CR 400.7, 707.2)
#[test]
#[ignore = "adv: a clone returns as the card it copied, open"]
fn undying_a_clone_returns_as_its_own_card() {
    let mut g = game();
    let w = perm(&mut g, Q, "Young Wolf");
    let i = perm(&mut g, P, "Phantasmal Image");
    assert_eq!(g.perm(i).cd, Some(card(&g, "Young Wolf")));
    zones::leave(&mut g, w).unwrap(); // nothing is left to copy
    zones::die(&mut g, i, "sac").unwrap();
    settle(&mut g);
    assert!(named(&g, P, "Young Wolf").is_empty(), "the Image became a real Young Wolf");
}

#[test]
#[ignore = "adv: a clone returns as the card it copied, open"]
fn undying_from_mikaeus_a_clone_returns_as_its_own_card() {
    let mut g = game();
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    let w = perm(&mut g, Q, "Grave Titan");
    let c = card(&g, "Phantasmal Image");
    let i = perm(&mut g, P, "Phantasmal Image");
    assert_eq!(g.perm(i).phys, Some(c));
    assert_eq!(g.perm(i).cd, Some(card(&g, "Grave Titan")));
    let zombies = n_tokens(&g, P);
    zones::leave(&mut g, w).unwrap();
    zones::die(&mut g, i, "sac").unwrap();
    settle(&mut g);
    let _ = zombies;
    let real = named(&g, P, "Grave Titan").into_iter().filter(|&m| g.perm(m).phys.is_none()).count();
    assert_eq!(real, 0, "the Image came back as a real Grave Titan");
}

/// a commander with printed undying: its owner may let the trigger return it (CR 903.9a), as under Mikaeus
#[test]
#[ignore = "adv: a commander's own undying never returns it, open"]
fn undying_a_commander_with_printed_undying_returns() {
    for person_plays in [false, true] {
        let mut g = game();
        set_commander(&mut g, P, "Hancock, Ghoulish Mayor");
        g.player_mut(P).cmd_in_zone = false;
        let h = perm(&mut g, P, "Hancock, Ghoulish Mayor");
        g.perm_mut(h).is_cmd = true;
        if person_plays {
            person(&mut g, P, &["battlefield", "Return", "undying"]);
        }
        zones::die(&mut g, h, "sac").unwrap();
        settle(&mut g);
        assert_eq!(named(&g, P, "Hancock").len(), 1, "person {person_plays}");
    }
}

#[test]
fn undying_a_stolen_commander_returns_to_its_owner_as_a_commander() {
    let mut g = game();
    set_commander(&mut g, Q, "Thraximundar");
    g.player_mut(Q).cmd_in_zone = false;
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    let t = perm(&mut g, P, "Thraximundar");
    g.perm_mut(t).orig = Q;
    g.perm_mut(t).is_cmd = true;
    zones::die(&mut g, t, "sac").unwrap();
    settle(&mut g);
    let q = named(&g, Q, "Thraximundar");
    assert!(named(&g, P, "Thraximundar").is_empty());
    assert!(q.len() == 1 && g.perm(q[0]).is_cmd && !g.player(Q).cmd_in_zone);
}

#[test]
fn undying_a_stolen_creature_under_mikaeus_and_a_stolen_persist_one() {
    let mut g = game();
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    let e = perm(&mut g, P, "Llanowar Elves");
    g.perm_mut(e).orig = Q;
    zones::die(&mut g, e, "sac").unwrap();
    settle(&mut g);
    let q = named(&g, Q, "Llanowar Elves");
    assert!(q.len() == 1 && g.perm(q[0]).plus == 1, "with a +1/+1 counter, under its owner");

    let mut g = game();
    let f = perm(&mut g, P, "Kitchen Finks");
    g.perm_mut(f).orig = Q;
    let (a, b) = (g.player(P).life, g.player(Q).life);
    zones::die(&mut g, f, "sac").unwrap();
    settle(&mut g);
    let q = named(&g, Q, "Kitchen Finks");
    assert!(q.len() == 1 && g.perm(q[0]).plus == -1);
    assert_eq!((g.player(P).life, g.player(Q).life), (a, b + 2), "its owner gains the life");
}

fn mikaeus_and_elves(first: bool) -> Game {
    let mut g = game();
    if first {
        perm(&mut g, P, "Mikaeus, the Unhallowed");
        perm(&mut g, P, "Llanowar Elves");
    } else {
        perm(&mut g, P, "Llanowar Elves");
        perm(&mut g, P, "Mikaeus, the Unhallowed");
    }
    g
}

/// every way they die together: a spell, a toughness wipe, state-based actions
#[test]
#[ignore = "adv: state-based deaths are not simultaneous, open"]
fn undying_mikaeus_dies_at_the_same_time_every_way() {
    let mut bad = vec![];
    for first in [true, false] {
        for how in ["Damnation", "Toxic Deluge", "Nevinyrral's Disk", "The Meathook Massacre", "state-based"] {
            let mut g = mikaeus_and_elves(first);
            match how {
                "Nevinyrral's Disk" => {
                    person(&mut g, Q, &[]);
                    let d = perm(&mut g, Q, how);
                    g.perm_mut(d).tapped = false;
                    pool(&mut g, Q, "C");
                    g.active = Some(Q);
                    assert_eq!(use_perm(&mut g, Q, d), None);
                    settle(&mut g);
                }
                "state-based" => {
                    for m in g.player(P).perms.clone() {
                        g.perm_mut(m).eot_pt.1 = -20;
                    }
                    settle(&mut g);
                    // (the -20 is on the old objects only)
                }
                _ => {
                    let c = hand(&mut g, Q, &[how])[0];
                    let ctx = Ctx { x: 7, ..Ctx::default() };
                    pool(&mut g, Q, "BBBBBBBBB");
                    cast::cast_card(&mut g, Q, c, "hand", ctx).unwrap();
                    settle(&mut g);
                }
            }
            if !named(&g, P, "Mikaeus").is_empty() {
                bad.push(format!("{how}: Mikaeus lived"));
                continue;
            }
            // (a -X/-X until end of turn does not reach the new object)
            if named(&g, P, "Llanowar Elves").len() != 1 {
                bad.push(format!("{how}, Mikaeus first: {first}"));
            }
        }
    }
    assert!(bad.is_empty(), "the Elves had undying as they died: {bad:?}");
}

/// Mikaeus and another creature die in the same combat damage step (CR 510.2, 603.10a)
#[test]
#[ignore = "adv: combat deaths are not simultaneous, open"]
fn undying_mikaeus_dies_in_the_same_combat() {
    let mut bad = vec![];
    for mikaeus_first in [true, false] {
        let mut g = game();
        let m = perm(&mut g, P, "Mikaeus, the Unhallowed");
        let e = perm(&mut g, P, "Llanowar Elves");
        let (x, y) = (perm(&mut g, Q, "Grave Titan"), perm(&mut g, Q, "Grave Titan"));
        for a in [x, y] {
            g.perm_mut(a).sick = false;
        }
        g.active = Some(Q);
        let blocks = if mikaeus_first { vec![(x, m), (y, e)] } else { vec![(x, e), (y, m)] };
        sim_core::engine::combat::resolve_blocks(&mut g, Q, vec![x, y], P, blocks, &mut 0).unwrap();
        settle(&mut g);
        assert!(!g.perm(m).on_bf && !g.perm(e).on_bf, "both died");
        if named(&g, P, "Llanowar Elves").len() != 1 {
            bad.push(mikaeus_first);
        }
    }
    assert!(bad.is_empty(), "the Elves did not return, Mikaeus's blocker first: {bad:?}");
}

/// Mikaeus gone in an earlier wipe of the same turn gives nothing to the next one, nor to another player's creatures
#[test]
fn undying_mikaeus_of_an_earlier_or_other_wipe_gives_nothing() {
    let mut g = game();
    let mik = perm(&mut g, P, "Mikaeus, the Unhallowed");
    let e = perm(&mut g, P, "Llanowar Elves");
    g.perm_mut(e).data.set(DataKey::Indestr, Val::Bool(true));
    let theirs = perm(&mut g, Q, "Llanowar Elves");
    cast_now(&mut g, Q, "Day of Judgment", None);
    assert!(!g.perm(mik).on_bf && g.perm(e).on_bf && !g.perm(theirs).on_bf);
    assert!(named(&g, Q, "Llanowar Elves").is_empty(), "Q's Elves had no undying");
    g.perm_mut(e).data.remove(DataKey::Indestr);
    cast_now(&mut g, Q, "Damnation", None);
    assert!(named(&g, P, "Llanowar Elves").is_empty(), "the second wipe: Mikaeus was long gone");
}

#[test]
fn undying_a_blanked_mikaeus_in_the_wipe_gives_nothing() {
    let mut g = game();
    let mik = perm(&mut g, P, "Mikaeus, the Unhallowed");
    perm(&mut g, P, "Llanowar Elves");
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(mik));
    cast_now(&mut g, Q, "Damnation", None);
    assert!(named(&g, P, "Llanowar Elves").is_empty());
}

#[test]
fn clamp_of_an_earlier_wipe_draws_nothing_later() {
    let mut g = game();
    let c = perm(&mut g, P, "Skullclamp");
    let t = token(&mut g, P, 4);
    g.perm_mut(c).attached = Some(t);
    g.perm_mut(t).data.set(DataKey::Indestr, Val::Bool(true));
    let d = perm(&mut g, P, "Nevinyrral's Disk");
    person(&mut g, P, &[]);
    g.perm_mut(d).tapped = false;
    pool(&mut g, P, "C");
    assert_eq!(use_perm(&mut g, P, d), None);
    settle(&mut g);
    assert!(!g.perm(c).on_bf && g.perm(t).on_bf);
    g.perm_mut(t).data.remove(DataKey::Indestr);
    let n = hand_n(&g, P);
    cast_now(&mut g, Q, "Damnation", None);
    assert!(!g.perm(t).on_bf);
    assert_eq!(hand_n(&g, P), n);
}

/// the return cap is per card and turn: a thousand honest returns are allowed
#[test]
fn undying_many_honest_returns_in_one_turn() {
    let mut g = game_for("mikaeus");
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    perm(&mut g, P, "Kitchen Finks");
    for i in 0..200 {
        let f = named(&g, P, "Kitchen Finks");
        assert_eq!(f.len(), 1, "return {i}");
        zones::die(&mut g, f[0], "sac").unwrap();
        settle(&mut g);
    }
}

// ================================================================== 5. creature types
#[test]
#[ignore = "adv: an Elk stays an Elk when the Aura leaves, open"]
fn types_an_elk_is_itself_again_when_the_aura_leaves() {
    let mut g = game();
    let m = perm(&mut g, P, "Drannith Magistrate");
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(m));
    let a = named(&g, Q, "Kenrith's Transformation");
    assert_eq!(a.len(), 1, "the Aura is on the battlefield");
    assert!(chars::has_subtype(&g, m, "elk") && !chars::is_human_creature(&g, m));
    zones::die(&mut g, a[0], "destroy").unwrap();
    settle(&mut g);
    assert!(chars::is_human_creature(&g, m), "a Human again");
    assert_eq!((g.perm(m).pow, g.perm(m).tgh, g.perm(m).neutered), (1, 3, false));
}

#[test]
fn types_an_elk_that_is_blinked_is_itself_again() {
    let mut g = game();
    let m = perm(&mut g, P, "Drannith Magistrate");
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(m));
    zones::bounce(&mut g, m).unwrap();
    let c = card(&g, "Drannith Magistrate");
    assert!(g.player(P).hand.contains(&c));
    let n = zones::enter(&mut g, P, c, zones::Enter::default()).unwrap();
    assert!(chars::is_human_creature(&g, n));
}

#[test]
#[ignore = "adv: a type added after the Elk Aura is not read, open"]
fn types_added_on_top_of_an_elk() {
    // Maskwood Nexus: every type
    let mut g = game();
    let m = perm(&mut g, P, "Llanowar Elves");
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(m));
    perm(&mut g, P, "Maskwood Nexus");
    for t in ["elk", "human", "elf", "goblin"] {
        assert!(chars::has_subtype(&g, m, t), "{t}");
    }
    // Captivating Vampire: "it becomes a Vampire in addition to its other types", after it became an Elk
    let mut g = game();
    let m = perm(&mut g, Q, "Llanowar Elves");
    cast_now(&mut g, P, "Kenrith's Transformation", Some(m));
    let cap = perm(&mut g, P, "Captivating Vampire");
    for _ in 0..5 {
        let spec = zones::Tokens { types: vec!["vampire"], sick: false, ..zones::Tokens::new(1, 1) };
        zones::make_tokens(&mut g, P, spec).unwrap();
    }
    person(&mut g, P, &["Llanowar"]);
    assert_eq!(use_perm(&mut g, P, cap), None);
    settle(&mut g);
    assert_eq!(g.perm(m).owner, P, "taken");
    assert!(chars::has_subtype(&g, m, "elk") && chars::has_subtype(&g, m, "vampire"), "an Elk Vampire");
}

/// lords, tribal counts and protection read the types a permanent has now
#[test]
#[ignore = "adv: Arachnogenesis reads the printed types, open"]
fn types_every_reader_sees_the_elk() {
    let mut bad: Vec<String> = vec![];
    // lords
    for (lord, body) in [("Goblin King", "Goblin Chieftain"), ("Imperious Perfect", "Llanowar Elves")] {
        let mut g = game();
        let m = perm(&mut g, P, body);
        perm(&mut g, P, lord);
        cast_now(&mut g, Q, "Kenrith's Transformation", Some(m));
        if values::epow(&g, m) != 3 {
            bad.push(format!("{lord} pumps an Elk: {}", values::epow(&g, m)));
        }
    }
    // Yawgmoth: protection from Humans
    let mut g = game();
    let y = perm(&mut g, P, "Yawgmoth, Thran Physician");
    let h = perm(&mut g, Q, "Drannith Magistrate");
    let prot = |g: &Game| sim_core::cardcode::prot_vs(g, y, h);
    assert!(prot(&g), "a Human");
    cast_now(&mut g, P, "Kenrith's Transformation", Some(h));
    assert!(chars::has_subtype(&g, h, "elk") && !chars::has_subtype(&g, h, "human"));
    if prot(&g) {
        bad.push("Yawgmoth is protected from an Elk".into());
    }
    // Arachnogenesis ("non-Spider creatures"): a Spider that became an Elk is no Spider, a face-down one neither
    let mut g = game();
    let s = perm(&mut g, Q, "Giant Spider");
    g.fog_spiders = Some(g.turn_stamp());
    assert!(!sim_core::impls::titania::spider_fog(&g, s), "control: a Spider's damage is dealt");
    cast_now(&mut g, P, "Kenrith's Transformation", Some(s));
    assert!(chars::has_subtype(&g, s, "elk") && !chars::has_subtype(&g, s, "spider"));
    if !sim_core::impls::titania::spider_fog(&g, s) {
        bad.push("Arachnogenesis lets an Elk deal damage as a Spider".into());
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn types_face_down_creatures_are_no_tribe() {
    let mut g = game();
    perm(&mut g, P, "Goblin King");
    perm(&mut g, P, "Imperious Perfect");
    let c = take(&mut g, P, "Whipcorder");
    let m = sim_core::impls::galadriel::enter_face_down(&mut g, P, c).unwrap();
    assert!(chars::subtypes(&g, m).is_empty());
    assert_eq!(values::epow(&g, m), 2);
    perm(&mut g, P, "Maskwood Nexus");
    assert_eq!(values::epow(&g, m), 4, "every type: a Goblin and an Elf");
}

// ================================================================== 6. Ojer Taq
fn ojer_commander() -> (Game, PermId) {
    let mut g = game();
    set_commander(&mut g, P, OJER);
    g.player_mut(P).cmd_in_zone = false;
    let o = perm(&mut g, P, OJER);
    g.perm_mut(o).is_cmd = true;
    (g, o)
}

#[test]
fn ojer_taq_commander_ai_returns_as_a_commander_land() {
    let (mut g, o) = ojer_commander();
    zones::die(&mut g, o, "destroy").unwrap();
    settle(&mut g);
    let t = named(&g, P, "Ojer Taq");
    assert!(t.len() == 1 && g.player(P).lands.contains(&t[0]) && !g.player(P).cmd_in_zone);
}

/// the Temple is still the commander: transformed back into Ojer Taq, its combat damage is commander damage (CR 903.10a)
#[test]
#[ignore = "adv: the returned Temple is no commander, open"]
fn ojer_taq_commander_deals_commander_damage_after_it_transforms_back() {
    let (mut g, o) = ojer_commander();
    // control: the commander itself
    let hit = |g: &mut Game, m: PermId| {
        g.perm_mut(m).tapped = false;
        g.perm_mut(m).sick = false;
        g.player_mut(P).attacking = None;
        g.perm(m).is_cmd
    };
    assert!(hit(&mut g, o));
    zones::die(&mut g, o, "destroy").unwrap();
    settle(&mut g);
    let t = named(&g, P, "Ojer Taq")[0];
    g.perm_mut(t).tapped = false;
    lands(&mut g, P, "Plains", 3, false);
    g.player_mut(P).atk_count = (Some(g.turn_stamp()), 3);
    let opt = offered(&mut g, P, "Temple of Civilization").unwrap();
    perform(&mut g, P, opt.act.as_ref().unwrap()).unwrap();
    settle(&mut g);
    assert!(g.is_creature(t) && g.player(P).perms.contains(&t));
    assert!(hit(&mut g, t), "combat reads `is_cmd` for the 21 commander damage: it is not set");
}

#[test]
fn ojer_taq_commander_is_not_lost_when_no_trigger_happens() {
    let mut bad = vec![];
    for stop in ["Hushbringer", "Rest in Peace"] {
        let (mut g, o) = ojer_commander();
        perm(&mut g, Q, stop);
        zones::die(&mut g, o, "destroy").unwrap();
        settle(&mut g);
        assert!(!g.perm(o).on_bf);
        if !g.player(P).cmd_in_zone {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "nothing returns it, and it is not in the command zone either: {bad:?}");
}

#[test]
fn ojer_taq_commander_temple_that_dies_goes_to_the_command_zone() {
    let (mut g, o) = ojer_commander();
    zones::die(&mut g, o, "destroy").unwrap();
    settle(&mut g);
    let t = named(&g, P, "Ojer Taq")[0];
    turn::remove_land(&mut g, P, t, Some(zones::Zone::Gy));
    settle(&mut g);
    assert!(g.player(P).cmd_in_zone, "the land face is the commander too");
}

#[test]
fn ojer_taq_commander_person_declines() {
    let (mut g, o) = ojer_commander();
    let h = ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.prompt.contains("Ojer Taq") && r.choices.is_empty() {
            return Answer::No;
        }
        if r.prompt.contains("Ojer Taq") {
            return Answer::Pick(r.choices.iter().position(|c| c.to_lowercase().starts_with("no")).unwrap_or(1));
        }
        Answer::Yes
    });
    g.humans.add(P, Arc::new(h));
    zones::die(&mut g, o, "destroy").unwrap();
    settle(&mut g);
    assert!(g.player(P).cmd_in_zone && named(&g, P, "Ojer Taq").is_empty());
}

#[test]
fn ojer_taq_commander_copied_by_a_clone() {
    // the Image dies as a copy of our commander: it is no commander, and the commander stays where it is
    let (mut g, o) = ojer_commander();
    let i = perm(&mut g, P, "Phantasmal Image");
    settle(&mut g); // the legend rule keeps one
    let left = named(&g, P, "Ojer Taq");
    assert_eq!(left.len(), 1);
    if left == [o] {
        assert!(!g.player(P).cmd_in_zone && !g.perm(i).on_bf);
        assert!(g.player(P).gy.contains(&card(&g, "Phantasmal Image")));
    }
}

// ================================================================== 7. Isochron Scepter
/// the copy ceases to exist; a card of the same name that the copy draws is a real card and stays
#[test]
#[ignore = "adv: the Scepter removes a real card its copy drew, open"]
fn scepter_never_removes_a_real_card_of_the_same_name() {
    let mut bad = vec![];
    for person_plays in [true, false] {
        let mut g = game();
        if person_plays {
            person(&mut g, P, &[]);
        }
        let s = scepter_with(&mut g, "Opt");
        let c = card(&g, "Opt");
        pool(&mut g, P, if person_plays { "CC" } else { "" });
        g.player_mut(P).library = vec![c; 6];
        g.player_mut(P).hand.clear();
        lands(&mut g, P, "Island", 2, false);
        if person_plays {
            assert_eq!(use_perm(&mut g, P, s), None);
        } else {
            let o = offered(&mut g, P, "Isochron Scepter").expect("the AI casts Opt");
            perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        }
        settle(&mut g);
        let pl = g.player(P);
        let total = [&pl.hand, &pl.library, &pl.gy].iter().map(|z| count(&g, z, "Opt")).sum::<usize>();
        if (total, count(&g, &pl.exile, "Opt")) != (6, 1) || count(&g, &pl.hand, "Opt") != 1 {
            bad.push((person_plays, total, count(&g, &pl.hand, "Opt")));
        }
    }
    assert!(bad.is_empty(), "six real cards, one of them drawn; (person, real cards left, in hand): {bad:?}");
}

/// the first activation taps the lands when the rocks are tapped: their colours are then spent
#[test]
#[ignore = "adv: the lands that start the loop are counted twice, open"]
fn scepter_line_with_tapped_rocks_has_spent_its_lands() {
    let board = |lands_n: &[&str]| {
        let mut g = game_for("jin_gitaxias");
        g.player_mut(P).hand.clear();
        scepter_with(&mut g, "Dramatic Reversal");
        for n in ["Sol Ring", "Mind Stone"] {
            let m = perm(&mut g, P, n);
            g.perm_mut(m).tapped = true;
        }
        for n in lands_n {
            lands(&mut g, P, n, 1, false);
        }
        library(&mut g, P, &["Walking Ballista", "Island"]);
        hand(&mut g, P, &["Demonic Tutor"]);
        g
    };
    assert!(line_ready(&board(&["Swamp", "Island", "Island"]), P, SCEPTER_LINE), "control: the Swamp is left");
    assert!(
        !line_ready(&board(&["Swamp", "Island"]), P, SCEPTER_LINE),
        "both lands pay for the first copy: no {{B}} is left"
    );
}

/// a land is no part of the untap loop: its colour is not unlimited
#[test]
fn scepter_line_a_land_makes_its_colour_once() {
    let mut g = game_for("jin_gitaxias");
    g.player_mut(P).hand.clear();
    scepter_with(&mut g, "Dramatic Reversal");
    perm(&mut g, P, "Sol Ring");
    perm(&mut g, P, "Mind Stone");
    lands(&mut g, P, "Swamp", 1, true);
    library(&mut g, P, &["Walking Ballista", "Island"]);
    hand(&mut g, P, &["Demonic Tutor"]);
    assert!(!line_ready(&g, P, SCEPTER_LINE), "the Swamp is tapped and stays tapped");
}

#[test]
#[ignore = "adv: Urza's free spells ignore the free-spell counters, open"]
fn sink_urza_under_a_free_spell_lock() {
    let mut bad = vec![];
    for stop in ["Boromir, Warden of the Tower", "Void Mirror", "Lavinia, Azorius Renegade", "Drannith Magistrate"] {
        let mut g = game_for("jin_gitaxias");
        rings(&mut g, 5);
        library(&mut g, P, &["Counterspell", "Mind Stone", "Sol Ring", "Rocket Launcher"]);
        perm(&mut g, P, "Urza, Lord High Artificer");
        assert!(line_ready(&g, P, MONOLITH_LINE), "control");
        perm(&mut g, Q, stop);
        if line_ready(&g, P, MONOLITH_LINE) {
            bad.push(stop);
        }
    }
    assert!(bad.is_empty(), "Urza plays the cards for no mana: each is countered under {bad:?}");
}

// ================================================================== 8. the Skullclamp AI
/// equip as long as it is offered, all options taken in turn: how often, and what died
fn clamp_spree(g: &mut Game) -> usize {
    for n in 0..50 {
        let Some(o) = offered(g, P, "Skullclamp") else { return n };
        if !perform(g, P, o.act.as_ref().unwrap()).unwrap() {
            return n;
        }
        settle(g);
    }
    50
}

#[test]
fn ai_clamp_ends_with_the_creatures() {
    let mut g = game_for("lurrus");
    lands(&mut g, P, "Plains", 20, false);
    perm(&mut g, P, "Skullclamp");
    perm(&mut g, P, "Skullclamp");
    for _ in 0..3 {
        token(&mut g, P, 1);
    }
    token(&mut g, P, 3);
    token(&mut g, P, 3);
    let n = clamp_spree(&mut g);
    assert!(n <= 7, "{n} equips");
}

#[test]
fn ai_clamp_and_undying_ends() {
    let mut g = game_for("mikaeus");
    lands(&mut g, P, "Swamp", 20, false);
    perm(&mut g, P, "Skullclamp");
    perm(&mut g, P, "Butcher Ghoul");
    perm(&mut g, P, "Kitchen Finks");
    let n = clamp_spree(&mut g);
    assert!(n <= 8, "{n} equips");
}

/// draws that go to someone else, or are cut to one, are no reason to kill a creature
#[test]
#[ignore = "adv: the AI clamps for cards a Notion Thief takes, open"]
fn ai_clamp_under_a_notion_thief() {
    let mut g = game_for("lurrus");
    lands(&mut g, P, "Plains", 1, false);
    perm(&mut g, P, "Skullclamp");
    token(&mut g, P, 1);
    assert!(offered(&mut g, P, "Skullclamp").is_some(), "control");
    perm(&mut g, Q, "Notion Thief");
    assert!(offered(&mut g, P, "Skullclamp").is_none(), "Q would draw both cards");
}

/// the only outlet of a loop that wins this turn is worth more than two cards
#[test]
fn ai_does_not_clamp_what_its_ready_line_needs() {
    let mut g = game_for(YAWG_DECK);
    g.player_mut(P).hand.clear();
    lands(&mut g, P, "Swamp", 1, false);
    perm(&mut g, P, "Skullclamp");
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, P, "Bastion of Remembrance");
    perm(&mut g, P, "Viscera Seer");
    let t = token(&mut g, P, 3);
    let _ = t;
    turn::take_turn(&mut g, P).unwrap();
    assert!(g.over && g.winner == Some(P));
}

/// the drain loop is one land short this turn and its only outlet is a Viscera Seer: clamping the Seer to death gives
/// the win of the next turn away
#[test]
#[ignore = "adv: the AI clamps its only sacrifice outlet to death, open"]
fn ai_does_not_clamp_the_outlet_of_next_turns_win() {
    let mut g = game_for(YAWG_DECK);
    g.player_mut(P).hand.clear();
    lands(&mut g, P, "Swamp", 1, false);
    lands(&mut g, P, "Swamp", 5, true);
    perm(&mut g, P, "Skullclamp");
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Blood Artist");
    let seer = perm(&mut g, P, "Viscera Seer");
    token(&mut g, P, 3);
    hand(&mut g, P, &["Exquisite Blood"]);
    let mut next = g.clone();
    for l in next.player(P).lands.clone() {
        next.perm_mut(l).tapped = false;
    }
    assert!(line_ready(&next, P, BOND_LINE), "control: it wins once the lands untap");
    clamp_spree(&mut g);
    assert!(g.perm(seer).on_bf, "the only sacrifice outlet was clamped to death");
}

// ================================================================== 10. the four items the report left open
#[test]
#[ignore = "adv: Blood Artist targets a hexproof opponent, open"]
fn open_item_blood_artist_ai_targets_a_hexproof_opponent() {
    let mut g = four();
    perm(&mut g, P, "Blood Artist");
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    perm(&mut g, Q, "Grave Titan");
    perm(&mut g, Q, "Grave Titan");
    let l = g.player(Q).life;
    let t = token(&mut g, P, 1);
    zones::die(&mut g, t, "sac").unwrap();
    settle(&mut g);
    assert_eq!(g.player(Q).life, l, "\"target player\": Q has hexproof");
    assert_eq!(g.player(R).life + g.player(S).life, 79, "another opponent is a legal target");
}

#[test]
#[ignore = "adv: Sephiroth targets a hexproof opponent, open"]
fn open_item_blood_artists_kin_target_a_hexproof_opponent() {
    let mut bad = vec![];
    for n in ["Falkenrath Noble", "Vengeful Bloodwitch", "Sephiroth, Fabled SOLDIER // Sephiroth, One-Winged Angel"] {
        let mut g = four();
        perm(&mut g, P, n);
        perm(&mut g, Q, "Shalai, Voice of Plenty");
        perm(&mut g, Q, "Grave Titan");
        perm(&mut g, Q, "Grave Titan");
        let l = g.player(Q).life;
        let t = token(&mut g, P, 1);
        zones::die(&mut g, t, "sac").unwrap();
        settle(&mut g);
        if g.player(Q).life != l {
            bad.push(n);
        }
    }
    assert!(bad.is_empty(), "a hexproof opponent was targeted by {bad:?}");
}

#[test]
#[ignore = "adv: Sculpting Steel copies Skullclamp, not the Mirror, open"]
fn open_item_sculpting_steel_takes_skullclamp_over_a_cursed_mirror() {
    let mut g = game();
    perm(&mut g, P, "Cursed Mirror");
    perm(&mut g, P, "Skullclamp");
    perm(&mut g, Q, "Grave Titan");
    let before = named(&g, P, "Skullclamp").len();
    cast_now(&mut g, P, "Sculpting Steel", None);
    assert_eq!(
        named(&g, P, "Skullclamp").len(),
        before,
        "a Cursed Mirror that is a hasty Grave Titan is the better copy"
    );
}

#[test]
#[ignore = "adv: the tutor sink ignores Opposition Agent, open"]
fn open_item_tutor_sink_under_opposition_agent() {
    let mut g = game_for("jin_gitaxias");
    rings(&mut g, 5);
    lands(&mut g, P, "Swamp", 1, false);
    library(&mut g, P, &["Walking Ballista", "Island", "Island"]);
    hand_only(&mut g, P, &["Demonic Tutor"]);
    assert!(line_ready(&g, P, MONOLITH_LINE), "control");
    perm(&mut g, Q, "Opposition Agent");
    assert!(!line_ready(&g, P, MONOLITH_LINE), "the Agent takes the Ballista");
}
