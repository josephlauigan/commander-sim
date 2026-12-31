//! Sixth repair round on the shared-cause review: what a person holds is theirs to use (D2), a loop reads the board
//! again after its windows (D3), what a line says it delivers (D5, D6), Urza's random loop, thefts (D8, D11), the
//! drain's targets (D13), a drawn game (D14) and Containment Priest (D20).

use sim_core::control::Answer;
use sim_core::engine::{cast, combat, life, stack, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{combos, urza_loop};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, Step};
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
    let mut g = seats(&["mikaeus_retired", KR, KRENKO]);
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
    // ("done": the creatures are targets, named as the spell is cast, CR 601.2c, not picked as it resolves)
    let h = person(&mut g, Q, cast0(), &["1/1", "done"], false);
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
        let mut g = seats(&["mikaeus_retired", KR]);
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
    let mut g = seats(&["mikaeus_retired", KR]);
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

// ------------------------------------------------------------------ Urza's random loop (the two boards lost in the
// fourth review: Rings of Brighthearth + Basalt Monolith + Urza with no certain finisher)

const MONOLITH: &str = "Power Artifact / Rings of Brighthearth + Monolith";

/// P with Urza, the Monolith, the Rings and three Islands; `library` in place of the deck's, or the deck's own without
/// the pieces
fn urza_board(key: &str, seed: u64, library: Option<&[&str]>) -> Game {
    let mut g = table_with(&[key, KR, KRENKO, "edgar-markov-mardu-vampires"], seed, 40);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    let pieces = ["Urza, Lord High Artificer", "Basalt Monolith", "Rings of Brighthearth"];
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    // (first: the testkit takes a land it puts out from the library)
    lands(&mut g, P, "Island", 3, false);
    match library {
        Some(names) => {
            let v: Vec<_> = names.iter().map(|n| card(&g, n)).collect();
            g.player_mut(P).library = v;
        }
        None => {
            let gone: Vec<_> = pieces.iter().map(|n| card(&g, n)).collect();
            g.player_mut(P).library.retain(|c| !gone.contains(c));
        }
    }
    for n in pieces {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    g
}

fn odds(g: &Game) -> f64 {
    urza_loop::chance(g, P, &[]).unwrap_or(0.0)
}

/// the offered odds and the share of `n` seeds in which the line, carried out, wins; `blue`: all but that many Islands
/// are tapped
fn played_out_with(key: &str, library: Option<&[&str]>, blue: usize, n: u64) -> (f64, f64) {
    let i = combos::combo_index(MONOLITH).unwrap();
    let board = |seed| {
        let mut g = urza_board(key, seed, library);
        for l in g.player(P).lands.clone().into_iter().skip(blue) {
            g.perm_mut(l).tapped = true;
        }
        g
    };
    let offered = odds(&board(1));
    let mut wins = 0;
    for seed in 0..n {
        let mut g = board(seed);
        combos::attempt(&mut g, P, i as i64).unwrap();
        settle(&mut g);
        wins += u64::from((1..4).all(|q| !g.player(PlayerId(q)).alive));
        assert!(g.player(P).alive, "seed {seed}: the loop never costs p the game");
    }
    (offered, wins as f64 / n as f64)
}

fn played_out(key: &str, library: Option<&[&str]>, n: u64) -> (f64, f64) {
    played_out_with(key, library, 3, n)
}

/// four standard deviations of the share of `n` seeds, and a little for a small n
fn close(offered: f64, won: f64, n: u64) -> bool {
    (offered - won).abs() <= 4.0 * (offered * (1.0 - offered) / n as f64).sqrt() + 0.005
}

#[test]
fn urzas_odds_are_those_of_the_cards_left() {
    let lib = |names: &[&str]| odds(&urza_board("jin_gitaxias_retired", 1, Some(names)));
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} != {b}");
    let (b, i) = ("Walking Ballista", "Island");
    // one fetcher and the Ballista: whichever comes first
    near(lib(&[b, "Staff of Domination", i, i, i]), 0.5);
    near(lib(&[b, "Staff of Domination", "Fabricate", i, i, i]), 2.0 / 3.0);
    // The One Ring draws one of what is left
    near(lib(&[b, "The One Ring", i]), 1.0 / 3.0);
    // Mystic Forge: the new top card is seen after each activation
    near(lib(&[b, "Mystic Forge", i, i]), 3.0 / 8.0);
    // nothing that gets at the Ballista
    near(lib(&[b, i, i, i]), 0.0);
    // Reshape and Whir cast free have X = 0; a Ballista exiled has none either
    near(lib(&[b, "Reshape", "Whir of Invention", i]), 0.0);
    near(lib(&["Staff of Domination", i, i]), 0.0);
}

#[test]
fn urzas_loop_wins_as_often_as_its_odds() {
    let (b, i, ring) = ("Walking Ballista", "Island", "The One Ring");
    let (br, tc, tm, po) = ("Brainstorm", "Thoughtcast", "Thought Monitor", "Ponder");
    let (top, forge, sol) = ("Sensei's Divining Top", "Mystic Forge", "Sol Ring");
    // (the cards, and the untapped Islands)
    let boards: [(&[&str], usize); 14] = [
        (&[b, "Staff of Domination", i, i, i], 3),
        (&[b, ring, i], 3),
        (&[b, forge, i, i], 3),
        (&[b, "Fabricate", "Trinket Mage", sol, "Mind Stone", i, i], 3),
        (&[b, forge, top, sol, "Mind Stone", "Counterspell", i, i, i], 3),
        (&[b, tm, tc, br, po, sol, i, i, i, i, i, i], 3),
        (&[b, "Tezzeret, Cruel Captain", "Tezzeret the Seeker", "Inventors' Fair", i, i, i, i], 3),
        (&[b, "Endless Atlas", "War Room", top, sol, i, i, i, i, i], 3),
        // a Brainstorm with a Ponder to give back, or nothing spare
        (&[b, br, po, i, i, i, i, i, i], 3),
        (&[b, br, tc, tm, top, ring], 3),
        // blue mana short
        (&[b, tm, tc, br, po, ring, i, i, i, i, i, i], 1),
        (&[b, br, tc, tm, po, ring, top, forge, sol, "Counterspell", i, i, i, i], 2),
        (&[b, br, tc, tm, po, i, i, i, i, i], 0),
        (&[b, br, tc, tm, ring, "Endless Atlas", "War Room", "Fabricate", sol, "Counterspell", i, i, i, i, i, i, i], 1),
    ];
    for (n, (lib, blue)) in boards.iter().enumerate() {
        let (offered, won) = played_out_with("jin_gitaxias_retired", Some(lib), *blue, 2000);
        eprintln!("board {n}: offered {offered:.4}, won {won:.4}");
        assert!(close(offered, won, 2000), "board {n} {lib:?}: offered {offered:.4}, won {won:.4}");
    }
}

/// the two boards of the review, with the decks' own libraries
#[test]
fn urzas_two_lost_wins_are_offered_and_played_out() {
    for key in ["jin_gitaxias_retired", "urza-mono-blue-artifacts"] {
        let i = combos::combo_index(MONOLITH).unwrap();
        let g = urza_board(key, 1, None);
        assert!(combos::ready_to_go(&g, P, i), "{key}: offered");
        let t = combos::all()[i].takes.unwrap()(&g, P);
        assert!(t.full(&g, P), "{key}: takes everyone");
        assert!(t.chance.is_some_and(|c| c > 0.5 && c < 1.0), "{key}: {:?}", t.chance);
        let (offered, won) = played_out(key, None, 1500);
        eprintln!("{key}: offered {offered:.4}, won {won:.4}");
        assert!(close(offered, won, 1500), "{key}: offered {offered:.4}, won {won:.4}");
    }
}

