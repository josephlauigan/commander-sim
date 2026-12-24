//! The Gix discard engine, batch B: the outlets. Cryptbreaker (its tap-three-Zombies draw), Smuggler's Copter (crew 1, the
//! loot when it attacks), Bog Witch (a mana ability that discards), Zombie Infestation, Zephyr Boots, Delirium Skeins, Bone
//! Shards, Mask of Memory, Liliana of the Veil, Mox Diamond (both enter sites), Bitter Triumph, the channel lands, Gix's own
//! discard-X ability, and Gix's draw trigger for any creature that hits one of his controller's opponents (L5).
//!
//! Every discard is one `zones::discard_cards` call, so one discard event. The probe hooks sit on Sol Ring (a card with no
//! discard rules of its own) and write to a thread-local log, as in `cards_gix_discard.rs`.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, combat, turn, values, zones};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src};
use sim_core::ids::CardId;
use sim_core::impls::discard_engine as de;
use sim_core::impls::gix_outlets as go;
use sim_core::state::Ctx;
use std::cell::RefCell;
use std::sync::Arc;

const PROBE: &str = "Sol Ring";
const NECRO: &str = "Necropotence";
const TERGRID: &str = "Tergrid, God of Fright // Tergrid's Lantern";
const GIX: &str = "Gix, Yawgmoth Praetor";
const CRYPT: &str = go::CRYPTBREAKER;
const COPTER: &str = go::COPTER;
const WITCH: &str = go::BOG_WITCH;
const MISER: &str = de::BONE_MISER;
const CONSTRUCT: &str = de::CONSTRUCT;
const INFEST: &str = "Zombie Infestation";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn discards(name: &str) -> usize {
    logged().iter().filter(|s| s.starts_with(&format!("discard {name} "))).count()
}

fn batches() -> Vec<String> {
    logged().into_iter().filter(|s| s.starts_with("batch ")).collect()
}

fn zone_of(g: &Game, q: PlayerId, c: CardId) -> &'static str {
    let pl = g.player(q);
    if pl.gy.contains(&c) {
        "gy"
    } else if pl.exile.contains(&c) {
        "exile"
    } else if pl.hand.contains(&c) {
        "hand"
    } else {
        "elsewhere"
    }
}

/// logs the discarded card, where it is, and how many cards the opponent's library and exile hold as the trigger resolves
fn probe_discard(g: &mut Game, s: Src, q: PlayerId, c: CardId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, s);
    if !sim_core::engine::stack::trigger_window(g, o, Some(s), "probe", None)? {
        return Ok(());
    }
    log(format!(
        "discard {} p{} -> {} (library of p1 {}, exile of p1 {})",
        g.db.get(c).name,
        q.0,
        zone_of(g, q, c),
        g.player(P1).library.len(),
        g.player(P1).exile.len()
    ));
    Ok(())
}

fn probe_batch(g: &mut Game, s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, s);
    if !sim_core::engine::stack::trigger_window(g, o, Some(s), "probe batch", None)? {
        return Ok(());
    }
    log(format!("batch {} p{}", cards.len(), q.0));
    Ok(())
}

fn table_with_probe(keys: &[&str], seed: u64) -> Game {
    LOG.with(|l| l.borrow_mut().clear());
    let mut g = table_with(keys, seed, 40);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let c = r.card(&g.db, PROBE).unwrap();
    c.discard = Some(probe_discard);
    c.discard_batch = Some(probe_batch);
    g.registry = Arc::new(r);
    g
}

fn gix_table() -> Game {
    let mut g = table_with_probe(&["gix", "sheoldred"], 7);
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
    }
    g
}

fn names(g: &Game, cs: &[CardId]) -> Vec<String> {
    cs.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn gy_names(g: &Game, p: PlayerId) -> Vec<String> {
    names(g, &g.player(p).gy.clone())
}

fn clear_hand(g: &mut Game, p: PlayerId) {
    g.player_mut(p).hand.clear();
}

fn person(
    g: &mut Game,
    p: PlayerId,
    f: impl Fn(&str, &[String]) -> Option<usize> + Send + 'static,
) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match f(&r.prompt, &r.choices) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    h.set_autopass("all");
    g.humans.add(p, h.clone());
    h
}

fn questions(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().filter(|r| r.kind != "priority").map(|r| r.prompt.clone()).collect()
}

fn zombie_tokens(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).token && values::has_type(g, m, "zombie")).count()
}

/// a Zombie token (2/2), summoning sick or not
fn zombie(g: &mut Game, p: PlayerId, sick: bool) -> PermId {
    let spec = zones::Tokens { sick, types: vec!["zombie"], ..zones::Tokens::new(1, 2) };
    zones::make_tokens(g, p, spec).unwrap()[0]
}

/// the card's registered options hook, run for p (the AI's plays), and each option performed in order of utility
fn options(g: &mut Game, src: PermId, p: PlayerId, post: Option<bool>) -> Vec<sim_core::hooks::Opt> {
    let c = g.perm(src).cd.unwrap();
    let f = g.registry.get(c).and_then(|i| i.options).expect("an options hook");
    f(g, src, p, post).unwrap()
}

fn perform(g: &mut Game, p: PlayerId, o: &sim_core::hooks::Opt) -> bool {
    sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

fn crew(g: &mut Game, p: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::Crew, Call::Player { p }).unwrap();
}

fn attack(g: &mut Game, p: PlayerId, atk: Vec<PermId>, d: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::Attack, Call::Attack { p, atk, d }).unwrap();
}

// ======================================================== Cryptbreaker
#[test]
fn cryptbreaker_discard_token_fires_event() {
    // {1}{B}, {T}, discard a card: a 2/2 Zombie, with the card discarded as one discard event
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let cb = perm(&mut g, P0, CRYPT);
    lands(&mut g, P0, "Swamp", 6, false); // with the Island in hand, seven lands: a land card is spare
    let h = hand(&mut g, P0, &["Island"])[0];
    let o = options(&mut g, cb, P0, Some(false));
    let tok = o.iter().find(|x| x.label.contains("discard: a Zombie")).expect("the token ability is offered");
    assert!(perform(&mut g, P0, tok));
    assert!(g.player(P0).gy.contains(&h));
    assert!(g.perm(cb).tapped, "{{T}} is part of the cost");
    assert_eq!(discards("Island"), 1, "{:?}", logged());
    assert_eq!(batches(), ["batch 1 p0"]);
    assert_eq!(zombie_tokens(&g, P0), 1);
}

#[test]
fn cryptbreaker_ai_throws_away_no_good_card_for_a_zombie() {
    let mut g = gix_table();
    let cb = perm(&mut g, P0, CRYPT);
    lands(&mut g, P0, "Swamp", 6, false);
    hand(&mut g, P0, &["Grave Titan", "Demonic Tutor", "Sheoldred, the Apocalypse"]);
    assert!(options(&mut g, cb, P0, Some(false)).iter().all(|x| !x.label.contains("discard: a Zombie")));
    hand(&mut g, P0, &["Island"]); // the seventh land: spare
    assert!(options(&mut g, cb, P0, Some(false)).iter().any(|x| x.label.contains("discard: a Zombie")));
    // summoning sick, tapped, or no {1}{B}: not offered
    g.perm_mut(cb).sick = true;
    assert!(options(&mut g, cb, P0, Some(false)).is_empty());
}

#[test]
fn cryptbreaker_ai_keeps_a_madness_card_its_own_cost_would_leave_unpaid() {
    // Dark Withering (madness {B}) is spare only when the mana left after Cryptbreaker's {1}{B} still pays for it
    let mut g = gix_table();
    let cb = perm(&mut g, P0, CRYPT);
    // (the AI values a removal spell by its target: against a Mulldrifter Withering is worth 8, below `CHEAP_WORTH`)
    let victim = perm(&mut g, P1, "Craterhoof Behemoth");
    let w = hand(&mut g, P0, &["Dark Withering"])[0];
    // the card is worth keeping on its own (`gix_outlets::CHEAP_WORTH`): only its madness could make it spare
    assert!(sim_core::engine::tutors::card_worth(&g, P0, w, false) >= go::CHEAP_WORTH);
    lands(&mut g, P0, "Swamp", 2, false);
    assert!(
        options(&mut g, cb, P0, Some(false)).iter().all(|x| !x.label.contains("discard: a Zombie")),
        "two Swamps: the Zombie would leave nothing for the madness cast"
    );
    lands(&mut g, P0, "Swamp", 1, false);
    let o = options(&mut g, cb, P0, Some(false));
    let tok = o.iter().find(|x| x.label.contains("discard: a Zombie")).expect("three Swamps: {B} is left");
    assert!(perform(&mut g, P0, tok));
    assert!(!g.perm(victim).on_bf, "Dark Withering was cast for {{B}}: {:?}", g.log);
    assert_eq!(zombie_tokens(&g, P0), 1);
}

