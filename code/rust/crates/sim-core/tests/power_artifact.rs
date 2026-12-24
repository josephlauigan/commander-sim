//! Power Artifact as a real Aura (Unit 1): an artifact chosen as the spell is cast (a person is asked, the AI aims it at
//! one of its own), a spell that fizzles before it enters when its target is gone, an Aura that falls with its host, the
//! combo's ready check and the person's shortcut that need the Aura on the Monolith (and its locks), and the start cost
//! helper (`t45_urza_yawgmoth::act_cost`).
//!
//! Each test says in its first comment line what kind it is:
//! - BUG-REPRODUCING: fails on the parent commit (f6d980e6, Power Artifact with no Aura code at all);
//! - PRESERVATION: passes on both, and pins what must not change.
//!
//! How the first kind were shown to fail is in the handoff (`/tmp/handoff/pa-u1.md`).

mod play_common;
use play_common::*;
use sim_core::ai::brain::{Situation, do_cast};
use sim_core::engine::cast::{cast_card, castable, copy_spell, resolve, spell_imp};
use sim_core::human::human::abilities_of;
use sim_core::impls::{combos, t45_urza_yawgmoth::act_cost};
use sim_core::state::{Ctx, DataKey, Step, Val};
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<String>>>;

const TYMNA: &str = "tymna_thrasios_retired";

/// seat 0 as a person: the first priority is `first` (an action), later priorities pass; every other request goes to
/// `f` (None: the first choice). Everything asked is recorded as "kind: prompt [choices]".
fn person(g: &mut Game, first: Option<Value>, f: impl Fn(&Request) -> Option<Answer> + Send + 'static) -> Log {
    let log: Log = Arc::new(Mutex::new(vec![]));
    let l2 = log.clone();
    let first = Mutex::new(first);
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(move |r: &Request| {
            l2.lock().unwrap().push(format!("{}: {} {:?}", r.kind, r.prompt, r.choices));
            if r.kind == "priority" {
                return match first.lock().unwrap().take() {
                    Some(a) => Answer::Action(a),
                    None => Answer::Action(json!({"do": "pass"})),
                };
            }
            if let Some(a) = f(r) {
                return a;
            }
            if r.kind == "attack" || r.kind == "block" { Answer::Picks(vec![]) } else { Answer::Pick(0) }
        })),
    );
    log
}

fn run(g: &mut Game) {
    let _ = sim_core::human::human::human_main(g, P0, false);
}

fn asked(log: &Log, word: &str) -> bool {
    log.lock().unwrap().iter().any(|l| l.contains(word))
}

fn dump(log: &Log) -> String {
    log.lock().unwrap().join("\n")
}

fn text(r: &Request, word: &str) -> Answer {
    Answer::Pick(
        r.choices.iter().position(|c| c.contains(word)).unwrap_or_else(|| panic!("no {word:?} in {:?}", r.choices)),
    )
}

fn cast_last(g: &Game) -> Value {
    json!({"do": "cast", "card": g.player(P0).hand.len() - 1})
}

fn use_perm(g: &Game, m: PermId) -> Value {
    json!({"do": "use", "perm": g.player(P0).perms.iter().position(|&x| x == m).unwrap()})
}

