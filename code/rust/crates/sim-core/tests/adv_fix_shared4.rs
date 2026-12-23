//! Fourth adversarial round on the shared-cause repairs: the two combat damage steps (against a small model of CR 510),
//! what each combo line delivers, the windows before a shortcut loop, Agent of Treachery's loop, the endless drain and
//! control changes of lands. A test marked `#[ignore = "adv4: ..., open"]` fails for a real defect.

use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::{combat, control, life, stack, turn, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::rng::Rng;
use sim_core::settings::Profile;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);
const KR: &str = "kraum-tymna-blue-breach-midrange";
const JIN: &str = "jin_gitaxias";
const CHU: &str = "chulane-bant-value-combo";
const BRAGO: &str = "brago-azorius-blink-control";
const YW: &str = "yawgmoth-mono-black-aristocrats";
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

/// four players with empty hands, P's first main phase
fn four(key: &str) -> Game {
    seats(&[key, KR, KRENKO, "edgar-markov-mardu-vampires"])
}

/// P's library: forty Wastes, then `names`, the last one on top
fn lib(g: &mut Game, names: &[&str]) {
    let mut v = vec![card(g, "Wastes"); 40];
    v.extend(names.iter().map(|n| card(g, n)));
    g.player_mut(P).library = v;
}

fn ps(g: &mut Game, names: &[&str]) {
    for n in names {
        let m = perm(g, P, n);
        g.perm_mut(m).sick = false;
    }
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

/// f on a thread with room for a deep stack
fn big(f: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, f).unwrap().join().unwrap();
    });
}

fn idx(part: &str) -> usize {
    combos::combo_index(part).unwrap_or_else(|| panic!("no line {part}"))
}

/// "-" not offered, "W" a full win, "L" offered and no win by itself, else the seats taken out
fn show(g: &Game, part: &str) -> String {
    let i = idx(part);
    if !combos::ready_to_go(g, P, i) {
        return "-".into();
    }
    let Some(f) = combos::all()[i].takes else { return "L".into() };
    let t = f(g, P);
    if t.full(g, P) { "W".into() } else { t.who.iter().map(|q| q.0.to_string()).collect() }
}

fn go(g: &mut Game, part: &str) {
    big(|| {
        combos::attempt(g, P, idx(part) as i64).unwrap();
        settle(g);
    });
}

fn alive(g: &Game) -> [bool; 3] {
    [Q, R, S].map(|q| g.player(q).alive)
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).copied().filter(|&m| g.perm(m).name.contains(name)).collect()
}

fn body(g: &mut Game, who: PlayerId, p: i32, t: i32) -> PermId {
    let m = token(g, who, p.max(1));
    g.perm_mut(m).pow = p;
    g.perm_mut(m).tgh = t;
    m
}

fn give(g: &mut Game, m: PermId, kw: &'static str) {
    g.perm_mut(m).eot_kw.push(kw);
}

fn fight(g: &mut Game, atk: &[PermId], blocks: &[(PermId, PermId)]) -> Vec<PermId> {
    g.step = Step::Combat;
    g.in_combat = atk.to_vec();
    g.atk_targets = atk.iter().map(|&a| (a, Q)).collect();
    let c = combat::resolve_blocks(g, P, atk.to_vec(), Q, blocks.to_vec(), &mut 0).unwrap();
    settle(g);
    c
}