#[test]
fn cryptbreaker_taps_three_zombies_sick_ok_changeling_counts() {
    let mut g = gix_table();
    let cb = perm(&mut g, P0, CRYPT); // itself a Zombie
    let sick = zombie(&mut g, P0, true); // summoning sick: no {T} symbol, so it may be tapped
    let ling = perm(&mut g, P0, "Changeling Outcast"); // a changeling is a Zombie
    let other = token(&mut g, P0, 1); // not a Zombie
    let n = g.player(P0).hand.len();
    let life = g.player(P0).life;
    assert_eq!(go::zombies(&g, P0).len(), 3, "Cryptbreaker, the sick token and the changeling; not the vanilla token");
    assert!(!go::cryptbreaker_draw(&mut g, cb, P0, vec![cb, sick, other]).unwrap(), "a non-Zombie is not a cost");
    assert!(!go::cryptbreaker_draw(&mut g, cb, P0, vec![cb, sick, sick]).unwrap(), "nor the same Zombie twice");
    assert!(!g.perm(cb).tapped && !g.perm(sick).tapped && g.player(P0).hand.len() == n, "nothing was paid");
    assert!(go::cryptbreaker_draw(&mut g, cb, P0, vec![cb, sick, ling]).unwrap());
    assert!([cb, sick, ling].iter().all(|&m| g.perm(m).tapped));
    assert!(!g.perm(other).tapped);
    assert_eq!(g.player(P0).hand.len(), n + 1, "a card drawn");
    assert_eq!(g.player(P0).life, life - 1, "and 1 life lost");
    // a tapped Zombie is not an untapped one
    assert!(go::zombies(&g, P0).is_empty());
    assert!(!go::cryptbreaker_draw(&mut g, cb, P0, vec![cb, sick, ling]).unwrap());
}

#[test]
fn cryptbreaker_ai_draws_at_eot() {
    let mut g = gix_table();
    g.active = Some(P1);
    let cb = perm(&mut g, P0, CRYPT);
    zombie(&mut g, P0, true);
    assert!(options(&mut g, cb, P0, None).is_empty(), "two Zombies: not three");
    let t = zombie(&mut g, P0, true);
    let eot = options(&mut g, cb, P0, None);
    assert_eq!(eot.len(), 1, "three untapped Zombies at the end of the turn before its own");
    assert!(options(&mut g, cb, P0, Some(false)).is_empty(), "not in the first main phase");
    let main2 = options(&mut g, cb, P0, Some(true));
    assert_eq!(main2.len(), 1);
    assert!(main2[0].utility < eot[0].utility, "the end of the turn is better: the Zombies untap");
    // life 10 or a library of 5 stops it
    g.player_mut(P0).life = 10;
    assert!(options(&mut g, cb, P0, None).is_empty());
    g.player_mut(P0).life = 30;
    let keep = g.player_mut(P0).library.split_off(5);
    assert!(options(&mut g, cb, P0, None).is_empty(), "a library of 5");
    g.player_mut(P0).library.extend(keep);
    // it taps the tokens and the sick Zombies first, not Cryptbreaker or a permanent card, and the draw resolves
    let real = perm(&mut g, P0, "Changeling Outcast");
    zombie(&mut g, P0, false);
    g.perm_mut(t).sick = false;
    let n = g.player(P0).hand.len();
    let life = g.player(P0).life;
    let o = options(&mut g, cb, P0, None);
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).hand.len(), n + 1);
    assert_eq!(g.player(P0).life, life - 1);
    assert!(!g.perm(real).tapped && !g.perm(cb).tapped, "the tokens were the cost");
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).token && g.perm(m).tapped).count(), 3);
}

#[test]
fn cryptbreaker_person_picks_three_zombies() {
    let mut g = gix_table();
    let cb = perm(&mut g, P0, CRYPT);
    let a = zombie(&mut g, P0, true);
    let b = zombie(&mut g, P0, true);
    let c = zombie(&mut g, P0, false);
    let h = person(&mut g, P0, |_, _| Some(0));
    let abil = sim_core::human::human::abilities_of(&mut g, P0, cb).unwrap();
    let labels: Vec<String> = abil.iter().map(|a| a.0.clone()).collect();
    assert!(labels.iter().any(|l| l.starts_with("Tap three untapped Zombies")), "{labels:?}");
    assert!(labels.iter().any(|l| l.starts_with("{1}{B}, {T}, discard a card")), "the other ability too: {labels:?}");
    let n = g.player(P0).hand.len();
    let k = labels.iter().position(|l| l.starts_with("Tap three untapped Zombies")).unwrap();
    let (_, kind) = abil.into_iter().nth(k).unwrap();
    let sim_core::human::human::AbilityKind::Extra(f) = kind else { panic!("a person path") };
    assert!(f(&mut g, P0, cb).unwrap().is_none());
    assert!([cb, a, b, c].iter().filter(|&&m| g.perm(m).tapped).count() == 3);
    assert_eq!(g.player(P0).hand.len(), n + 1);
    assert_eq!(questions(&h).iter().filter(|q| q.starts_with("Cryptbreaker: tap which Zombie")).count(), 3);
    // cancelling before the third Zombie taps nothing
    let mut g = gix_table();
    let cb = perm(&mut g, P0, CRYPT);
    zombie(&mut g, P0, false);
    zombie(&mut g, P0, false);
    let asked = std::sync::atomic::AtomicUsize::new(0);
    person(&mut g, P0, move |p, _| {
        if p.starts_with("Cryptbreaker: tap which Zombie")
            && asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2
        {
            Some(0)
        } else {
            None
        }
    });
    let abil = sim_core::human::human::abilities_of(&mut g, P0, cb).unwrap();
    let k = abil.iter().position(|a| a.0.starts_with("Tap three untapped Zombies")).unwrap();
    let sim_core::human::human::AbilityKind::Extra(f) = abil.into_iter().nth(k).unwrap().1 else { panic!() };
    assert!(f(&mut g, P0, cb).unwrap().is_none());
    assert!(go::zombies(&g, P0).len() == 3, "cancelled: nothing tapped");
}

// ======================================================== Smuggler's Copter
#[test]
fn copter_crew_one_attacks_loots_one_event() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    let cop = perm(&mut g, P0, COPTER);
    let t = token(&mut g, P0, 1);
    hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    crew(&mut g, P0);
    assert!(g.is_creature(cop) && g.perm(t).tapped, "a 1/1 token crews it");
    assert_eq!((g.perm(cop).pow, g.perm(cop).tgh), (3, 3));
    assert!(sim_core::dsl::has_kw(&g, cop, "flying"));
    let lib = g.player(P0).library.len();
    attack(&mut g, P0, vec![cop], P1);
    assert_eq!(g.player(P0).library.len(), lib - 1, "one card drawn");
    assert_eq!(g.player(P0).hand.len(), 2, "and one discarded");
    assert_eq!(g.player(P0).gy.len(), 1);
    assert_eq!(batches(), ["batch 1 p0"], "the loot's discard is one event");
}

#[test]
fn copter_not_crewed_without_a_creature() {
    let mut g = gix_table();
    g.active = Some(P0);
    let cop = perm(&mut g, P0, COPTER);
    crew(&mut g, P0);
    assert!(!g.is_creature(cop), "no creature to tap");
    // a 0-power creature has no power to crew with
    let z = zombie(&mut g, P0, false);
    g.perm_mut(z).pow = 0;
    crew(&mut g, P0);
    assert!(!g.is_creature(cop) && !g.perm(z).tapped);
    // Gix himself is never tapped by the AI
    perm(&mut g, P0, GIX);
    crew(&mut g, P0);
    assert!(!g.is_creature(cop), "Gix stays home");
}