/// seat 0 (Tymna/Thrasios) in its first main phase, a seat that plays Sephiroth across the table
fn pa_table() -> Game {
    let mut g = table(&[TYMNA, "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn pa_card(g: &Game) -> sim_core::ids::CardId {
    card(g, "Power Artifact")
}

/// a Power Artifact put onto the battlefield on `host` (a noncast placement with the host named). The attachment is
/// also set by hand, so that the setup is the same on the parent commit, where nothing attaches the card
fn aura_on(g: &mut Game, p: PlayerId, host: PermId) -> PermId {
    g.attach_to = Some(host);
    let a = perm(g, p, "Power Artifact");
    g.attach_to = None;
    g.perm_mut(a).attached = Some(host);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    a
}

/// a Walking Ballista with two counters (a 0/0 with none dies as it enters)
fn ballista(g: &mut Game, p: PlayerId) -> PermId {
    g.last_x = 4; // half the mana its cast paid
    let c = take(g, p, "Walking Ballista");
    let how = sim_core::engine::zones::Enter { sick: false, was_cast: true, ..Default::default() };
    let b = sim_core::engine::zones::enter(g, p, c, how).unwrap();
    assert!(g.perm(b).on_bf, "the Ballista entered with counters");
    b
}

fn ready(g: &Game) -> bool {
    combos::ready(g, P0, combos::combo_index("Power Artifact").unwrap())
}

fn attached_to(g: &Game, p: PlayerId) -> Option<PermId> {
    perms_named(g, p, "Power Artifact").first().and_then(|&a| g.perm(a).attached)
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.contains(&card(g, name))
}

/// a game whose Aura spell's target is chosen and then changed, and the spell resolved: nothing entered or left
fn fizzle_case(change: impl FnOnce(&mut Game, PermId)) -> (Game, u32, u64) {
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    let c = hand(&mut g, P0, &["Power Artifact"])[0];
    let ctx = Ctx { target: Some(basalt), ..Ctx::default() };
    g.player_mut(P0).hand.retain(|&x| x != c);
    change(&mut g, basalt);
    let (enters, ver) = (g.enter_no, g.bf_ver);
    resolve(&mut g, P0, c, &ctx, "hand").unwrap();
    (g, enters, ver)
}

fn fizzled(g: &Game, enters: u32, ver: u64) {
    assert!(perms_named(g, P0, "Power Artifact").is_empty(), "it must not be on the battlefield");
    assert!(in_gy(g, P0, "Power Artifact"), "a spell that does not resolve goes to its owner's graveyard");
    assert_eq!(g.enter_no, enters, "nothing entered the battlefield: no enters trigger, no object");
    assert_eq!(g.bf_ver, ver, "nothing entered or left the battlefield (no leaves trigger, no revolt)");
}

// ======================================================== the person's cast
#[test]
fn person_is_asked_which_artifact_and_answering_attaches() {
    // BUG-REPRODUCING: today the card is cast with no question and enters unattached
    let mut g = pa_table();
    perm(&mut g, P0, "Sol Ring");
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    hand(&mut g, P0, &["Power Artifact"]);
    pool(&mut g, P0, &[('U', 2)]);
    let first = cast_last(&g);
    let log = person(&mut g, Some(first), |r| r.prompt.contains("enchant which artifact").then(|| text(r, "Basalt")));
    run(&mut g);
    let q = dump(&log);
    assert!(q.contains("Power Artifact: enchant which artifact?"), "{q}");
    let line = q.lines().find(|l| l.contains("enchant which artifact")).unwrap();
    assert!(line.contains("Sol Ring") && line.contains("Basalt Monolith"), "both artifacts are offered: {line}");
    assert_eq!(attached_to(&g, P0), Some(basalt), "{q}");
    assert!(g.auras.iter().any(|&a| g.perm(a).attached == Some(basalt)));
    assert_eq!(pool_total(&g, P0), 0, "{{U}}{{U}} was paid");
}

#[test]
fn only_artifacts_it_can_target_are_offered() {
    // BUG-REPRODUCING: today nothing is offered at all
    let mut g = pa_table();
    perm(&mut g, P0, "Sol Ring"); // plain, own
    let own_hex = perm(&mut g, P0, "Mana Vault"); // own, hexproof: still a legal target for its controller
    g.perm_mut(own_hex).eot_kw.push("hexproof");
    let hex = perm(&mut g, P1, "Mox Opal");
    g.perm_mut(hex).eot_kw.push("hexproof");
    let shroud = perm(&mut g, P1, "Mana Crypt");
    g.perm_mut(shroud).eot_kw.push("shroud");
    let pro = perm(&mut g, P1, "Chrome Mox");
    g.perm_mut(pro).eot_kw.push("pro_U");
    let hx_blue = perm(&mut g, P1, "Mox Diamond");
    g.perm_mut(hx_blue).eot_kw.push("hx_U");
    let hx_red = perm(&mut g, P1, "Lotus Petal"); // hexproof from red only: a blue spell may target it
    g.perm_mut(hx_red).eot_kw.push("hx_R");
    perm(&mut g, P1, "Thran Dynamo"); // plain, the opponent's
    let phased = perm(&mut g, P1, "Sapphire Medallion");
    g.perm_mut(phased).phased = true;
    perm(&mut g, P1, "Forest"); // not an artifact
    hand(&mut g, P0, &["Power Artifact"]);
    pool(&mut g, P0, &[('U', 2)]);
    let first = cast_last(&g);
    let log = person(&mut g, Some(first), |r| r.prompt.contains("enchant which artifact").then_some(Answer::Decline));
    run(&mut g);
    let q = dump(&log);
    let line = q.lines().find(|l| l.contains("enchant which artifact")).unwrap_or_else(|| panic!("not asked: {q}"));
    for yes in ["Sol Ring", "Mana Vault", "Thran Dynamo", "Lotus Petal"] {
        assert!(line.contains(yes), "{yes} is a legal target: {line}");
    }
    for no in ["Mox Opal", "Mana Crypt", "Chrome Mox", "Mox Diamond", "Sapphire Medallion", "Forest"] {
        assert!(!line.contains(no), "{no} is not: {line}");
    }
}

#[test]
fn backing_out_of_the_target_leaves_the_card_and_the_mana() {
    // BUG-REPRODUCING: today there is no question to back out of: the spell is cast
    let mut g = pa_table();
    perm(&mut g, P0, "Sol Ring");
    hand(&mut g, P0, &["Power Artifact"]);
    pool(&mut g, P0, &[('U', 2)]);
    let c = pa_card(&g);
    let first = cast_last(&g);
    let log = person(&mut g, Some(first), |r| r.prompt.contains("enchant which artifact").then_some(Answer::Decline));
    run(&mut g);
    assert!(asked(&log, "enchant which artifact"), "{}", dump(&log));
    assert!(g.player(P0).hand.contains(&c), "the card stays in hand");
    assert_eq!(pool_total(&g, P0), 2, "no mana was spent");
    assert!(perms_named(&g, P0, "Power Artifact").is_empty());
    assert!(!in_gy(&g, P0, "Power Artifact"));
}

#[test]
fn with_no_artifact_the_person_is_refused_and_the_ai_cannot_cast() {
    // BUG-REPRODUCING: today it casts with nothing to enchant
    let mut g = pa_table();
    perm(&mut g, P1, "Forest");
    hand(&mut g, P0, &["Power Artifact"]);
    pool(&mut g, P0, &[('U', 2)]);
    let c = pa_card(&g);
    let seat0 = person(&mut g, None, |_| None);
    let why = sim_core::human::legal::check_cast(&mut g, P0, c, "hand").expect("refused");
    assert!(why.contains("no artifact to enchant"), "{why}");
    drop(seat0);
    let first = cast_last(&g);
    let log = person(&mut g, Some(first), |_| None);
    run(&mut g);
    assert!(perms_named(&g, P0, "Power Artifact").is_empty(), "{}", dump(&log));
    assert!(g.player(P0).hand.contains(&c), "it stays in hand");
    assert_eq!(pool_total(&g, P0), 2);
    // the AI
    let mut g = pa_table();
    perm(&mut g, P1, "Sol Ring"); // only an opponent's artifact: the AI aims it at its own
    hand(&mut g, P0, &["Power Artifact"]);
    pool(&mut g, P0, &[('U', 2)]);
    let c = pa_card(&g);
    assert!(!castable(&g, P0, c, "hand"), "the AI has no artifact of its own to enchant");
    assert!(!do_cast(&mut g, P0, c, None).unwrap());
    assert_eq!(pool_total(&g, P0), 2, "nothing was paid");
}

#[test]
fn a_creature_artifact_is_a_host() {
    // BUG-REPRODUCING: today it attaches to nothing; with the Aura it falls with the creature
    let mut g = pa_table();
    let ballista = ballista(&mut g, P0);
    hand(&mut g, P0, &["Power Artifact"]);
    pool(&mut g, P0, &[('U', 2)]);
    let first = cast_last(&g);
    let log = person(&mut g, Some(first), |r| {
        r.prompt.contains("enchant which artifact").then(|| text(r, "Walking Ballista"))
    });
    run(&mut g);
    assert!(asked(&log, "Walking Ballista"), "{}", dump(&log));
    assert_eq!(attached_to(&g, P0), Some(ballista));
    sim_core::engine::zones::die(&mut g, ballista, "destroy").unwrap();
    assert!(perms_named(&g, P0, "Power Artifact").is_empty());
    assert!(in_gy(&g, P0, "Power Artifact"), "it falls with its host");
}

// ======================================================== resolution
#[test]
fn a_target_destroyed_while_it_is_on_the_stack_fizzles_with_no_side_effects() {
    // BUG-REPRODUCING: today it resolves and enters (unattached)
    let (g, e, v) = fizzle_case(|g, basalt| {
        sim_core::engine::zones::die(g, basalt, "destroy").unwrap();
    });
    // the Monolith's own leaving moved the counters before the spell resolved; only the Aura's must be absent
    assert_eq!(g.enter_no, e);
    assert_eq!(g.bf_ver, v);
    assert!(perms_named(&g, P0, "Power Artifact").is_empty() && in_gy(&g, P0, "Power Artifact"));
}

#[test]
fn a_target_bounced_phased_or_stripped_of_its_type_fizzles() {
    // BUG-REPRODUCING: today it resolves and enters in every case
    let (g, e, v) = fizzle_case(|g, b| {
        sim_core::engine::zones::bounce(g, b).unwrap();
    });
    fizzled(&g, e, v);
    let (g, e, v) = fizzle_case(|g, b| g.perm_mut(b).phased = true);
    fizzled(&g, e, v);
    let (g, e, v) = fizzle_case(|g, b| g.perm_mut(b).data.set(DataKey::Facedown, Val::Bool(true))); // no longer an artifact
    fizzled(&g, e, v);
}

#[test]
fn a_target_that_gained_shroud_or_went_to_an_opponent_with_hexproof_fizzles() {
    // BUG-REPRODUCING: today it resolves and enters
    let (g, e, v) = fizzle_case(|g, b| g.perm_mut(b).eot_kw.push("shroud"));
    fizzled(&g, e, v);
    let (g, e, v) = fizzle_case(|g, b| {
        // its controller changes, and it has hexproof: an opponent's spell can't target it
        g.player_mut(P0).perms.retain(|&x| x != b);
        g.perm_mut(b).owner = P1;
        g.player_mut(P1).perms.push(b);
        g.perm_mut(b).eot_kw.push("hexproof");
    });
    fizzled(&g, e, v);
    let (g, e, v) = fizzle_case(|g, b| g.perm_mut(b).eot_kw.push("pro_U"));
    fizzled(&g, e, v);
}

#[test]
fn a_target_that_gained_only_hexproof_under_its_own_controller_is_still_legal() {
    // BUG-REPRODUCING: today nothing attaches (the attachment is what fails on the parent)
    let (g, _, _) = fizzle_case(|g, b| g.perm_mut(b).eot_kw.push("hexproof"));
    assert!(attached_to(&g, P0).is_some(), "hexproof does not stop its controller's own spell");
    assert!(!in_gy(&g, P0, "Power Artifact"));
}

#[test]
fn a_target_that_changed_controllers_without_hexproof_is_still_legal_and_keeps_the_aura() {
    // BUG-REPRODUCING: today nothing attaches
    let (g, _, _) = fizzle_case(|g, b| {
        g.player_mut(P0).perms.retain(|&x| x != b);
        g.perm_mut(b).owner = P1;
        g.player_mut(P1).perms.push(b);
    });
    let a = perms_named(&g, P0, "Power Artifact")[0];
    assert!(g.perm(g.perm(a).attached.unwrap()).owner == P1, "it is on the opponent's artifact, and still P0's Aura");
    assert_eq!(g.perm(a).owner, P0);
}

#[test]
fn a_host_destroyed_exiled_bounced_or_sacrificed_takes_the_aura_to_the_graveyard() {
    // BUG-REPRODUCING: cast onto its host, the Aura attaches (today it enters unattached and stays when the host goes)
    for how in ["destroy", "exile", "bounce", "sac"] {
        let mut g = pa_table();
        let host = perm(&mut g, P0, "Mana Vault");
        hand(&mut g, P0, &["Power Artifact"]);
        lands(&mut g, P0, "Island", 2, false);
        let c = pa_card(&g);
        assert!(do_cast(&mut g, P0, c, None).unwrap());
        let a = perms_named(&g, P0, "Power Artifact")[0];
        assert_eq!(g.perm(a).attached, Some(host), "{how}: cast onto its host");
        match how {
            "destroy" | "sac" => sim_core::engine::zones::die(&mut g, host, how).unwrap(),
            "exile" => sim_core::engine::zones::exile_perm(&mut g, host).unwrap(),
            _ => {
                sim_core::engine::zones::bounce(&mut g, host).unwrap();
            }
        }
        assert!(!g.perm(a).on_bf, "{how}: the Aura leaves with its host");
        assert!(in_gy(&g, P0, "Power Artifact"), "{how}");
    }
}

#[test]
fn a_host_that_changes_controller_keeps_the_aura_attached() {
    // PRESERVATION: the life cycle (`aura_fall` runs on leaving only) already works for any host
    let mut g = pa_table();
    let host = perm(&mut g, P0, "Mana Vault");
    let a = aura_on(&mut g, P0, host);
    g.player_mut(P0).perms.retain(|&x| x != host);
    g.perm_mut(host).owner = P1;
    g.player_mut(P1).perms.push(host);
    assert_eq!(g.perm(a).attached, Some(host));
    assert!(g.perm(a).on_bf);
}

// ======================================================== noncast placement
#[test]
fn a_noncast_aura_goes_on_the_named_host_and_never_on_another_when_it_is_not_legal() {
    // BUG-REPRODUCING: today it enters unattached on both
    let mut g = pa_table();
    let host = perm(&mut g, P0, "Mana Vault");
    perm(&mut g, P0, "Basalt Monolith");
    g.attach_to = Some(host);
    let a = perm(&mut g, P0, "Power Artifact");
    g.attach_to = None;
    assert_eq!(g.perm(a).attached, Some(host));
    // a host that is not an artifact: the Aura is not put there, and it does not pick another
    let mut g = pa_table();
    perm(&mut g, P0, "Basalt Monolith");
    let forest = perm(&mut g, P1, "Forest");
    g.attach_to = Some(forest);
    let c = take(&mut g, P0, "Power Artifact");
    let r = sim_core::engine::zones::enter(&mut g, P0, c, sim_core::engine::zones::Enter::default());
    g.attach_to = None;
    r.unwrap();
    assert!(perms_named(&g, P0, "Power Artifact").is_empty());
    assert!(in_gy(&g, P0, "Power Artifact"), "no legal host was named: it goes to the graveyard");
    // protection: an artifact with protection from blue can't be enchanted by it either
    let mut g = pa_table();
    let pro = perm(&mut g, P0, "Mana Vault");
    g.perm_mut(pro).eot_kw.push("pro_U");
    g.attach_to = Some(pro);
    let c = take(&mut g, P0, "Power Artifact");
    let r = sim_core::engine::zones::enter(&mut g, P0, c, sim_core::engine::zones::Enter::default());
    g.attach_to = None;
    r.unwrap();
    assert!(perms_named(&g, P0, "Power Artifact").is_empty());
}

#[test]
fn a_noncast_aura_with_no_host_named_picks_a_legal_artifact_even_one_with_hexproof() {
    // BUG-REPRODUCING: today it enters unattached
    let mut g = pa_table();
    let only = perm(&mut g, P0, "Mana Vault");
    g.perm_mut(only).eot_kw.push("hexproof");
    perm(&mut g, P0, "Power Artifact");
    assert_eq!(attached_to(&g, P0), Some(only), "nothing is targeted: hexproof does not matter");
    // a person is asked, and the opponent's artifacts are among the choices
    let mut g = pa_table();
    perm(&mut g, P0, "Mana Vault");
    perm(&mut g, P1, "Sol Ring");
    let log = person(&mut g, None, |r| r.prompt.contains("enchant which artifact").then(|| text(r, "Sol Ring")));
    let c = take(&mut g, P0, "Power Artifact");
    sim_core::engine::zones::enter(&mut g, P0, c, sim_core::engine::zones::Enter::default()).unwrap();
    assert!(asked(&log, "enchant which artifact"), "{}", dump(&log));
    let sol = perms_named(&g, P1, "Sol Ring")[0];
    assert_eq!(attached_to(&g, P0), Some(sol));
}

// ======================================================== copies of the spell
#[test]
fn a_copy_of_the_spell_attaches_to_a_legal_target_or_ceases_to_exist() {
    // BUG-REPRODUCING: today the copy enters unattached
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    perm(&mut g, P0, "Sol Ring");
    let c = pa_card(&g);
    let ctx = Ctx { target: Some(basalt), ..Ctx::default() };
    copy_spell(&mut g, P0, c, Some(&ctx), false).unwrap();
    let copies = perms_named(&g, P0, "Power Artifact");
    assert_eq!(copies.len(), 1);
    assert_eq!(g.perm(copies[0]).attached, Some(basalt), "the copy keeps the spell's target");
    assert!(g.perm(copies[0]).token);
    // the target is gone: the AI's copy picks one of its own
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    let gone = perm(&mut g, P0, "Mana Vault");
    sim_core::engine::zones::die(&mut g, gone, "destroy").unwrap();
    let ctx = Ctx { target: Some(gone), ..Ctx::default() };
    copy_spell(&mut g, P0, c, Some(&ctx), false).unwrap();
    assert_eq!(attached_to(&g, P0), Some(basalt));
    // no artifact at all: the copy ceases to exist
    let mut g = pa_table();
    let (e, v) = (g.enter_no, g.bf_ver);
    copy_spell(&mut g, P0, c, None, false).unwrap();
    assert!(perms_named(&g, P0, "Power Artifact").is_empty());
    assert_eq!((g.enter_no, g.bf_ver), (e, v), "nothing entered");
    // a person is asked for the copy's target and may keep the original
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    perm(&mut g, P0, "Sol Ring");
    let log = person(&mut g, None, |r| r.prompt.contains("The copy of Power Artifact").then(|| text(r, "Sol Ring")));
    let ctx = Ctx { target: Some(basalt), ..Ctx::default() };
    copy_spell(&mut g, P0, c, Some(&ctx), false).unwrap();
    assert!(asked(&log, "The copy of Power Artifact: enchant which artifact?"), "{}", dump(&log));
    let sol = perms_named(&g, P0, "Sol Ring")[0];
    assert_eq!(attached_to(&g, P0), Some(sol));
}

// ======================================================== the AI
#[test]
fn the_ai_aims_it_at_basalt_not_sol_ring_and_pays_before_choosing_nothing_else() {
    // BUG-REPRODUCING: today it casts with no target and enters unattached
    let mut g = pa_table();
    perm(&mut g, P0, "Sol Ring");
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    ballista(&mut g, P0);
    hand(&mut g, P0, &["Power Artifact"]);
    lands(&mut g, P0, "Island", 2, false);
    let c = pa_card(&g);
    assert!(castable(&g, P0, c, "hand"));
    assert!(do_cast(&mut g, P0, c, None).unwrap());
    assert_eq!(attached_to(&g, P0), Some(basalt));
    // Grim Monolith over a plain artifact, and Basalt over Grim
    let mut g = pa_table();
    perm(&mut g, P0, "Sol Ring");
    let grim = perm(&mut g, P0, "Grim Monolith");
    hand(&mut g, P0, &["Power Artifact"]);
    lands(&mut g, P0, "Island", 2, false);
    assert!(do_cast(&mut g, P0, c, None).unwrap());
    assert_eq!(attached_to(&g, P0), Some(grim));
    let mut g = pa_table();
    let grim = perm(&mut g, P0, "Grim Monolith");
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    hand(&mut g, P0, &["Power Artifact"]);
    lands(&mut g, P0, "Island", 2, false);
    assert!(do_cast(&mut g, P0, c, None).unwrap());
    assert_eq!(attached_to(&g, P0), Some(basalt));
    assert_ne!(attached_to(&g, P0), Some(grim));
    // no Monolith: the artifact with the largest reducible activated cost (a Ballista's {4}), not a mana rock
    let mut g = pa_table();
    perm(&mut g, P0, "Sol Ring");
    let ballista = ballista(&mut g, P0);
    hand(&mut g, P0, &["Power Artifact"]);
    lands(&mut g, P0, "Island", 2, false);
    assert!(do_cast(&mut g, P0, c, None).unwrap());
    assert_eq!(attached_to(&g, P0), Some(ballista));
}

#[test]
fn sigardas_aid_offers_it_on_an_artifact_only_board_and_not_without_an_artifact() {
    // BUG-REPRODUCING: today the offer needs a creature
    let mut g = pa_table();
    perm(&mut g, P0, "Sigarda's Aid");
    perm(&mut g, P0, "Basalt Monolith");
    hand(&mut g, P0, &["Power Artifact"]);
    lands(&mut g, P0, "Island", 2, false);
    let s = Situation::new(&g, P0);
    let o = sim_core::ai::pool::special_options(&mut g, P0, &s, None).unwrap();
    assert!(
        o.iter().any(|x| x.label.contains("Power Artifact (flash)")),
        "{:?}",
        o.iter().map(|x| &x.label).collect::<Vec<_>>()
    );
    // PRESERVATION half: with a creature but no artifact it is not offered (it could not be cast)
    let mut g = pa_table();
    perm(&mut g, P0, "Sigarda's Aid");
    token(&mut g, P0, 2);
    hand(&mut g, P0, &["Power Artifact"]);
    lands(&mut g, P0, "Island", 2, false);
    let s = Situation::new(&g, P0);
    let o = sim_core::ai::pool::special_options(&mut g, P0, &s, None).unwrap();
    assert!(!o.iter().any(|x| x.label.contains("Power Artifact")), "no artifact to enchant");
}

// ======================================================== other Auras are unchanged
#[test]
fn rancor_still_asks_which_creature_and_attaches_as_before() {
    // PRESERVATION
    let mut g = pa_table();
    let bear = token(&mut g, P0, 2);
    token(&mut g, P0, 3);
    hand(&mut g, P0, &["Rancor"]);
    pool(&mut g, P0, &[('G', 1)]);
    let first = cast_last(&g);
    let log = person(&mut g, Some(first), |r| r.prompt.contains("enchant which creature").then_some(Answer::Pick(0)));
    run(&mut g);
    assert!(asked(&log, "Rancor: enchant which creature?"), "{}", dump(&log));
    let r = perms_named(&g, P0, "Rancor")[0];
    assert_eq!(g.perm(r).attached, Some(bear));
    assert!(!asked(&log, "enchant which artifact"));
}

#[test]
fn reality_acid_still_picks_its_own_host() {
    // PRESERVATION: a custom-picker Aura (it goes on an opponent's permanent)
    let mut g = pa_table();
    perm(&mut g, P1, "Sol Ring");
    perm(&mut g, P0, "Basalt Monolith");
    let c = hand(&mut g, P0, &["Reality Acid"])[0];
    lands(&mut g, P0, "Island", 3, false);
    assert!(do_cast(&mut g, P0, c, None).unwrap());
    let acid = perms_named(&g, P0, "Reality Acid")[0];
    let host = g.perm(acid).attached.expect("attached");
    assert_eq!(g.perm(host).owner, P1, "an opponent's permanent, as before");
}

#[test]
fn animate_dead_still_goes_through_the_reanimation_path() {
    // PRESERVATION: Animate Dead is modelled as the effect only (the creature returns; no Aura stays on the battlefield)
    let mut g = pa_table();
    let cre = take(&mut g, P0, "Thrasios, Triton Hero");
    g.player_mut(P0).gy.push(cre);
    perm(&mut g, P0, "Basalt Monolith");
    let c = hand(&mut g, P0, &["Animate Dead"])[0];
    pool(&mut g, P0, &[('B', 2)]);
    let before = g.auras.len();
    let _ = do_cast(&mut g, P0, c, None).unwrap();
    assert_eq!(g.auras.len(), before, "nothing registers as an attached Aura");
    assert!(perms_named(&g, P0, "Animate Dead").is_empty());
}

// ======================================================== stack importance
#[test]
fn a_targeted_power_artifact_keeps_the_importance_it_has_with_no_target() {
    // BUG-REPRODUCING: today `spell_imp` returns zero for any target
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    hand(&mut g, P0, &["Walking Ballista"]);
    let c = hand(&mut g, P0, &["Power Artifact"])[0];
    let bare = spell_imp(&g, P0, c, &Ctx::default());
    let aimed = spell_imp(&g, P0, c, &Ctx { target: Some(basalt), ..Ctx::default() });
    assert!(bare.0 > 0.0, "the card completes a combo: importance {}", bare.0);
    assert_eq!(aimed.0, bare.0);
    assert_eq!(aimed.1, bare.1, "no affected player is named for it");
    assert!(aimed.1.is_empty());
}

#[test]
fn a_spell_that_aims_at_a_permanent_keeps_its_zero_importance_and_its_affected_player() {
    // PRESERVATION: every other spell with a target is unchanged
    let mut g = pa_table();
    let sol = perm(&mut g, P1, "Sol Ring");
    let c = hand(&mut g, P0, &["Swords to Plowshares"])[0];
    let (imp, aff) = spell_imp(&g, P0, c, &Ctx { target: Some(sol), ..Ctx::default() });
    assert_eq!(imp, 0.0);
    assert_eq!(aff.len(), 1);
    assert_eq!(aff[0].0, P1);
}

#[test]
fn an_opponent_with_a_counterspell_counters_the_aimed_aura_in_at_least_four_of_twelve_games() {
    // BUG-REPRODUCING (a lower bound, not a comparison with a bare cast): an aimed Aura used to read as worth nothing to
    // everyone but its target's controller, so a counterspell was never held for it; here the opponent (Counterspell, {U}{U}
    // open) is the one deciding, across 12 seeds
    let mut countered = 0;
    for seed in 1..=12u64 {
        let mut g = table_with(&[TYMNA, "seph"], seed, 40);
        g.active = Some(P0);
        g.step = Step::Main1;
        let basalt = perm(&mut g, P0, "Basalt Monolith");
        hand(&mut g, P0, &["Walking Ballista"]);
        let c = hand(&mut g, P0, &["Power Artifact"])[0];
        g.player_mut(P1).hand.clear();
        hand(&mut g, P1, &["Counterspell"]);
        lands(&mut g, P1, "Island", 2, false);
        let ctx = Ctx { target: Some(basalt), ..Ctx::default() };
        let _ = cast_card(&mut g, P0, c, "hand", ctx).unwrap();
        if perms_named(&g, P0, "Power Artifact").is_empty() && in_gy(&g, P1, "Counterspell") {
            countered += 1;
        }
    }
    assert!(countered >= 4, "the opponent answered the Aura in only {countered} of 12 games");
}

// ======================================================== the combo's ready check
fn combo_board() -> (Game, PermId) {
    // Tymna/Thrasios with a sink (Walking Ballista in hand) and Basalt Monolith out
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    hand(&mut g, P0, &["Walking Ballista"]);
    (g, basalt)
}

#[test]
fn ready_needs_the_aura_on_the_monolith_not_on_another_artifact() {
    // BUG-REPRODUCING: today any Power Artifact and a Monolith on the battlefield is ready
    let (mut g, basalt) = combo_board();
    let sol = perm(&mut g, P0, "Sol Ring");
    aura_on(&mut g, P0, sol);
    assert!(!ready(&g), "the Aura is on Sol Ring");
    let _ = basalt;
}

#[test]
fn ready_with_the_aura_on_basalt() {
    // PRESERVATION: the supported line stays ready
    let (mut g, basalt) = combo_board();
    aura_on(&mut g, P0, basalt);
    assert!(ready(&g));
}

#[test]
fn ready_is_false_when_the_monolith_is_locked() {
    // BUG-REPRODUCING: today the lock is never read
    let (mut g, basalt) = combo_board();
    aura_on(&mut g, P0, basalt);
    perm(&mut g, P1, "Collector Ouphe");
    assert!(!ready(&g), "Collector Ouphe: no non-mana ability of an artifact (its untap) can be activated");
    let (mut g, basalt) = combo_board();
    aura_on(&mut g, P0, basalt);
    let needle = perm(&mut g, P1, "Pithing Needle");
    let c = card(&g, "Basalt Monolith");
    g.perm_mut(needle).data.set(DataKey::Imprint, Val::Card(c));
    assert!(!ready(&g), "a Pithing Needle naming Basalt Monolith");
}

#[test]
fn a_sick_animated_monolith_cannot_start_the_loop() {
    // BUG-REPRODUCING: today there is no check
    let (mut g, basalt) = combo_board();
    aura_on(&mut g, P0, basalt);
    assert!(ready(&g));
    g.perm_mut(basalt).data.set(DataKey::Anim, Val::Bool(true)); // a creature now
    g.perm_mut(basalt).sick = true;
    assert!(!ready(&g), "a summoning-sick creature can't pay {{T}}");
    g.perm_mut(basalt).sick = false;
    assert!(ready(&g));
}

#[test]
fn the_rings_route_still_works_with_the_aura_on_another_artifact() {
    // PRESERVATION: Sol 10: the Aura on the Staff, Rings and Basalt out, {5} to start it
    let (mut g, _) = combo_board();
    let staff = perm(&mut g, P0, "Staff of Domination");
    aura_on(&mut g, P0, staff);
    perm(&mut g, P0, "Rings of Brighthearth");
    lands(&mut g, P0, "Island", 5, false);
    assert!(ready(&g), "Rings + Basalt, five mana");
}

#[test]
fn the_rings_route_needs_its_five_mana_and_an_unattached_aura_does_not_stand_in_for_it() {
    // BUG-REPRODUCING: today the Aura (on the Staff) counts as the partner and a tapped Basalt needs one mana
    let (mut g, basalt) = combo_board();
    let staff = perm(&mut g, P0, "Staff of Domination");
    aura_on(&mut g, P0, staff);
    perm(&mut g, P0, "Rings of Brighthearth");
    g.perm_mut(basalt).tapped = true;
    lands(&mut g, P0, "Island", 4, false);
    assert!(!ready(&g), "Rings needs five mana in all; the Aura is on the Staff");
    lands(&mut g, P0, "Island", 1, false);
    assert!(ready(&g));
}

#[test]
fn the_aura_route_works_on_grim_with_both_monoliths_out() {
    // PRESERVATION (Sol 10: a patch that only adds an attachment test after the first match would break it)
    let (mut g, basalt) = combo_board();
    g.perm_mut(basalt).tapped = true;
    let grim = perm(&mut g, P0, "Grim Monolith");
    aura_on(&mut g, P0, grim);
    assert!(ready(&g), "Grim is untapped: it starts from its own mana");
}

#[test]
fn a_tapped_monolith_needs_the_reduced_untap_to_start_basalt_one_grim_two() {
    // BUG-REPRODUCING (Grim: today it needs nothing); Basalt's {1} is PRESERVATION
    let (mut g, basalt) = combo_board();
    aura_on(&mut g, P0, basalt);
    g.perm_mut(basalt).tapped = true;
    assert!(!ready(&g), "no mana for the {{1}}");
    lands(&mut g, P0, "Island", 1, false);
    assert!(ready(&g), "{{1}}");
    let mut g = pa_table();
    let grim = perm(&mut g, P0, "Grim Monolith");
    hand(&mut g, P0, &["Walking Ballista"]);
    aura_on(&mut g, P0, grim);
    g.perm_mut(grim).tapped = true;
    lands(&mut g, P0, "Island", 1, false);
    assert!(!ready(&g), "Grim's untap is {{4}}, {{2}} with the Aura: one land is not enough");
    lands(&mut g, P0, "Island", 1, false);
    assert!(ready(&g), "{{2}}");
}

#[test]
fn the_aura_route_needs_the_monolith_to_be_the_aura_players_own() {
    // BUG-REPRODUCING: today an Aura on an opponent's Monolith counts
    let (mut g, _) = combo_board();
    let theirs = perm(&mut g, P1, "Basalt Monolith");
    let a = aura_on(&mut g, P0, theirs);
    // (no Monolith of its own with the Aura: the P0 Basalt has none)
    assert!(!ready(&g));
    let _ = a;
}

#[test]
fn the_start_cost_helper_adds_gadgeteer_and_the_aura_with_one_floor() {
    // BUG-REPRODUCING (the helper does not exist on the parent; its arithmetic is the new code)
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    assert_eq!(act_cost(&g, P0, basalt, 3, 0), 3, "no reduction anywhere: unchanged");
    aura_on(&mut g, P0, basalt);
    assert_eq!(act_cost(&g, P0, basalt, 3, 0), 1);
    assert_eq!(act_cost(&g, P0, basalt, 4, 0), 2);
    assert_eq!(act_cost(&g, P0, basalt, 1, 0), 1, "never under one mana");
    assert_eq!(act_cost(&g, P0, basalt, 2, 0), 1);
    assert_eq!(act_cost(&g, P0, basalt, 0, 0), 0, "no mana in it: unchanged");
    assert_eq!(
        act_cost(&g, P0, basalt, 2, 1),
        0,
        "{{2}}{{G}}: the coloured part stays, so the generic part can reach 0"
    );
    perm(&mut g, P0, "Forensic Gadgeteer");
    assert_eq!(act_cost(&g, P0, basalt, 3, 0), 1, "one floor, not 0: {{3}} - 1 - 2 is still {{1}}");
    assert_eq!(act_cost(&g, P0, basalt, 4, 0), 1);
    assert_eq!(act_cost(&g, P0, basalt, 5, 0), 2);
    let sol = perm(&mut g, P0, "Sol Ring");
    assert_eq!(act_cost(&g, P0, sol, 3, 0), 2, "the Gadgeteer's {{1}} alone on another artifact");
    // an Aura on an opponent's artifact reduces that artifact for whoever activates it
    let theirs = perm(&mut g, P1, "Mana Vault");
    aura_on(&mut g, P0, theirs);
    assert_eq!(act_cost(&g, P1, theirs, 4, 0), 2);
    assert_eq!(act_cost(&g, P0, theirs, 4, 0), 1, "P0's Gadgeteer stacks only for P0's own activation");
}

#[test]
fn loop_valid_is_true_on_the_monolith_and_false_once_the_aura_moves_is_locked_or_changes_hands() {
    // (predicates only: the combo's run is `the_ai_loop_wins_when_nobody_answers_it` and the window tests below)
    // BUG-REPRODUCING (the last half): today a Monolith with any Power Artifact wins
    let (mut g, basalt) = combo_board();
    aura_on(&mut g, P0, basalt);
    assert!(ready(&g));
    let (g2, _) = combo_board();
    let mut g2 = g2;
    let sol = perm(&mut g2, P0, "Sol Ring");
    aura_on(&mut g2, P0, sol);
    assert!(!ready(&g2));
    // the Aura moved or gone after the window: the loop is not valid any more
    let a = perms_named(&g, P0, "Power Artifact")[0];
    assert!(sim_core::impls::power_artifact::loop_valid(&g, P0, a, basalt).is_some());
    g.perm_mut(a).attached = None;
    assert!(sim_core::impls::power_artifact::loop_valid(&g, P0, a, basalt).is_none(), "attachment");
    g.perm_mut(a).attached = Some(basalt);
    perm(&mut g, P1, "Collector Ouphe");
    assert!(sim_core::impls::power_artifact::loop_valid(&g, P0, a, basalt).is_none(), "locks");
    let (mut g, basalt) = combo_board();
    let a = aura_on(&mut g, P0, basalt);
    g.perm_mut(basalt).owner = P1;
    assert!(sim_core::impls::power_artifact::loop_valid(&g, P0, a, basalt).is_none(), "control");
}

// ======================================================== the person's shortcut
fn loop_labels(g: &mut Game, m: PermId) -> Vec<String> {
    abilities_of(g, P0, m).unwrap().into_iter().map(|a| a.0).collect()
}

const LOOP: &str = "start the loop: infinite colourless mana (Power Artifact)";

#[test]
fn the_person_is_offered_and_completes_the_loop_on_a_tapped_basalt_for_one_mana() {
    // BUG-REPRODUCING: today there is no shortcut for the Aura
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    perm(&mut g, P0, "Walking Ballista");
    aura_on(&mut g, P0, basalt);
    g.perm_mut(basalt).tapped = true;
    assert!(!loop_labels(&mut g, basalt).iter().any(|l| l == LOOP), "no mana for the {{1}}");
    pool(&mut g, P0, &[('C', 1)]);
    assert!(loop_labels(&mut g, basalt).iter().any(|l| l == LOOP), "{:?}", loop_labels(&mut g, basalt));
    let first = use_perm(&g, basalt);
    let log = person(&mut g, Some(first), |r| {
        if r.prompt.contains("how much {C}") {
            return Some(text(r, "20 {C}"));
        }
        r.choices.iter().position(|c| c == LOOP).map(Answer::Pick)
    });
    run(&mut g);
    assert_eq!(pool_total(&g, P0), 20, "the {{1}} was paid and the loop made 20: {}", dump(&log));
    assert!(g.perm(basalt).tapped, "Basalt ends tapped");
}

#[test]
fn the_person_is_offered_the_loop_on_grim_for_two_and_not_when_locked_or_unattached() {
    // BUG-REPRODUCING
    let mut g = pa_table();
    let grim = perm(&mut g, P0, "Grim Monolith");
    assert!(!loop_labels(&mut g, grim).iter().any(|l| l == LOOP), "no Aura");
    let a = aura_on(&mut g, P0, grim);
    g.perm_mut(grim).tapped = true;
    pool(&mut g, P0, &[('C', 1)]);
    assert!(!loop_labels(&mut g, grim).iter().any(|l| l == LOOP), "Grim's untap is {{2}} with the Aura");
    pool(&mut g, P0, &[('C', 1)]);
    assert!(loop_labels(&mut g, grim).iter().any(|l| l == LOOP));
    // offered on the Aura too, and untapped needs nothing
    assert!(loop_labels(&mut g, a).iter().any(|l| l == LOOP));
    g.perm_mut(grim).tapped = false;
    g.player_mut(P0).pool = Default::default();
    assert!(loop_labels(&mut g, grim).iter().any(|l| l == LOOP), "untapped: its own mana starts it");
    // the Aura on another artifact: not offered
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    let sol = perm(&mut g, P0, "Sol Ring");
    aura_on(&mut g, P0, sol);
    assert!(!loop_labels(&mut g, basalt).iter().any(|l| l == LOOP));
    // locked: Collector Ouphe takes the untap away (no abilities are listed at all)
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    aura_on(&mut g, P0, basalt);
    assert!(loop_labels(&mut g, basalt).iter().any(|l| l == LOOP));
    perm(&mut g, P1, "Collector Ouphe");
    assert!(!loop_labels(&mut g, basalt).iter().any(|l| l == LOOP));
}

#[test]
fn the_rings_shortcut_is_unchanged() {
    // PRESERVATION: Basalt + Rings, {5}
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    perm(&mut g, P0, "Rings of Brighthearth");
    assert!(!loop_labels(&mut g, basalt).iter().any(|l| l == "start the loop: infinite colourless mana"));
    pool(&mut g, P0, &[('C', 5)]);
    let l = loop_labels(&mut g, basalt);
    assert!(l.iter().any(|l| l == "start the loop: infinite colourless mana"), "{l:?}");
    assert!(!l.iter().any(|l| l == LOOP));
}

// ======================================================== fixes after the adversarial review
#[test]
fn a_target_that_went_away_while_paying_is_not_re_aimed_it_fizzles() {
    // BUG-REPRODUCING: the AI aims at its only artifact, a Lotus Petal, and the payment sacrifices it. The spell goes on
    // the stack with the target it chose and fizzles (it never enters); the old code chose again after payment, found
    // nothing and gave up with the mana spent and the card still in hand
    let mut g = pa_table();
    let petal = perm(&mut g, P0, "Lotus Petal");
    hand(&mut g, P0, &["Power Artifact"]);
    lands(&mut g, P0, "Island", 1, false);
    let c = pa_card(&g);
    let enters = g.enter_no;
    assert!(do_cast(&mut g, P0, c, None).unwrap());
    assert!(!g.perm(petal).on_bf, "the Petal paid for it");
    assert!(perms_named(&g, P0, "Power Artifact").is_empty(), "nothing to enchant: it did not enter");
    assert_eq!(g.enter_no, enters, "no enters event");
    assert!(in_gy(&g, P0, "Power Artifact"), "it fizzled: owner's graveyard");
    assert!(!g.player(P0).hand.contains(&c));
    assert_eq!((g.mana_spent, g.mana_colored), (0, false), "the next spell does not read this cast's mana record");
}

#[test]
fn a_cast_with_no_target_and_no_host_leaves_a_clean_mana_record() {
    // BUG-REPRODUCING: a caller that paid and has nothing to aim at (card code that calls cast_card): the cast is
    // refused and its mana record is dropped, not left for the next spell
    let mut g = pa_table();
    hand(&mut g, P0, &["Power Artifact"]);
    let c = pa_card(&g);
    g.mana_spent = 2;
    g.mana_colored = true;
    g.treasure_paid = 1;
    assert!(
        !cast_card(&mut g, P0, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
    );
    assert!(g.player(P0).hand.contains(&c), "the card stays in hand");
    assert_eq!((g.mana_spent, g.mana_colored, g.treasure_paid), (0, false, 0));
}

#[test]
fn the_aimed_target_is_used_not_the_free_pick() {
    // BUG-REPRODUCING (and it fails the "Aura picks again as it enters" mutation): aimed at Sol Ring while the AI's own
    // free pick would be the Monolith
    let mut g = pa_table();
    let sol = perm(&mut g, P0, "Sol Ring");
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    let c = hand(&mut g, P0, &["Power Artifact"])[0];
    let _ = cast_card(&mut g, P0, c, "hand", Ctx { target: Some(sol), ..Ctx::default() }).unwrap();
    assert_eq!(attached_to(&g, P0), Some(sol), "the target the spell was cast with, not Basalt ({basalt:?})");
}

#[test]
fn the_person_who_answers_sol_ring_gets_sol_ring_and_is_asked_once() {
    // BUG-REPRODUCING: the answer is the target (the first test answers Basalt, which the free pick would also be)
    let mut g = pa_table();
    let sol = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Basalt Monolith");
    hand(&mut g, P0, &["Power Artifact"]);
    pool(&mut g, P0, &[('U', 2)]);
    let first = cast_last(&g);
    let log = person(&mut g, Some(first), |r| r.prompt.contains("enchant which artifact").then(|| text(r, "Sol Ring")));
    run(&mut g);
    let asks = log.lock().unwrap().iter().filter(|l| l.contains("enchant which artifact")).count();
    assert_eq!(asks, 1, "{}", dump(&log));
    assert_eq!(attached_to(&g, P0), Some(sol), "{}", dump(&log));
}

#[test]
fn the_shortcut_runs_on_the_monolith_that_was_clicked() {
    // BUG-REPRODUCING: two valid pairs (an untapped Basalt and an untapped Grim, each with an Aura); the shortcut used
    // the first pair whichever permanent was clicked
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    let grim = perm(&mut g, P0, "Grim Monolith");
    aura_on(&mut g, P0, basalt);
    aura_on(&mut g, P0, grim);
    let first = use_perm(&g, grim);
    let log = person(&mut g, Some(first), |r| {
        if r.prompt.contains("how much {C}") {
            return Some(text(r, "20 {C}"));
        }
        r.choices.iter().position(|c| c == LOOP).map(Answer::Pick)
    });
    run(&mut g);
    assert_eq!(pool_total(&g, P0), 20, "{}", dump(&log));
    assert!(g.perm(grim).tapped, "the Grim Monolith that was clicked ends tapped");
    assert!(!g.perm(basalt).tapped, "the other pair was not used");
    // clicking the Aura on Basalt runs Basalt's pair
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    let grim = perm(&mut g, P0, "Grim Monolith");
    aura_on(&mut g, P0, basalt);
    let a2 = aura_on(&mut g, P0, grim);
    let first = use_perm(&g, a2);
    person(&mut g, Some(first), |r| {
        if r.prompt.contains("how much {C}") {
            return Some(text(r, "20 {C}"));
        }
        r.choices.iter().position(|c| c == LOOP).map(Answer::Pick)
    });
    run(&mut g);
    assert!(g.perm(grim).tapped && !g.perm(basalt).tapped, "the Aura that was clicked picks its own Monolith");
}

// ======================================================== the rechecks after the response window
/// a person at seat q who may answer what goes on the stack: `f` answers a request (None: pass on priority, decline
/// anything else)
fn responder(g: &mut Game, q: PlayerId, f: impl Fn(&Request) -> Option<Answer> + Send + 'static) {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if let Some(a) = f(r) {
            return a;
        }
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Decline }
    }));
    h.set_autopass("all");
    g.humans.add(q, h);
}