// ------------------------------------------------------------------ "takes" against real play-outs (D5, D6)

/// a small generator for the random boards
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// P's creatures that can attack in `g`
fn can_attack(g: &Game) -> Vec<PermId> {
    g.player(P)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m)
                && !x.tapped
                && (!x.noatk || sim_core::engine::values::epow(g, m) >= 3)
                && !sim_core::dsl::has_kw(g, m, "defender")
                && (!x.sick || combat::has_haste(g, m))
        })
        .collect()
}

/// q dies to these attackers whatever it blocks with, each block assignment played by the engine's combat
fn dies(g: &Game, q: PlayerId, atk: &[PermId]) -> bool {
    let blockers: Vec<PermId> =
        g.player(q).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).tapped).collect();
    let choices = atk.len() + 1;
    (0..choices.pow(blockers.len() as u32)).all(|code| {
        let mut left = code;
        let mut blocks = vec![];
        for &b in &blockers {
            let k = left % choices;
            left /= choices;
            if k > 0 {
                if !combat::can_block(g, b, atk[k - 1]) {
                    return true; // (no legal block: the same as one of the others)
                }
                blocks.push((atk[k - 1], b));
            }
        }
        let mut h = g.clone();
        h.log = None;
        h.step = Step::Combat;
        h.in_combat = atk.to_vec();
        h.atk_targets = atk.iter().map(|&a| (a, q)).collect();
        combat::resolve_blocks(&mut h, P, atk.to_vec(), q, blocks, &mut 0).unwrap();
        settle(&mut h);
        !h.player(q).alive
    })
}

/// whether one split of the attackers kills all of `claim`, and the most opponents one split kills
fn best_attack(g: &Game, claim: &[PlayerId]) -> (bool, usize) {
    let opps = [Q, PlayerId(2), PlayerId(3)];
    let atk = can_attack(g);
    let n = atk.len();
    let kills: Vec<Vec<bool>> = opps
        .iter()
        .map(|&q| {
            (0..1usize << n)
                .map(|mask| {
                    let v: Vec<PermId> = (0..n).filter(|i| mask & 1 << i != 0).map(|i| atk[i]).collect();
                    !v.is_empty() && dies(g, q, &v)
                })
                .collect()
        })
        .collect();
    let (mut claimed, mut most) = (claim.is_empty(), 0);
    for code in 0..4usize.pow(n as u32) {
        let mut left = code;
        let mut mask = [0usize; 3];
        for i in 0..n {
            if left % 4 > 0 {
                mask[left % 4 - 1] |= 1 << i;
            }
            left /= 4;
        }
        let dead: Vec<PlayerId> = (0..3).filter(|&k| kills[k][mask[k]]).map(|k| opps[k]).collect();
        most = most.max(dead.len());
        claimed |= claim.iter().all(|q| dead.contains(q));
    }
    (claimed, most)
}