#[test]
fn copter_person_crews_and_loots() {
    let mut g = gix_table();
    g.active = Some(P0);
    let cop = perm(&mut g, P0, COPTER);
    let t = token(&mut g, P0, 1);
    hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    let h = person(&mut g, P0, |p, ch| {
        if p.contains("Discard") || p.contains("discard which") {
            ch.iter().position(|c| c.contains("Dark Ritual"))
        } else {
            Some(0)
        }
    });
    crew(&mut g, P0);
    assert!(g.is_creature(cop) && g.perm(t).tapped);
    attack(&mut g, P0, vec![cop], P1);
    let qs = questions(&h);
    assert!(qs.iter().any(|q| q.starts_with("Smuggler's Copter: crew 1?")), "{qs:?}");
    assert!(qs.iter().any(|q| q.starts_with("Smuggler's Copter: draw a card, then discard a card?")), "{qs:?}");
    assert_eq!(g.player(P0).gy.len(), 1, "the person picked the discard: {qs:?}");
    assert_eq!(gy_names(&g, P0), ["Dark Ritual"]);
    // declining the loot draws and discards nothing
    let mut g = gix_table();
    g.active = Some(P0);
    let cop = perm(&mut g, P0, COPTER);
    hand(&mut g, P0, &["Dark Ritual"]);
    person(&mut g, P0, |p, _| if p.contains("draw a card, then discard") { Some(1) } else { Some(0) });
    attack(&mut g, P0, vec![cop], P1);
    assert_eq!(g.player(P0).hand.len(), 1);
    assert!(g.player(P0).gy.is_empty());
}

#[test]
fn copter_ai_does_not_loot_with_a_nearly_empty_library() {
    let mut g = gix_table();
    g.active = Some(P0);
    let cop = perm(&mut g, P0, COPTER);
    hand(&mut g, P0, &["Dark Ritual"]);
    g.player_mut(P0).library.truncate(5);
    attack(&mut g, P0, vec![cop], P1);
    assert_eq!(g.player(P0).library.len(), 5);
    assert_eq!(g.player(P0).hand.len(), 1);
}

#[test]
fn copter_attacks_in_a_real_combat_and_loots() {
    // the whole path: the AI crews at the beginning of combat, attacks with the 3/3 flier, loots
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Combat;
    perm(&mut g, P0, PROBE);
    let _cop = perm(&mut g, P0, COPTER);
    let t = token(&mut g, P0, 1);
    g.perm_mut(t).sick = true; // a creature that could not attack anyway crews
    hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    let life = g.player(P1).life;
    combat::combat(&mut g, P0).unwrap();
    assert!(g.perm(t).tapped, "the sick token crewed");
    assert_eq!(g.player(P1).life, life - 3, "the Copter hit for 3");
    assert_eq!(batches(), ["batch 1 p0"], "one loot, one discard event");
    assert_eq!(g.player(P0).hand.len(), 2);
}

// ======================================================== Bog Witch
#[test]
fn bog_witch_is_not_a_free_dork() {
    let g = gix_table();
    let c = card(&g, WITCH);
    let d = g.db.get(c);
    assert!(!d.tags.has(sim_core::tag::Tag::Dork), "no dork tag: it is not a mana source for the planner");
    assert!(!d.has_dsl(), "the compiled mana ability is gone: the card code is the only path");
    // the planner and the AI's mana count do not see it
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let before = sim_core::engine::mana::total_mana(&g, P0, false);
    perm(&mut g, P0, WITCH);
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), before);
}

#[test]
fn bog_witch_adds_bbb_for_b_tap_discard() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    let w = perm(&mut g, P0, WITCH);
    let sw = lands(&mut g, P0, "Swamp", 1, false);
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    assert!(go::witch_go(&mut g, w, P0, hs[0].0 as i64).unwrap());
    assert!(g.perm(w).tapped && g.perm(sw[0]).tapped, "tapped, and the {{B}} came from the Swamp");
    assert!(g.player(P0).gy.contains(&hs[0]));
    assert_eq!(batches(), ["batch 1 p0"]);
    assert!(sim_core::engine::mana::can_pay(&g, P0, 0, "BBB", false), "{{B}}{{B}}{{B}} (and Sol Ring's two)");
    // tapped, summoning sick, no {B} or no card: nothing happens
    assert!(!go::witch_go(&mut g, w, P0, 0).unwrap(), "tapped");
    let mut g = gix_table();
    let w = perm(&mut g, P0, WITCH);
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(!go::witch_go(&mut g, w, P0, 0).unwrap(), "no card to discard");
    hand(&mut g, P0, &["Dark Ritual"]);
    g.perm_mut(w).sick = true;
    assert!(!go::witch_go(&mut g, w, P0, 0).unwrap(), "summoning sick: a {{T}} cost");
    g.perm_mut(w).sick = false;
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &["Dark Ritual"]);
    let mut g2 = gix_table();
    let w2 = perm(&mut g2, P0, WITCH);
    hand(&mut g2, P0, &["Dark Ritual"]);
    assert!(!go::witch_go(&mut g2, w2, P0, 0).unwrap(), "no {{B}} to pay");
    let _ = (g, w);
}

#[test]
fn bog_witch_with_bone_miser_land_nets_five() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, MISER);
    let w = perm(&mut g, P0, WITCH);
    lands(&mut g, P0, "Swamp", 1, false);
    let hs = hand(&mut g, P0, &["Island"]);
    assert!(go::witch_go(&mut g, w, P0, hs[0].0 as i64).unwrap());
    // {B} paid; a land discarded: Bone Miser's {B}{B} and the Witch's {B}{B}{B}
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 5);
}

#[test]
fn bog_witch_ai_plays_it_only_for_a_card_it_cannot_otherwise_cast() {
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    lands(&mut g, P0, "Swamp", 4, false);
    hand(&mut g, P0, &["Island", "Swamp"]);
    assert!(options(&mut g, w, P0, Some(false)).is_empty(), "nothing to cast with the mana");
    let gt = hand(&mut g, P0, &["Grave Titan"])[0]; // {4}{B}{B}: four lands and the Witch's net two make six
    let o = options(&mut g, w, P0, Some(false));
    assert_eq!(o.len(), 1, "Grave Titan is within reach");
    assert!(options(&mut g, w, P0, None).is_empty(), "main phases only");
    assert!(perform(&mut g, P0, &o[0]));
    assert!(g.player(P0).hand.contains(&gt), "it discarded a spare land, not the Titan");
    assert_eq!(g.player(P0).hand.len(), 2);
    assert!(sim_core::engine::mana::can_pay(&g, P0, 4, "BB", false), "now the Titan is affordable");
    // with no spare card, never
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    lands(&mut g, P0, "Swamp", 4, false);
    hand(&mut g, P0, &["Grave Titan"]);
    assert!(options(&mut g, w, P0, Some(false)).is_empty(), "the Titan is the only card");
}

#[test]
fn bog_witch_person_adds_bbb_to_the_pool() {
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    hand(&mut g, P0, &["Dark Ritual", "Island"]);
    pool(&mut g, P0, &[('B', 1)]);
    let h = person(&mut g, P0, |p, ch| {
        if p.starts_with("Bog Witch: discard which") { ch.iter().position(|c| c.contains("Island")) } else { Some(0) }
    });
    let abil = sim_core::human::human::abilities_of(&mut g, P0, w).unwrap();
    let k = abil.iter().position(|a| a.0.starts_with("{B}, {T}, discard a card")).expect("listed");
    let sim_core::human::human::AbilityKind::Extra(f) = abil.into_iter().nth(k).unwrap().1 else { panic!() };
    assert!(f(&mut g, P0, w).unwrap().is_none());
    assert!(g.perm(w).tapped);
    assert_eq!(gy_names(&g, P0), ["Island"]);
    assert_eq!(pool_text(&g, P0), "{B}{B}{B}");
    assert!(questions(&h).iter().any(|q| q.starts_with("Bog Witch: discard which card?")));
    // without {B} in the pool it says why, and the card stays
    let mut g = gix_table();
    let w = perm(&mut g, P0, WITCH);
    hand(&mut g, P0, &["Dark Ritual"]);
    person(&mut g, P0, |_, _| Some(0));
    let abil = sim_core::human::human::abilities_of(&mut g, P0, w).unwrap();
    let sim_core::human::human::AbilityKind::Extra(f) =
        abil.into_iter().find(|a| a.0.contains("discard a card")).unwrap().1
    else {
        panic!()
    };
    let why = f(&mut g, P0, w).unwrap();
    assert!(why.is_some_and(|w| w.starts_with("Can't activate Bog Witch")));
    assert!(!g.perm(w).tapped && g.player(P0).gy.is_empty());
}

