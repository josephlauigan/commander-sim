//! Sixth repair round on the shared-cause review: what a person holds is theirs to use (D2), a loop reads the board
//! again after its windows (D3), what a line says it delivers (D5, D6), Urza's random loop, thefts (D8, D11), the
//! drain's targets (D13), a drawn game (D14) and Containment Priest (D20).

use sim_core::control::Answer;
use sim_core::engine::{combat, life, stack, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const KR: &str = "kraum-tymna-blue-breach-midrange";
const KRENKO: &str = "krenko-mono-red-goblins";

fn seats(keys: &[&str]) -> Game {
    let mut g = table(keys);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..keys.len() {
        g.player_mut(PlayerId(q as u8)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

fn body(g: &mut Game, who: PlayerId, p: i32, t: i32) -> PermId {
    let m = token(g, who, p.max(1));
    g.perm_mut(m).pow = p;
    g.perm_mut(m).tgh = t;
    m
}

fn fight(g: &mut Game, atk: &[PermId], blocks: &[(PermId, PermId)]) {
    g.step = Step::Combat;
    g.in_combat = atk.to_vec();
    g.atk_targets = atk.iter().map(|&a| (a, Q)).collect();
    if let Err(e) = combat::resolve_blocks(g, P, atk.to_vec(), Q, blocks.to_vec(), &mut 0) {
        panic!("{e:?}: {:?}", g.log);
    }
    settle(g);
}

/// Q's answers: at the first priority the given action (then pass); a choice is the first option holding one of
/// `wants`, taken in order; a yes/no is yes unless `no`
struct Person {
    asked: Arc<Mutex<Vec<String>>>,
}

fn person(g: &mut Game, who: PlayerId, act: serde_json::Value, wants: &'static [&'static str], no: bool) -> Person {
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = asked.clone();
    let mut act = Some(act);
    let mut next = 0;
    let h = ScriptHuman::from_fn(move |r| {
        seen.lock().unwrap().push(format!("{}: {} {:?}", r.kind, r.prompt, r.choices));
        match r.kind {
            "priority" => Answer::Action(match act.take().filter(|a| !a.is_null()) {
                Some(a) => a,
                None => serde_json::json!({"do":"pass"}),
            }),
            _ if r.choices.len() == 2 && r.choices[0] == "yes" => Answer::Pick(no as usize),
            _ => {
                let k = wants.get(next).and_then(|w| r.choices.iter().position(|c| c.contains(w)));
                if let Some(k) = k {
                    next += 1;
                    Answer::Pick(k)
                } else {
                    Answer::Cancel
                }
            }
        }
    });
    g.humans.add(who, Arc::new(h));
    Person { asked }
}

impl Person {
    fn log(&self) -> String {
        self.asked.lock().unwrap().join("\n")
    }
}

fn cast0() -> serde_json::Value {
    serde_json::json!({"do":"cast","card":0})
}

fn pass() -> serde_json::Value {
    serde_json::Value::Null
}

/// P attacks Q with a 3/3 and a 9/9; Q holds `names`, has four of each basic untapped and mana in the pool
fn attacked(names: &[&str]) -> (Game, PermId, PermId) {
    let mut g = seats(&["mikaeus", KR, KRENKO]);
    let a = body(&mut g, P, 3, 3);
    let b = body(&mut g, P, 9, 9);
    for land in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        lands(&mut g, Q, land, 3, false);
    }
    hand(&mut g, Q, names);
    for c in "WWWUUUBBRRGGCCCCCC".chars() {
        g.player_mut(Q).pool.add(c, 1);
    }
    (g, a, b)
}

fn holds(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).hand.iter().any(|&c| &*g.db.get(c).name == name)
}

const DEFENCES: &[&str] = &[
    "Aetherize",
    "Constant Mists",
    "Razorgrass Ambush // Razorgrass Field",
    "Dizzy Spell",
    "Icy Reception",
    "Amazing Acrobatics",
    "Heroic Sacrifice",
    "Akroma's Will",
    "Mandate of Peace",
    "Galadhrim Ambush",
    "Judgment of Alexander",
    "The Wandering Emperor",
    "Eiganjo, Seat of the Empire",
    "Talon Gates of Madara",
    "Yawgmoth, Thran Physician",
    "Swords to Plowshares",
];

/// a person who passes keeps every card and every land, however the attack goes
#[test]
fn an_attack_on_a_person_casts_nothing_of_theirs() {
    for name in DEFENCES {
        let (mut g, a, b) = attacked(&[name]);
        g.player_mut(Q).life = 10; // a lethal attack
        person(&mut g, Q, pass(), &[], false);
        let pool = g.player(Q).pool.total();
        fight(&mut g, &[a, b], &[]);
        assert!(holds(&g, Q, name), "{name} left the hand");
        assert_eq!(g.player(Q).pool.total(), pool, "{name}: mana spent");
        assert!(g.player(Q).lands.iter().all(|&l| !g.perm(l).tapped), "{name}: a land was tapped");
        assert!(!g.player(Q).alive, "{name}: nothing was done for them");
    }
}

/// the same for permanents with abilities the AI takes by itself
#[test]
fn an_attack_on_a_person_uses_none_of_their_permanents() {
    for name in ["Spore Frog", "Kor Haven", "Cromat", "Sisters of Stone Death", "Tajic, Legion's Edge"] {
        let (mut g, a, b) = attacked(&[]);
        let m = if name == "Kor Haven" { lands(&mut g, Q, name, 1, false)[0] } else { perm(&mut g, Q, name) };
        g.player_mut(Q).life = 10;
        person(&mut g, Q, pass(), &[], false);
        let pool = g.player(Q).pool.total();
        let blocks = if name == "Cromat" || name.starts_with("Sisters") { vec![(a, m)] } else { vec![] };
        fight(&mut g, &[a, b], &blocks);
        assert_eq!(g.player(Q).pool.total(), pool, "{name}: mana spent");
        assert!(!g.perm(m).tapped, "{name}: tapped");
        assert!(g.perm(b).on_bf && !g.perm(b).tapped, "{name}: used on the attacker");
    }
}

/// and each can be cast by the person, with the choices the card gives
#[test]
fn a_person_casts_aetherize() {
    let (mut g, a, b) = attacked(&["Aetherize"]);
    person(&mut g, Q, cast0(), &[], false);
    fight(&mut g, &[a, b], &[]);
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf, "both attackers returned");
    assert_eq!(g.player(Q).life, 40);
}

