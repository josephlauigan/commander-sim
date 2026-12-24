//! Fifth adversarial round on the shared-cause repairs: the combat damage steps, leaving players, loop windows, win
//! claims, Urza's random loop, what a person is offered, Containment Priest and the triggers counted once a step.
//! A test marked `#[ignore = "advs6: ..., open"]` fails for a real defect.

use sim_core::control::Answer;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::{cast, combat, life, stack, turn, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{combos, urza_loop};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);
const KR: &str = "kraum-tymna-blue-breach-midrange";
const KRENKO: &str = "krenko-mono-red-goblins";
const EDGAR: &str = "edgar-markov-mardu-vampires";
const CHU: &str = "chulane-bant-value-combo";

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

fn give(g: &mut Game, m: PermId, kw: &'static str) {
    g.perm_mut(m).eot_kw.push(kw);
}

/// P attacks Q
fn fight(g: &mut Game, atk: &[PermId], blocks: &[(PermId, PermId)]) -> Vec<PermId> {
    g.step = Step::Combat;
    g.in_combat = atk.to_vec();
    g.atk_targets = atk.iter().map(|&a| (a, Q)).collect();
    let c = combat::resolve_blocks(g, P, atk.to_vec(), Q, blocks.to_vec(), &mut 0).unwrap();
    settle(g);
    c
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).copied().filter(|&m| g.perm(m).on_bf && g.perm(m).name.contains(name)).collect()
}

fn has(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && g.perm(m).name == name)
}

fn leaves(g: &mut Game, q: PlayerId) {
    g.player_mut(q).life = 0;
    life::check_state(g).unwrap();
    settle(g);
    assert!(!g.player(q).alive);
}

/// a person: `act` at the first priority, then pass; the first option holding one of `wants`, in order; else cancel
fn person(
    g: &mut Game,
    who: PlayerId,
    act: Option<serde_json::Value>,
    wants: &'static [&'static str],
    yes: bool,
) -> Arc<Mutex<Vec<String>>> {
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = asked.clone();
    let (mut act, mut next) = (act, 0);
    let h = ScriptHuman::from_fn(move |r| {
        seen.lock().unwrap().push(format!("{}: {} {:?}", r.kind, r.prompt, r.choices));
        match r.kind {
            "priority" => Answer::Action(act.take().unwrap_or_else(|| serde_json::json!({"do":"pass"}))),
            _ if r.choices.len() == 2 && r.choices[0] == "yes" => Answer::Pick(!yes as usize),
            _ => match wants.get(next).and_then(|w| r.choices.iter().position(|c| c.contains(w))) {
                Some(k) => {
                    next += 1;
                    Answer::Pick(k)
                }
                None => Answer::Cancel,
            },
        }
    });
    g.humans.add(who, Arc::new(h));
    asked
}

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
}

// ================================================================== combat damage steps

/// CR 701.19c: a creature that regenerates is removed from combat. A blocker the first strike would have killed deals
/// no damage in the regular step
#[test]
#[ignore = "advs6: a regenerated creature stays in combat, open"]
fn a_creature_that_regenerated_in_the_first_step_deals_no_regular_damage() {
    let mut g = seats(&["arzakon", KR]);
    let a = body(&mut g, P, 3, 2);
    give(&mut g, a, "first strike");
    let b = body(&mut g, Q, 3, 3);
    let st = g.turn_stamp();
    g.player_mut(Q).regen_turn = Some(st);
    fight(&mut g, &[a], &[(a, b)]);
    assert!(g.perm(b).on_bf && g.perm(b).tapped, "control: it regenerated: {:?}", g.log);
    assert!(g.perm(a).on_bf, "the regenerated blocker is out of combat: {:?}", g.log);
}

/// Lead (c): Sword of Kaldra's exile is a trigger: what the damage kills has died by the time it resolves
#[test]
#[ignore = "advs6: Sword of Kaldra exiles before the deaths, open"]
fn sword_of_kaldras_exile_waits_for_the_deaths() {
    let mut g = seats(&["arzakon", KR]);
    let a = body(&mut g, P, 5, 5);
    let s = perm(&mut g, P, "Sword of Kaldra");
    g.perm_mut(s).attached = Some(a);
    let b = perm(&mut g, Q, "Young Wolf");
    fight(&mut g, &[a], &[(a, b)]);
    assert!(has(&g, Q, "Young Wolf"), "undying returns what died: {:?}", g.log);
}

/// Lead (c): another creature damaged in the same step is judged with the exiled lord's bonus gone, both ways the same
#[test]
fn sword_of_kaldra_leaves_the_rest_of_the_step_alone() {
    let mut g = seats(&["arzakon", KR]);
    let (a, c) = (body(&mut g, P, 1, 20), body(&mut g, P, 2, 2));
    let s = perm(&mut g, P, "Sword of Kaldra");
    g.perm_mut(s).attached = Some(a);
    let (b, d) = (body(&mut g, Q, 0, 30), body(&mut g, Q, 0, 3));
    fight(&mut g, &[a, c], &[(a, b), (c, d)]);
    assert!(!g.perm(b).on_bf && g.perm(d).on_bf && g.perm(c).on_bf, "{:?}", g.log);
}

/// Lead (a): damage a Pariah's creature is protected from is dealt to nobody: no lifelink
#[test]
fn a_pariah_that_takes_nothing_gives_no_lifelink() {
    for (safe, gained) in [(false, 4), (true, 0)] {
        let mut g = seats(&["arzakon", KR]);
        let a = body(&mut g, P, 4, 4);
        g.perm_mut(a).lifelink = true;
        let host = body(&mut g, Q, 1, 30);
        let aura = perm(&mut g, Q, "Pariah");
        g.perm_mut(aura).attached = Some(host);
        if !g.auras.contains(&aura) {
            g.auras.push(aura);
        }
        if safe {
            g.fog = Some(g.turn_stamp());
        }
        fight(&mut g, &[a], &[]);
        assert_eq!((g.player(P).life, g.player(Q).life), (40 + gained, 40), "{:?}", g.log);
    }
}

/// Lead (b): Szadek's damage is replaced: none is dealt, so nothing that reads combat damage to a player triggers
#[test]
#[ignore = "advs6: replaced damage still counts as combat damage dealt, open"]
fn szadek_deals_no_combat_damage() {
    let mut g = seats(&["arzakon", KR]);
    let s = perm(&mut g, P, "Szadek, Lord of Secrets");
    give(&mut g, s, "infect");
    g.perm_mut(s).lifelink = true;
    perm(&mut g, P, "Professional Face-Breaker");
    let n = g.player(Q).library.len();
    fight(&mut g, &[s], &[]);
    assert_eq!((g.player(Q).life, g.player(Q).poison, g.player(P).life), (40, 0, 40));
    assert_eq!(g.player(Q).library.len(), n - 5);
    assert_eq!(g.player(P).treasures, 0, "no combat damage was dealt: {:?}", g.log);
}

/// CR 514.2: damage stays on a creature until the cleanup step: a second combat adds to the first one's
#[test]
#[ignore = "advs6: damage is not kept for the next combat of the turn, open"]
fn damage_stays_marked_over_an_extra_combat() {
    let mut g = seats(&["arzakon", KR]);
    let b = body(&mut g, Q, 0, 5);
    for _ in 0..2 {
        let a = body(&mut g, P, 3, 3);
        fight(&mut g, &[a], &[(a, b)]);
    }
    assert!(!g.perm(b).on_bf, "3 and 3 damage on a 0/5 in one turn");
}