// ======================================================== the other outlets
#[test]
fn zombie_infestation_two_cards_one_event() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let zi = perm(&mut g, P0, INFEST);
    lands(&mut g, P0, "Swamp", 4, false); // with the three in hand, seven lands: land cards are spare
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    let o = options(&mut g, zi, P0, Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).gy.len(), 2);
    assert_eq!(batches(), ["batch 2 p0"], "discard two cards is one event");
    assert_eq!(zombie_tokens(&g, P0), 1);
    // one card is not enough
    let mut g = gix_table();
    let zi = perm(&mut g, P0, INFEST);
    hand(&mut g, P0, &["Island"]);
    assert!(options(&mut g, zi, P0, Some(false)).is_empty());
}

#[test]
fn zombie_infestation_is_not_activated_with_good_spells_in_hand_and_no_payoff() {
    // the AI keeps its good cards: no payoff out, a hand of spells it wants to cast
    let mut g = gix_table();
    g.active = Some(P0);
    let zi = perm(&mut g, P0, INFEST);
    lands(&mut g, P0, "Swamp", 4, false);
    hand(&mut g, P0, &["Grave Titan", "Sheoldred, the Apocalypse", "Demonic Tutor", "Swords to Plowshares"]);
    assert!(options(&mut g, zi, P0, Some(false)).is_empty(), "good spells stay in the hand");
    assert!(options(&mut g, zi, P0, None).is_empty());
    // the compiled ability is gone: nothing else offers it either
    assert!(sim_core::dsl::ability_options(&mut g, P0, true).unwrap().iter().all(|o| !o.label.starts_with(INFEST)));
}

#[test]
fn zombie_infestation_is_used_for_junk_with_a_payoff_out() {
    // two spare cards: junk goes; a payoff makes a decent card a card to lose too
    let mut g = gix_table();
    g.active = Some(P0);
    let zi = perm(&mut g, P0, INFEST);
    perm(&mut g, P0, MISER);
    lands(&mut g, P0, "Swamp", 5, false); // with the two in hand, seven lands
    hand(&mut g, P0, &["Grave Titan", "Island", "Island"]);
    let o = options(&mut g, zi, P0, Some(false));
    assert_eq!(o.len(), 1, "two spare lands");
    assert!(perform(&mut g, P0, &o[0]));
    assert!(g.player(P0).hand.contains(&card(&g, "Grave Titan")), "the Titan stayed");
    assert_eq!(g.player(P0).gy.len(), 2);
}

#[test]
fn zephyr_boots_loot_fires_event() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let boots = perm(&mut g, P0, "Zephyr Boots");
    let a = token(&mut g, P0, 2);
    g.perm_mut(boots).attached = Some(a);
    hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    let fired = sim_core::dsl::Fired { attacker: Some(a), defender: Some(P1), dmg: Some(2), ..Default::default() };
    sim_core::dsl::fire(&mut g, "combat_damage", fired).unwrap();
    assert_eq!(g.player(P0).gy.len(), 1);
    assert_eq!(g.player(P0).hand.len(), 2, "drew one, discarded one");
    assert_eq!(batches(), ["batch 1 p0"]);
}

#[test]
fn mask_of_memory_draw_two_discard_one_event() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let mask = perm(&mut g, P0, "Mask of Memory");
    let a = token(&mut g, P0, 2);
    g.perm_mut(mask).attached = Some(a);
    hand(&mut g, P0, &["Dark Ritual", "Counterspell"]);
    let fired = sim_core::dsl::Fired { attacker: Some(a), defender: Some(P1), dmg: Some(2), ..Default::default() };
    sim_core::dsl::fire(&mut g, "combat_damage", fired).unwrap();
    assert_eq!(g.player(P0).gy.len(), 1);
    assert_eq!(g.player(P0).hand.len(), 3, "drew two, discarded one");
    assert_eq!(batches(), ["batch 1 p0"]);
}

#[test]
fn liliana_plus_one_one_event_per_player() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let li = perm(&mut g, P0, "Liliana of the Veil");
    hand(&mut g, P0, &["Dark Ritual", "Island"]);
    hand(&mut g, P1, &["Counterspell", "Swamp"]);
    sim_core::impls::t3::lotv_plus(&mut g, P0, li).unwrap();
    let mut b = batches();
    b.sort();
    assert_eq!(b, ["batch 1 p0", "batch 1 p1"], "each player discards once");
}

#[test]
fn delirium_skeins_one_event_per_player_tergrid_takes_permanents() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    perm(&mut g, P0, TERGRID);
    let skeins = hand(&mut g, P0, &["Delirium Skeins"])[0];
    hand(&mut g, P0, &["Dark Ritual", "Counterspell", "Island"]);
    hand(&mut g, P1, &["Mana Vault", "Arcane Signet", "Swamp"]);
    let perms = g.player(P0).perms.len();
    let lands_before = g.player(P0).lands.len();
    let _ = cast::cast_card(&mut g, P0, skeins, "hand", Ctx::default()).unwrap();
    let mut b = batches();
    b.sort();
    assert_eq!(b, ["batch 3 p0", "batch 3 p1"], "one event for each player");
    assert!(g.player(P1).gy.is_empty(), "every permanent card of the opponent was taken: {:?}", gy_names(&g, P1));
    assert_eq!(g.player(P0).perms.len(), perms + 2, "Mana Vault and Arcane Signet");
    assert_eq!(g.player(P0).lands.len(), lands_before + 1, "and the Swamp");
    assert_eq!(g.player(P0).gy.len(), 4, "Tergrid's controller keeps its own three discards and the Skeins");
}

#[test]
fn bone_shards_ai_discards_with_payoff_sacrifices_without() {
    // no payoff: a cheap token is sacrificed, the hand is untouched
    let mut g = gix_table();
    let shards = hand(&mut g, P0, &["Bone Shards"])[0];
    let spare = hand(&mut g, P0, &["Dark Ritual"])[0];
    let t = token(&mut g, P0, 1);
    assert!(cast::additional_cost(&mut g, P0, shards, false).unwrap());
    assert!(!g.perm(t).on_bf, "the token was sacrificed");
    assert!(g.player(P0).hand.contains(&spare) && g.player(P0).gy.is_empty());
    // a payoff out (Feast of Sanity): the discard pays, the token lives
    let mut g = gix_table();
    perm(&mut g, P0, de::FEAST);
    let shards = hand(&mut g, P0, &["Bone Shards"])[0];
    let spare = hand(&mut g, P0, &["Dark Ritual"])[0];
    let t = token(&mut g, P0, 1);
    let opp = g.player(P1).life;
    assert!(cast::additional_cost(&mut g, P0, shards, false).unwrap());
    assert!(g.perm(t).on_bf, "the token stayed");
    assert!(g.player(P0).gy.contains(&spare), "the card was discarded");
    assert_eq!(g.player(P1).life, opp - 1, "and Feast of Sanity pinged");
    // the only other card in hand is the spell itself, and nothing to sacrifice: it can't be paid
    let mut g = gix_table();
    perm(&mut g, P0, de::FEAST);
    let shards = hand(&mut g, P0, &["Bone Shards"])[0];
    assert!(!cast::additional_cost(&mut g, P0, shards, false).unwrap());
}