fn stat(g: &Game, p: PlayerId, key: &str) -> i64 {
    g.player(p).stats.get(key).copied().unwrap_or(0)
}

fn aura_combo() -> usize {
    combos::combo_index("Power Artifact").unwrap()
}

#[test]
fn the_ai_loop_wins_when_nobody_answers_it() {
    // PRESERVATION: the supported line runs end to end through `attempt`
    let (mut g, basalt) = combo_board();
    aura_on(&mut g, P0, basalt);
    assert!(ready(&g));
    combos::attempt(&mut g, P0, aura_combo() as i64).unwrap();
    assert_eq!(g.winner, Some(P0));
}

#[test]
fn the_ai_loop_stops_when_the_aura_goes_in_the_window_though_the_answer_missed_its_aim() {
    // BUG-REPRODUCING against a patch without the recheck: P1's removal is aimed at the Monolith and is countered by
    // P2, who also destroys the Aura in response, so the window's own test ("the piece it aimed at left") says nothing
    // happened. The loop must not run
    let mut g = table(&[TYMNA, "seph", "sauron"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    hand(&mut g, P0, &["Walking Ballista"]);
    let aura = aura_on(&mut g, P0, basalt);
    hand(&mut g, P1, &["Nature's Claim"]);
    lands(&mut g, P1, "Forest", 1, false);
    hand(&mut g, P2, &["Counterspell", "Nature's Claim"]);
    pool(&mut g, P2, &[('U', 2), ('G', 1)]);
    let n = std::sync::atomic::AtomicUsize::new(0);
    responder(&mut g, P2, move |r| {
        if r.kind == "priority" && n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2 {
            return Some(Answer::Action(json!({"do": "cast", "card": 0}))); // the Counterspell, then the second Claim
        }
        if r.kind == "target" {
            return Some(Answer::Pick(r.choices.iter().position(|c| c.contains("Power Artifact")).unwrap_or(0)));
        }
        None
    });
    assert!(ready(&g));
    combos::attempt(&mut g, P0, aura_combo() as i64).unwrap();
    assert!(!g.perm(aura).on_bf, "P2's Claim destroyed the Aura");
    assert!(g.perm(basalt).on_bf, "P1's removal, aimed at the Monolith, was countered");
    assert_eq!(g.winner, None, "the loop does not run without its Aura");
    assert_eq!(stat(&g, P0, "combo_stopped"), 1);
}

#[test]
fn the_persons_loop_stops_when_a_piece_is_removed_in_response() {
    // BUG-REPRODUCING against a patch without the recheck: the ability resolves (nothing counters it) but its Monolith, or
    // the Aura on it, is gone; no {C} is made and the person is not asked how much
    for word in ["Power Artifact", "Basalt Monolith"] {
        let mut g = pa_table();
        let basalt = perm(&mut g, P0, "Basalt Monolith");
        let aura = aura_on(&mut g, P0, basalt);
        hand(&mut g, P1, &["Nature's Claim"]);
        pool(&mut g, P1, &[('G', 1)]);
        let n = std::sync::atomic::AtomicUsize::new(0);
        responder(&mut g, P1, move |r| {
            if r.kind == "priority" && n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 1 {
                return Some(Answer::Action(json!({"do": "cast", "card": 0})));
            }
            if r.kind == "target" {
                return Some(Answer::Pick(r.choices.iter().position(|c| c.contains(word)).unwrap_or(0)));
            }
            None
        });
        let first = use_perm(&g, basalt);
        let log = person(&mut g, Some(first), |r| {
            if r.prompt.contains("how much {C}") {
                return Some(text(r, "20 {C}"));
            }
            r.choices.iter().position(|c| c == LOOP).map(Answer::Pick)
        });
        run(&mut g);
        assert!(!g.perm(basalt).on_bf || !g.perm(aura).on_bf, "{word}: P1's Claim removed a piece: {}", dump(&log));
        assert!(!asked(&log, "how much {C}"), "{word}: the loop did not run: {}", dump(&log));
        assert_eq!(pool_total(&g, P0), 0, "{word}: no mana");
    }
}

#[test]
fn the_shortcut_is_not_offered_for_a_monolith_that_changed_hands() {
    // BUG-REPRODUCING (nothing offers the Aura's shortcut on the parent): the offer follows `loop_valid`, which refuses a
    // Monolith under another player's control (the control and lock cases of the recheck are `loop_valid`'s, tested above)
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    aura_on(&mut g, P0, basalt);
    assert!(loop_labels(&mut g, basalt).iter().any(|l| l == LOOP));
    g.player_mut(P0).perms.retain(|&x| x != basalt);
    g.perm_mut(basalt).owner = P1;
    g.player_mut(P1).perms.push(basalt);
    assert!(!loop_labels(&mut g, basalt).iter().any(|l| l == LOOP), "not hers any more");
}

// ======================================================== after the final review
/// the AI's own main phase (option generation, the plan rows, `do_cast`), as the turn loop runs it
fn ai_main_phase(g: &mut Game) {
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).turns = 4; // (the generic commander policy waits until turn two)
    g.round = 4;
    sim_core::ai::brain::main(g, P0, false).unwrap();
}

#[test]
fn the_ais_main_phase_casts_it_on_basalt_once_basalt_is_out_and_holds_it_before() {
    // BUG-REPRODUCING (the first half: today it is cast and enters attached to nothing; the hold is the plan row
    // `[[prio]] Power Artifact when out:Basalt Monolith`, preserved)
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    perm(&mut g, P0, "Sol Ring");
    let c = hand(&mut g, P0, &["Power Artifact"])[0];
    lands(&mut g, P0, "Island", 2, false);
    ai_main_phase(&mut g);
    assert!(!g.player(P0).hand.contains(&c), "it was cast");
    assert_eq!(attached_to(&g, P0), Some(basalt), "and aimed at Basalt, not Sol Ring");
    // no Monolith yet (an artifact to enchant, and the mana): the plan row holds it
    let mut g = pa_table();
    perm(&mut g, P0, "Sol Ring");
    let c = hand(&mut g, P0, &["Power Artifact"])[0];
    lands(&mut g, P0, "Island", 2, false);
    ai_main_phase(&mut g);
    assert!(g.player(P0).hand.contains(&c), "held until the Monolith is out");
    assert!(perms_named(&g, P0, "Power Artifact").is_empty());
}

#[test]
fn the_ai_does_not_aim_it_at_an_artifact_that_sacrifices_itself_for_mana() {
    // BUG-REPRODUCING (against a patch without the ranking): a Lotus Petal on the table with a Sol Ring
    let mut g = pa_table();
    perm(&mut g, P0, "Lotus Petal");
    let sol = perm(&mut g, P0, "Sol Ring");
    let c = hand(&mut g, P0, &["Power Artifact"])[0];
    lands(&mut g, P0, "Island", 2, false);
    assert!(do_cast(&mut g, P0, c, None).unwrap());
    assert_eq!(attached_to(&g, P0), Some(sol));
}
