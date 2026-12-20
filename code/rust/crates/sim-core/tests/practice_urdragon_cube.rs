//! Cosmic Cube in practice mode: the person is shown the top six, offered the spells they may cast free (mana value up to
//! the greatest power among their attackers), asked for the target, and for a cost increase (Grand Arbiter Augustin IV);
//! "cast nothing" or any cancel puts all six on the bottom. The bot's side is cards_urdragon_cube.rs.

mod play_common;
use play_common::*;
use sim_core::engine::combat;
use sim_core::ids::CardId;
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<String>>>;

fn tbl() -> Game {
    let mut g = table(&["scion_dragons_retired", "miirym-temur-dragons", "urza-mono-blue-artifacts"]);
    g.active = Some(P0);
    perm(&mut g, P0, "Cosmic Cube");
    g
}

/// seat 0 as a person: every request is recorded as "kind: prompt [choices]"; `f` answers it (None: the first choice;
/// priority is passed, attacks and blocks are none)
fn person(g: &mut Game, f: impl Fn(&Request) -> Option<Answer> + Send + 'static) -> Log {
    let log: Log = Arc::new(Mutex::new(vec![]));
    let l2 = log.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        l2.lock().unwrap().push(format!("{}: {} {:?}", r.kind, r.prompt, r.choices));
        if &*r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        if let Some(a) = f(r) {
            return a;
        }
        if &*r.kind == "attack" || &*r.kind == "block" { Answer::Picks(vec![]) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h);
    log
}

fn text(r: &Request, word: &str) -> Answer {
    Answer::Pick(
        r.choices.iter().position(|c| c.contains(word)).unwrap_or_else(|| panic!("{word:?} in {:?}", r.choices)),
    )
}

fn asked(log: &Log, word: &str) -> bool {
    log.lock().unwrap().iter().any(|l| l.contains(word))
}

fn dump(log: &Log) -> String {
    log.lock().unwrap().join("\n")
}

fn top(g: &mut Game, names: &[&str]) -> Vec<CardId> {
    let cs: Vec<CardId> = names.iter().map(|n| take(g, P0, n)).collect();
    for &c in cs.iter().rev() {
        g.player_mut(P0).library.push(c);
    }
    cs
}

fn in_lib(g: &Game, name: &str) -> bool {
    g.player(P0).library.iter().any(|&c| &*g.db.get(c).name == name)
}

fn stat(g: &Game, name: &str) -> i64 {
    g.player(P0).stats.get(name).copied().unwrap_or(0)
}

/// P0 attacks with creatures of these powers; the Cube triggers
fn attack(g: &mut Game, powers: &[i32]) {
    let atk: Vec<PermId> = powers.iter().map(|&p| token(g, P0, p)).collect();
    combat::attack_triggers(g, P0, &atk, P1).unwrap();
}

#[test]
fn t29_the_person_sees_six_cards_and_is_offered_only_what_they_may_cast() {
    let mut g = tbl();
    top(&mut g, &["Hellkite Tyrant", "Forest", "Ancient Brass Dragon", "Sol Ring", "Island", "Mountain"]);
    let log =
        person(&mut g, |r| if r.prompt.starts_with("Cosmic Cube") { Some(text(r, "cast nothing")) } else { None });
    attack(&mut g, &[6]);
    let l = dump(&log);
    let q = l.lines().find(|x| x.contains("Cosmic Cube: cast a spell")).unwrap_or_else(|| panic!("{l}"));
    assert!(q.contains("mana value 6 or less"), "{q}");
    assert!(q.contains("Hellkite Tyrant") && q.contains("Sol Ring") && q.contains("cast nothing"), "{q}");
    assert!(
        !q.contains("Forest") && !q.contains("Island") && !q.contains("Ancient Brass Dragon"),
        "lands and the over-cap card are not offered: {q}"
    );
    assert_eq!(stat(&g, "jr_cube_cast"), 0);
}

#[test]
fn t29b_the_person_casts_the_card_they_pick_and_the_rest_go_to_the_bottom() {
    let mut g = tbl();
    top(&mut g, &["Hellkite Tyrant", "Forest", "Ancient Brass Dragon", "Sol Ring", "Island", "Mountain"]);
    let log = person(&mut g, |r| if r.prompt.starts_with("Cosmic Cube") { Some(text(r, "Sol Ring")) } else { None });
    let n = g.player(P0).library.len();
    attack(&mut g, &[6]);
    assert!(has_perm(&g, P0, "Sol Ring"), "{}", dump(&log));
    assert!(!has_perm(&g, P0, "Hellkite Tyrant"));
    assert_eq!(g.player(P0).library.len(), n - 1);
    assert!(in_lib(&g, "Hellkite Tyrant") && in_lib(&g, "Forest") && in_lib(&g, "Ancient Brass Dragon"));
}