#[test]
fn bone_shards_a_person_may_discard_instead_of_sacrificing() {
    let mut g = gix_table();
    let shards = hand(&mut g, P0, &["Bone Shards"])[0];
    let spare = hand(&mut g, P0, &["Dark Ritual"])[0];
    let t = token(&mut g, P0, 1);
    let h = person(&mut g, P0, |p, ch| {
        if p.contains("sacrifice which permanent") { ch.iter().position(|c| c == "discard a card") } else { Some(0) }
    });
    assert!(cast::additional_cost(&mut g, P0, shards, false).unwrap());
    assert!(g.perm(t).on_bf, "nothing was sacrificed");
    assert!(g.player(P0).gy.contains(&spare), "the person discarded");
    assert!(questions(&h).iter().any(|q| q.contains("sacrifice which permanent (or discard a card)?")));
    // with no card to spare the only way is the sacrifice, and it is offered without the discard label
    let mut g = gix_table();
    let shards = hand(&mut g, P0, &["Bone Shards"])[0];
    token(&mut g, P0, 1);
    let h = person(&mut g, P0, |_, _| Some(0));
    assert!(cast::additional_cost(&mut g, P0, shards, false).unwrap());
    assert!(h.asked().iter().all(|r| !r.choices.iter().any(|c| c == "discard a card")));
}

#[test]
fn mox_diamond_land_is_a_discard_both_sites() {
    for entered in ["cast", "put onto the battlefield"] {
        let mut g = gix_table();
        perm(&mut g, P0, PROBE);
        let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
        let sw = hand(&mut g, P0, &["Swamp"])[0];
        if entered == "cast" {
            let _ = cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
        } else {
            g.player_mut(P0).hand.retain(|&x| x != mox);
            zones::enter(&mut g, P0, mox, zones::Enter { was_cast: false, ..Default::default() }).unwrap();
        }
        assert_eq!(discards("Swamp"), 1, "{entered}: {:?}", logged());
        assert_eq!(batches(), ["batch 1 p0"], "{entered}");
        assert!(g.player(P0).gy.contains(&sw), "{entered}");
        assert!(
            g.player(P0).perms.iter().any(|&m| g.perm(m).cd == Some(mox)),
            "{entered}: the Mox is on the battlefield"
        );
    }
    // no land card: the Mox goes to the graveyard, and nothing is discarded
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
    hand(&mut g, P0, &["Dark Ritual"]);
    let _ = cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).gy.contains(&mox) && logged().is_empty());
}

#[test]
fn mox_diamond_a_person_picks_the_land_or_none() {
    let mut g = gix_table();
    let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
    let lands_in_hand = hand(&mut g, P0, &["Swamp", "Island"]);
    let h = person(&mut g, P0, |p, ch| {
        if p.starts_with("Mox Diamond: discard which land") {
            ch.iter().position(|c| c.starts_with("Island"))
        } else {
            Some(0)
        }
    });
    let _ = cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).gy.contains(&lands_in_hand[1]) && g.player(P0).hand.contains(&lands_in_hand[0]));
    assert!(questions(&h).iter().any(|q| q.starts_with("Mox Diamond: discard which land card instead?")));
    // none: the Mox goes to the graveyard and the land stays
    let mut g = gix_table();
    let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    person(&mut g, P0, |_, _| None);
    let _ = cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).gy.contains(&mox) && g.player(P0).hand.contains(&sw));
}

#[test]
fn mox_diamond_never_discards_an_exiled_land_held_in_the_hand() {
    let mut g = gix_table();
    let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    g.player_mut(P0).impulse.push(sw); // an exiled card the player may play
    let _ = cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).gy.contains(&mox), "the only land card is in exile: no land to discard");
    assert!(g.player(P0).hand.contains(&sw));
}

#[test]
fn mox_diamond_with_construct_replays_the_land() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    perm(&mut g, P0, CONSTRUCT);
    let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    let _ = cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).hand.contains(&sw), "Construct exiled the discarded land: it is back, playable this turn");
    assert!(g.player(P0).impulse.contains(&sw));
    assert!(!g.player(P0).gy.contains(&sw));
    let lands = g.player(P0).lands.len();
    turn::play_land_card(&mut g, P0, sw, "plays").unwrap();
    assert_eq!(g.player(P0).lands.len(), lands + 1);
}

#[test]
fn bitter_triumph_ai_discards_with_payoff_else_life() {
    // a victim and the mana
    fn setup(payoff: bool, life: i32) -> (Game, CardId, CardId, PermId) {
        let mut g = gix_table();
        g.active = Some(P0);
        g.step = sim_core::state::Step::Main1;
        lands(&mut g, P0, "Swamp", 2, false);
        if payoff {
            perm(&mut g, P0, de::FEAST);
        }
        g.player_mut(P0).life = life;
        let tr = hand(&mut g, P0, &["Bitter Triumph"])[0];
        let spare = hand(&mut g, P0, &["Dark Ritual"])[0];
        let victim = perm(&mut g, P1, "Sheoldred, the Apocalypse");
        (g, tr, spare, victim)
    }
    // no payoff, healthy: 3 life
    let (mut g, tr, spare, victim) = setup(false, 30);
    let ctx = Ctx { target: Some(victim), ..Ctx::default() };
    assert!(sim_core::ai::brain::do_cast_with(&mut g, P0, tr, None, ctx).unwrap());
    assert_eq!(g.player(P0).life, 27, "it paid 3 life");
    assert!(g.player(P0).hand.contains(&spare));
    // a payoff out: it discards, pays no life (and Feast pings and gains)
    let (mut g, tr, spare, victim) = setup(true, 30);
    let ctx = Ctx { target: Some(victim), ..Ctx::default() };
    assert!(sim_core::ai::brain::do_cast_with(&mut g, P0, tr, None, ctx).unwrap());
    assert!(g.player(P0).gy.contains(&spare), "discarded: {:?}", gy_names(&g, P0));
    assert_eq!(g.player(P0).life, 31, "no life paid; Feast of Sanity gained 1");
    // under 10 life: it discards too
    let (mut g, tr, spare, victim) = setup(false, 9);
    let ctx = Ctx { target: Some(victim), ..Ctx::default() };
    assert!(sim_core::ai::brain::do_cast_with(&mut g, P0, tr, None, ctx).unwrap());
    assert!(g.player(P0).gy.contains(&spare));
    assert_eq!(g.player(P0).life, 9);
    // a payoff out but no other card: the life is paid
    let (mut g, tr, spare, victim) = setup(true, 30);
    g.player_mut(P0).hand.retain(|&x| x != spare);
    let ctx = Ctx { target: Some(victim), ..Ctx::default() };
    assert!(sim_core::ai::brain::do_cast_with(&mut g, P0, tr, None, ctx).unwrap());
    assert_eq!(g.player(P0).life, 27);
}

#[test]
fn bitter_triumph_person_cannot_discard_an_exiled_card() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    lands(&mut g, P0, "Swamp", 2, false);
    hand(&mut g, P0, &["Bitter Triumph"]);
    let ex = hand(&mut g, P0, &["Dark Ritual"])[0];
    g.player_mut(P0).impulse.push(ex);
    perm(&mut g, P1, "Sheoldred, the Apocalypse");
    pool(&mut g, P0, &[('B', 2)]);
    let h = main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), pick(0), pick(0)]);
    // the only other card in hand is an exiled one: the cost menu is just "pay 3 life" (and cancel)
    let asked = h.asked();
    let menu = asked.iter().find(|r| r.prompt.contains("pay its extra cost how?")).expect("asked how to pay");
    assert_eq!(menu.choices, ["pay 3 life", "cancel"]);
    assert!(g.player(P0).hand.contains(&ex));
}

// ======================================================== channel
fn channel_option(g: &mut Game, name: &str, post: Option<bool>) -> (CardId, Vec<sim_core::hooks::Opt>) {
    let c = hand(g, P0, &[name])[0];
    let f = g.registry.get(c).and_then(|i| i.hand_options).expect("a hand option");
    let o = f(g, c, P0, post).unwrap();
    (c, o)
}

fn assert_channelled(g: &Game, c: CardId, name: &str) {
    assert!(g.player(P0).gy.contains(&c) || g.player(P0).exile.contains(&c), "{name} left the hand");
    assert_eq!(discards(name), 1, "{name}: one discard event: {:?}", logged());
    assert_eq!(batches(), ["batch 1 p0"], "{name}");
}