// ================================================================== two damage steps against a model of CR 510
#[derive(Clone, Copy, Debug)]
struct Body {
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

fn roll(rng: &mut Rng) -> Body {
    let mut one = |n: u64| rng.below(n) == 0;
    let (first, double, trample, touch, link) = (one(4), one(5), one(3), one(6), one(3));
    let pow = rng.below(6) as i32;
    Body {
        pow,
        tgh: 1 + rng.below(6) as i32,
        first,
        double,
        trample,
        touch: touch && !trample && pow > 0, // (deathtouch with trample: see `deathtouch_and_trample_assign_one`)
        link,
        alive: true,
        marked: 0,
        poisoned: false,
    }
}

/// CR 510.1-510.4 for pairs (attacker, its blocker): (P's life change, Q's life, did a trampler die in the step in
/// which it dealt damage past its blocker), the pairs left as they end
fn model(pairs: &mut [(Body, Option<Body>)], mut life: i32) -> (i32, i32, bool) {
    let mut gained = 0;
    let mut lost_trample = false;
    let quick = |b: &Body| b.first || b.double;
    let any = pairs.iter().any(|(a, b)| quick(a) || b.as_ref().is_some_and(quick));
    // who had first or double strike as the first step began
    let had: Vec<(bool, bool)> = pairs.iter().map(|(a, b)| (quick(a), b.as_ref().is_some_and(quick))).collect();
    for step in if any { 0..2 } else { 1..2 } {
        if life <= 0 {
            break;
        }
        let hits = |b: &Body, had: bool| b.alive && b.pow > 0 && if step == 0 { had } else { !had || b.double };
        let mut past = vec![false; pairs.len()];
        for (i, (a, b)) in pairs.iter_mut().enumerate() {
            let (ah, bh) = (hits(a, had[i].0), b.as_ref().is_some_and(|b| hits(b, had[i].1)));
            if !a.alive {
                continue;
            }
            let (ap, was) = (a.pow, a.link);
            if let Some(b) = b.as_mut().filter(|b| b.alive) {
                if ah {
                    let to_b = if a.trample { ap.min((b.tgh - b.marked).max(0)) } else { ap };
                    b.marked += to_b;
                    b.poisoned |= a.touch && to_b > 0;
                    life -= ap - to_b;
                    past[i] = ap > to_b;
                }
                if bh {
                    a.marked += b.pow;
                    a.poisoned |= b.touch;
                    if b.link {
                        life += b.pow;
                    }
                }
            } else if ah && (b.is_none() || a.trample) {
                life -= ap;
            } else if ah {
                continue; // blocked, nothing to hit
            }
            if ah && was {
                gained += ap;
            }
        }
        for (i, (a, b)) in pairs.iter_mut().enumerate() {
            let was = a.alive;
            for x in std::iter::once(&mut *a).chain(b.as_mut()) {
                x.alive &= x.marked < x.tgh && !x.poisoned;
            }
            lost_trample |= was && !a.alive && past[i];
        }
    }
    (gained, life, lost_trample)
}

fn spawn(g: &mut Game, who: PlayerId, x: &Body) -> PermId {
    let m = body(g, who, x.pow, x.tgh);
    for (on, kw) in [(x.first, "first strike"), (x.double, "double strike"), (x.trample, "trample")] {
        if on {
            give(g, m, kw);
        }
    }
    g.perm_mut(m).dt = x.touch;
    g.perm_mut(m).lifelink = x.link;
    m
}

#[test]
fn random_boards_follow_the_rules_of_combat_damage() {
    let mut rng = Rng::from_u64(510);
    let (mut bad, mut seen) = (vec![], 0);
    for k in 0..4000 {
        let mut pairs: Vec<(Body, Option<Body>)> =
            (0..1 + rng.below(5)).map(|_| (roll(&mut rng), (rng.below(3) > 0).then(|| roll(&mut rng)))).collect();
        let start = if rng.below(4) == 0 { 1 + rng.below(12) as i32 } else { 40 };
        let mut g = seats(&["arzakon", KR, KRENKO]);
        g.player_mut(Q).life = start;
        let ms: Vec<(PermId, Option<PermId>)> =
            pairs.iter().map(|(a, b)| (spawn(&mut g, P, a), b.as_ref().map(|b| spawn(&mut g, Q, b)))).collect();
        let atk: Vec<PermId> = ms.iter().map(|x| x.0).collect();
        let blocks: Vec<(PermId, PermId)> = ms.iter().filter_map(|&(a, b)| b.map(|b| (a, b))).collect();
        fight(&mut g, &atk, &blocks);
        let was = format!("{pairs:?}");
        let (gained, life, lost_trample) = model(&mut pairs, start);
        if lost_trample {
            continue; // `a_trampler_that_dies_in_the_step_still_tramples_over`
        }
        seen += 1;
        let dead = life <= 0;
        let on = |m: PermId| g.perm(m).on_bf;
        let mut ok = g.player(Q).alive != dead && g.player(P).life == 40 + gained && (dead || g.player(Q).life == life);
        for (&(a, b), (x, y)) in ms.iter().zip(&pairs) {
            ok &= on(a) == x.alive;
            if let (Some(b), Some(y), false) = (b, y, dead) {
                ok &= on(b) == y.alive;
            }
        }
        if !ok {
            bad.push(format!(
                "board {k} life {start}: want P {} Q {life}, got P {} Q {}: {was}",
                40 + gained,
                g.player(P).life,
                g.player(Q).life
            ));
        }
    }
    assert!(seen > 3000, "{seen}");
    assert!(bad.is_empty(), "{} of {seen} boards: {:#?}", bad.len(), &bad[..bad.len().min(4)]);
}

/// combat damage is dealt at once (CR 510.2): a 5/5 trampler and its 5/1 blocker kill each other and 4 go to the player,
/// with and without a first striker elsewhere in the combat
#[test]
#[ignore = "adv4: a trampler that dies loses the damage past its blocker, open"]
fn a_trampler_that_dies_in_the_step_still_tramples_over() {
    let mut seen = vec![];
    for other in [false, true] {
        let mut g = seats(&["arzakon", KR]);
        let (a, b) = (body(&mut g, P, 5, 5), body(&mut g, Q, 5, 1));
        give(&mut g, a, "trample");
        let mut atk = vec![a];
        if other {
            let f = body(&mut g, P, 1, 1);
            give(&mut g, f, "first strike");
            atk.push(f);
        }
        fight(&mut g, &atk, &[(a, b)]);
        assert!(!g.perm(a).on_bf && !g.perm(b).on_bf);
        seen.push(g.player(Q).life);
    }
    assert_eq!(seen, [36, 35]);
}

/// Hercules counts the damage each step dealt to him, not the power of a creature that struck in the other step
#[test]
#[ignore = "adv4: Hercules counts damage not yet dealt, open"]
fn hercules_counts_first_strike_damage_once() {
    // Hercules strikes first (3 damage to a 5/4): the 5/4 has dealt him nothing yet, so he has no counters when it kills him
    let mut g = seats(&["arzakon", KR]);
    let h = perm(&mut g, Q, "Hercules, Olympian Hero");
    give(&mut g, h, "first strike");
    let a = body(&mut g, P, 5, 4);
    fight(&mut g, &[a], &[(a, h)]);
    assert!(!g.perm(h).on_bf, "a 3/3 dealt 5 damage dies: {} counters", g.perm(h).plus);
    let marks = |first: bool| {
        let mut g = seats(&["arzakon", KR]);
        let h = perm(&mut g, Q, "Hercules, Olympian Hero");
        let a = body(&mut g, P, 1, 30);
        if first {
            give(&mut g, a, "first strike");
        }
        let before = g.perm(h).plus;
        fight(&mut g, &[a], &[(a, h)]);
        assert!(g.perm(h).on_bf);
        g.perm(h).plus - before
    };
    assert_eq!(marks(true), marks(false));
}

/// CR 702.2c, 702.19b: with deathtouch one damage is lethal, so a 5/5 trampler sends 4 past a 3/3 blocker
#[test]
#[ignore = "adv4: trample ignores deathtouch, open"]
fn deathtouch_and_trample_assign_one() {
    let mut g = seats(&["arzakon", KR]);
    let (a, b) = (body(&mut g, P, 5, 5), body(&mut g, Q, 3, 3));
    give(&mut g, a, "trample");
    g.perm_mut(a).dt = true;
    fight(&mut g, &[a], &[(a, b)]);
    assert_eq!(g.player(Q).life, 36);
}

/// a double striker attacks a planeswalker its first strike kills: it is still attacking that planeswalker, not the
/// player, so the regular step deals nothing (CR 506.4c, 510.1b)
#[test]
#[ignore = "adv4: the second strike goes to the player, open"]
fn a_double_striker_that_killed_its_planeswalker_does_not_hit_the_player() {
    let mut g = seats(&["arzakon", KR]);
    let w = perm(&mut g, Q, "Karn, the Great Creator");
    g.perm_mut(w).loyalty = Some(3);
    let a = body(&mut g, P, 4, 4);
    give(&mut g, a, "double strike");
    assert_eq!(combat::walker_attacks(&g, P, &[a], Q, &[]), vec![(a, w)], "control: it attacks Karn");
    fight(&mut g, &[a], &[]);
    assert!(!g.perm(w).on_bf);
    assert_eq!(g.player(Q).life, 40);
}

/// the same with two attackers: the first striker kills the planeswalker, the other one was attacking it too
#[test]
#[ignore = "adv4: damage for a dead planeswalker goes to the player, open"]
fn a_regular_attacker_whose_planeswalker_died_to_first_strike_deals_nothing() {
    let mut g = seats(&["arzakon", KR]);
    let w = perm(&mut g, Q, "Karn, the Great Creator");
    g.perm_mut(w).loyalty = Some(5);
    let (a, b) = (body(&mut g, P, 3, 3), body(&mut g, P, 4, 4));
    give(&mut g, a, "first strike");
    assert_eq!(combat::walker_attacks(&g, P, &[a, b], Q, &[]).len(), 2, "control: both attack Karn");
    g.perm_mut(a).eot_pt = (3, 0); // pumped after the declaration: it kills Karn alone
    assert_eq!(combat::walker_attacks(&g, P, &[a, b], Q, &[]).len(), 2, "control: still both");
    fight(&mut g, &[a, b], &[]);
    assert_eq!(g.player(Q).life, 40);
}

/// a person attacks: every creature attacks, the i-th at the i-th player named in `at`
fn attacks_as(g: &mut Game, at: &'static [&'static str]) -> Arc<ScriptHuman> {
    let mut i = 0;
    let h = Arc::new(ScriptHuman::from_fn(move |r| match r.kind {
        "attack" => Answer::Picks((0..r.choices.len()).collect()),
        "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
        _ if r.prompt.starts_with("Attack which") => {
            Answer::Pick(r.choices.iter().position(|c| c.starts_with("split them")).unwrap())
        }
        _ if r.prompt.contains("attacks which") => {
            let k = r.choices.iter().position(|c| c.contains(at[i])).unwrap_or(0);
            i += 1;
            Answer::Pick(k)
        }
        _ if r.choices.is_empty() => Answer::Yes,
        _ => Answer::Pick(0),
    }));
    g.humans.add(P, h.clone());
    h
}