#[test]
fn a_person_casts_constant_mists_with_and_without_buyback() {
    for back in [false, true] {
        let (mut g, a, b) = attacked(&["Constant Mists"]);
        let wants: &'static [&'static str] = if back { &["Plains"] } else { &["none"] };
        let h = person(&mut g, Q, cast0(), wants, false);
        let n = g.player(Q).lands.len();
        fight(&mut g, &[a, b], &[]);
        assert_eq!(g.player(Q).life, 40, "{}", h.log());
        assert_eq!(holds(&g, Q, "Constant Mists"), back, "{}", h.log());
        assert_eq!(g.player(Q).lands.len(), n - back as usize);
    }
}

#[test]
fn a_person_targets_razorgrass_ambush_and_the_shrinkers() {
    for (name, died, took) in
        [("Razorgrass Ambush // Razorgrass Field", true, 9), ("Dizzy Spell", false, 9), ("Icy Reception", false, 9)]
    {
        let (mut g, a, b) = attacked(&[name]);
        let h = person(&mut g, Q, cast0(), &["3/3"], false);
        fight(&mut g, &[a, b], &[]);
        assert_eq!(g.perm(a).on_bf, !died, "{name}: {}", h.log());
        assert_eq!(40 - g.player(Q).life, took, "{name}: {}", h.log());
        assert!(!holds(&g, Q, name), "{name}: cast");
    }
}

#[test]
fn a_person_taps_with_amazing_acrobatics_and_redirects_with_heroic_sacrifice() {
    let (mut g, a, b) = attacked(&["Amazing Acrobatics"]);
    let idle = body(&mut g, P, 1, 1);
    let h = person(&mut g, Q, cast0(), &["1/1", "no more"], false);
    fight(&mut g, &[a, b], &[]);
    assert!(g.perm(idle).tapped, "{}", h.log());

    let (mut g, a, b) = attacked(&["Heroic Sacrifice"]);
    let big = body(&mut g, Q, 1, 20);
    let _small = body(&mut g, Q, 1, 1);
    let h = person(&mut g, Q, cast0(), &["1/20"], false);
    fight(&mut g, &[a, b], &[]);
    assert_eq!(g.player(Q).life, 40, "{}", h.log());
    assert!(g.perm(big).on_bf, "{}", h.log());
}