#[test]
fn takenuma_channel_fires_the_event() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Swamp", 6, false);
    let titan = card(&g, "Grave Titan");
    g.player_mut(P0).gy.push(titan);
    let (c, o) = channel_option(&mut g, "Takenuma, Abandoned Mire", Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_channelled(&g, c, "Takenuma, Abandoned Mire");
    // the discard came before the ability, which returned a creature card (Grave Titan or a milled one)
    assert_eq!(g.player(P0).hand.len(), 1);
    let back = g.player(P0).hand[0];
    assert!(g.db.get(back).creature, "{}", g.db.get(back).name);
}

#[test]
fn boseiju_channel_fires_the_event() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Forest", 2, false);
    let vault = perm(&mut g, P1, "Smothering Tithe");
    let (c, o) = channel_option(&mut g, "Boseiju, Who Endures", Some(false));
    assert_eq!(o.len(), 1, "Smothering Tithe is worth destroying");
    assert!(perform(&mut g, P0, &o[0]));
    assert_channelled(&g, c, "Boseiju, Who Endures");
    assert!(!g.perm(vault).on_bf);
}

#[test]
fn otawara_channel_fires_the_event_and_reads_the_real_hand() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Island", 4, false);
    let t = perm(&mut g, P1, "Sheoldred, the Apocalypse");
    let (c, o) = channel_option(&mut g, "Otawara, Soaring City", Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_channelled(&g, c, "Otawara, Soaring City");
    assert!(!g.perm(t).on_bf, "bounced");
    // an exiled Otawara held in the hand is not a card to channel
    let mut g = gix_table();
    g.active = Some(P0);
    lands(&mut g, P0, "Island", 4, false);
    perm(&mut g, P1, "Sheoldred, the Apocalypse");
    let (c, o) = channel_option(&mut g, "Otawara, Soaring City", Some(false));
    g.player_mut(P0).impulse.push(c);
    assert!(!perform(&mut g, P0, &o[0]), "an exiled card cannot be channelled");
    assert!(g.player(P0).hand.contains(&c) && g.player(P0).gy.is_empty());
}

#[test]
fn sokenzan_channel_fires_the_event() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Mountain", 6, false);
    let (c, o) = channel_option(&mut g, "Sokenzan, Crucible of Defiance", Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_channelled(&g, c, "Sokenzan, Crucible of Defiance");
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count(), 2, "two Spirits");
}

#[test]
fn eiganjo_channel_fires_the_event() {
    // the AI's: it channels from the hand at an attacking creature
    let mut g = gix_table();
    g.active = Some(P1);
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Plains", 3, false);
    let a = perm(&mut g, P1, "Goldspan Dragon");
    let c = hand(&mut g, P0, &["Eiganjo, Seat of the Empire"])[0];
    let f = g.registry.get(c).and_then(|i| i.hand_defend).expect("a hand defend hook");
    let mut atk = vec![a];
    let mut assign = vec![];
    f(&mut g, c, P0, P1, &mut atk, &mut assign).unwrap();
    assert_channelled(&g, c, "Eiganjo, Seat of the Empire");
}

#[test]
fn skyturtle_and_tanuki_channel_fire_the_event() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Forest", 3, false);
    let (c, o) = channel_option(&mut g, "Greater Tanuki", Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_channelled(&g, c, "Greater Tanuki");
    // Colossal Skyturtle: bounce the opponents' best creature for {1}{U}
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Island", 2, false);
    let t = perm(&mut g, P1, "Sheoldred, the Apocalypse");
    let (c, o) = channel_option(&mut g, "Colossal Skyturtle", Some(false));
    let bounce: Vec<_> = o.iter().filter(|x| x.label.contains("bounce")).collect();
    assert_eq!(bounce.len(), 1, "{:?}", o.iter().map(|x| &x.label).collect::<Vec<_>>());
    assert!(perform(&mut g, P0, bounce[0]));
    assert_channelled(&g, c, "Colossal Skyturtle");
    assert!(!g.perm(t).on_bf);
}

#[test]
fn a_channelled_land_is_exiled_by_necropotence_and_stolen_by_tergrid() {
    // drift: a channel is a discard now, so Necropotence's controller exiles the land and a Tergrid takes it
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, NECRO);
    lands(&mut g, P0, "Island", 4, false);
    perm(&mut g, P1, "Sheoldred, the Apocalypse");
    let (c, o) = channel_option(&mut g, "Otawara, Soaring City", Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    assert!(g.player(P0).exile.contains(&c) && !g.player(P0).gy.contains(&c), "Necropotence exiled it");
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P1, TERGRID);
    lands(&mut g, P0, "Island", 4, false);
    perm(&mut g, P1, "Sheoldred, the Apocalypse");
    let lands_before = g.player(P1).lands.len();
    let (c, o) = channel_option(&mut g, "Otawara, Soaring City", Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    assert!(!g.player(P0).gy.contains(&c), "taken from the graveyard");
    assert_eq!(g.player(P1).lands.len(), lands_before + 1, "Tergrid put the channelled land onto its battlefield");
}

// ======================================================== Gix
fn gix_ready(top: &[&str]) -> (Game, PermId) {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    perm(&mut g, P0, PROBE);
    let gx = perm(&mut g, P0, GIX);
    lands(&mut g, P0, "Swamp", 7, false);
    // the top of the opponent's library, first card first
    let cs: Vec<CardId> = top.iter().map(|n| take(&mut g, P1, n)).collect();
    for &c in cs.iter().rev() {
        g.player_mut(P1).library.push(c);
    }
    (g, gx)
}

#[test]
fn gix_ai_discard_x_one_event_payoffs_before_exile() {
    let (mut g, gx) = gix_ready(&["Swamp", "Island", "Forest"]);
    perm(&mut g, P0, MISER);
    clear_hand(&mut g, P0);
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    let lib = g.player(P1).library.len();
    let o = options(&mut g, gx, P0, Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(batches(), ["batch 3 p0"], "one event for X cards");
    // every payoff trigger saw the opponent's library whole: the discard came before the exile
    let l = logged();
    assert!(
        l.iter()
            .filter(|s| s.starts_with("discard "))
            .all(|s| s.contains(&format!("library of p1 {lib}, exile of p1 0"))),
        "{l:?}"
    );
    assert_eq!(g.player(P1).library.len(), lib - 3);
    assert!(g.player(P0).hand.is_empty() || g.player(P0).hand.len() <= 1);
}

#[test]
fn gix_ai_plays_at_most_one_land_and_only_on_its_turn() {
    // its own turn, land drop unused: one land of the three exiled lands
    let (mut g, gx) = gix_ready(&["Swamp", "Island", "Forest"]);
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    let lands_before = g.player(P0).lands.len();
    let o = options(&mut g, gx, P0, Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).lands.len(), lands_before + 1, "one land");
    assert_eq!(g.player(P1).exile.len(), 2, "the other two stay exiled");
    // the land drop already used: none
    let (mut g, gx) = gix_ready(&["Swamp", "Island", "Forest"]);
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    g.player_mut(P0).lands_played = 1;
    let o = options(&mut g, gx, P0, Some(false));
    let lands_before = g.player(P0).lands.len();
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).lands.len(), lands_before, "no land drop left");
    assert_eq!(g.player(P1).exile.len(), 3);
    // not its controller's turn (the ability is activated at instant speed): none
    let (mut g, gx) = gix_ready(&["Swamp", "Island", "Forest"]);
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    let o = options(&mut g, gx, P0, Some(false));
    g.active = Some(P1);
    let lands_before = g.player(P0).lands.len();
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).lands.len(), lands_before, "an opponent's turn");
    assert_eq!(g.player(P1).exile.len(), 3);
}