/// first-strike damage is one step for the whole combat: Drana hits R before a creature attacking Q deals its damage,
/// whichever defender comes first (CR 510.4)
#[test]
#[ignore = "adv4: the damage steps run defender by defender, open"]
fn first_strike_is_one_step_for_every_defender() {
    let mut seen = vec![];
    for at in [&["Krenko", "Kraum"], &["Kraum", "Krenko"]] {
        let mut g = seats(&["mikaeus", KR, KRENKO]);
        let d = perm(&mut g, P, "Drana, Liberator of Malakir");
        let t = body(&mut g, P, 3, 3);
        for m in [d, t] {
            g.perm_mut(m).sick = false;
        }
        attacks_as(&mut g, at);
        g.step = Step::Combat;
        combat::combat(&mut g, P).unwrap();
        let mut lost = [Q, R].map(|q| 40 - g.player(q).life);
        lost.sort();
        seen.push(lost);
    }
    assert_eq!(seen, vec![[2, 4], [2, 4]], "Drana 2, then the pumped token 4");
}

/// Teferi's Protection between the steps phases the blocker out: it deals and is dealt no regular damage (CR 506.4)
#[test]
#[ignore = "adv4: a phased blocker still fights, open"]
fn a_blocker_phased_out_between_the_steps_fights_no_more() {
    let mut g = seats(&["mikaeus", KR, KRENKO]);
    let d = perm(&mut g, P, "Drana, Liberator of Malakir");
    let a = body(&mut g, P, 3, 3);
    let b = body(&mut g, Q, 9, 9);
    lands(&mut g, Q, "Plains", 3, false);
    hand(&mut g, Q, &["Teferi's Protection"]);
    for c in "CCW".chars() {
        g.player_mut(Q).pool.add(c, 1);
    }
    let mut cast = false;
    let h = ScriptHuman::from_fn(move |r| match r.kind {
        "priority" if r.prompt.contains("Drana") && !std::mem::replace(&mut cast, true) => {
            Answer::Action(serde_json::json!({"do":"cast", "card":0}))
        }
        "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
        _ if r.choices.is_empty() => Answer::Yes,
        _ => Answer::Pick(0),
    });
    g.humans.add(Q, Arc::new(h));
    fight(&mut g, &[d, a], &[(a, b)]);
    assert!(g.player(Q).life_locked && g.perm(b).phased, "control: cast on Drana's trigger");
    assert!(g.perm(a).on_bf, "the blocker is phased out");
}