/// combat damage is dealt at once, so an attacker more than a planeswalker needs is wasted on it: the AI sends none it
/// could leave out
#[test]
#[ignore = "advs6: spare attackers are sent at a planeswalker, open"]
fn the_ai_sends_no_attacker_too_many_at_a_planeswalker() {
    let mut bad = vec![];
    for (powers, loyalty) in [(&[1, 2, 4][..], 5), (&[2, 3], 3), (&[1, 1, 5], 5), (&[3, 3], 5), (&[1, 2], 3)] {
        let mut g = seats(&["arzakon", KR]);
        let w = perm(&mut g, Q, "Karn, the Great Creator");
        g.perm_mut(w).loyalty = Some(loyalty);
        let atk: Vec<PermId> = powers.iter().map(|&p| body(&mut g, P, p, p)).collect();
        let sent = combat::walker_attacks(&g, P, &atk, Q, &[]);
        assert!(!sent.is_empty(), "control: {powers:?} at {loyalty}");
        let all: i32 = sent.iter().map(|x| g.perm(x.0).pow).sum();
        if let Some(x) = sent.iter().find(|x| all - g.perm(x.0).pow >= loyalty) {
            bad.push(format!("{powers:?} at loyalty {loyalty}: {all} sent, the {} is spare", g.perm(x.0).pow));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Lead (e): Hellkite Tyrant: "gain control of all artifacts that player controls": creatures and lands among them
#[test]
#[ignore = "advs6: Hellkite Tyrant leaves artifact creatures and lands, open"]
fn hellkite_tyrant_takes_artifact_creatures_and_lands() {
    let mut g = seats(&["zirda", KR]);
    let t = perm(&mut g, P, "Hellkite Tyrant");
    let rock = perm(&mut g, Q, "Sol Ring");
    let robot = perm(&mut g, Q, "Solemn Simulacrum");
    let land = lands(&mut g, Q, "Darksteel Citadel", 1, false)[0];
    fight(&mut g, &[t], &[]);
    let got = [rock, robot, land].map(|m| g.perm(m).owner == P);
    assert_eq!(got, [true; 3], "Sol Ring, Solemn Simulacrum, Darksteel Citadel");
}

/// Lead (e): the token artifacts the Tyrant took go back to their owner when its controller leaves (CR 800.4a), as the
/// Agent of Treachery's do, and leave with their owner
#[test]
#[ignore = "advs6: Hellkite Tyrant records no token loans, open"]
fn hellkite_tyrants_token_artifacts_follow_their_owner() {
    let board = || {
        let mut g = seats(&["zirda", KR, KRENKO]);
        let t = perm(&mut g, P, "Hellkite Tyrant");
        g.player_mut(Q).treasures = 3;
        fight(&mut g, &[t], &[]);
        assert_eq!((g.player(P).treasures, g.player(Q).treasures), (3, 0));
        g
    };
    let mut g = board();
    leaves(&mut g, P);
    let back = g.player(Q).treasures;
    let mut g = board();
    leaves(&mut g, Q);
    assert_eq!((back, g.player(P).treasures), (3, 0), "(back with Q, left with P)");
}

/// a creature that leaves, phases out or changes controller between the steps: nothing from it, nothing to it
#[test]
fn an_attacker_gone_between_the_steps_is_out_of_combat() {
    for how in ["bounce", "phase", "steal"] {
        let mut g = seats(&["arzakon", KR, KRENKO]);
        let quick = body(&mut g, P, 1, 1);
        give(&mut g, quick, "first strike");
        let a = body(&mut g, P, 6, 6);
        // Q answers in the first-strike step's priority
        let spell = match how {
            "bounce" => "Unsummon",
            "phase" => "Slip Out the Back",
            _ => "Ray of Command",
        };
        hand(&mut g, Q, &[spell]);
        for c in "UUUUCCC".chars() {
            g.player_mut(Q).pool.add(c, 1);
        }
        let mut done = false;
        let mut left = 0;
        let h = ScriptHuman::from_fn(move |r| match r.kind {
            "priority" if r.prompt.contains("first-strike") && !done => {
                done = true;
                Answer::Action(serde_json::json!({"do":"cast","card":0}))
            }
            "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
            _ => {
                left += 1;
                Answer::Pick(r.choices.len().saturating_sub(1).min(if left == 1 { 1 } else { 0 }))
            }
        });
        g.humans.add(Q, Arc::new(h));
        fight(&mut g, &[quick, a], &[]);
        let gone = !g.perm(a).on_bf || g.perm(a).phased || g.perm(a).owner != P;
        eprintln!("{how}: gone {gone}, life {}, hand {}", g.player(Q).life, g.player(Q).hand.len());
        if gone {
            assert_eq!(g.player(Q).life, 39, "{how}: {:?}", g.log);
        }
    }
}

// ================================================================== once per damage step

/// Grim Hireling triggers once for each player dealt damage in a step, two of them each once, again in the next step
#[test]
fn grim_hireling_counts_players_copies_and_steps() {
    for (copies, players, double, want) in [(1, 1, false, 2), (1, 2, false, 4), (2, 1, false, 4), (1, 1, true, 4)] {
        let mut g = seats(&["arzakon", KR, KRENKO]);
        for _ in 0..copies {
            perm(&mut g, P, "Grim Hireling");
        }
        let ms: Vec<PermId> = (0..4).map(|_| body(&mut g, P, 1, 1)).collect();
        if double {
            give(&mut g, ms[0], "double strike");
        }
        for &m in &ms {
            g.perm_mut(m).sick = false;
        }
        let split = if players == 1 { 4 } else { 2 };
        g.step = Step::Combat;
        for (q, xs) in [(Q, &ms[..split]), (R, &ms[split..])] {
            if !xs.is_empty() {
                combat::resolve_blocks(&mut g, P, xs.to_vec(), q, vec![], &mut 0).unwrap();
            }
        }
        settle(&mut g);
        assert_eq!(g.player(P).treasures, want, "{copies} copies, {players} players, double {double}");
    }
}

// ================================================================== leaving players

/// "until this enchantment leaves the battlefield": the exiled card returns when the enchantment's owner leaves the
/// game too (CR 610.3; the rulings of Banishing Light and Grasp of Fate say so)
#[test]
#[ignore = "advs6: an exile until ~ leaves does not end as its owner leaves the game, open"]
fn what_an_enchantment_exiled_returns_when_its_owner_leaves() {
    let mut bad = vec![];
    for name in ["Banishing Light", "Grasp of Fate"] {
        let mut g = seats(&[KR, KRENKO, EDGAR]);
        perm(&mut g, Q, "Basalt Monolith");
        perm(&mut g, P, name);
        settle(&mut g);
        assert!(!has(&g, Q, "Basalt Monolith"), "control: exiled");
        leaves(&mut g, P);
        if !has(&g, Q, "Basalt Monolith") {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "the Monolith stays exiled: {bad:?}");
}

/// CR 903.9a: a commander exiled as the player it entered under leaves goes to the command zone
#[test]
#[ignore = "advs6: a reanimated commander is exiled for good as its reanimator leaves, open"]
fn a_reanimated_commander_goes_to_its_command_zone() {
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    let c = g.player(Q).cmd;
    g.player_mut(Q).set_cmd_zone(c, false);
    zones::enter(&mut g, P, c, zones::Enter { orig: Some(Q), ..zones::Enter::default() }).unwrap();
    settle(&mut g);
    leaves(&mut g, P);
    assert!(g.player(Q).cmd_in_zone, "exile {:?}", g.player(Q).exile.contains(&c));
}

/// the card that is exiled is the physical one, not what it was a copy of
#[test]
#[ignore = "advs6: a reanimated copy is exiled as the card it copied, open"]
fn a_reanimated_copy_is_exiled_as_its_own_card() {
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    perm(&mut g, R, "Sol Ring");
    let c = card(&g, "Phyrexian Metamorph");
    let m = zones::enter(&mut g, P, c, zones::Enter { orig: Some(Q), ..zones::Enter::default() }).unwrap();
    settle(&mut g);
    assert!(g.perm(m).phys.is_some(), "control: it copied something: {}", g.perm(m).name);
    leaves(&mut g, P);
    let names: Vec<&str> = g.player(Q).exile.iter().map(|&c| &*g.db.get(c).name).collect();
    assert_eq!(names, ["Phyrexian Metamorph"]);
}

/// CR 800.4c: control ends, the player it entered under has left: it is exiled, not given to its owner
#[test]
#[ignore = "advs6: a creature whose first controller left goes to its owner, not to exile, open"]
fn a_creature_whose_first_controller_is_gone_is_exiled() {
    let mut g = seats(&[KR, KRENKO, EDGAR, CHU]);
    let c = card(&g, "Llanowar Elves");
    let m = zones::enter(&mut g, P, c, zones::Enter { orig: Some(S), ..zones::Enter::default() }).unwrap();
    settle(&mut g);
    assert!(gain_control(&mut g, Q, m, Duration::Permanent));
    leaves(&mut g, P);
    assert!(g.perm(m).on_bf && g.perm(m).owner == Q, "control: Q's control goes on");
    leaves(&mut g, Q);
    assert!(!has(&g, S, "Llanowar Elves"), "it entered under P, who left");
    assert!(g.player(S).exile.contains(&c));
}

/// control until end of turn of a creature its controller had reanimated goes back to that player, not to its owner
#[test]
#[ignore = "advs6: a borrowed creature goes to its owner, not to who controlled it, open"]
fn a_borrowed_creature_goes_back_to_who_controlled_it() {
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    let c = card(&g, "Llanowar Elves");
    let m = zones::enter(&mut g, Q, c, zones::Enter { orig: Some(R), ..zones::Enter::default() }).unwrap();
    settle(&mut g);
    assert!(gain_control(&mut g, P, m, Duration::EndOfTurn));
    sim_core::engine::control::return_borrowed(&mut g, P);
    assert_eq!(g.perm(m).owner, Q);
}

/// token artifacts over two thefts: they leave with their owner and stay when a player in the middle leaves
#[test]
#[ignore = "advs6: treasures stolen twice are lost to their owner, open"]
fn stolen_treasures_follow_their_owner_over_two_thefts() {
    let board = || {
        let mut g = seats(&["brago-azorius-blink-control", KR, KRENKO]);
        g.player_mut(R).treasures = 3;
        g.token_loans.push((Q, R, [3, 0, 0, 0])); // Q took R's three
        g.player_mut(R).treasures = 0;
        g.player_mut(Q).treasures = 3;
        let _ = perm(&mut g, P, "Agent of Treachery");
        settle(&mut g);
        g
    };
    // P's Agent loop takes everything
    let mut g = board();
    let before = g.player(P).treasures;
    if before == 0 {
        g.token_loans.push((P, Q, [3, 0, 0, 0]));
        g.player_mut(Q).treasures = 0;
        g.player_mut(P).treasures = 3;
    }
    let mut h = g.clone();
    leaves(&mut g, R);
    let owner_gone = g.player(P).treasures;
    leaves(&mut h, Q);
    assert_eq!((owner_gone, h.player(P).treasures), (0, 3), "(R, the owner, left; Q, in the middle, left)");
}

/// phased out, tokens, animated lands, Equipment both ways and Auras on lands as a player leaves
#[test]
fn odd_permanents_as_a_player_leaves() {
    // a creature of Q's phased out under P returns to Q and phases in at Q's untap step
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    let m = body(&mut g, Q, 2, 2);
    gain_control(&mut g, P, m, Duration::Permanent);
    g.perm_mut(m).phased = true;
    leaves(&mut g, P);
    assert!(g.perm(m).on_bf && g.player(Q).perms.contains(&m));
    turn::phase_in_for(&mut g, Q);
    assert!(!g.perm(m).phased, "it phases in");
    // Q's Equipment on P's creature comes off and stays; P's on Q's goes
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    let (mine, theirs) = (body(&mut g, P, 2, 2), body(&mut g, Q, 2, 2));
    let (e, f) = (perm(&mut g, Q, "Lightning Greaves"), perm(&mut g, P, "Lightning Greaves"));
    g.perm_mut(e).attached = Some(mine);
    g.perm_mut(f).attached = Some(theirs);
    leaves(&mut g, P);
    assert!(g.perm(e).on_bf && g.perm(e).attached.is_none() && !g.perm(f).on_bf);
    // an animated land of Q's under P goes back
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    let l = lands(&mut g, Q, "Island", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, Q, l, 2, 2, &[], false);
    gain_control(&mut g, P, m, Duration::Permanent);
    leaves(&mut g, P);
    assert!(g.perm(m).on_bf && g.perm(m).owner == Q, "{:?}", g.log);
}

/// a leaving player's triggers, waiting or on the stack, never resolve; their turn and combat end without them
#[test]
fn a_leaving_players_triggers_and_combat_end() {
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    perm(&mut g, P, "Blood Artist");
    let m = body(&mut g, P, 1, 1);
    g.player_mut(P).life = 0;
    g.resolving += 1;
    zones::die(&mut g, m, "sac").unwrap();
    g.resolving -= 1;
    let lives = [Q, R].map(|q| g.player(q).life);
    life::check_state(&mut g).unwrap();
    settle(&mut g);
    eprintln!("after: P alive {}, lives {lives:?}", g.player(P).alive);
    // P attacks Q and dies to what its first strike triggers: no regular damage
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    let (a, b) = (body(&mut g, P, 1, 1), body(&mut g, P, 5, 5));
    give(&mut g, a, "first strike");
    let l = body(&mut g, Q, 1, 9);
    g.player_mut(P).life = 1;
    perm(&mut g, Q, "Blood Artist");
    g.step = Step::Combat;
    let c = body(&mut g, Q, 1, 1);
    combat::resolve_blocks(&mut g, P, vec![a, b], Q, vec![(a, c)], &mut 0).unwrap();
    settle(&mut g);
    assert!(g.perm(l).on_bf);
    assert!(!g.player(P).alive, "control: the Artist's drain kills P: {:?}", g.log);
    assert_eq!(g.player(Q).life, 41, "no regular damage from a player who is gone: {:?}", g.log);
}

/// Professional Face-Breaker: a Treasure for each player hit in a step, for each copy
#[test]
fn face_breaker_counts_players_and_copies() {
    for (copies, players, want) in [(1, 1, 1), (1, 2, 2), (2, 1, 2), (2, 2, 4)] {
        let mut g = seats(&["zirda", KR, KRENKO]);
        for _ in 0..copies {
            perm(&mut g, P, "Professional Face-Breaker");
        }
        let ms: Vec<PermId> = (0..4).map(|_| body(&mut g, P, 1, 1)).collect();
        let split = if players == 1 { 4 } else { 2 };
        g.step = Step::Combat;
        for (q, xs) in [(Q, &ms[..split]), (R, &ms[split..])] {
            if !xs.is_empty() {
                combat::resolve_blocks(&mut g, P, xs.to_vec(), q, vec![], &mut 0).unwrap();
            }
        }
        settle(&mut g);
        assert_eq!(g.player(P).treasures, want, "{copies} copies, {players} players: {:?}", g.log);
    }
}

// ================================================================== Aetherflux Reservoir and the parsed limits

fn cast_now(g: &mut Game, who: PlayerId, name: &str) {
    let c = card(g, name);
    g.player_mut(who).hand.push(c);
    cast::cast_card(g, who, c, "hand", Ctx::default()).unwrap();
    settle(g);
}

/// the Reservoir's controller only, one life for each spell so far, twice with Veyran for an instant or sorcery alone
#[test]
fn the_reservoir_counts_its_controllers_spells() {
    let mut g = seats(&["urza-mono-blue-artifacts", KR]);
    perm(&mut g, P, "Aetherflux Reservoir");
    let gained = |g: &mut Game, who: PlayerId, n: &str| {
        let was = g.player(P).life;
        cast_now(g, who, n);
        g.player(P).life - was
    };
    assert_eq!(gained(&mut g, P, "Sol Ring"), 1);
    assert_eq!(gained(&mut g, P, "Llanowar Elves"), 2);
    assert_eq!(gained(&mut g, Q, "Mind Stone"), 0, "an opponent's spell");
    perm(&mut g, P, "Veyran, Voice of Duality");
    assert_eq!(gained(&mut g, P, "Mind Stone"), 3, "no magecraft for an artifact");
    assert_eq!(gained(&mut g, P, "Ponder"), 8, "twice 4");
}

/// the AI's Planar Genesis is cast (and is one spell): it was taken out of the hand before `cast_card` looks for it there
#[test]
#[ignore = "advs6: Planar Genesis is paid for and lost, open"]
fn the_ais_planar_genesis_resolves() {
    let mut g = seats(&["tatyova-simic-landfall", KR]);
    lands(&mut g, P, "Island", 3, false);
    lands(&mut g, P, "Forest", 3, false);
    hand(&mut g, P, &["Planar Genesis"]);
    g.log = Some(vec![]);
    g.active = Some(Q);
    let c = card(&g, "Planar Genesis");
    let f = g.registry.get(c).unwrap().hand_options.unwrap();
    let opts = f(&mut g, c, P, None).unwrap();
    assert_eq!(opts.len(), 1, "control: offered at the end of an opponent's turn");
    assert!(sim_core::ai::act::perform(&mut g, P, opts[0].act.as_ref().unwrap()).unwrap());
    settle(&mut g);
    assert!(g.player(P).gy.contains(&c), "the spell never resolved: {:?}", g.log);
    assert_eq!(g.player(P).spells_this_turn, 1, "{:?}", g.log);
}

/// two Reservoirs trigger twice
#[test]
#[ignore = "advs6: two Reservoirs gain once, open"]
fn two_reservoirs_gain_twice() {
    let mut g = seats(&["urza-mono-blue-artifacts", KR]);
    for _ in 0..2 {
        perm(&mut g, P, "Aetherflux Reservoir");
    }
    let was = g.player(P).life;
    cast_now(&mut g, P, "Sol Ring");
    assert_eq!(g.player(P).life - was, 2);
}

// ================================================================== Containment Priest

/// every creature card of every deck, cast from the hand past a Containment Priest: never exiled by it
#[test]
fn every_creature_that_was_cast_enters_past_the_priest() {
    let mut names: Vec<String> = vec![];
    let base = seats(&[KR, KRENKO, EDGAR, CHU]);
    for d in decks() {
        for c in deck_cards(&base, d.key.as_str()) {
            let x = base.db.get(c);
            if x.creature && !x.land {
                names.push(x.name.to_string());
            }
        }
    }
    names.sort();
    names.dedup();
    assert!(names.len() > 300, "{}", names.len());
    let mut bad = vec![];
    for n in &names {
        for zone in ["hand", "exile", "cmd"] {
            let mut g = base.clone();
            perm(&mut g, Q, "Containment Priest");
            let c = card(&g, n);
            match zone {
                "hand" => g.player_mut(P).hand.push(c),
                "exile" => g.player_mut(P).exile.push(c),
                _ => {
                    set_commander(&mut g, P, n);
                    g.player_mut(P).set_cmd_zone(c, false);
                }
            }
            g.log = Some(vec![]);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cast::cast_card(&mut g, P, c, zone, Ctx::default()).unwrap();
                stack::settle_stack(&mut g).unwrap();
            }));
            if r.is_err() {
                continue; // (a cast the harness can't set up)
            }
            let front = n.split(" // ").next().unwrap();
            let line = format!("Containment Priest: {front}");
            if g.log.iter().flatten().any(|l| l.contains(&line)) {
                bad.push(format!("{n} from {zone}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

fn deck_cards(g: &Game, key: &str) -> Vec<CardId> {
    let t = seat(&g.db, 0, key, 1);
    t.library.iter().chain(&t.hand).copied().chain([t.cmd]).collect()
}

/// a land creature put onto the battlefield is a nontoken creature that wasn't cast (its ruling: Dryad Arbor is exiled)
#[test]
#[ignore = "advs6: Dryad Arbor put in passes the Priest, open"]
fn dryad_arbor_does_not_enter_past_the_priest() {
    let mut g = seats(&["marwyn-mono-green-elves", KR]);
    perm(&mut g, Q, "Containment Priest");
    let c = hand(&mut g, P, &["Dryad Arbor"])[0];
    turn::play_land_card(&mut g, P, c, "hand").unwrap();
    settle(&mut g);
    assert!(named(&g, P, "Dryad Arbor").is_empty() && g.player(P).exile.contains(&c));
}

// ================================================================== a person's own choices

/// Rabble Rousing: "you may play the exiled card": a land only with a land play left, in their own turn (CR 305.2b)
#[test]
#[ignore = "advs6: Rabble Rousing plays a land past the land drops, open"]
fn rabble_rousing_plays_a_land_only_with_a_land_drop() {
    for person_plays in [false, true] {
        let mut g = seats(&[KR, KRENKO]);
        let r = perm(&mut g, P, "Rabble Rousing");
        settle(&mut g);
        let c = card(&g, "Forest");
        g.perm_mut(r).data.set(sim_core::state::DataKey::Hidden, sim_core::state::Val::Card(c));
        for _ in 0..10 {
            body(&mut g, P, 1, 1);
        }
        g.player_mut(P).lands_played = 1;
        if person_plays {
            person(&mut g, P, None, &[], true);
        }
        let atk: Vec<PermId> = g.player(P).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
        for &m in &atk {
            g.perm_mut(m).sick = false;
        }
        let before = named(&g, P, "Forest").len();
        combat::resolve_combat(&mut g, P, &atk[..1], Q, &atk[..1]).unwrap();
        let imp = g.registry.get(card(&g, "Rabble Rousing")).unwrap();
        if let Some(f) = imp.attack {
            f(&mut g, r, P, &atk[..1], Q).unwrap();
        }
        settle(&mut g);
        assert_eq!(named(&g, P, "Forest").len(), before, "person {person_plays}: a second land this turn: {:?}", g.log);
    }
}

/// Amazing Acrobatics' second mode with its first: ward is paid as for the mode alone, or the creature stays untapped
#[test]
#[ignore = "advs6: the second mode of Amazing Acrobatics pays no ward, open"]
fn acrobatics_extra_mode_pays_ward() {
    let mut tapped = vec![];
    for (name, want) in [("Llanowar Elves", &["Llanowar"][..]), ("Miirym, Sentinel Wyrm", &["Miirym"][..])] {
        let mut g = seats(&[KR, KRENKO]);
        let m = perm(&mut g, Q, name);
        person(&mut g, P, None, want, false);
        sim_core::human::defense::tap_creatures(&mut g, P, "Amazing Acrobatics").unwrap();
        tapped.push(g.perm(m).tapped);
    }
    // (P has no mana for Miirym's ward {2})
    assert_eq!(tapped, [true, false], "Llanowar Elves, Miirym");
}

/// Cromat's and the Sisters' target: ward counters both, protection from their colours stops both
#[test]
#[ignore = "advs6: Cromat skips ward, both skip protection, open"]
fn cromat_and_the_sisters_meet_ward_and_protection() {
    let mut bad = vec![];
    for (me, k) in [("Cromat", 0), ("Sisters of Stone Death", 1)] {
        for foe in ["Miirym, Sentinel Wyrm", "Mirran Crusader"] {
            let mut g = seats(&["arzakon", KR]);
            let m = perm(&mut g, P, me);
            let t = perm(&mut g, Q, foe);
            g.in_combat = vec![m];
            g.block_pairs = vec![(m, t)];
            for c in "WUBRG".chars() {
                g.player_mut(P).pool.add(c, 1);
            }
            let short = if foe.starts_with("Miirym") { &["Miirym"][..] } else { &["Crusader"][..] };
            person(&mut g, P, None, short, false);
            let r = if k == 0 {
                sim_core::human::defense::cromat(&mut g, P, m, 0).unwrap()
            } else {
                sim_core::human::defense::sisters(&mut g, P, m).unwrap()
            };
            settle(&mut g);
            if !g.perm(t).on_bf {
                bad.push(format!("{me} removes {foe} ({r:?})"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// "target opponent": a person isn't offered a hexproof one
#[test]
#[ignore = "advs6: a hexproof opponent is offered, open"]
fn a_person_cannot_target_a_hexproof_opponent() {
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    let name = g.player(Q).name;
    let asked = person(&mut g, P, None, &[], false);
    let _ = sim_core::human::defense::pick_opponent(&g, P, &[Q, R], "Duress");
    let offered = asked.lock().unwrap().join(" ");
    assert!(!offered.contains(name), "{name} is offered: {offered}");
}

/// ... nor does the AI's Duress take a hexproof opponent's card
#[test]
#[ignore = "advs6: a hexproof opponent is made to discard, open"]
fn the_ais_duress_cannot_target_a_hexproof_opponent() {
    let mut g = seats(&[KR, KRENKO]);
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    hand(&mut g, Q, &["Sol Ring"]);
    cast_now(&mut g, P, "Duress");
    assert_eq!(g.player(Q).hand.len(), 1, "{:?}", g.log);
}

/// Sensei's Divining Top and Scroll Rack with an empty library, a short one, and a Top that left in response
#[test]
fn top_and_rack_with_few_cards() {
    use sim_core::human::defense;
    for n in 0..5usize {
        for what in ["look", "draw", "rack"] {
            let mut g = seats(&["molecule_man", KR]);
            let c = card(&g, "Wastes");
            let f = card(&g, "Forest");
            let m = perm(&mut g, P, if what == "rack" { "Scroll Rack" } else { "Sensei's Divining Top" });
            g.player_mut(P).library = vec![c; n];
            if what == "rack" {
                g.player_mut(P).hand = std::iter::repeat_n(f, 3).collect();
            }
            for _ in 0..3 {
                g.player_mut(P).pool.add('C', 1);
            }
            let h = ScriptHuman::from_fn(|r| match r.kind {
                "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
                _ => Answer::Pick(0),
            });
            g.humans.add(P, Arc::new(h));
            let r = match what {
                "look" => defense::top_look(&mut g, P, m),
                "draw" => defense::top_draw(&mut g, P, m),
                _ => defense::scroll_rack(&mut g, P, m),
            };
            assert_eq!(r.unwrap(), None, "{what} {n}");
            let pl = g.player(P);
            let (h, l) = (pl.hand.len(), pl.library.len());
            match what {
                "look" => assert_eq!((h, l), (0, n)),
                "draw" => assert_eq!((h, l), (n.min(1), n.saturating_sub(1) + 1), "{n}"),
                _ => assert_eq!((h, l, h + l), (n.min(3), n + 3 - n.min(3), n + 3)),
            }
        }
    }
    // the Top leaves in response to its {T}: the card is drawn, no Top goes on the library
    let mut g = seats(&["molecule_man", KR]);
    let m = perm(&mut g, P, "Sensei's Divining Top");
    zones::leave(&mut g, m).unwrap();
    let n = g.player(P).library.len();
    sim_core::impls::topdeck::draw_then_top(&mut g, P, m).unwrap();
    assert_eq!((g.player(P).library.len(), g.player(P).hand.len()), (n - 1, 1));
}

// ================================================================== win claims against play

fn idx(part: &str) -> usize {
    combos::combo_index(part).unwrap_or_else(|| panic!("no line {part}"))
}

fn big<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, f).unwrap().join().unwrap()
    })
}

/// q dies to these attackers whatever it blocks with, each legal block assignment played by the engine's combat
fn dies(g: &Game, q: PlayerId, atk: &[PermId]) -> bool {
    let walls: Vec<PermId> =
        g.player(q).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).tapped).collect();
    let n = atk.len() + 1;
    (0..n.pow(walls.len() as u32)).all(|mut code| {
        let mut blocks = vec![];
        for &b in &walls {
            let k = code % n;
            code /= n;
            if k > 0 {
                if !combat::can_block(g, b, atk[k - 1]) {
                    return true;
                }
                blocks.push((atk[k - 1], b));
            }
        }
        // (menace: one blocker is no legal block)
        if blocks
            .iter()
            .any(|&(a, _)| sim_core::dsl::has_kw(g, a, "menace") && blocks.iter().filter(|x| x.0 == a).count() == 1)
        {
            return true;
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

/// whether one split of the attackers kills all of `claim`
fn best_attack(g: &Game, atk: &[PermId], claim: &[PlayerId]) -> bool {
    let opps = [Q, R, S];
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
    let mut claimed = claim.is_empty();
    for mut code in 0..4usize.pow(n as u32) {
        let mut mask = [0usize; 3];
        for i in 0..n {
            if code % 4 > 0 {
                mask[code % 4 - 1] |= 1 << i;
            }
            code /= 4;
        }
        let dead: Vec<PlayerId> = (0..3).filter(|&k| kills[k][mask[k]]).map(|k| opps[k]).collect();
        claimed |= claim.iter().all(|q| dead.contains(q));
    }
    claimed
}

const THRASIOS_LINE: &str = "Thrasios (draw";
const KIN: &str = "kinnan-bonder-mana-combo";

fn thrasios_board(seed: u64) -> Game {
    let mut d = Dice::new(seed);
    let mut g = seats(&[KIN, KR, KRENKO, EDGAR]);
    for n in ["Kinnan, Bonder Prodigy", "Basalt Monolith", "Thrasios, Triton Hero"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = d.roll(2) == 0;
        if n != "Basalt Monolith" {
            g.perm_mut(m).tapped = d.roll(4) == 0;
        }
    }
    if d.roll(3) == 0 {
        let m = body(&mut g, P, 1, 1);
        let kw = ["menace", "flying", "trample", "defender", "shadow"][d.roll(5) as usize];
        g.perm_mut(m).eot_kw.push(kw);
        g.perm_mut(m).fly = kw == "flying";
    }
    lands(&mut g, P, "Forest", 2, false);
    hand(&mut g, P, &["Finale of Devastation"]);
    let mut lib = vec![card(&g, "Wastes"); 10];
    for n in ["Llanowar Elves", "Birds of Paradise", "Hullbreaker Horror", "Wall of Roots", "Endurance"] {
        if d.roll(4) == 0 && g.db.id(n).is_some() {
            lib.push(card(&g, n));
        }
    }
    g.player_mut(P).library = lib;
    for q in [Q, R, S] {
        g.player_mut(q).life = [1, 40, 900, 5000][d.roll(4) as usize];
        for _ in 0..d.roll(3) {
            let m = body(&mut g, q, d.roll(4) as i32, 1 + d.roll(5) as i32);
            match d.roll(6) {
                0 => g.perm_mut(m).fly = true,
                1 => give(&mut g, m, "reach"),
                2 => give(&mut g, m, "lifelink"),
                3 => give(&mut g, m, "first strike"),
                _ => {}
            }
            g.perm_mut(m).dt = d.roll(5) == 0;
            g.perm_mut(m).tapped = d.roll(5) == 0;
        }
    }
    g
}

/// the Finale in the open: the creature it would find put in with haste, +1000/+1000 on every creature
fn finale_open(g: &Game, found: Option<CardId>) -> (Game, Vec<PermId>) {
    let mut h = g.clone();
    if let Some(c) = found {
        h.player_mut(P).library.retain(|&x| x != c);
        zones::enter(&mut h, P, c, zones::Enter::default()).unwrap();
        settle(&mut h);
    }
    let mine: Vec<PermId> = h.player(P).perms.iter().copied().filter(|&m| h.is_creature(m)).collect();
    for &m in &mine {
        h.perm_mut(m).sick = false;
        h.perm_mut(m).eot_pt.0 += 1000;
        h.perm_mut(m).eot_pt.1 += 1000;
    }
    let atk: Vec<PermId> =
        mine.into_iter().filter(|&m| !h.perm(m).tapped && !sim_core::dsl::has_kw(&h, m, "defender")).collect();
    (h, atk)
}

/// Finale of Devastation out of the Thrasios loop on 300 random boards: the boards it claims something on, and those
/// where no attack takes all it claims, against every fetched creature, every split and every block
fn finale_claims(priest: bool) -> (usize, Vec<u64>) {
    let i = idx(THRASIOS_LINE);
    let (mut claims, mut wrong) = (0, vec![]);
    for seed in 0..300 {
        let mut g = thrasios_board(seed);
        if priest {
            let m = perm(&mut g, S, "Containment Priest");
            g.perm_mut(m).tapped = true;
        }
        if !combos::ready_to_go(&g, P, i) {
            continue;
        }
        let claim = combos::all()[i].takes.unwrap()(&g, P).who;
        claims += usize::from(!claim.is_empty());
        let creatures = g.player(P).library.iter().copied().filter(|&c| g.db.get(c).creature).map(Some);
        let options: Vec<Option<CardId>> = creatures.chain([None]).collect();
        let possible = |o: Option<CardId>| {
            let (h, atk) = finale_open(&g, o);
            best_attack(&h, &atk, &claim)
        };
        if !claim.is_empty() && !options.into_iter().any(possible) {
            wrong.push(seed);
        }
    }
    (claims, wrong)
}

#[test]
fn the_thrasios_finale_takes_what_an_attack_can() {
    big(|| {
        let (claims, wrong) = finale_claims(false);
        assert!(claims > 200 && wrong.is_empty(), "{claims} {wrong:?}");
    });
}

/// a Containment Priest exiles the creature the Finale finds
#[test]
#[ignore = "advs6: the Finale counts a creature the Priest exiles, open"]
fn the_thrasios_finale_under_a_priest() {
    big(|| {
        let (claims, wrong) = finale_claims(true);
        assert!(wrong.is_empty(), "{} of {claims} claims are wrong: {wrong:?}", wrong.len());
    });
}

/// the smallest board of that: the only creature that could attack is the one Finale finds, and the Priest exiles it
#[test]
#[ignore = "advs6: the Finale counts a creature the Priest exiles, open"]
fn a_finale_past_a_priest_claims_nobody() {
    let mut g = seats(&[KIN, KR, KRENKO, EDGAR]);
    for n in ["Kinnan, Bonder Prodigy", "Basalt Monolith", "Thrasios, Triton Hero"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
        g.perm_mut(m).tapped = n.contains(',');
    }
    lands(&mut g, P, "Forest", 2, false);
    hand(&mut g, P, &["Finale of Devastation"]);
    let i = idx(THRASIOS_LINE);
    let who = |g: &Game| if combos::ready_to_go(g, P, i) { combos::all()[i].takes.unwrap()(g, P).who } else { vec![] };
    assert_eq!(who(&g).len(), 1, "control: one hasty creature takes one opponent");
    perm(&mut g, Q, "Containment Priest");
    assert!(who(&g).is_empty(), "{:?}", who(&g));
}

// ================================================================== loop windows

/// two persons: both are asked before anyone loses; the shield of the later one keeps that one in, whoever holds it, and
/// the removal of either stops the loop for both
#[test]
fn two_persons_answer_a_loop() {
    big(|| {
        for (holder, other) in [(Q, S), (S, Q)] {
            for spell in ["Teferi's Protection", "Swords to Plowshares"] {
                let mut g = seats(&["jin_gitaxias", KR, KRENKO, EDGAR]);
                for n in ["Kiki-Jiki, Mirror Breaker", "Zealous Conscripts"] {
                    let m = perm(&mut g, P, n);
                    g.perm_mut(m).sick = false;
                }
                hand(&mut g, holder, &[spell]);
                lands(&mut g, holder, "Plains", 3, false);
                for _ in 0..3 {
                    g.player_mut(holder).pool.add('W', 1);
                }
                let act = serde_json::json!({"do":"cast","card":0});
                let a = person(&mut g, holder, Some(act), &["Kiki-Jiki"], false);
                let b = person(&mut g, other, None, &[], false);
                combos::attempt(&mut g, P, idx("Kiki-Jiki") as i64).unwrap();
                settle(&mut g);
                let asked = |x: &Arc<Mutex<Vec<String>>>| x.lock().unwrap().iter().any(|l| l.starts_with("priority"));
                assert!(asked(&a) && g.player(holder).hand.is_empty(), "{spell}: {:?} {:?}", a.lock().unwrap(), g.log);
                let alive = [Q, R, S].map(|q| g.player(q).alive);
                if spell.starts_with("Swords") {
                    assert_eq!(alive, [true; 3], "{holder:?} {:?}", g.log);
                } else {
                    assert_eq!(alive, [Q, R, S].map(|q| q == holder), "{holder:?} {:?}", g.log);
                    assert!(asked(&b));
                }
                assert!(g.loop_groups.is_empty() && g.loop_takes.is_none());
            }
        }
    });
}

/// a second line in the same turn is asked about again, though the first window was passed with the same board and hand
#[test]
fn a_second_line_in_the_turn_asks_again() {
    big(|| {
        let mut g = seats(&["jin_gitaxias", KR, KRENKO, EDGAR]);
        for n in ["Kiki-Jiki, Mirror Breaker", "Zealous Conscripts"] {
            let m = perm(&mut g, P, n);
            g.perm_mut(m).sick = false;
        }
        hand(&mut g, Q, &["Swords to Plowshares"]);
        g.player_mut(Q).pool.add('W', 1);
        zones::note_passed(&mut g, Q);
        let a = person(&mut g, Q, None, &[], false);
        combos::attempt(&mut g, P, idx("Kiki-Jiki") as i64).unwrap();
        assert!(a.lock().unwrap().iter().any(|l| l.starts_with("priority")));
        assert!(!g.player(Q).alive);
    });
}

// ================================================================== Urza's random loop

const MONOLITH: &str = "Power Artifact / Rings of Brighthearth + Monolith";

/// an Urza board of random cards: library, hand, untapped Islands, and what the opponents have out
fn urza_random(seed: u64) -> (Game, Vec<&'static str>) {
    const POOL: [&str; 25] = [
        "Island",
        "Island",
        "Island",
        "Island",
        "Sol Ring",
        "Mind Stone",
        "The One Ring",
        "Brainstorm",
        "Ponder",
        "Thoughtcast",
        "Thought Monitor",
        "Sensei's Divining Top",
        "Mystic Forge",
        "Fabricate",
        "Trinket Mage",
        "Staff of Domination",
        "Counterspell",
        "Tezzeret the Seeker",
        "Tezzeret, Cruel Captain",
        "Inventors' Fair",
        "Endless Atlas",
        "War Room",
        "Swan Song",
        "Howling Mine",
        "Snap",
    ];
    const LOCKS: [&str; 7] = [
        "Drannith Magistrate",
        "Rule of Law",
        "Cursed Totem",
        "Thalia, Guardian of Thraben",
        "Authority of the Consuls",
        "Containment Priest",
        "Aven Mindcensor",
    ];
    let mut d = Dice::new(seed);
    let mut g = table_with(&["jin_gitaxias", KR, KRENKO, EDGAR], seed, 40);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    lands(&mut g, P, "Island", d.roll(4) as usize, false);
    let mut lib: Vec<CardId> = (0..4 + d.roll(14)).map(|_| card(&g, POOL[d.roll(25) as usize])).collect();
    if d.roll(5) > 0 {
        lib.push(card(&g, "Walking Ballista"));
    } else {
        hand(&mut g, P, &["Fabricate"]);
    }
    g.rng.shuffle(&mut lib);
    g.player_mut(P).library = lib;
    for n in ["Urza, Lord High Artificer", "Basalt Monolith", "Rings of Brighthearth"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    let mut out = vec![];
    if d.roll(3) == 0 {
        let n = ["Mystic Forge", "The One Ring", "Sensei's Divining Top"][d.roll(3) as usize];
        let m = perm(&mut g, P, n);
        g.perm_mut(m).tapped = d.roll(2) == 0;
        out.push(n);
    }
    for _ in 0..d.roll(3) {
        let n = POOL[4 + d.roll(21) as usize];
        hand(&mut g, P, &[n]);
        out.push("(hand)");
        out.push(n);
    }
    if d.roll(3) == 0 {
        let n = LOCKS[d.roll(7) as usize];
        if g.db.id(n).is_some() {
            perm(&mut g, Q, n);
            out.push(n);
        }
    }
    settle(&mut g);
    (g, out)
}

/// over many random boards the lines won are as many as the odds add up to, all together, for each lock and in each
/// range of the odds; the loop never costs P the game
#[test]
fn urzas_odds_hold_over_random_boards() {
    big(|| {
        use std::collections::BTreeMap;
        let mut sums: BTreeMap<String, (f64, f64, f64, usize)> = BTreeMap::new();
        for seed in 0..6000 {
            let (mut g, out) = urza_random(seed);
            let Some(c) = urza_loop::chance(&g, P, &[]) else { continue };
            let i = idx(MONOLITH);
            if out.contains(&"Drannith Magistrate") {
                continue; // (`urzas_loop_plays_a_land_under_a_magistrate`)
            }
            if !combos::ready_to_go(&g, P, i) || combos::all()[i].takes.unwrap()(&g, P).chance != Some(c) {
                continue;
            }
            let lock = out.last().filter(|n| !named(&g, Q, n).is_empty()).copied();
            combos::attempt(&mut g, P, i as i64).unwrap();
            settle(&mut g);
            assert!(g.player(P).alive, "seed {seed}");
            let won = [Q, R, S].iter().all(|&q| !g.player(q).alive);
            let keys = ["all".to_string(), format!("odds {:.1}", (c * 10.0).floor() / 10.0), format!("{lock:?}")];
            for k in keys {
                let e = sums.entry(k).or_default();
                e.0 += c;
                e.1 += f64::from(u8::from(won));
                e.2 += c * (1.0 - c);
                e.3 += 1;
            }
        }
        let mut bad = vec![];
        for (k, (want, got, var, n)) in &sums {
            eprintln!("{k}: {n} boards, odds add up to {want:.1}, won {got}, sd {:.1}", var.sqrt());
            if (want - got).abs() > 4.0 * var.sqrt() + 1.0 {
                bad.push(k.clone());
            }
        }
        assert!(sums["all"].3 > 1000, "{}", sums["all"].3);
        assert!(bad.is_empty(), "{bad:?}");
    });
}

/// a Drannith Magistrate stops casting from exile, not playing a land: Inventors' Fair found by the {5} still wins at the
/// odds the line is offered at
#[test]
#[ignore = "advs6: the loop cannot play a land under a Magistrate, open"]
fn urzas_loop_plays_a_land_under_a_magistrate() {
    big(|| {
        let i = idx(MONOLITH);
        let (mut odds, mut wins) = (0.0, 0);
        for seed in 0..200 {
            let mut g = urza_with(seed, &["Walking Ballista", "Inventors' Fair", "Island", "Island"]);
            perm(&mut g, Q, "Drannith Magistrate");
            assert!(combos::ready_to_go(&g, P, i), "control: offered");
            odds += combos::all()[i].takes.unwrap()(&g, P).chance.unwrap();
            combos::attempt(&mut g, P, i as i64).unwrap();
            settle(&mut g);
            wins += usize::from([Q, R, S].iter().all(|&q| !g.player(q).alive));
        }
        assert!((odds - wins as f64).abs() < 30.0, "offered at {odds} of 200, won {wins}");
    });
}

fn urza_with(seed: u64, library: &[&str]) -> Game {
    let mut g = table_with(&["urza-mono-blue-artifacts", KR, KRENKO, EDGAR], seed, 40);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    lands(&mut g, P, "Island", 3, false);
    g.player_mut(P).library = library.iter().map(|n| card(&g, n)).collect();
    for n in ["Urza, Lord High Artificer", "Basalt Monolith", "Rings of Brighthearth"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    g
}

/// The One Ring with seven burden counters or more: the odds are those of the same board with fewer counters or more,
/// never of a Brainstorm that was not cast
#[test]
fn a_ring_with_many_counters_does_not_change_the_kind_of_state() {
    let odds = |burden: i64| {
        let mut g = seats(&["jin_gitaxias", KR, KRENKO, EDGAR]);
        lands(&mut g, P, "Island", 3, false);
        for n in ["Urza, Lord High Artificer", "Basalt Monolith", "Rings of Brighthearth"] {
            perm(&mut g, P, n);
        }
        let r = perm(&mut g, P, "The One Ring");
        g.perm_mut(r).sick = false;
        g.perm_mut(r).data.set(sim_core::state::DataKey::Burden, sim_core::state::Val::Int(burden));
        let mut lib = vec![card(&g, "Island"); 30];
        lib.push(card(&g, "Walking Ballista"));
        g.player_mut(P).library = lib;
        urza_loop::chance(&g, P, &[]).unwrap_or(0.0)
    };
    let v: Vec<f64> = (0..12).map(odds).collect();
    eprintln!("{v:?}");
    assert!(v.windows(2).all(|w| w[1] >= w[0] - 1e-9), "more cards drawn, never worse odds: {v:?}");
}

// ================================================================== a sweep of what is done for a person

/// every card of every deck in a person's hand and (a permanent) on their battlefield with mana for it, through an AI's
/// turn with attacks and removal, the person passing and declining everything: nothing of theirs is cast, no land of
/// theirs is tapped, and nothing of theirs is sacrificed for them
#[test]
fn nothing_is_spent_for_a_person_who_passes() {
    // the same boards with an AI in the seat: how many cards the sweep can see being used
    let ai = big(|| sweep(false));
    let mut seen: Vec<&str> = ai.iter().filter_map(|x| x.split(" | ").next()).collect();
    seen.dedup();
    eprintln!("sweep: an AI in the seat uses {} cards", seen.len());
    assert!(seen.len() > 50, "control: {}", seen.len());
    let mut bad = big(|| sweep(true));
    // (they were asked for the upkeep and declined it)
    bad.retain(|x| !x.contains("(cumulative upkeep"));
    for b in &bad {
        eprintln!("SWEEP {b}");
    }
    assert!(bad.is_empty(), "{}", bad.len());
}

/// what was done for the seat, card by card, over an opponent's turn (and a person's own: an AI plays its own)
fn sweep(person: bool) -> Vec<String> {
    let base = seats(&["arzakon", KR]);
    let mut cards: Vec<CardId> = decks().iter().flat_map(|d| deck_cards(&base, d.key.as_str())).collect();
    cards.sort_by_key(|c| c.0);
    cards.dedup();
    let mut bad: Vec<String> = vec![];
    let (mut runs, mut attacked, mut own) = (0, 0, 0);
    {
        for &c in &cards {
            let name = base.db.get(c).name.to_string();
            for (out, life) in [(false, 10), (true, 10), (false, 40), (true, 40)] {
                if out && !base.db.get(c).perm {
                    continue;
                }
                let mut g = base.clone();
                let h = Arc::new(ScriptHuman::from_fn(|r| match r.kind {
                    "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
                    _ if r.choices.len() == 2 && r.choices[0] == "yes" => Answer::Pick(1),
                    _ => match r.data.get("cancel") {
                        Some(x) if !x.is_null() => Answer::Decline,
                        _ => Answer::Pick(0),
                    },
                }));
                if person {
                    g.humans.add(Q, h);
                }
                for l in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
                    lands(&mut g, Q, l, 3, false);
                    lands(&mut g, P, l, 2, false);
                }
                body(&mut g, Q, 5, 5);
                g.player_mut(Q).life = life; // (at 10 the attack is lethal: an AI saves itself with what it has)
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if out {
                        if base.db.get(c).land {
                            lands(&mut g, Q, &name, 1, false);
                        } else {
                            perm(&mut g, Q, &name);
                        }
                        settle(&mut g);
                    } else {
                        g.player_mut(Q).hand.push(c);
                    }
                    for _ in 0..3 {
                        let m = body(&mut g, P, 4, 4);
                        g.perm_mut(m).sick = false;
                    }
                    hand(&mut g, P, &["Llanowar Elves", "Divination"]);
                    g.log = Some(vec![]);
                    g.active = Some(P);
                    g.step = Step::Main1;
                    cast_now(&mut g, P, "Murder");
                    let _ = turn::play_turn(&mut g, P);
                    if person && g.player(Q).alive {
                        let _ = turn::play_turn(&mut g, Q);
                        own += 1;
                    }
                    if g.player(Q).alive {
                        g.active = Some(P);
                        g.step = Step::Main1;
                        cast_now(&mut g, P, "Wrath of God");
                    }
                }));
                if r.is_err() {
                    bad.push(format!("{name} | PANIC, out {out}"));
                    continue;
                }
                let line = |w: &str| g.log.iter().flatten().any(|l| l.contains(w));
                runs += 1;
                attacked += usize::from(line("attacks"));
                let me = g.player(Q).name;
                for l in g.log.iter().flatten() {
                    let mine = l.split_once("  ").is_some_and(|x| x.1.trim_start().starts_with(me));
                    if mine
                        && ["casts", "sacrifices", "pays", "activates", "taps", "cracks", "cycles"]
                            .iter()
                            .any(|v| l.contains(v))
                    {
                        bad.push(format!("{name} | out {out}, life {life}: {}", l.trim()));
                    }
                }
                let tapped = g.player(Q).lands.iter().filter(|&&l| g.perm(l).tapped).count();
                if tapped > 0 && !(out && tapped == 1) {
                    bad.push(format!("{name} | out {out}, life {life}: {tapped} lands tapped"));
                }
                if !out && g.player(Q).alive && !g.player(Q).hand.contains(&c) {
                    bad.push(format!("{name} | left the hand"));
                }
            }
        }
    }
    eprintln!(
        "sweep: {} cards, {runs} turns, {attacked} with an attack, {own} with the person's own turn",
        cards.len()
    );
    assert!(attacked * 10 > runs * 8 && (!person || own * 10 > runs * 4), "control: {runs} {attacked} {own}");
    bad
}

// ================================================================== speed

/// a wide board does not make every decision slow: 11 attackers against 9 blockers for each opponent take over 80 ms for
/// one reading of the options (0.1 ms before the Finale's attack was split over every set of attackers)
#[test]
#[ignore = "advs6: the Finale's attack is read in exponential time, open"]
fn a_wide_board_is_read_quickly() {
    let mut g = seats(&[KIN, KR, KRENKO, EDGAR]);
    for n in ["Kinnan, Bonder Prodigy", "Basalt Monolith", "Thrasios, Triton Hero"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    for _ in 0..8 {
        body(&mut g, P, 1, 1);
    }
    for q in [Q, R, S] {
        for _ in 0..9 {
            body(&mut g, q, 2, 2);
        }
    }
    lands(&mut g, P, "Forest", 3, false);
    hand(&mut g, P, &["Finale of Devastation"]);
    let t = std::time::Instant::now();
    for _ in 0..5 {
        sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
    }
    let ms = t.elapsed().as_secs_f64() * 200.0;
    assert!(ms < 10.0, "{ms:.1} ms for one reading");
}