#[test]
fn gix_x_spells_cast_for_x_zero() {
    // Walking Ballista has {X}{X}: cast from the opponent's library by Gix it enters with no counters
    let (mut g, gx) = gix_ready(&["Walking Ballista", "Swamp", "Island"]);
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    let o = options(&mut g, gx, P0, Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    let bal = card(&g, "Walking Ballista");
    assert!(
        !g.player(P1).perms.iter().any(|&m| g.perm(m).cd == Some(bal))
            && !g.player(P0).perms.iter().any(|&m| g.perm(m).cd == Some(bal)),
        "a 0/0 with X = 0 does not stay on the battlefield"
    );
    assert!(g.player(P1).gy.contains(&bal), "the spell stays the opponent's: its graveyard");
}

#[test]
fn adv_gix_x_with_empty_or_one_card_hand_not_offered() {
    let (mut g, gx) = gix_ready(&["Swamp", "Island", "Forest"]);
    assert!(options(&mut g, gx, P0, Some(false)).is_empty(), "no cards");
    hand(&mut g, P0, &["Island"]);
    assert!(options(&mut g, gx, P0, Some(false)).is_empty(), "one card");
    hand(&mut g, P0, &["Island"]);
    assert_eq!(options(&mut g, gx, P0, Some(false)).len(), 1, "two junk cards");
}

#[test]
fn adv_gix_x_never_discards_exiled_cards_held_in_hand() {
    let (mut g, gx) = gix_ready(&["Swamp", "Island", "Forest"]);
    let ex = hand(&mut g, P0, &["Island", "Island"]);
    g.player_mut(P0).impulse.extend(&ex);
    assert!(options(&mut g, gx, P0, Some(false)).is_empty(), "the exiled cards are not discardable");
    assert!(go::gix_discards(&g, P0).is_empty());
    let real = hand(&mut g, P0, &["Swamp", "Swamp"]);
    let o = options(&mut g, gx, P0, Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert!(real.iter().all(|c| g.player(P0).gy.contains(c)));
    assert!(ex.iter().all(|c| g.player(P0).hand.contains(c)), "the exiled cards were not discarded");
}

#[test]
fn adv_commander_discarded_to_infestation() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let zi = perm(&mut g, P0, INFEST);
    set_commander(&mut g, P0, "Sheoldred, the Apocalypse");
    let cmd = card(&g, "Sheoldred, the Apocalypse");
    g.player_mut(P0).hand.push(cmd);
    g.player_mut(P0).set_cmd_zone(cmd, false);
    hand(&mut g, P0, &["Island"]);
    let h = person(&mut g, P0, |_, _| Some(0)); // the first card: the commander, then the Island
    let abil = sim_core::human::human::abilities_of(&mut g, P0, zi).unwrap();
    let k = abil.iter().position(|a| a.0.starts_with("Discard two cards")).expect("listed");
    let sim_core::human::human::AbilityKind::Extra(f) = abil.into_iter().nth(k).unwrap().1 else { panic!() };
    assert!(f(&mut g, P0, zi).unwrap().is_none());
    assert!(!g.player(P0).hand.contains(&cmd), "the commander left the hand");
    assert!(g.player(P0).cmd_zone_of(cmd), "to the command zone");
    assert!(!g.player(P0).gy.contains(&cmd));
    assert_eq!(batches(), ["batch 2 p0"], "it was discarded: the event counts both cards");
    assert_eq!(zombie_tokens(&g, P0), 1);
    assert!(questions(&h).iter().any(|q| q.starts_with("Zombie Infestation: discard which card? (1 of 2)")));
}

#[test]
fn gix_person_discard_x_reads_the_real_hand() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    let gx = perm(&mut g, GIX_SEAT, GIX);
    lands(&mut g, P0, "Swamp", 7, false);
    let ex = hand(&mut g, P0, &["Island"])[0];
    g.player_mut(P0).impulse.push(ex);
    let real = hand(&mut g, P0, &["Swamp"])[0];
    pool(&mut g, P0, &[('B', 7)]);
    let h = person(&mut g, P0, |p, ch| {
        if p.starts_with("Gix: X = ?") { ch.iter().position(|c| c.starts_with("X = 1")) } else { Some(0) }
    });
    let abil = sim_core::human::human::abilities_of(&mut g, P0, gx).unwrap();
    let k = abil.iter().position(|a| a.0.starts_with("{4}{B}{B}{B}, discard X cards")).expect("listed");
    let sim_core::human::human::AbilityKind::Extra(f) = abil.into_iter().nth(k).unwrap().1 else { panic!() };
    let _ = f(&mut g, P0, gx).unwrap();
    let x_menu: Vec<String> = h.asked().iter().find(|r| r.prompt.starts_with("Gix: X = ?")).unwrap().choices.clone();
    assert_eq!(
        x_menu.len(),
        2 + 1,
        "X = 0 and X = 1 (the exiled card is not a card to discard), and cancel: {x_menu:?}"
    );
    assert!(g.player(P0).gy.contains(&real) && g.player(P0).hand.contains(&ex));
}

const GIX_SEAT: PlayerId = P0;

// ======================================================== L5: Gix's draw
#[test]
fn gix_draw_for_opponents_creature_hitting_another_opponent() {
    // P0 controls Gix; P1's creature hits P2, another opponent of P0: P1 (its controller) pays 1 life and draws
    let mut g = table_with_probe(&["gix", "sheoldred", "emet_selch_retired"], 7);
    perm(&mut g, P0, GIX);
    let a = token(&mut g, P1, 2);
    let (l1, h1, h0, l0) = (g.player(P1).life, g.player(P1).hand.len(), g.player(P0).hand.len(), g.player(P0).life);
    sim_core::engine::hooks::fire_trigger(&mut g, Event::CombatDamage, Call::CombatDamage { p: P1, a, d: P2, dmg: 2 })
        .unwrap();
    assert_eq!(g.player(P1).life, l1 - 1, "the creature's controller paid the life");
    assert_eq!(g.player(P1).hand.len(), h1 + 1, "and drew");
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (h0, l0), "Gix's controller did neither");
    // the creature hits Gix's controller: not one of his opponents: no draw
    let h1 = g.player(P1).hand.len();
    sim_core::engine::hooks::fire_trigger(&mut g, Event::CombatDamage, Call::CombatDamage { p: P1, a, d: P0, dmg: 2 })
        .unwrap();
    assert_eq!(g.player(P1).hand.len(), h1, "damage to Gix's controller does not trigger it");
    // Gix's own controller's creature hitting an opponent still draws for him
    let b = token(&mut g, P0, 2);
    let h0 = g.player(P0).hand.len();
    sim_core::engine::hooks::fire_trigger(
        &mut g,
        Event::CombatDamage,
        Call::CombatDamage { p: P0, a: b, d: P2, dmg: 2 },
    )
    .unwrap();
    assert_eq!(g.player(P0).hand.len(), h0 + 1);
}

#[test]
fn gix_draw_the_creatures_controller_decides() {
    // an AI at 10 life or a small library declines; a person is asked, and it is the creature's controller who is asked
    let mut g = table_with_probe(&["gix", "sheoldred", "emet_selch_retired"], 7);
    perm(&mut g, P0, GIX);
    let a = token(&mut g, P1, 2);
    g.player_mut(P1).life = 10;
    let h1 = g.player(P1).hand.len();
    sim_core::engine::hooks::fire_trigger(&mut g, Event::CombatDamage, Call::CombatDamage { p: P1, a, d: P2, dmg: 2 })
        .unwrap();
    assert_eq!(g.player(P1).hand.len(), h1, "the AI declines at 10 life");
    // the person controls the creature: asked, may decline; Gix's AI controller is not asked
    let mut g = table_with_probe(&["gix", "sheoldred", "emet_selch_retired"], 7);
    perm(&mut g, P0, GIX);
    let a = token(&mut g, P1, 2);
    let h = person(&mut g, P1, |_, _| Some(1)); // "no"
    let h1 = g.player(P1).hand.len();
    sim_core::engine::hooks::fire_trigger(&mut g, Event::CombatDamage, Call::CombatDamage { p: P1, a, d: P2, dmg: 2 })
        .unwrap();
    assert_eq!(g.player(P1).hand.len(), h1);
    assert!(questions(&h).iter().any(|q| q.starts_with("Gix, Yawgmoth Praetor: pay 1 life to draw a card?")));
    // a person controlling Gix is not asked about a creature that is not theirs
    let mut g = table_with_probe(&["gix", "sheoldred", "emet_selch_retired"], 7);
    perm(&mut g, P0, GIX);
    let a = token(&mut g, P1, 2);
    let h = person(&mut g, P0, |_, _| Some(0));
    let h1 = g.player(P1).hand.len();
    sim_core::engine::hooks::fire_trigger(&mut g, Event::CombatDamage, Call::CombatDamage { p: P1, a, d: P2, dmg: 2 })
        .unwrap();
    assert_eq!(g.player(P1).hand.len(), h1 + 1, "the AI controller of the creature paid and drew");
    assert!(questions(&h).iter().all(|q| !q.starts_with("Gix, Yawgmoth Praetor: pay 1 life")), "{:?}", questions(&h));
}