/// Pariah: the creature that takes the first-strike damage dies before the regular step, whose damage reaches the player
#[test]
#[ignore = "adv4: redirected damage is judged after the second step, open"]
fn a_pariah_dies_between_the_steps() {
    let mut g = seats(&["arzakon", "light-paws-aura-voltron"]);
    let host = body(&mut g, Q, 1, 2);
    g.attach_to = Some(host);
    let aura = perm(&mut g, Q, "Pariah");
    g.attach_to = None;
    assert!(g.perm(aura).on_bf && g.perm(aura).attached == Some(host), "control");
    let a = body(&mut g, P, 4, 4);
    give(&mut g, a, "double strike");
    fight(&mut g, &[a], &[]);
    assert!(!g.perm(host).on_bf, "control: the damage went to the creature");
    assert_eq!(g.player(Q).life, 36, "4 to the creature, then 4 to the player");
}

/// CR 510.3: after first-strike damage the players get priority before the regular damage
#[test]
#[ignore = "adv4: no priority between the damage steps, open"]
fn a_person_gets_priority_between_the_damage_steps() {
    let mut g = seats(&["arzakon", KR]);
    let a = body(&mut g, P, 2, 2);
    give(&mut g, a, "double strike");
    lands(&mut g, Q, "Plains", 1, false);
    hand(&mut g, Q, &["Swords to Plowshares"]);
    let seen: Arc<Mutex<Vec<i32>>> = Arc::default();
    struct Look(Arc<Mutex<Vec<i32>>>);
    impl sim_core::control::Human for Look {
        fn ask(&self, g: &Game, _: PlayerId, r: sim_core::control::Request) -> Answer {
            if r.kind == "priority" {
                self.0.lock().unwrap().push(g.player(Q).life);
                return Answer::Action(serde_json::json!({"do":"pass"}));
            }
            if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
        }
        fn tell(&self, _: PlayerId, _: sim_core::sym::Sym, _: &str) {}
    }
    g.humans.add(Q, Arc::new(Look(seen.clone())));
    fight(&mut g, &[a], &[]);
    assert_eq!(g.player(Q).life, 36);
    assert!(seen.lock().unwrap().contains(&38), "asked at {:?}", seen.lock().unwrap());
}

#[test]
fn each_step_triggers_once_and_counts_commander_damage() {
    let mut g = seats(&["arzakon", KR, KRENKO]);
    let a = perm(&mut g, P, "Drana, Liberator of Malakir");
    g.perm_mut(a).is_cmd = true;
    give(&mut g, a, "double strike");
    let c = fight(&mut g, &[a], &[]);
    // 2, a counter, then 3 and another counter
    assert_eq!((g.player(Q).life, g.perm(a).plus, c.len()), (35, 2, 2));
    assert_eq!(g.player(Q).cmd_dmg.iter().chain(&g.player(Q).cmd2_dmg).sum::<i32>(), 5);
}

#[test]
fn a_first_striker_strikes_once_and_the_others_after_it() {
    let mut g = seats(&["arzakon", KR, KRENKO]);
    let a = body(&mut g, P, 3, 3);
    give(&mut g, a, "first strike");
    let b = body(&mut g, P, 2, 2);
    fight(&mut g, &[a, b], &[]);
    assert_eq!(g.player(Q).life, 35, "3 once, 2 once");
}

#[test]
fn a_defender_dead_in_the_first_step_ends_its_combat() {
    let mut g = seats(&["arzakon", KR, KRENKO]);
    g.player_mut(Q).life = 3;
    let (a, b) = (body(&mut g, P, 3, 3), body(&mut g, P, 2, 2));
    let block = body(&mut g, Q, 9, 9);
    give(&mut g, a, "first strike");
    fight(&mut g, &[a, b], &[(b, block)]);
    assert!(!g.player(Q).alive && g.perm(b).on_bf, "the blocker left with its player");
    assert!(!g.over && g.blocking.is_empty());
}