/// the abilities are the person's to use, in the declare blockers step
#[test]
fn a_person_uses_the_defensive_abilities_of_their_permanents() {
    // Spore Frog
    let (mut g, a, b) = attacked(&[]);
    let frog = perm(&mut g, Q, "Spore Frog");
    let h = person(&mut g, Q, serde_json::json!({"do":"use","perm":0}), &["prevent all combat damage"], false);
    fight(&mut g, &[a, b], &[]);
    assert!(!g.perm(frog).on_bf && g.player(Q).life == 40, "{}", h.log());

    // Kor Haven on the 9/9
    let (mut g, a, b) = attacked(&[]);
    g.player_mut(Q).lands.clear();
    let haven = lands(&mut g, Q, "Kor Haven", 1, false)[0];
    let h = person(&mut g, Q, serde_json::json!({"do":"use","land":0}), &["prevent", "9/9"], false);
    fight(&mut g, &[a, b], &[]);
    assert_eq!(g.player(Q).life, 37, "{}", h.log());
    assert!(g.perm(haven).tapped);

    // Cromat destroys the creature it blocks; Sisters exile theirs
    for (name, want) in [("Cromat", "destroy target creature"), ("Sisters of Stone Death", "exile target creature")] {
        let (mut g, a, b) = attacked(&[]);
        let m = perm(&mut g, Q, name);
        g.perm_mut(m).sick = false;
        let wants: &'static [&'static str] =
            if name == "Cromat" { &["destroy target creature", "9/9"] } else { &["exile target creature", "9/9"] };
        let h = person(&mut g, Q, serde_json::json!({"do":"use","perm":0}), wants, false);
        fight(&mut g, &[a, b], &[(b, m)]);
        assert!(!g.perm(b).on_bf, "{name} ({want}): {}", h.log());
    }

    // Tajic gains first strike and kills the 3/3 before it strikes
    let (mut g, a, _) = attacked(&[]);
    let t = perm(&mut g, Q, "Tajic, Legion's Edge");
    g.perm_mut(t).sick = false;
    let h = person(&mut g, Q, serde_json::json!({"do":"use","perm":0}), &["first strike"], false);
    fight(&mut g, &[a], &[(a, t)]);
    assert!(!g.perm(a).on_bf && g.perm(t).on_bf, "{}", h.log());
}

/// "... you may pay": a person is asked, and pays only on yes
#[test]
fn a_person_is_asked_before_a_may_pay() {
    for no in [true, false] {
        let mut g = seats(&["mikaeus", KR]);
        let m = perm(&mut g, Q, "Cromat");
        g.player_mut(Q).pool.add('B', 1);
        g.player_mut(Q).pool.add('G', 1);
        let h = person(&mut g, Q, pass(), &[], no);
        sim_core::engine::removal::apply_removal(&mut g, Some(P), m, "destroy", None).unwrap();
        settle(&mut g);
        assert_eq!(g.player(Q).pool.total() == 2, no, "{}", h.log());
    }
}

/// Archon of Cruelty: the opponent chooses what they discard
#[test]
fn a_person_chooses_what_they_discard_to_archon_of_cruelty() {
    let mut g = seats(&["mikaeus", KR]);
    hand(&mut g, Q, &["Brainstorm", "Counterspell", "Ponder"]);
    let h = person(&mut g, Q, pass(), &["Ponder"], false);
    zones::archon_trig(&mut g, P, Some(Q)).unwrap();
    assert!(!holds(&g, Q, "Ponder") && holds(&g, Q, "Brainstorm") && holds(&g, Q, "Counterspell"), "{}", h.log());
}

/// The Craterhoof board of the fourth review: five attackers (Chulane 7/9, Drake, three tokens, Hoof) with trample and
/// three opponents at 6, each with one 0/300 blocker. A blocker stops one attacker only, so two attackers at an opponent
/// kill it, and five attackers can do that to two opponents, not three: "takes two", as the line says.
#[test]
fn five_attackers_kill_two_of_three_opponents_past_one_wall_each() {
    let (r, s) = (PlayerId(2), PlayerId(3));
    let mut g = seats(&["chulane-bant-value-combo", KR, KRENKO, "edgar-markov-mardu-vampires"]);
    let mut atk = vec![];
    for x in [7, 6, 6, 6, 10] {
        let m = body(&mut g, P, x, x);
        g.perm_mut(m).sick = false;
        g.perm_mut(m).eot_kw.push("trample");
        atk.push(m);
    }
    let walls: Vec<PermId> = [Q, r, s].iter().map(|&q| body(&mut g, q, 0, 300)).collect();
    for q in [Q, r, s] {
        g.player_mut(q).life = 6;
    }
    let groups = [(Q, vec![atk[0], atk[1]]), (r, vec![atk[2], atk[3]]), (s, vec![atk[4]])];
    g.step = Step::Combat;
    for ((q, v), &w) in groups.iter().zip(&walls) {
        g.in_combat = v.clone();
        g.atk_targets = v.iter().map(|&a| (a, *q)).collect();
        combat::resolve_blocks(&mut g, P, v.clone(), *q, vec![(v[0], w)], &mut 0).unwrap();
    }
    settle(&mut g);
    assert_eq!([Q, r, s].map(|q| g.player(q).alive), [false, false, true], "{:?}", g.log);
}