/// a random Aluren board: Chulane and a few creatures, a finisher and a few creature cards in the library, opponents
/// with random life and blockers
fn aluren_board(seed: u64) -> (Game, &'static str) {
    let mut d = Dice(seed.wrapping_mul(0x9E37_79B9) | 1);
    let mut g = seats(&["chulane-bant-value-combo", KR, KRENKO, "edgar-markov-mardu-vampires"]);
    for n in ["Aluren", "Chulane, Teller of Tales"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    for _ in 0..d.roll(3) {
        let (pow, tgh) = (d.roll(7) as i32, 1 + d.roll(5) as i32);
        let m = body(&mut g, P, pow, tgh);
        g.perm_mut(m).sick = d.roll(4) == 0;
        g.perm_mut(m).tapped = d.roll(5) == 0;
        g.perm_mut(m).fly = d.roll(8) == 0;
    }
    lands(&mut g, P, "Forest", 12, false);
    hand(&mut g, P, &["Shrieking Drake"]);
    let finisher = if d.roll(2) == 0 { "Craterhoof Behemoth" } else { "Finale of Devastation" };
    let mut lib = vec![card(&g, "Wastes"); 10];
    lib.push(card(&g, finisher));
    for n in ["Llanowar Elves", "Coiling Oracle"] {
        if d.roll(2) == 0 {
            lib.push(card(&g, n));
        }
    }
    g.player_mut(P).library = lib;
    for q in [Q, PlayerId(2), PlayerId(3)] {
        let top = if d.roll(3) == 0 { 60 } else { 25 };
        g.player_mut(q).life = 1 + d.roll(top) as i32;
        for _ in 0..d.roll(4) {
            let tgh = match d.roll(8) {
                0 => 300,
                k => k as i32 * 2,
            };
            let m = body(&mut g, q, d.roll(9) as i32, tgh);
            match d.roll(6) {
                0 => g.perm_mut(m).eot_kw.push("lifelink"),
                1 => g.perm_mut(m).eot_kw.push("first strike"),
                2 => g.perm_mut(m).dt = true,
                _ => {}
            }
            g.perm_mut(m).tapped = d.roll(6) == 0;
        }
    }
    (g, finisher)
}

/// the loop's finish carried out: every creature card Aluren casts enters, then the finisher
fn play_finish(g: &Game, finisher: &str) -> Game {
    let mut h = g.clone();
    let cheap: Vec<CardId> = h
        .player(P)
        .library
        .iter()
        .chain(&h.player(P).hand)
        .copied()
        .filter(|&c| h.db.get(c).creature && h.db.get(c).cmc <= 3)
        .collect();
    // (the bouncers first: what they return is cast again after them)
    let mut cheap = cheap;
    cheap.sort_by_key(|&c| &*h.db.get(c).name != "Shrieking Drake");
    let others = cheap.iter().any(|&c| &*h.db.get(c).name != "Shrieking Drake");
    cheap.retain(|&c| others && &*h.db.get(c).name != "Shrieking Drake" || !others);
    if others {
        // a bouncer stays out when another free creature is cast after it: its trigger returns that one, cast again
        let drake = card(&h, "Shrieking Drake");
        h.player_mut(P).hand.retain(|&x| x != drake);
        let m = body(&mut h, P, 1, 1);
        h.perm_mut(m).fly = true;
        h.perm_mut(m).sick = true;
    }
    for c in cheap {
        let pl = h.player_mut(P);
        pl.library.retain(|&x| x != c);
        pl.hand.retain(|&x| x != c);
        zones::enter(&mut h, P, c, zones::Enter::default()).unwrap();
        settle(&mut h);
    }
    let c = card(&h, finisher);
    h.player_mut(P).library.retain(|&x| x != c);
    if finisher == "Finale of Devastation" {
        h.player_mut(P).hand.push(c);
        cast::cast_card(&mut h, P, c, "hand", Ctx { x: 10, ..Ctx::default() }).unwrap();
    } else {
        zones::enter(&mut h, P, c, zones::Enter::default()).unwrap();
    }
    settle(&mut h);
    h
}

/// D5, D6: what a draw loop's finish says it takes, against every split of the attack and every block, on 400 random
/// boards. Never more than a real attack can do.
#[test]
fn a_draw_finishs_takes_hold_up_in_play() {
    let line = combos::combo_index("Aluren + Chulane").unwrap();
    let (mut wrong_yes, mut wrong_no, mut boards, mut claims) = (vec![], vec![], 0, 0);
    for seed in 0..400 {
        let (mut g, finisher) = aluren_board(seed);
        if seed % 5 == 0 {
            perm(&mut g, Q, "Authority of the Consuls"); // what the loop puts in can't attack
        }
        let claim =
            if combos::ready_to_go(&g, P, line) { combos::all()[line].takes.unwrap()(&g, P).who } else { vec![] };
        let h = play_finish(&g, finisher);
        let (claimed, most) = best_attack(&h, &claim);
        boards += 1;
        claims += usize::from(!claim.is_empty());
        if !claimed {
            wrong_yes.push((seed, finisher, claim.clone(), most));
        }
        if most > claim.len() {
            wrong_no.push((seed, finisher, claim.len(), most));
        }
    }
    eprintln!(
        "draw finish: {boards} boards, {claims} claims, wrong yes {}, wrong no {}",
        wrong_yes.len(),
        wrong_no.len()
    );
    eprintln!("wrong yes: {:?}", &wrong_yes[..wrong_yes.len().min(12)]);
    eprintln!("wrong no: {:?}", &wrong_no[..wrong_no.len().min(12)]);
    assert!(wrong_yes.is_empty(), "{wrong_yes:?}");
}

/// an Urza board with no Ballista and no Oracle: what is left is an Aetherflux Reservoir among a random library
fn reservoir_board(seed: u64) -> Game {
    const POOL: [&str; 22] = [
        "Sol Ring",
        "Mind Stone",
        "Everflowing Chalice",
        "Counterspell",
        "Swan Song",
        "Force of Will",
        "Pact of Negation",
        "Thoughtcast",
        "Brainstorm",
        "Ponder",
        "Thought Monitor",
        "Howling Mine",
        "Chrome Mox",
        "Mox Opal",
        "Snap",
        "Cyclonic Rift",
        "Mystical Tutor",
        "Sapphire Medallion",
        "Grim Monolith",
        "Isochron Scepter",
        "Island",
        "Island",
    ];
    let mut d = Dice(seed.wrapping_mul(0x9E37_79B9) | 1);
    let mut g = urza_board("jin_gitaxias_retired", seed, Some(&[]));
    let mut lib = vec![];
    for _ in 0..12 + d.roll(20) {
        lib.push(card(&g, POOL[d.roll(POOL.len() as u64) as usize]));
    }
    let res = card(&g, "Aetherflux Reservoir");
    match d.roll(3) {
        0 => {
            let m = perm(&mut g, P, "Aetherflux Reservoir");
            g.perm_mut(m).sick = false;
        }
        1 => g.player_mut(P).hand.push(res),
        _ => lib.push(res),
    }
    g.player_mut(P).library = lib;
    // (lives around what a library that size pays for)
    let n = g.player(P).library.len() as u64;
    for q in 1..4 {
        g.player_mut(PlayerId(q)).life = 1 + d.roll(1 + n * n / 2) as i32;
    }
    g
}

/// every card of the library exiled by Urza and cast, the Reservoir first. A card that draws from the empty library is
/// only cast, never resolved: one sorcery-speed one at the end with the instants on top of it, the shots fired under
/// them. True when the life pays 50 for each shot owed.
fn reservoir_played(g: &Game) -> bool {
    const DRAWS: [&str; 4] = ["Thoughtcast", "Brainstorm", "Ponder", "Thought Monitor"];
    let mut h = g.clone();
    let shots: i32 = [1, 2, 3].iter().map(|&q| (h.player(PlayerId(q)).life + 49) / 50).sum();
    let res = card(&h, "Aetherflux Reservoir");
    let mut exiled = std::mem::take(&mut h.player_mut(P).library);
    exiled.reverse();
    h.player_mut(P).exile.extend(exiled.iter().copied());
    h.player_mut(P).mana.add(sim_core::engine::pool::Kind::C, 100_000);
    if let Some(&c) = h.player(P).hand.iter().find(|&&c| c == res) {
        cast::cast_card(&mut h, P, c, "hand", Ctx::default()).unwrap();
        settle(&mut h);
    } else if exiled.contains(&res) {
        h.player_mut(P).exile.retain(|&x| x != res);
        cast::cast_card(&mut h, P, res, "exile", Ctx::default()).unwrap();
        settle(&mut h);
    }
    let (mut fast, mut slow) = (0, 0);
    let rest: Vec<CardId> = h.player(P).exile.to_vec();
    for c in rest {
        let d = h.db.get(c);
        if d.land || !cast::cast_allowed(&h, P, c, "exile") {
            continue;
        }
        if DRAWS.contains(&&*d.name) {
            *(if d.instant { &mut fast } else { &mut slow }) += 1;
            continue;
        }
        h.player_mut(P).exile.retain(|&x| x != c);
        cast::cast_card(&mut h, P, c, "exile", Ctx::default()).unwrap();
        settle(&mut h);
    }
    let mut life = h.player(P).life;
    for i in 1..=fast + slow.min(1) {
        life += cast::casts_this_turn(&h, P) as i32 + i;
    }
    h.player(P).alive && life > 50 * shots
}

/// D5: the Reservoir finish an Urza line counts on, against casting every card for real, on 400 random libraries
#[test]
fn urzas_reservoir_finish_holds_up_in_play() {
    let line = combos::combo_index(MONOLITH).unwrap();
    let (mut wrong_yes, mut wrong_no, mut claims, mut wins) = (vec![], vec![], 0, 0);
    for seed in 0..400 {
        let g = reservoir_board(seed);
        let claim = combos::ready_to_go(&g, P, line) && combos::all()[line].takes.unwrap()(&g, P).full(&g, P);
        let won = reservoir_played(&g);
        claims += usize::from(claim);
        wins += usize::from(won);
        if claim && !won {
            wrong_yes.push(seed);
        }
        if !claim && won {
            wrong_no.push(seed);
        }
    }
    eprintln!(
        "reservoir: 400 boards, {claims} claims, {wins} play-outs win, wrong yes {}, wrong no {}",
        wrong_yes.len(),
        wrong_no.len()
    );
    eprintln!("wrong yes: {:?}", &wrong_yes[..wrong_yes.len().min(12)]);
    eprintln!("wrong no: {:?}", &wrong_no[..wrong_no.len().min(12)]);
    assert!(wrong_yes.is_empty(), "{wrong_yes:?}");
}

// ------------------------------------------------------------------ parsed searches keep their mana value limit

/// "Search your library for ... with mana value N or less / or greater": the limit was lost in parsing, so Trinket
/// Mage fetched any artifact
#[test]
fn a_parsed_search_keeps_its_mana_value_limit() {
    // (the tutor, a card within its limit, and one the search would rather have)
    let cases = [
        ("Trinket Mage", "Sol Ring", "Basalt Monolith"),
        ("Ranger of Eos", "Llanowar Elves", "Craterhoof Behemoth"),
        ("Fierce Empath", "Craterhoof Behemoth", "Llanowar Elves"),
    ];
    for (tutor, fits, beyond) in cases {
        let mut g = seats(&[KR, KRENKO]);
        g.player_mut(P).library = vec![card(&g, beyond); 3];
        let c = card(&g, fits);
        g.player_mut(P).library.push(c);
        perm(&mut g, P, tutor);
        settle(&mut g);
        assert!(holds(&g, P, fits), "{tutor} finds {fits}: {:?}", g.log);
        assert!(!holds(&g, P, beyond), "{tutor} does not find {beyond}");
    }
    // Protean Hulk, dying: a creature of mana value 6 or less
    let mut g = seats(&[KR, KRENKO]);
    g.player_mut(P).library = vec![card(&g, "Craterhoof Behemoth"), card(&g, "Llanowar Elves")];
    let hulk = perm(&mut g, P, "Protean Hulk");
    zones::die(&mut g, hulk, "destroy").unwrap();
    settle(&mut g);
    let on = |g: &Game, n: &str| g.player(P).perms.iter().any(|&m| g.perm(m).name == n);
    assert!(on(&g, "Llanowar Elves") && !on(&g, "Craterhoof Behemoth"), "{:?}", g.log);
}

/// Fiend Artisan's search is for mana value X or less, the X paid
#[test]
fn a_search_for_x_or_less_finds_no_more_than_the_x_paid() {
    let mut g = seats(&[KR, KRENKO]);
    g.player_mut(P).library = vec![card(&g, "Craterhoof Behemoth"), card(&g, "Coiling Oracle")];
    let artisan = perm(&mut g, P, "Fiend Artisan");
    g.perm_mut(artisan).sick = false;
    perm(&mut g, P, "Llanowar Elves");
    // {X}{B/G} with three Swamps: X = 2
    lands(&mut g, P, "Swamp", 3, false);
    assert!(sim_core::dsl::activate(&mut g, P, artisan, 1).unwrap());
    settle(&mut g);
    let on = |g: &Game, n: &str| g.player(P).perms.iter().any(|&m| g.perm(m).name == n);
    assert!(on(&g, "Coiling Oracle") && !on(&g, "Craterhoof Behemoth"), "{:?}", g.log);
}

/// Kinnan + Basalt + Thrasios: the draw of the deck, a Finale of Devastation with all the colourless mana and the
/// attack, played out. What the line says it takes dies to a real attack whatever is blocked.
#[test]
fn a_kinnan_finales_takes_hold_up_in_play() {
    let line = combos::combo_index("Kinnan + Basalt Monolith + Thrasios (draw the deck)").unwrap();
    let (mut claims, mut wrong_yes, mut wrong_no) = (0, vec![], 0);
    for seed in 0..200u64 {
        let mut d = Dice(seed.wrapping_mul(0x9E37_79B9) | 1);
        let mut g = seats(&["chulane-bant-value-combo", KR, KRENKO, "edgar-markov-mardu-vampires"]);
        for n in ["Kinnan, Bonder Prodigy", "Basalt Monolith", "Thrasios, Triton Hero"] {
            let m = perm(&mut g, P, n);
            g.perm_mut(m).sick = d.roll(3) == 0;
            g.perm_mut(m).tapped = n != "Basalt Monolith" && d.roll(6) == 0;
        }
        if d.roll(3) == 0 {
            let m = body(&mut g, P, 1 + d.roll(4) as i32, 1 + d.roll(4) as i32);
            g.perm_mut(m).tapped = d.roll(4) == 0;
        }
        lands(&mut g, P, "Forest", 3, false);
        lands(&mut g, P, "Island", 3, false);
        let mut lib = vec![card(&g, "Wastes"); 4];
        lib.push(card(&g, "Finale of Devastation"));
        if d.roll(2) == 0 {
            lib.push(card(&g, "Llanowar Elves"));
        }
        g.player_mut(P).library = lib;
        for q in [Q, PlayerId(2), PlayerId(3)] {
            g.player_mut(q).life = 1 + d.roll(90) as i32;
            for _ in 0..d.roll(5).saturating_sub(2) {
                let m = body(&mut g, q, d.roll(9) as i32, 1 + d.roll(12) as i32);
                if d.roll(5) == 0 {
                    g.perm_mut(m).eot_kw.push("lifelink");
                }
                g.perm_mut(m).tapped = d.roll(3) == 0;
            }
        }
        if seed % 5 == 0 {
            perm(&mut g, Q, "Authority of the Consuls");
        }
        let claim = combos::all()[line].takes.unwrap()(&g, P).who;
        let mut h = g.clone();
        let c = card(&h, "Finale of Devastation");
        h.player_mut(P).library.retain(|&x| x != c);
        h.player_mut(P).hand.push(c);
        h.player_mut(P).mana.add(sim_core::engine::pool::Kind::C, 200);
        cast::cast_card(&mut h, P, c, "hand", Ctx { x: 100, ..Ctx::default() }).unwrap();
        settle(&mut h);
        let (claimed, most) = best_attack(&h, &claim);
        claims += usize::from(!claim.is_empty());
        if !claimed {
            wrong_yes.push((seed, claim.clone()));
        } else if most > claim.len() {
            wrong_no += 1;
        }
    }
    println!("kinnan finale: 200 boards, {claims} claims, wrong yes {}, wrong no {wrong_no}", wrong_yes.len());
    assert!(wrong_yes.is_empty(), "{wrong_yes:?}");
}

// ------------------------------------------------------------------ what the fourth review did not test

fn give(g: &mut Game, m: PermId, kw: &'static str) {
    g.perm_mut(m).eot_kw.push(kw);
}

/// P, a person who passes, attacks Q's planeswalker with all of these
fn at_walker(g: &mut Game, loyalty: i32, atk: &[PermId], blocks: &[(PermId, PermId)]) -> PermId {
    let w = perm(g, Q, "Karn, the Great Creator");
    g.perm_mut(w).loyalty = Some(loyalty);
    person(g, P, pass(), &[], false);
    g.human_walker_atk = atk.iter().map(|&a| (a, w)).collect();
    fight(g, atk, blocks);
    w
}

/// several attackers on one planeswalker hit it together: it takes all of a step's damage, the player none of it, and
/// what was declared at it goes nowhere once it is gone
#[test]
fn several_attackers_on_a_planeswalker_hit_it_together() {
    let mut g = seats(&["arzakon_retired", KR]);
    let atk: Vec<PermId> = (0..3).map(|_| body(&mut g, P, 2, 2)).collect();
    let w = at_walker(&mut g, 9, &atk, &[]);
    assert_eq!(g.perm(w).loyalty, Some(3));
    assert_eq!(g.player(Q).life, 40);

    let mut g = seats(&["arzakon_retired", KR]);
    let atk: Vec<PermId> = (0..3).map(|_| body(&mut g, P, 3, 3)).collect();
    let w = at_walker(&mut g, 4, &atk, &[]);
    assert!(!g.perm(w).on_bf);
    assert_eq!(g.player(Q).life, 40, "nothing carries over to the player");

    // two first strikers kill it: the third attacker was attacking it too
    let mut g = seats(&["arzakon_retired", KR]);
    let atk: Vec<PermId> = (0..3).map(|_| body(&mut g, P, 3, 3)).collect();
    give(&mut g, atk[0], "first strike");
    give(&mut g, atk[1], "first strike");
    let w = at_walker(&mut g, 6, &atk, &[]);
    assert!(!g.perm(w).on_bf);
    assert_eq!(g.player(Q).life, 40);

    // a blocked trampler's excess goes to what it attacks, a blocked attacker without trample deals the walker nothing
    let mut g = seats(&["arzakon_retired", KR]);
    let atk: Vec<PermId> = (0..2).map(|_| body(&mut g, P, 5, 5)).collect();
    give(&mut g, atk[0], "trample");
    let blocks = [(atk[0], body(&mut g, Q, 0, 2)), (atk[1], body(&mut g, Q, 0, 2))];
    let w = at_walker(&mut g, 9, &atk, &blocks);
    assert_eq!(g.perm(w).loyalty, Some(6));
    assert_eq!(g.player(Q).life, 40);
}

/// several attackers on a battle take its defense counters together, and it is defeated once
#[test]
fn several_attackers_on_a_battle_defeat_it_once() {
    let mut g = seats(&["arzakon_retired", KR]);
    let c = card(&g, "Invasion of Ikoria // Zilortha, Apex of Ikoria");
    let w = sim_core::impls::card_models3::battle_enter(&mut g, P, c, 6).unwrap();
    settle(&mut g);
    assert_eq!(sim_core::impls::card_models3::protector(&g, w), Some(Q));
    let atk: Vec<PermId> = (0..2).map(|_| body(&mut g, P, 4, 4)).collect();
    person(&mut g, P, pass(), &["yes"], false);
    g.human_walker_atk = atk.iter().map(|&a| (a, w)).collect();
    fight(&mut g, &atk, &[]);
    assert!(!g.perm(w).on_bf);
    assert_eq!(g.player(Q).life, 40);
    let z = g.player(P).perms.iter().filter(|&&m| g.perm(m).name == "Zilortha, Apex of Ikoria").count();
    assert_eq!(z, 1, "{:?}", g.log);
}

/// the monarch changes with the first damage step that reaches them, and the second step of the same combat finds that
/// they are no longer the monarch
#[test]
fn the_monarch_changes_once_over_both_damage_steps() {
    let mut g = seats(&["arzakon_retired", KR]);
    g.monarch = Some(Q);
    let a = body(&mut g, P, 2, 2);
    give(&mut g, a, "double strike");
    let b = body(&mut g, P, 3, 3);
    fight(&mut g, &[a, b], &[]);
    assert_eq!(g.monarch, Some(P));
    assert_eq!(g.player(Q).life, 40 - 2 - 2 - 3);
    let taken = g.log.as_ref().unwrap().iter().filter(|l| l.contains("becomes the monarch")).count();
    assert_eq!(taken, 1, "{:?}", g.log);
}

/// a second combat has its own two damage steps: who struck first in the first one strikes first again
#[test]
fn an_extra_combat_has_its_own_damage_steps() {
    let mut g = seats(&["arzakon_retired", KR]);
    let a = body(&mut g, P, 2, 2);
    give(&mut g, a, "double strike");
    let b = body(&mut g, P, 3, 3);
    give(&mut g, b, "first strike");
    let c = body(&mut g, P, 5, 5);
    fight(&mut g, &[a, b, c], &[]);
    assert_eq!(g.player(Q).life, 40 - 12);
    for m in [a, b, c] {
        g.perm_mut(m).tapped = false;
    }
    g.in_combat.clear();
    fight(&mut g, &[a, b, c], &[]);
    assert_eq!(g.player(Q).life, 40 - 24);
}

/// Heroic Sacrifice's creature takes the first step's damage and dies before the second, whose damage reaches the
/// player: "if it's still on the battlefield"
#[test]
fn heroic_sacrifices_creature_dies_between_the_steps() {
    let mut g = seats(&["arzakon_retired", KR]);
    lands(&mut g, Q, "Plains", 3, false);
    let host = body(&mut g, Q, 1, 1);
    hand(&mut g, Q, &["Heroic Sacrifice"]);
    g.player_mut(Q).library = vec![card(&g, "Wastes"); 3];
    let a = body(&mut g, P, 3, 3);
    give(&mut g, a, "first strike");
    let b = body(&mut g, P, 2, 2);
    let c = card(&g, "Heroic Sacrifice");
    assert!(cast::cast_card(&mut g, Q, c, "hand", Ctx::default()).unwrap());
    settle(&mut g);
    fight(&mut g, &[a, b], &[]);
    assert!(!g.perm(host).on_bf);
    assert_eq!(g.player(Q).life, 40 - 2, "{:?}", g.log);
    assert_eq!(g.player(Q).hand.len(), 1, "one card for the creature's death");
}

/// an animated land taken and then taken back is its owner's land again when the animation ends
#[test]
fn an_animated_land_taken_and_taken_back_is_a_land_again() {
    use sim_core::engine::control::{Duration, gain_control};
    let mut g = seats(&["arzakon_retired", KR, KRENKO]);
    lands(&mut g, P, "Island", 1, false);
    let l = g.player(P).lands[0];
    let m = sim_core::impls::lands::animate(&mut g, P, l, 2, 2, &[], false);
    assert!(gain_control(&mut g, Q, m, Duration::Permanent));
    assert!(gain_control(&mut g, P, m, Duration::Permanent));
    settle(&mut g);
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    assert_eq!(g.player(P).lands, vec![l]);
    assert!(g.player(P).perms.is_empty() && g.player(Q).perms.is_empty() && g.player(Q).lands.is_empty());
}

/// "whenever one or more creatures deal combat damage" triggers once for each damage step, for all of its damage: a
/// first striker and another attacker give two, two creatures striking together one
#[test]
fn one_or_more_triggers_fire_once_for_each_damage_step() {
    let got = |g: &Game, n: &str| match n {
        "Grim Hireling" | "Prosperous Thief" => i64::from(g.player(P).treasures + g.player(P).tapped_treasures),
        "Norn's Decree" => i64::from(g.player(P).poison),
        _ => g.player(P).hand.len() as i64,
    };
    for (name, one) in [("Grim Hireling", 2), ("Prosperous Thief", 1), ("Mindblade Render", 1), ("Norn's Decree", 1)] {
        for first_strikers in [0, 1] {
            let mut g = seats(&["arzakon_retired", KR]);
            let owner = if name == "Norn's Decree" { Q } else { P };
            perm(&mut g, owner, name);
            g.player_mut(P).library = vec![card(&g, "Wastes"); 5];
            let atk: Vec<PermId> = (0..2).map(|_| body(&mut g, P, 2, 2)).collect();
            for &a in &atk {
                g.perm_mut(a).ttypes = vec!["warrior", "rogue"];
            }
            if first_strikers == 1 {
                give(&mut g, atk[0], "first strike");
            }
            fight(&mut g, &atk, &[]);
            assert_eq!(
                got(&g, name),
                one * (1 + first_strikers),
                "{name}, {first_strikers} first strikers: {:?}",
                g.log
            );
            // and a second combat triggers it again
            for &a in &atk {
                g.perm_mut(a).tapped = false;
            }
            fight(&mut g, &atk, &[]);
            assert_eq!(got(&g, name), 2 * one * (1 + first_strikers), "{name}, a second combat");
        }
    }
}

/// Spirit Link and The Aetherspark read all the damage their creature deals, to a blocker as much as to a player, in
/// each damage step
#[test]
fn spirit_link_and_the_aetherspark_read_damage_to_creatures() {
    for name in ["Spirit Link", "The Aetherspark"] {
        let mut g = seats(&["arzakon_retired", KR]);
        let a = body(&mut g, P, 5, 9);
        give(&mut g, a, "double strike");
        give(&mut g, a, "trample");
        let b = body(&mut g, Q, 1, 7);
        let m = perm(&mut g, P, name);
        g.perm_mut(m).attached = Some(a);
        let before = |g: &Game| if name == "Spirit Link" { g.player(P).life } else { g.perm(m).loyalty.unwrap() };
        let start = before(&g);
        fight(&mut g, &[a], &[(a, b)]);
        // first step: 5 to the blocker (lethal is 7). Second: 2 to it, 3 over
        assert_eq!(before(&g) - start, 10, "{name}: {:?}", g.log);
        assert_eq!(g.player(Q).life, 40 - 3, "{name}");
    }
}

// ------------------------------------------------------------------ random combats against a model of CR 510
#[derive(Clone, Copy)]
struct Fighter {
    pow: i32,
    tgh: i32,
    first: bool,
    double: bool,
    trample: bool,
    touch: bool,
    link: bool,
    alive: bool,
    marked: i32,
    poisoned: bool,
}

fn fighter(d: &mut Dice) -> Fighter {
    let pow = d.roll(6) as i32;
    Fighter {
        pow,
        tgh: 1 + d.roll(6) as i32,
        first: d.roll(4) == 0,
        double: d.roll(5) == 0,
        trample: d.roll(3) == 0,
        touch: d.roll(5) == 0 && pow > 0,
        link: d.roll(3) == 0,
        alive: true,
        marked: 0,
        poisoned: false,
    }
}

fn spawn_fighter(g: &mut Game, who: PlayerId, f: &Fighter, name: &str) -> PermId {
    let m = body(g, who, f.pow, f.tgh);
    for (on, kw) in [(f.first, "first strike"), (f.double, "double strike"), (f.trample, "trample")] {
        if on {
            give(g, m, kw);
        }
    }
    let x = g.perm_mut(m);
    x.dt = f.touch;
    x.lifelink = f.link;
    x.sick = false;
    x.name = sim_core::sym::intern(name);
    m
}

/// one attacker: what it was declared at (a defender 1-3, its planeswalker or the player) and its blocker
struct Lane {
    a: Fighter,
    b: Option<Fighter>,
    d: usize,
    walker: bool,
}

/// CR 510: each step's damage is assigned as things stand when it begins and dealt at once, then the deaths; a
/// planeswalker or player gone after the first step is dealt nothing in the second
fn rules(lanes: &mut [Lane], life: &mut [i32; 4], loyalty: &mut [i32; 4]) {
    let quick = |f: &Fighter| f.first || f.double;
    let had: Vec<(bool, bool)> = lanes.iter().map(|l| (quick(&l.a), l.b.as_ref().is_some_and(quick))).collect();
    let split = had.iter().any(|h| h.0 || h.1);
    for step in if split { 0..2 } else { 1..2 } {
        let hits = |f: &Fighter, had: bool| f.alive && f.pow > 0 && if step == 0 { had } else { !had || f.double };
        let (at_life, at_loyalty) = (*life, *loyalty);
        for (i, l) in lanes.iter_mut().enumerate() {
            if !l.a.alive || at_life[l.d] <= 0 {
                continue;
            }
            let (ah, bh) = (hits(&l.a, had[i].0), l.b.as_ref().is_some_and(|b| hits(b, had[i].1)));
            let a = l.a;
            let mut past = if ah && l.b.is_none() { a.pow } else { 0 };
            let mut dealt = 0;
            if let Some(b) = l.b.as_mut() {
                if b.alive {
                    if ah {
                        let mut lethal = (b.tgh - b.marked).max(0);
                        if a.touch {
                            lethal = lethal.min(1);
                        }
                        let to_b = if a.trample { a.pow.min(lethal) } else { a.pow };
                        b.marked += to_b;
                        b.poisoned |= a.touch && to_b > 0;
                        dealt += to_b;
                        past = a.pow - to_b;
                    }
                    if bh {
                        l.a.marked += b.pow;
                        l.a.poisoned |= b.touch;
                        if b.link {
                            life[l.d] += b.pow;
                        }
                    }
                } else if ah && a.trample {
                    past = a.pow;
                }
            }
            if l.walker {
                if at_loyalty[l.d] > 0 {
                    loyalty[l.d] -= past;
                    dealt += past;
                }
            } else {
                life[l.d] -= past;
                dealt += past;
            }
            if a.link {
                life[0] += dealt;
            }
        }
        for l in lanes.iter_mut() {
            for x in std::iter::once(&mut l.a).chain(l.b.as_mut()) {
                x.alive &= x.marked < x.tgh && !x.poisoned;
            }
        }
    }
}

/// 3,000 random combats against three defenders: first and double strike, trample with and without deathtouch,
/// lifelink, several attackers on a planeswalker or a player, creatures, planeswalkers and players gone between the
/// steps. The engine leaves every life total, loyalty and creature as the rules do
#[test]
fn random_combats_with_three_defenders_follow_the_rules() {
    const NAMES: [&str; 6] = ["Aaa", "Bbb", "Ccc", "Ddd", "Eee", "Fff"];
    const WALLS: [&str; 6] = ["Uuu", "Vvv", "Www", "Xxx", "Yyy", "Zzz"];
    let mut bad = vec![];
    for seed in 0..3000u64 {
        let mut d = Dice(seed.wrapping_mul(0x9E37_79B9) | 1);
        let mut g = seats(&["arzakon_retired", KR, KRENKO, "edgar-markov-mardu-vampires"]);
        let mut life = [40i32; 4];
        let mut loyalty = [0i32; 4];
        let mut walkers = [None; 4];
        for q in 1..4 {
            if d.roll(4) == 0 {
                life[q] = 1 + d.roll(8) as i32;
                g.player_mut(PlayerId(q as u8)).life = life[q];
            }
            if d.roll(2) == 0 {
                loyalty[q] = 1 + d.roll(8) as i32;
                let w = perm(&mut g, PlayerId(q as u8), "Karn, the Great Creator");
                g.perm_mut(w).loyalty = Some(loyalty[q]);
                walkers[q] = Some(w);
            }
        }
        let mut lanes = vec![];
        let mut ids = vec![];
        for i in 0..1 + d.roll(6) as usize {
            let at = 1 + d.roll(3) as usize;
            let lane = Lane {
                a: fighter(&mut d),
                b: (d.roll(3) > 0).then(|| fighter(&mut d)),
                d: at,
                walker: loyalty[at] > 0 && d.roll(2) == 0,
            };
            let m = spawn_fighter(&mut g, P, &lane.a, NAMES[i]);
            let w = lane.b.as_ref().map(|b| spawn_fighter(&mut g, PlayerId(at as u8), b, WALLS[i]));
            lanes.push(lane);
            ids.push((m, w));
        }
        let aims: Vec<(String, bool)> =
            lanes.iter().map(|l| (g.player(PlayerId(l.d as u8)).name.to_string(), l.walker)).collect();
        for who in 0..4u8 {
            let aims = aims.clone();
            let h = ScriptHuman::from_fn(move |r| match r.kind {
                "attack" => Answer::Picks((0..r.choices.len()).collect()),
                "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
                "block" => {
                    let i = NAMES.iter().position(|n| r.prompt.contains(n));
                    let k = i.and_then(|i| r.choices.iter().position(|c| c.contains(WALLS[i])));
                    Answer::Pick(k.unwrap_or(r.choices.len() - 1))
                }
                // one attacker has no "split them": the first question already names where it goes
                _ if r.prompt.starts_with("Attack which") || r.prompt.contains("attacks which") => {
                    if let Some(k) = r.choices.iter().position(|c| c.starts_with("split them")) {
                        return Answer::Pick(k);
                    }
                    let i = NAMES.iter().position(|n| r.prompt.contains(n)).unwrap_or(0);
                    let (name, walker) = &aims[i];
                    let k = r
                        .choices
                        .iter()
                        .position(|c| c.contains(name.as_str()) && c.contains("planeswalker") == *walker);
                    Answer::Pick(k.unwrap_or_else(|| panic!("{i} {name} {walker}: {:?}", r.choices)))
                }
                _ if r.choices.is_empty() => Answer::Yes,
                _ => Answer::Cancel,
            });
            g.humans.add(PlayerId(who), Arc::new(h));
        }
        g.step = Step::Combat;
        combat::combat(&mut g, P).unwrap();
        settle(&mut g);
        rules(&mut lanes, &mut life, &mut loyalty);
        let mut wrong = vec![];
        for q in 0..4 {
            let pl = g.player(PlayerId(q as u8));
            if pl.alive != (life[q] > 0) || (life[q] > 0 && pl.life != life[q]) {
                wrong.push(format!("seat {q}: life {} alive {}, rules {}", pl.life, pl.alive, life[q]));
            }
            if let Some(w) = walkers[q].filter(|_| life[q] > 0) {
                let left = g.perm(w).on_bf.then(|| g.perm(w).loyalty.unwrap_or(0));
                if left != (loyalty[q] > 0).then_some(loyalty[q]) {
                    wrong.push(format!("seat {q}: loyalty {left:?}, rules {}", loyalty[q]));
                }
            }
        }
        for (i, (l, &(a, b))) in lanes.iter().zip(&ids).enumerate() {
            if g.perm(a).on_bf != l.a.alive {
                wrong.push(format!("attacker {i}: on the battlefield {}", g.perm(a).on_bf));
            }
            if let (Some(b), Some(f), true) = (b, l.b.as_ref(), life[l.d] > 0)
                && g.perm(b).on_bf != f.alive
            {
                wrong.push(format!("blocker {i}: on the battlefield {}", g.perm(b).on_bf));
            }
        }
        if !wrong.is_empty() {
            let shape: Vec<String> = lanes
                .iter()
                .map(|l| {
                    let f = |x: &Fighter| {
                        format!(
                            "{}/{}{}{}{}{}{}",
                            x.pow,
                            x.tgh,
                            if x.first { " fs" } else { "" },
                            if x.double { " ds" } else { "" },
                            if x.trample { " tr" } else { "" },
                            if x.touch { " dt" } else { "" },
                            if x.link { " ll" } else { "" }
                        )
                    };
                    format!(
                        "{} -> {}{} blocked {:?}",
                        f(&l.a),
                        l.d,
                        if l.walker { "w" } else { "" },
                        l.b.as_ref().map(f)
                    )
                })
                .collect();
            bad.push(format!("seed {seed}: {wrong:?} {shape:?}"));
        }
    }
    assert!(bad.is_empty(), "{} of 3000: {:#?}", bad.len(), &bad[..bad.len().min(5)]);
}

/// Containment Priest exiles a nontoken creature that would enter without having been cast, by whatever way it comes; a
/// cast creature, from the hand or from exile, a creature token and a noncreature permanent enter as always
#[test]
fn containment_priest_exiles_what_was_not_cast() {
    let mut g = seats(&[KR, KRENKO]);
    perm(&mut g, Q, "Containment Priest");
    lands(&mut g, P, "Forest", 8, false);
    let on = |g: &Game, n: &str| g.player(P).perms.iter().any(|&m| g.perm(m).name == n);
    // put onto the battlefield
    let c = card(&g, "Coiling Oracle");
    zones::enter(&mut g, P, c, zones::Enter::default()).unwrap();
    settle(&mut g);
    assert!(!on(&g, "Coiling Oracle"));
    assert!(g.player(P).exile.contains(&c), "exiled, not lost: {:?}", g.log);
    // fetched to the battlefield by a dying Protean Hulk
    g.player_mut(P).library = vec![card(&g, "Llanowar Elves")];
    let hulk = card(&g, "Protean Hulk");
    g.player_mut(P).hand.push(hulk);
    g.player_mut(P).mana.add(sim_core::engine::pool::Kind::G, 7);
    assert!(cast::cast_card(&mut g, P, hulk, "hand", Ctx::default()).unwrap());
    settle(&mut g);
    assert!(on(&g, "Protean Hulk"), "a cast creature enters: {:?}", g.log);
    let m = g.player(P).perms.iter().copied().find(|&m| g.perm(m).name == "Protean Hulk").unwrap();
    zones::die(&mut g, m, "destroy").unwrap();
    settle(&mut g);
    assert!(!on(&g, "Llanowar Elves"), "{:?}", g.log);
    // cast from exile
    let c = card(&g, "Llanowar Elves");
    g.player_mut(P).exile.push(c);
    assert!(cast::cast_card(&mut g, P, c, "exile", Ctx::default()).unwrap());
    settle(&mut g);
    assert!(on(&g, "Llanowar Elves"), "{:?}", g.log);
    // a creature token and a noncreature permanent
    let t = body(&mut g, P, 2, 2);
    assert!(g.perm(t).on_bf);
    let c = card(&g, "Sol Ring");
    zones::enter(&mut g, P, c, zones::Enter::default()).unwrap();
    assert!(on(&g, "Sol Ring"));
}

/// D11 (CR 800.4a), by kind: an Aura a leaving player owns goes, one on a creature that goes with them falls to its
/// owner's graveyard; a token goes with its owner and back to them from a thief; a permanent that entered under the
/// leaving player's control with another's card is exiled
#[test]
fn a_leaving_player_takes_their_own_and_gives_back_what_they_only_controlled() {
    use sim_core::engine::control::{self, Duration};
    let names = |g: &Game, q: PlayerId| -> Vec<String> {
        g.player(q).perms.iter().map(|&m| g.perm(m).name.to_string()).collect()
    };
    let leave = |g: &mut Game, q: PlayerId| {
        g.player_mut(q).life = 0;
        life::check_state(g).unwrap();
        settle(g);
        assert!(!g.player(q).alive);
    };
    for gone in [P, Q] {
        let mut g = seats(&[KR, KRENKO, "edgar-markov-mardu-vampires"]);
        // Q's Aura on P's creature, P's Aura on Q's
        let mine = body(&mut g, P, 2, 2);
        let theirs = body(&mut g, Q, 3, 3);
        for (who, on) in [(Q, mine), (P, theirs)] {
            let a = perm(&mut g, who, "Rancor");
            g.perm_mut(a).attached = Some(on);
        }
        // a token of Q's that P took
        let spec = zones::Tokens { sick: false, ..zones::Tokens::new(1, 5) };
        let t = zones::make_tokens(&mut g, Q, spec).unwrap()[0];
        control::gain_control(&mut g, P, t, Duration::Permanent);
        // Q's card on the battlefield under P since it entered
        let c = card(&g, "Llanowar Elves");
        zones::enter(&mut g, P, c, zones::Enter { orig: Some(Q), ..zones::Enter::default() }).unwrap();
        settle(&mut g);
        leave(&mut g, gone);
        let rancor = card(&g, "Rancor");
        if gone == P {
            assert!(!g.perm(mine).on_bf, "P's creature leaves");
            assert!(g.player(Q).gy.contains(&rancor) || g.player(Q).hand.contains(&rancor), "Q's Aura falls off");
            assert!(g.perm(theirs).on_bf && !names(&g, Q).iter().any(|n| n == "Rancor"), "P's Aura leaves");
            assert!(g.perm(t).on_bf && g.player(Q).perms.contains(&t), "the token goes back");
            assert!(g.player(Q).exile.contains(&c), "the card that entered under P is exiled");
            assert!(!names(&g, Q).iter().any(|n| n == "Llanowar Elves"));
        } else {
            assert!(!g.perm(theirs).on_bf && !g.perm(t).on_bf, "Q's creature and token leave, whoever has them");
            assert!(!g.player(P).perms.contains(&t));
            assert!(g.perm(mine).on_bf && !names(&g, P).iter().any(|n| n == "Rancor"));
            assert!(!names(&g, P).iter().any(|n| n == "Llanowar Elves"), "Q's card leaves with Q");
            assert!(g.player(P).gy.contains(&rancor) || g.player(P).hand.contains(&rancor), "P's Aura falls off");
        }
    }
}

/// D3: a damage loop's targets are read again after its window: Judgment of Alexander cast there by a person prevents
/// the Ballista's damage to them
#[test]
fn a_persons_damage_prevention_in_the_loop_window_saves_them() {
    let mut g = seats(&["jin_gitaxias_retired", KR, KRENKO, "edgar-markov-mardu-vampires"]);
    for n in ["Rings of Brighthearth", "Basalt Monolith"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    lands(&mut g, P, "Island", 2, false);
    hand(&mut g, P, &["Walking Ballista"]);
    hand(&mut g, Q, &["Judgment of Alexander"]);
    for c in "WWW".chars() {
        g.player_mut(Q).pool.add(c, 1);
    }
    let asked: Arc<Mutex<bool>> = Arc::default();
    let seen = asked.clone();
    let h = ScriptHuman::from_fn(move |r| match r.kind {
        "priority" if r.prompt.contains("combo loop") && !std::mem::replace(&mut *seen.lock().unwrap(), true) => {
            Answer::Action(cast0())
        }
        "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
        _ => Answer::Cancel,
    });
    g.humans.add(Q, Arc::new(h));
    let i = combos::combo_index("Power Artifact").unwrap();
    combos::attempt(&mut g, P, i as i64).unwrap();
    settle(&mut g);
    assert!(*asked.lock().unwrap() && g.player(Q).hand.is_empty(), "control: asked and cast: {:?}", g.log);
    let alive = [1, 2, 3].map(|q| g.player(PlayerId(q)).alive);
    assert_eq!(alive, [true, false, false], "{:?}", g.log);
    assert!(g.player(P).alive && !g.over);
}

/// D3: the same whenever in the line the shield goes up, and for the ways a line takes a seat: a fog, Judgment of
/// Alexander and Teferi's Protection against a swarm's attack, the last two against pings. Who is not behind it dies
#[test]
fn a_shield_put_up_in_any_window_of_a_line_keeps_its_owner_in() {
    let mut bad = vec![];
    for (part, pieces, held, shield) in [
        ("Kiki-Jiki", &["Kiki-Jiki, Mirror Breaker", "Zealous Conscripts"][..], None, "Constant Mists"),
        ("Kiki-Jiki", &["Kiki-Jiki, Mirror Breaker", "Zealous Conscripts"][..], None, "Judgment of Alexander"),
        ("Kiki-Jiki", &["Kiki-Jiki, Mirror Breaker", "Zealous Conscripts"][..], None, "Teferi's Protection"),
        (
            "Heliod, Sun-Crowned + Walking",
            &["Heliod, Sun-Crowned", "Walking Ballista"][..],
            None,
            "Judgment of Alexander",
        ),
        (
            "Heliod, Sun-Crowned + Walking",
            &["Heliod, Sun-Crowned", "Walking Ballista"][..],
            None,
            "Teferi's Protection",
        ),
        (
            "Power Artifact",
            &["Rings of Brighthearth", "Basalt Monolith"][..],
            Some("Walking Ballista"),
            "Teferi's Protection",
        ),
    ] {
        let deck = if part.starts_with("Heliod") { "zur-esper-enchantment-control" } else { "jin_gitaxias_retired" };
        let mut g = seats(&[deck, KR, KRENKO, "edgar-markov-mardu-vampires"]);
        for &n in pieces {
            if n == "Walking Ballista" {
                let c = card(&g, n);
                zones::enter(&mut g, P, c, zones::Enter { sick: false, plus: 2, ..Default::default() }).unwrap();
            } else {
                let m = perm(&mut g, P, n);
                g.perm_mut(m).sick = false;
            }
        }
        for land in ["Island", "Plains"] {
            lands(&mut g, P, land, 3, false);
        }
        if let Some(n) = held {
            hand(&mut g, P, &[n]);
        }
        hand(&mut g, Q, &[shield]);
        for land in ["Plains", "Forest"] {
            lands(&mut g, Q, land, 3, false);
        }
        for c in "WWWGGG".chars() {
            g.player_mut(Q).pool.add(c, 1);
        }
        let who = person(&mut g, Q, cast0(), &["none"], false); // (no buyback)
        let i = combos::combo_index(part).unwrap_or_else(|| panic!("no line {part}"));
        assert!(combos::ready_to_go(&g, P, i), "control: {part} is ready");
        combos::attempt(&mut g, P, i as i64)
            .unwrap_or_else(|e| panic!("{e:?} {part} + {shield}: {}\n{:?}", who.log(), g.log));
        settle(&mut g);
        assert!(g.player(Q).hand.is_empty(), "control: {shield} cast: {}\n{:?}", who.log(), g.log);
        let alive = [1, 2, 3].map(|q| g.player(PlayerId(q)).alive);
        // (a fog stops every attacker's damage, not only that to the one who cast it)
        let want = if shield == "Constant Mists" { [true; 3] } else { [true, false, false] };
        if alive != want {
            bad.push(format!("{part} + {shield}: {alive:?} {:?}", g.log));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// D2: Talon Gates from the hand is the person's own ability (any time, any creature or none), not the AI's option
#[test]
fn a_person_puts_talon_gates_in_and_picks_what_phases_out() {
    let mut g = seats(&["jin_gitaxias_retired", KR]);
    let c = hand(&mut g, P, &["Talon Gates of Madara"])[0];
    let theirs = body(&mut g, Q, 1, 1); // too small for the AI's choice
    for _ in 0..4 {
        g.player_mut(P).pool.add('C', 1);
    }
    let h = ScriptHuman::from_fn(|r| match r.kind {
        "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
        _ => Answer::Pick(0),
    });
    g.humans.add(P, Arc::new(h));
    let done = sim_core::impls::t6_lands::gates_person(&mut g, P, c).unwrap();
    settle(&mut g);
    assert_eq!(done, None, "{:?}", g.log);
    assert!(g.player(P).hand.is_empty() && g.player(P).lands.len() == 1 && g.perm(theirs).phased, "{:?}", g.log);
    assert_eq!(g.player(P).pool.m.iter().sum::<u32>(), 0, "{{4}} paid from the pool");
}