// ================================================================== the windows before a shortcut loop
/// a person who casts their first card in the window of a combo loop, at `target` when asked for one
fn answers_loop(g: &mut Game, q: PlayerId, target: &'static str) -> Arc<Mutex<Vec<String>>> {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let s = seen.clone();
    let mut cast = false;
    let h = ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            s.lock().unwrap().push(r.prompt.to_string());
            if r.prompt.contains("combo loop") && !std::mem::replace(&mut cast, true) {
                return Answer::Action(serde_json::json!({"do":"cast", "card":0}));
            }
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(r.choices.iter().position(|c| c.contains(target)).unwrap_or(0))
    });
    g.humans.add(q, Arc::new(h));
    seen
}

fn rings() -> Game {
    let mut g = four(JIN);
    ps(&mut g, &["Rings of Brighthearth", "Basalt Monolith"]);
    lands(&mut g, P, "Island", 2, false);
    hand(&mut g, P, &["Walking Ballista"]);
    g
}

/// Angel's Grace cast by a person in the loop's window: they can't lose the game this turn
#[test]
#[ignore = "adv4: win_over ignores every answer but a locked life total, open"]
fn a_persons_angels_grace_in_the_loop_window_saves_them() {
    let mut g = rings();
    hand(&mut g, R, &["Angel's Grace"]);
    g.player_mut(R).pool.add('W', 1);
    let seen = answers_loop(&mut g, R, "");
    go(&mut g, "Power Artifact");
    assert!(seen.lock().unwrap().iter().any(|p| p.contains("combo loop")), "control: asked");
    assert!(g.player(R).hand.is_empty(), "control: cast");
    assert_eq!(alive(&g), [false, true, false]);
}

/// the drain loop asks before it is shortened: the person exiles the creature that feeds it
#[test]
#[ignore = "adv4: the drain goes on after its feeder is exiled in the window, open"]
fn a_person_who_removes_the_feeder_stops_the_drain() {
    let mut g = four(YW);
    ps(&mut g, &["Vito, Thorn of the Dusk Rose", "Bloodthirsty Conqueror"]);
    hand(&mut g, R, &["Swords to Plowshares"]);
    g.player_mut(R).pool.add('W', 1);
    answers_loop(&mut g, R, "Bloodthirsty Conqueror");
    start(&mut g);
    assert!(named(&g, P, "Bloodthirsty Conqueror").is_empty(), "control: exiled");
    assert!(g.player(R).alive && !g.over);
}

/// before a loop runs, `interrupted` lets each opponent answer a piece with removal: a person chooses whether to
#[test]
#[ignore = "adv4: a combo's removal window casts a person's card without asking, open"]
fn a_persons_removal_is_not_cast_for_them() {
    let mut cast = vec![];
    for (key, line, names) in [
        (KRENKO, "Kiki-Jiki", &["Kiki-Jiki, Mirror Breaker", "Zealous Conscripts"][..]),
        (BRAGO, DEADEYE, &["Deadeye Navigator", "Peregrine Drake", "Agent of Treachery"]),
        (YW, "Sanguine Bond + Exq", &["Sanguine Bond", "Exquisite Blood", "Goblin Bombardment"]),
    ] {
        let mut g = four(key);
        ps(&mut g, names);
        lands(&mut g, P, "Island", 5, false);
        token(&mut g, P, 1);
        perm(&mut g, S, "Llanowar Elves");
        hand(&mut g, R, &["Swords to Plowshares", "Disenchant"]);
        lands(&mut g, R, "Plains", 2, false);
        g.player_mut(R).pool.add('W', 2);
        let h = Arc::new(ScriptHuman::from_fn(|r| match r.kind {
            "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
            _ => Answer::Cancel,
        }));
        g.humans.add(R, h.clone());
        go(&mut g, line);
        if g.player(R).hand.len() < 2 {
            cast.push(format!("{line}: asked {} times", h.asked().len()));
        }
    }
    assert!(cast.is_empty(), "{cast:?}");
}

/// a 0/3 with deathtouch deals no damage, so it kills nothing (CR 702.2b)
#[test]
#[ignore = "adv4: a 0-power deathtoucher kills, open"]
fn deathtouch_without_damage_kills_nothing() {
    let mut g = seats(&["arzakon", KR]);
    let (a, b) = (body(&mut g, P, 4, 4), body(&mut g, Q, 0, 3));
    g.perm_mut(b).dt = true;
    fight(&mut g, &[a], &[(a, b)]);
    assert!(g.perm(a).on_bf);
}

#[test]
fn a_person_is_asked_once_before_the_drain_loop() {
    let mut g = four(YW);
    ps(&mut g, &["Sanguine Bond", "Exquisite Blood", "Goblin Bombardment"]);
    token(&mut g, P, 1);
    lands(&mut g, R, "Plains", 1, false);
    hand(&mut g, R, &["Swords to Plowshares"]);
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let s = seen.clone();
    let h = ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            s.lock().unwrap().push(r.prompt.to_string());
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    });
    g.humans.add(R, Arc::new(h));
    go(&mut g, "Sanguine Bond + Exq");
    assert_eq!(g.winner, Some(P));
    let v = seen.lock().unwrap();
    let n = v.iter().filter(|p| p.contains("combo loop")).count();
    assert!((1..=2).contains(&n), "asked {n} times of {}", v.len());
}