#[test]
fn gix_draw_in_a_real_combat_for_each_creature() {
    // two attackers hit: each pays and draws for its own controller (the trigger is Gix's, once per creature)
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Combat;
    perm(&mut g, P0, GIX);
    let a = token(&mut g, P0, 2);
    let b = token(&mut g, P0, 2);
    let _ = (a, b);
    let n = g.player(P0).hand.len();
    combat::combat(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.len() > n, "Gix's controller drew for creatures that connected");
}

#[test]
fn a_discard_is_recorded_for_the_turn_in_a_game_with_no_hooked_card() {
    // Mox Diamond's land is a discard now: the table with Elesh Norn live and the one without must not differ by this
    let mut g = gix_table();
    g.hooks.clear();
    let h = hand(&mut g, P1, &["Island"]);
    zones::discard_cards(&mut g, P1, &h).unwrap();
    assert_eq!(g.player(P1).discarded_turn, Some(g.turn_stamp()));
}

// ---- the AI's "spare" rule (`gix_outlets::is_spare`): not a land it needs, and cheap or paid for
#[test]
fn a_land_card_is_not_spare_below_seven_lands() {
    // two lands out and one in hand: three lands, so the card is a land the AI needs (worth 25 in `card_worth`)
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let isl = hand(&mut g, P0, &["Island"])[0];
    assert!(!go::is_spare(&g, P0, isl));
    assert!(go::gix_discards(&g, P0).is_empty());
    // six lands counting the hand: still short
    lands(&mut g, P0, "Swamp", 3, false);
    assert!(!go::is_spare(&g, P0, isl));
    // a payoff that pays more than the land is worth does not change that
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, de::CHARIOT);
    assert!(de::discard_bonus(&g, P0, isl) >= 25.0);
    assert!(!go::is_spare(&g, P0, isl), "a needed land is never spare");
}

#[test]
fn a_land_card_is_spare_from_seven_lands() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 5, false);
    let hs = hand(&mut g, P0, &["Island", "Swamp"]);
    assert!(hs.iter().all(|&c| go::is_spare(&g, P0, c)), "seven lands counting the hand");
    assert_eq!(go::gix_discards(&g, P0).len(), 2);
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 6, false);
    let isl = hand(&mut g, P0, &["Island"])[0];
    assert!(go::is_spare(&g, P0, isl), "six lands out and the seventh in hand");
}

#[test]
fn a_card_is_spare_when_its_discard_bonus_covers_its_worth() {
    // Grave Titan is worth 56: not spare alone, and not with a 12-point payoff; Bone Miser (+30 for a creature) with
    // Cryptcaller Chariot (+30) and Feast of Sanity (+12) pay 72, so it is. Sol Ring (worth 88) stays
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 7, false);
    let hs = hand(&mut g, P0, &["Grave Titan", "Sol Ring"]);
    let (titan, ring) = (hs[0], hs[1]);
    assert!(!go::is_spare(&g, P0, titan));
    perm(&mut g, P0, de::FEAST);
    assert!(de::discard_bonus(&g, P0, titan) > 0.0);
    assert!(!go::is_spare(&g, P0, titan), "a small payoff does not make a good card spare");
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, de::CHARIOT);
    let (worth, bonus) = (sim_core::engine::tutors::card_worth(&g, P0, titan, false), de::discard_bonus(&g, P0, titan));
    assert!(bonus >= worth, "bonus {bonus} worth {worth}");
    assert!(go::is_spare(&g, P0, titan));
    assert!(!go::is_spare(&g, P0, ring), "a card worth more than the payoff stays");
    assert_eq!(go::gix_discards(&g, P0), [titan]);
}

#[test]
fn bone_shards_sacrifices_the_token_unless_a_card_is_spare() {
    // Bone Miser alone pays 30 for Grave Titan (worth 56): the token goes
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    let shards = hand(&mut g, P0, &["Bone Shards"])[0];
    let titan = hand(&mut g, P0, &["Grave Titan"])[0];
    let t = token(&mut g, P0, 1);
    assert!(!go::prefer_discard_but(&g, P0, Some(shards)));
    assert!(cast::additional_cost(&mut g, P0, shards, false).unwrap());
    assert!(g.player(P0).hand.contains(&titan) && !g.perm(t).on_bf, "the token was sacrificed, the Titan kept");
    // with the payoffs that pay for Grave Titan, the discard is preferred
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 7, false);
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, de::CHARIOT);
    perm(&mut g, P0, de::FEAST);
    let shards = hand(&mut g, P0, &["Bone Shards"])[0];
    let titan = hand(&mut g, P0, &["Grave Titan"])[0];
    let t = token(&mut g, P0, 1);
    assert!(go::prefer_discard_but(&g, P0, Some(shards)));
    assert!(cast::additional_cost(&mut g, P0, shards, false).unwrap());
    assert!(g.player(P0).gy.contains(&titan) && g.perm(t).on_bf, "the Titan was discarded, the token kept");
}

#[test]
fn pithing_needle_does_not_stop_bog_witch_but_a_revoker_does() {
    let name = |g: &mut Game, o: PlayerId, n: &str, w: &str| {
        let c = card(g, w);
        let m = perm(g, o, n);
        g.perm_mut(m).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
        m
    };
    let mut g = gix_table();
    let w = perm(&mut g, P0, WITCH);
    let cb = perm(&mut g, P0, CRYPT);
    assert!(!sim_core::cardcode::ability_locked(&g, w, P0));
    name(&mut g, P1, "Pithing Needle", WITCH);
    assert!(!sim_core::cardcode::ability_locked(&g, w, P0), "a mana ability: Needle does not stop it");
    name(&mut g, P1, "Pithing Needle", CRYPT);
    assert!(sim_core::cardcode::ability_locked(&g, cb, P0), "other cards are still stopped");
    name(&mut g, P1, "Phyrexian Revoker", WITCH);
    assert!(sim_core::cardcode::ability_locked(&g, w, P0), "Revoker has no mana-ability exception");
}

#[test]
fn abeyance_and_split_second_do_not_stop_bog_witchs_mana_ability() {
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    let cb = perm(&mut g, P0, CRYPT);
    // Abeyance: P0 can't activate abilities that aren't mana abilities this turn
    sim_core::engine::cast::lock_this_turn(&mut g, P0, sim_core::state::LockKind::InstSorcAbilities);
    assert!(sim_core::engine::cast::abilities_locked(&g, P0));
    assert!(!sim_core::cardcode::ability_locked(&g, w, P0), "a mana ability: Abeyance does not stop it");
    assert!(sim_core::cardcode::ability_locked(&g, cb, P0), "other abilities are stopped");
    // split second: a split-second spell on the stack
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    let cb = perm(&mut g, P0, CRYPT);
    let c = hand(&mut g, P1, &["Angel's Grace"])[0];
    let id = g.stack_pushes + 1;
    g.stack_pushes = id;
    g.stack.push(sim_core::state::StackItem {
        id,
        controller: P1,
        card: Some(c),
        ctx: Default::default(),
        zone: "hand",
        imp: 5.0,
        aff: vec![],
        generic: true,
        kind: sim_core::state::StackKind::Spell,
        name: "Angel's Grace".to_string(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    g.locks_used = true;
    assert!(sim_core::engine::cast::split_second_up(&g));
    assert!(!sim_core::cardcode::ability_locked(&g, w, P0), "a mana ability: split second does not stop it");
    assert!(sim_core::cardcode::ability_locked(&g, cb, P0), "other abilities are stopped");
}

#[test]
fn crewing_a_vehicle_counts_as_becoming_tapped_for_captain_america() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, "Captain America, Living Legend");
    let cop = perm(&mut g, P0, COPTER);
    let t = token(&mut g, P0, 1);
    crew(&mut g, P0);
    assert!(g.is_creature(cop), "the token crewed it");
    assert!(!g.perm(t).tapped, "its first tap this turn untapped it (Captain America, Living Legend)");
}