#[test]
fn t30_the_person_aims_a_free_removal_spell() {
    let mut g = tbl();
    let big = perm(&mut g, P1, "Birds of Paradise");
    let small = perm(&mut g, P1, "Llanowar Elves");
    top(&mut g, &["Swords to Plowshares", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let log = person(&mut g, |r| {
        if r.prompt.starts_with("Swords to Plowshares: choose a target") {
            Some(text(r, "Llanowar Elves"))
        } else if r.prompt.starts_with("Cosmic Cube") {
            Some(text(r, "Swords to Plowshares"))
        } else {
            None
        }
    });
    attack(&mut g, &[1]);
    assert!(asked(&log, "Swords to Plowshares: choose a target"), "{}", dump(&log));
    assert!(!g.perm(small).on_bf, "the person's target is exiled: {}", dump(&log));
    assert!(g.perm(big).on_bf, "not the AI's pick");
}

#[test]
fn t31_cast_nothing_puts_all_six_on_the_bottom() {
    let mut g = tbl();
    top(&mut g, &["Hellkite Tyrant", "Sol Ring", "Forest", "Island", "Mountain", "Plains"]);
    let (n, hand) = (g.player(P0).library.len(), g.player(P0).hand.len());
    let _log =
        person(&mut g, |r| if r.prompt.starts_with("Cosmic Cube") { Some(text(r, "cast nothing")) } else { None });
    attack(&mut g, &[6]);
    assert_eq!(g.player(P0).library.len(), n);
    assert_eq!(g.player(P0).hand.len(), hand);
    assert!(!has_perm(&g, P0, "Hellkite Tyrant") && !has_perm(&g, P0, "Sol Ring"));
    let six: Vec<String> = g.player(P0).library[..6].iter().map(|&c| g.db.get(c).name.to_string()).collect();
    for want in ["Hellkite Tyrant", "Sol Ring", "Forest", "Island", "Mountain", "Plains"] {
        assert!(six.iter().any(|x| x == want), "{want} is on the bottom: {six:?}");
    }
}

#[test]
fn t32_cancelling_at_the_target_prompt_casts_nothing() {
    let mut g = tbl();
    let victim = perm(&mut g, P1, "Llanowar Elves");
    top(&mut g, &["Swords to Plowshares", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let n = g.player(P0).library.len();
    let _log = person(&mut g, |r| {
        if r.prompt.starts_with("Swords to Plowshares: choose a target") {
            Some(Answer::Decline)
        } else if r.prompt.starts_with("Cosmic Cube") {
            Some(text(r, "Swords to Plowshares"))
        } else {
            None
        }
    });
    attack(&mut g, &[1]);
    assert!(g.perm(victim).on_bf);
    assert_eq!(g.player(P0).library.len(), n, "all six went to the bottom");
    assert!(in_lib(&g, "Swords to Plowshares"));
    assert_eq!(stat(&g, "jr_cube_cast"), 0);
}

#[test]
fn t33_the_person_is_asked_to_pay_a_cost_increase_and_may_decline() {
    for pay in [false, true] {
        let mut g = tbl();
        perm(&mut g, P1, "Grand Arbiter Augustin IV");
        let ls = lands(&mut g, P0, "Forest", 1, false);
        top(&mut g, &["Sol Ring", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
        let log = person(&mut g, move |r| {
            if r.prompt.starts_with("Cosmic Cube: pay") {
                Some(Answer::Pick(if pay { 0 } else { 1 }))
            } else if r.prompt.starts_with("Cosmic Cube: cast a spell") {
                Some(text(r, "Sol Ring"))
            } else {
                None
            }
        });
        attack(&mut g, &[1]);
        assert!(asked(&log, "Cosmic Cube: pay {1}"), "{}", dump(&log));
        assert_eq!(has_perm(&g, P0, "Sol Ring"), pay, "{}", dump(&log));
        assert_eq!(g.perm(ls[0]).tapped, pay);
        if !pay {
            assert!(in_lib(&g, "Sol Ring"));
        }
    }
}

#[test]
fn t33b_a_card_the_person_cannot_pay_the_increase_for_is_not_offered() {
    let mut g = tbl();
    perm(&mut g, P1, "Grand Arbiter Augustin IV");
    top(&mut g, &["Sol Ring", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let log = person(&mut g, |_| None);
    attack(&mut g, &[1]);
    assert!(!asked(&log, "Cosmic Cube: cast a spell"), "no land open: nothing to offer: {}", dump(&log));
    assert!(in_lib(&g, "Sol Ring"));
}

#[test]
fn t25b_a_person_casts_an_x_spell_with_x_zero() {
    let mut g = tbl();
    top(&mut g, &["Walking Ballista", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let log =
        person(&mut g, |r| if r.prompt.starts_with("Cosmic Cube") { Some(text(r, "Walking Ballista")) } else { None });
    attack(&mut g, &[3]);
    let ballista = card(&g, "Walking Ballista");
    assert_eq!(stat(&g, "jr_cube_cast"), 1, "{}", dump(&log));
    assert!(g.player(P0).gy.contains(&ballista), "cast with X = 0 it is a 0/0 and dies: {}", dump(&log));
}