// ================================================================== what a line delivers
/// Aluren's casts are free, but the loop makes no mana: Finale of Devastation for X = 10 gives +10/+10, and one unblocked
/// attacker does not take an opponent from 40
#[test]
#[ignore = "adv4: draw_finish never compares Finale's damage with life, open"]
fn a_finale_for_ten_does_not_kill_from_forty_with_one_attacker_each() {
    let mut g = four(CHU);
    ps(&mut g, &["Aluren", "Chulane, Teller of Tales"]);
    lands(&mut g, P, "Forest", 12, false);
    hand(&mut g, P, &["Shrieking Drake"]);
    let c = card(&g, "Finale of Devastation");
    let elf = card(&g, "Llanowar Elves");
    let mut v = vec![card(&g, "Ponder"); 40];
    v.extend([c, elf]);
    g.player_mut(P).library = v;
    // Chulane 2/4, the Drake 1/1, the Elves 1/1 and at best one creature Finale finds: under 60 damage for 120 life
    assert_eq!(show(&g, "Aluren + Chulane"), "-");
}

/// Craterhoof's attackers trample over blockers, whose toughness counts
#[test]
#[ignore = "adv4: draw_finish ignores blockers' toughness, open"]
fn craterhoof_counts_the_blockers_it_tramples_over() {
    let mut g = four(CHU);
    ps(&mut g, &["Aluren", "Chulane, Teller of Tales"]);
    lands(&mut g, P, "Forest", 8, false);
    hand(&mut g, P, &["Shrieking Drake"]);
    lib(&mut g, &["Craterhoof Behemoth"]);
    for _ in 0..3 {
        token(&mut g, P, 1);
    }
    for q in [Q, R, S] {
        g.player_mut(q).life = 6;
    }
    assert_eq!(show(&g, "Aluren + Chulane"), "W", "control: nobody can block");
    for q in [Q, R, S] {
        body(&mut g, q, 0, 300);
    }
    assert_eq!(show(&g, "Aluren + Chulane"), "-", "a 0/300 stops each attacker");
}

/// Solitary Confinement on one opponent (shroud, damage prevented): the loop is offered and takes the other two
#[test]
#[ignore = "adv4: the drain counts a shrouded player, open"]
fn the_drain_starts_at_an_opponent_it_can_reach() {
    let mut g = four(YW);
    ps(&mut g, &["Sanguine Bond", "Exquisite Blood", "Goblin Bombardment"]);
    token(&mut g, P, 1);
    perm(&mut g, Q, "Solitary Confinement");
    assert_eq!(show(&g, "Sanguine Bond + Exq"), "23");
    go(&mut g, "Sanguine Bond + Exq");
    assert_eq!(alive(&g), [true, false, false]);
}

/// Urza's {5} casts cards from exile for nothing; a coloured card in hand still costs its coloured mana, which the loop
/// does not make
#[test]
#[ignore = "adv4: urza_reservoir counts coloured cards in hand as free, open"]
fn the_reservoir_does_not_count_a_hand_it_cannot_pay_for() {
    let mut g = four(JIN);
    ps(&mut g, &["Rings of Brighthearth", "Basalt Monolith", "Urza, Lord High Artificer", "Aetherflux Reservoir"]);
    lib(&mut g, &[]);
    assert_eq!(show(&g, "Power Artifact"), "-", "control: nothing to cast");
    hand(&mut g, P, &["Cryptic Command"; 20]);
    assert_eq!(show(&g, "Power Artifact"), "-", "sixty blue mana for the hand, none of it made by the loop");
}

/// no line may read the order of p's library: the same cards in another order give the same answer
#[test]
fn the_brain_freeze_line_does_not_read_the_order_of_the_library() {
    let build = |oracle_on_top: bool, fuel: usize| {
        let mut g = four(KR);
        lands(&mut g, P, "Mountain", 1, false);
        lands(&mut g, P, "Island", 1, false);
        hand(&mut g, P, &["Underworld Breach", "Lion's Eye Diamond", "Brain Freeze"]);
        hand(&mut g, P, &["Mystic Remora"; 3]);
        let mut v = vec![card(&g, "Island"); fuel];
        let o = card(&g, "Thassa's Oracle");
        if oracle_on_top {
            v.push(o)
        } else {
            v.insert(0, o)
        }
        g.player_mut(P).library = v;
        g
    };
    let mut bad = vec![];
    for lib in 20..90 {
        for opp in [30, 40, 50, 60, 70, 80, 90] {
            let [a, b] = [true, false].map(|top| {
                let mut g = build(top, lib);
                let c = card(&g, "Island");
                for q in [Q, R, S] {
                    g.player_mut(q).library = vec![c; opp];
                }
                show(&g, "Brain Freeze (at the table)")
            });
            if a != b {
                bad.push(format!("{lib} cards, opponents {opp}: Oracle on top {a}, at the bottom {b}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} boards: {:?}", bad.len(), &bad[..bad.len().min(4)]);
}

// ================================================================== Agent of Treachery blinked without end
fn agent() -> Game {
    let mut g = four(BRAGO);
    ps(&mut g, &["Deadeye Navigator", "Peregrine Drake", "Agent of Treachery"]);
    lands(&mut g, P, "Island", 5, false);
    g
}
const DEADEYE: &str = "Peregrine Drake + Deadeye";

/// Treasures, Food, Clues and Blood are permanents too
#[test]
#[ignore = "adv4: steal_finish leaves Treasures, open"]
fn the_agent_loop_takes_the_token_artifacts() {
    let mut g = agent();
    zones::add_treasure(&mut g, Q, 3).unwrap();
    assert_eq!(g.player(Q).treasures, 3, "control");
    go(&mut g, DEADEYE);
    assert_eq!(g.player(Q).treasures, 0);
}

/// Hexing Squelcher gives the others "ward, pay 2 life": the Agent takes the Squelcher first, for 2 life in all
#[test]
#[ignore = "adv4: steal_finish pays Hexing Squelcher's ward each time, open"]
fn the_agent_loop_does_not_pay_a_ward_it_can_remove() {
    let mut g = agent();
    for _ in 0..15 {
        token(&mut g, R, 1);
    }
    let h = perm(&mut g, R, "Hexing Squelcher");
    go(&mut g, DEADEYE);
    assert_eq!(g.perm(h).owner, P);
    assert_eq!(g.player(P).life, 38, "one ward paid");
}

/// an Aura stays on its creature when its controller changes (CR 303.4e)
#[test]
#[ignore = "adv4: a control change detaches an Aura, open"]
fn a_stolen_aura_stays_attached() {
    let mut g = agent();
    let elf = perm(&mut g, Q, "Llanowar Elves");
    let c = take(&mut g, Q, "Rancor");
    let aura = zones::enter(&mut g, Q, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(aura).attached = Some(elf);
    control::gain_control(&mut g, P, aura, control::Duration::Permanent);
    settle(&mut g);
    assert!(g.perm(aura).on_bf);
    assert_eq!(g.perm(aura).attached, Some(elf));
}

#[test]
fn the_agent_loop_lists_and_the_rest_of_the_turn() {
    let mut g = agent();
    let mut theirs = vec![];
    for q in [Q, R, S] {
        theirs.extend(lands(&mut g, q, "Forest", 3, true));
        theirs.push(perm(&mut g, q, "Sol Ring"));
    }
    let own = perm(&mut g, P, "Mind Stone");
    control::gain_control(&mut g, Q, own, control::Duration::Permanent);
    big(|| turn::take_turn(&mut g, P).unwrap());
    let pl = g.player(P);
    let both: Vec<_> = pl.perms.iter().filter(|m| pl.lands.contains(m)).collect();
    assert!(both.is_empty(), "listed twice: {both:?}");
    assert!(
        theirs.iter().chain([&own]).all(|&m| g.perm(m).owner == P && (pl.perms.contains(&m) || pl.lands.contains(&m)))
    );
    assert_eq!(pl.mana.total(), 0, "the mana is gone at the end of the turn");
    assert!(pl.alive && alive(&g) == [true; 3] && !g.over);
}

#[test]
fn the_agent_loop_takes_what_it_can_target() {
    let mut g = agent();
    let elf = |g: &mut Game, q: PlayerId| perm(g, q, "Llanowar Elves");
    let (hidden, open, cmd, tok) = (elf(&mut g, Q), elf(&mut g, R), elf(&mut g, R), token(&mut g, S, 1));
    let dead = lands(&mut g, S, "Forest", 1, false)[0];
    give(&mut g, hidden, "hexproof");
    g.perm_mut(cmd).is_cmd = true;
    go(&mut g, DEADEYE);
    assert_eq!([hidden, open, cmd, tok, dead].map(|m| g.perm(m).owner), [Q, P, P, P, P]);
    // a stolen commander is still its owner's: when it dies it goes where its owner sends it
    zones::die(&mut g, cmd, "destroy").unwrap();
    settle(&mut g);
    assert!(g.player(P).gy.is_empty() && !g.player(P).perms.contains(&cmd));
}

/// CR 800.4a: when P leaves, what P only controlled goes back; when its owner leaves, it leaves too
#[test]
#[ignore = "adv4: eliminate keeps stolen permanents with the wrong player, open"]
fn stolen_permanents_follow_their_owner_when_a_player_leaves() {
    let mut bad = vec![];
    for who in ["thief", "owner"] {
        let mut g = agent();
        let (l, r) = (lands(&mut g, Q, "Forest", 1, false)[0], perm(&mut g, Q, "Sol Ring"));
        go(&mut g, DEADEYE);
        assert!(g.perm(l).owner == P && g.perm(r).owner == P, "control");
        let gone = if who == "thief" { P } else { Q };
        g.player_mut(gone).life = 0;
        life::check_state(&mut g).unwrap();
        assert!(!g.player(gone).alive);
        for (m, what) in [(l, "land"), (r, "Sol Ring")] {
            let listed = |q: PlayerId| g.player(q).perms.contains(&m) || g.player(q).lands.contains(&m);
            let ok = if who == "thief" { g.perm(m).on_bf && listed(Q) } else { !listed(P) };
            if !ok {
                bad.push(format!("the {who} left: {what}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ================================================================== lands that change hands
#[test]
fn lands_are_listed_once_through_every_change_of_control() {
    let mut g = four("arzakon");
    let l = lands(&mut g, Q, "Forest", 1, false)[0];
    let at = |g: &Game| -> Vec<(u8, usize, usize)> {
        g.players
            .iter()
            .map(|q| (q.id.0, q.perms.iter().filter(|&&m| m == l).count(), q.lands.iter().filter(|&&m| m == l).count()))
            .filter(|x| x.1 + x.2 > 0)
            .collect()
    };
    use control::Duration::*;
    control::gain_control(&mut g, P, l, EndOfTurn);
    assert_eq!(at(&g), [(0, 0, 1)]);
    control::return_borrowed(&mut g, P);
    assert_eq!(at(&g), [(1, 0, 1)]);
    control::gain_control(&mut g, P, l, Permanent);
    control::gain_control(&mut g, R, l, Permanent);
    assert_eq!(at(&g), [(2, 0, 1)], "a second theft");
    let anchor = perm(&mut g, S, "Sol Ring");
    control::gain_control(&mut g, S, l, WhileControls(anchor));
    assert_eq!(at(&g), [(3, 0, 1)]);
    zones::die(&mut g, anchor, "destroy").unwrap();
    settle(&mut g);
    assert_eq!(at(&g), [(2, 0, 1)], "the link ended");
    assert!(turn::remove_land(&mut g, R, l, Some(zones::Zone::Gy)));
    assert!(at(&g).is_empty());
    let c = g.perm(l).cd;
    assert!(g.player(Q).gy.iter().any(|&x| Some(x) == c), "to its owner's graveyard");
}

/// a creature land that changed hands while it was animated is still that land when the turn ends
#[test]
#[ignore = "adv4: a stolen animated land never reverts, open"]
fn a_stolen_animated_land_becomes_a_land_again() {
    let mut g = four("arzakon");
    let l = lands(&mut g, Q, "Mishra's Factory", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, Q, l, 2, 2, &[], false);
    control::gain_control(&mut g, P, m, control::Duration::Permanent);
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    let pl = g.player(P);
    assert!(pl.lands.contains(&l) && !pl.perms.contains(&m), "lands {:?} perms {:?}", pl.lands, pl.perms);
}

// ================================================================== the endless drain
fn endless(pieces: &[&str]) -> Game {
    let mut g = four(YW);
    ps(&mut g, pieces);
    perm(&mut g, Q, "Platinum Angel");
    g
}

fn start(g: &mut Game) {
    big(|| {
        life::gain(g, P, 1).unwrap();
        settle(g);
    });
}

#[test]
fn every_creature_half_is_sacrificed_to_break_the_drain() {
    // two drains and one feeder: sacrificing the feeder is enough
    let mut g = endless(&[
        "Vito, Thorn of the Dusk Rose",
        "Marauding Blight-Priest",
        "Bloodthirsty Conqueror",
        "Goblin Bombardment",
    ]);
    start(&mut g);
    assert_eq!((g.over, alive(&g)), (false, [true, false, false]));
    // the enchantment on one side, a creature on the other
    let mut g = endless(&["Sanguine Bond", "Bloodthirsty Conqueror", "Viscera Seer"]);
    start(&mut g);
    assert_eq!((g.over, alive(&g)), (false, [true, false, false]));
    // both halves enchantments: nothing breaks it
    let mut g = endless(&["Sanguine Bond", "Exquisite Blood", "Goblin Bombardment"]);
    token(&mut g, P, 1);
    start(&mut g);
    assert_eq!((g.over, g.winner, g.wintype), (true, None, Some("timeout")));
}

#[test]
fn a_drain_that_reaches_nobody_is_no_draw() {
    for how in ["locked", "hexproof", "no gain"] {
        let mut g = four(YW);
        ps(&mut g, &["Sanguine Bond", "Exquisite Blood"]);
        match how {
            "locked" => g.player_mut(Q).life_locked = true,
            "hexproof" => _ = perm(&mut g, Q, "Shalai, Voice of Plenty"),
            _ => _ = perm(&mut g, Q, "Erebos, God of the Dead"),
        }
        start(&mut g);
        let want = if how == "no gain" { [true; 3] } else { [true, false, false] };
        assert_eq!((g.over, alive(&g)), (false, want), "{how}");
    }
}

#[test]
fn a_drawn_game_leaves_nobody_out_that_was_in() {
    let mut g = endless(&["Sanguine Bond", "Exquisite Blood"]);
    start(&mut g);
    assert!(g.over && g.winner.is_none() && g.player(P).alive && g.player(Q).alive);
    // (the turn loop stops there, and declares nobody afterwards)
    life::check_state(&mut g).unwrap();
    assert_eq!((g.winner, g.wintype), (None, Some("timeout")));
}

/// Veil of Summer gives hexproof from black: Sanguine Bond can't target that player
#[test]
#[ignore = "adv4: the drain ignores Veil of Summer, open"]
fn a_black_drain_cannot_target_a_player_under_veil_of_summer() {
    let mut g = seats(&[YW, KR]);
    ps(&mut g, &["Sanguine Bond"]);
    g.player_mut(Q).veil_turn = Some(g.turn_stamp());
    start(&mut g);
    assert_eq!(g.player(Q).life, 40);
}

#[test]
fn the_option_is_worth_less_than_a_win_when_it_only_takes_permanents() {
    let mut g = agent();
    perm(&mut g, Q, "Sol Ring");
    let u =
        brain::main_options(&mut g, P, false).unwrap().iter().find(|o| o.label.contains("Deadeye")).map(|o| o.utility);
    assert!(u.is_some_and(|u| u < 14.0), "{u:?}");
}
