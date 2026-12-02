//! Adversarial tests for the Gix discard engine, batch B (an independent reviewer's tests, not the author's): the channel
//! helper and the seven channel abilities, Gix's discard X and his draw trigger (L5), Mox Diamond at both sites, Cryptbreaker,
//! Zombie Infestation, Bog Witch, Smuggler's Copter, Bone Shards and Bitter Triumph.
//!
//! A test that passes stays and is named for what it protects. A test that exposes a defect carries
//! `#[ignore = "B defect: ..."]`; run them with `-- --ignored`. Probe hooks sit on Sol Ring and Mana Vault (cards with no
//! discard rules of their own) and write to a thread-local log. A `CardId` is a card DEFINITION: two Swamps are the same id.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, combat, turn, values, zones};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Opt, Src};
use sim_core::ids::CardId;
use sim_core::impls::discard_engine as de;
use sim_core::impls::gix_outlets as go;
use sim_core::state::Ctx;
use std::cell::RefCell;
use std::sync::Arc;

const PROBE: &str = "Sol Ring";
const KILLER: &str = "Mana Vault";
const NECRO: &str = "Necropotence";
const TERGRID: &str = "Tergrid, God of Fright // Tergrid's Lantern";
const GIX: &str = "Gix, Yawgmoth Praetor";
const CRYPT: &str = go::CRYPTBREAKER;
const COPTER: &str = go::COPTER;
const WITCH: &str = go::BOG_WITCH;
const INFEST: &str = go::INFESTATION;
const MISER: &str = de::BONE_MISER;
const FEAST: &str = de::FEAST;
const TAKENUMA: &str = "Takenuma, Abandoned Mire";
const BOSEIJU: &str = "Boseiju, Who Endures";
const OTAWARA: &str = "Otawara, Soaring City";
const SOKENZAN: &str = "Sokenzan, Crucible of Defiance";
const TANUKI: &str = "Greater Tanuki";
const TURTLE: &str = "Colossal Skyturtle";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// the permanent the KILLER probe destroys as a discard trigger resolves (a target that leaves before the effect)
    static VICTIM: RefCell<Option<sim_core::ids::PermId>> = const { RefCell::new(None) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn batches() -> Vec<String> {
    logged().into_iter().filter(|s| s.starts_with("batch ")).collect()
}

fn discards(name: &str) -> usize {
    logged().iter().filter(|s| s.starts_with(&format!("discard {name} "))).count()
}

/// logs the discarded card, how many lands of the discarder are untapped, and how many discard events are pending for it
fn probe_discard(g: &mut Game, _s: Src, q: PlayerId, c: CardId) -> Res {
    let untapped = g.player(q).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
    log(format!(
        "discard {} p{} untapped {} pending {} pool {}",
        g.db.get(c).name,
        q.0,
        untapped,
        g.player(q).discard_pending.len(),
        g.player(q).mana.total()
    ));
    Ok(())
}

fn probe_batch(_g: &mut Game, _s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    log(format!("batch {} p{}", cards.len(), q.0));
    Ok(())
}

/// destroys VICTIM as a discard trigger resolves
fn probe_kill(g: &mut Game, _s: Src, _q: PlayerId, _c: CardId) -> Res {
    if let Some(m) = VICTIM.with(|v| v.borrow_mut().take()) {
        zones::die(g, m, "destroy")?;
    }
    Ok(())
}

fn table_probe(keys: &[&str], seed: u64) -> Game {
    LOG.with(|l| l.borrow_mut().clear());
    VICTIM.with(|v| *v.borrow_mut() = None);
    let mut g = table_with(keys, seed, 40);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let c = r.card(&g.db, PROBE).unwrap();
    c.discard = Some(probe_discard);
    c.discard_batch = Some(probe_batch);
    r.card(&g.db, KILLER).unwrap().discard = Some(probe_kill);
    g.registry = Arc::new(r);
    g
}

fn gix_table() -> Game {
    let mut g = table_probe(&["gix", "sheoldred"], 7);
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
    }
    g
}

fn gix3_table() -> Game {
    let mut g = table_probe(&["gix", "sheoldred", "marchesa"], 7);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g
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

fn options(g: &mut Game, src: PermId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let c = g.perm(src).cd.unwrap();
    let f = g.registry.get(c).and_then(|i| i.options).expect("an options hook");
    f(g, src, p, post).unwrap()
}

fn perform(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

fn zombie(g: &mut Game, p: PlayerId, sick: bool) -> PermId {
    let spec = zones::Tokens { sick, types: vec!["zombie"], ..zones::Tokens::new(1, 2) };
    zones::make_tokens(g, p, spec).unwrap()[0]
}

fn zombie_tokens(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).token && values::has_type(g, m, "zombie")).count()
}

fn gy_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).gy.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

/// the card in p's hand is an exiled card p may play (it is in the hand list but is not a card of the hand)
fn mark_exiled(g: &mut Game, p: PlayerId, c: CardId) {
    g.player_mut(p).impulse.push(c);
}

fn needle_names(g: &mut Game, owner: PlayerId, name: &str) {
    let c = card(g, name);
    let n = perm(g, owner, "Pithing Needle");
    g.perm_mut(n).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
}

// ======================================================== 1. the channel helper
/// one channel ability: its land, the lands that pay for it, and a position where the AI offers it. Returns the game, the
/// land card in hand and the AI's hand option.
fn channel_case(name: &str) -> (Game, CardId, Vec<Opt>) {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    let sol = perm(&mut g, P0, PROBE);
    g.perm_mut(sol).tapped = true; // the probe is a mana rock: it must not pay for the channel
    match name {
        BOSEIJU => {
            lands(&mut g, P0, "Forest", 2, false);
            perm(&mut g, P1, "Smothering Tithe");
        }
        OTAWARA => {
            lands(&mut g, P0, "Island", 4, false);
            perm(&mut g, P1, "Sheoldred, the Apocalypse");
        }
        SOKENZAN => {
            lands(&mut g, P0, "Mountain", 6, false);
        }
        TANUKI => {
            lands(&mut g, P0, "Forest", 3, false);
        }
        TURTLE => {
            lands(&mut g, P0, "Island", 2, false);
            perm(&mut g, P1, "Sheoldred, the Apocalypse");
        }
        TAKENUMA => {
            lands(&mut g, P0, "Swamp", 5, false); // (the AI wants six lands counting the ones in hand)
            let titan = card(&g, "Grave Titan");
            g.player_mut(P0).gy.push(titan);
        }
        _ => unreachable!(),
    }
    let c = hand(&mut g, P0, &[name])[0];
    let f = g.registry.get(c).and_then(|i| i.hand_options).expect("a hand option");
    let mut o = f(&mut g, c, P0, Some(false)).unwrap();
    if name == TURTLE {
        o.retain(|x| x.label.contains("bounce"));
    }
    (g, c, o)
}

const CHANNELS: [&str; 6] = [BOSEIJU, OTAWARA, SOKENZAN, TANUKI, TURTLE, TAKENUMA];

#[test]
fn channel_pays_its_mana_before_the_discard_for_every_land() {
    for name in CHANNELS {
        let (mut g, c, o) = channel_case(name);
        assert_eq!(
            o.len(),
            1,
            "{name}: the AI offers the channel: {:?}",
            o.iter().map(|x| &x.label).collect::<Vec<_>>()
        );
        assert!(perform(&mut g, P0, &o[0]), "{name}");
        assert_eq!(discards(name), 1, "{name}: one discard event: {:?}", logged());
        let n = g.player(P0).lands.len();
        assert!(
            logged()
                .iter()
                .any(|s| s.starts_with(&format!("discard {name} ")) && !s.contains(&format!(" untapped {n} "))),
            "{name}: the mana was paid before the discard trigger resolved: {:?}",
            logged()
        );
        assert!(
            logged().iter().any(|s| s.starts_with(&format!("discard {name} ")) && s.contains(" pending 1 ")),
            "{name}: one discard_pending entry while the trigger resolves: {:?}",
            logged()
        );
        assert!(g.player(P0).gy.contains(&c) || g.player(P0).exile.contains(&c), "{name}");
    }
}

#[test]
fn channel_refuses_an_exiled_copy_held_in_the_hand_for_every_land() {
    for name in CHANNELS {
        let (mut g, c, o) = channel_case(name);
        mark_exiled(&mut g, P0, c);
        assert_eq!(o.len(), 1, "{name}");
        assert!(!perform(&mut g, P0, &o[0]), "{name}: an exiled card cannot be channelled");
        assert!(g.player(P0).hand.contains(&c), "{name}");
        assert!(!g.player(P0).gy.contains(&c) && !g.player(P0).exile.contains(&c), "{name}");
        assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped), "{name}: no mana was spent");
        assert!(logged().is_empty(), "{name}: {:?}", logged());
    }
}

#[test]
fn eiganjo_channel_pays_first_and_refuses_an_exiled_copy() {
    let setup = || {
        let mut g = gix_table();
        g.active = Some(P1);
        let sol = perm(&mut g, P0, PROBE);
        g.perm_mut(sol).tapped = true;
        lands(&mut g, P0, "Plains", 3, false);
        let a = perm(&mut g, P1, "Goldspan Dragon");
        let c = hand(&mut g, P0, &["Eiganjo, Seat of the Empire"])[0];
        (g, a, c)
    };
    let run = |g: &mut Game, a: PermId, c: CardId| {
        let f = g.registry.get(c).and_then(|i| i.hand_defend).expect("a hand defend hook");
        let (mut atk, mut assign) = (vec![a], vec![]);
        f(g, c, P0, P1, &mut atk, &mut assign).unwrap();
    };
    let (mut g, a, c) = setup();
    run(&mut g, a, c);
    assert_eq!(discards("Eiganjo, Seat of the Empire"), 1, "{:?}", logged());
    assert!(
        logged().iter().any(|s| !s.contains(" untapped 3 ")),
        "the mana was paid before the discard: {:?}",
        logged()
    );
    let (mut g, a, c) = setup();
    mark_exiled(&mut g, P0, c);
    run(&mut g, a, c);
    assert!(g.player(P0).hand.contains(&c) && logged().is_empty(), "an exiled Eiganjo is not channelled");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
fn channel_target_that_leaves_before_the_effect_is_skipped_but_the_cost_stays_paid() {
    // a Discard trigger (the KILLER probe) destroys the target after the discard, before the effect
    for name in [BOSEIJU, OTAWARA] {
        let (mut g, c, o) = channel_case(name);
        let vault = perm(&mut g, P0, KILLER);
        g.perm_mut(vault).tapped = true;
        let target = if name == BOSEIJU { "Smothering Tithe" } else { "Sheoldred, the Apocalypse" };
        let t = g.player(P1).perms.iter().copied().find(|&m| g.perm(m).name == target).unwrap();
        VICTIM.with(|v| *v.borrow_mut() = Some(t));
        assert!(perform(&mut g, P0, &o[0]), "{name}");
        assert!(!g.perm(t).on_bf, "{name}: gone");
        assert!(g.player(P0).gy.contains(&c), "{name}: the land was discarded as the cost");
        assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped || g.perm(l).cd == Some(c)), "{name}: paid");
    }
}

#[test]
fn takenuma_returns_a_creature_milled_by_its_own_ability() {
    // the graveyard is empty: the card to return is among the three milled
    let mut g = gix_table();
    g.active = Some(P0);
    let titan = card(&g, "Grave Titan");
    let swamp = card(&g, "Swamp");
    let lib = &mut g.player_mut(P0).library;
    lib.retain(|&c| c != titan);
    lib.push(swamp);
    lib.push(swamp);
    lib.push(titan); // the top of the library is the last card
    let c = hand(&mut g, P0, &[TAKENUMA])[0];
    sim_core::impls::yoshimaru_p7::takenuma_channel(&mut g, P0, c).unwrap();
    assert!(g.player(P0).hand.contains(&titan), "the milled Grave Titan came back: hand {:?}", g.player(P0).hand);
    assert!(g.player(P0).gy.contains(&c), "Takenuma itself is in the graveyard (a land: not returned)");
}

#[test]
fn takenuma_with_nothing_to_return_mills_three_and_does_not_panic() {
    let mut g = gix_table();
    g.active = Some(P0);
    lands(&mut g, P0, "Swamp", 4, false);
    let swamp = card(&g, "Swamp");
    g.player_mut(P0).library = vec![swamp; 10];
    let c = hand(&mut g, P0, &[TAKENUMA])[0];
    // the person's/AI's shared effect with no creature or planeswalker card anywhere: three milled, nothing returned
    sim_core::impls::yoshimaru_p7::takenuma_channel(&mut g, P0, c).unwrap();
    assert_eq!(g.player(P0).library.len(), 7);
    assert!(g.player(P0).hand.is_empty(), "the channelled Takenuma left the hand and nothing came back");
}

#[test]
fn takenuma_costs_one_less_for_each_legendary_creature() {
    let mut g = gix_table();
    assert_eq!(sim_core::impls::yoshimaru_p7::takenuma_cost(&g, P0), 3, "the generic part of {{3}}{{B}}");
    perm(&mut g, P0, GIX); // a legendary creature
    assert_eq!(sim_core::impls::yoshimaru_p7::takenuma_cost(&g, P0), 2);
    perm(&mut g, P0, "Sheoldred, the Apocalypse");
    assert_eq!(sim_core::impls::yoshimaru_p7::takenuma_cost(&g, P0), 1);
    perm(&mut g, P0, "Sheoldred, the Apocalypse");
    perm(&mut g, P0, "Tergrid, God of Fright // Tergrid's Lantern"); // not a creature
    let c = sim_core::impls::yoshimaru_p7::takenuma_cost(&g, P0);
    assert!(c <= 1, "never below the {{B}}: {c}");
}

// ======================================================== 2. Gix's discard X
fn gix_ready(top: &[&str]) -> (Game, PermId) {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    perm(&mut g, P0, PROBE);
    let gx = perm(&mut g, P0, GIX);
    lands(&mut g, P0, "Swamp", 7, false);
    let cs: Vec<CardId> = top.iter().map(|n| take(&mut g, P1, n)).collect();
    for &c in cs.iter().rev() {
        g.player_mut(P1).library.push(c);
    }
    (g, gx)
}

#[test]
fn gix_x_exiles_from_the_opponent_with_the_largest_library() {
    let mut g = gix3_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    let gx = perm(&mut g, P0, GIX);
    lands(&mut g, P0, "Swamp", 7, false);
    hand(&mut g, P0, &["Island", "Island"]);
    g.player_mut(P1).library.truncate(30);
    let (l1, l2) = (g.player(P1).library.len(), g.player(P2).library.len());
    assert!(l2 > l1);
    let o = options(&mut g, gx, P0, Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P2).library.len(), l2 - 2, "the opponent with the larger library lost two cards");
    assert_eq!(g.player(P1).library.len(), l1, "the other lost none");
}

#[test]
fn gix_x_skips_a_dead_opponent_with_the_biggest_library() {
    let mut g = gix3_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    let gx = perm(&mut g, P0, GIX);
    lands(&mut g, P0, "Swamp", 7, false);
    hand(&mut g, P0, &["Island", "Island"]);
    g.player_mut(P2).library.truncate(30);
    g.player_mut(P1).alive = false;
    let l2 = g.player(P2).library.len();
    let o = options(&mut g, gx, P0, Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P2).library.len(), l2 - 2);
}

#[test]
fn gix_x_is_not_offered_when_no_library_holds_x_cards() {
    let (mut g, gx) = gix_ready(&[]);
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    g.player_mut(P1).library.truncate(2);
    assert!(options(&mut g, gx, P0, Some(false)).is_empty(), "X = 3 with a library of 2");
}

#[test]
fn gix_x_is_never_offered_off_the_main_phase_or_when_it_cannot_pay() {
    let (mut g, gx) = gix_ready(&["Swamp", "Island", "Forest"]);
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    let sol = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).name == PROBE).unwrap();
    g.perm_mut(sol).tapped = true; // (a mana rock would pay the seventh mana)
    assert!(options(&mut g, gx, P0, None).is_empty(), "instant-speed window");
    assert!(options(&mut g, gx, P0, Some(true)).is_empty(), "second main phase");
    let l = g.player(P0).lands[0];
    g.perm_mut(l).tapped = true;
    assert!(options(&mut g, gx, P0, Some(false)).is_empty(), "six untapped lands: {{4}}{{B}}{{B}}{{B}} is seven");
}

#[test]
fn gix_x_one_land_only_even_when_three_lands_are_exiled_and_the_rest_are_not_playable_later() {
    let (mut g, gx) = gix_ready(&["Swamp", "Island", "Forest", "Island"]);
    hand(&mut g, P0, &["Island", "Island", "Swamp", "Swamp"]);
    let lands_before = g.player(P0).lands.len();
    let o = options(&mut g, gx, P0, Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).lands.len(), lands_before + 1);
    assert_eq!(g.player(P1).exile.len(), 3, "three stay exiled");
    // none of them is a card p may play later
    assert!(g.player(P0).impulse.is_empty() && g.player(P0).impulse_long.is_empty());
    assert!(g.player(P1).exile.iter().all(|c| !g.player(P0).hand.contains(c)));
}

#[test]
fn gix_x_free_spell_pays_its_additional_cost() {
    // "cast without paying its mana cost" does not skip an additional cost (CR 118.9a): Bitter Triumph's discard or 3 life
    let (mut g, gx) = gix_ready(&["Bitter Triumph", "Swamp", "Island"]);
    perm(&mut g, P1, "Sheoldred, the Apocalypse"); // a target
    hand(&mut g, P0, &["Island", "Island", "Swamp"]); // all discarded: nothing left to pay with
    let life = g.player(P0).life;
    let o = options(&mut g, gx, P0, Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    let tri = card(&g, "Bitter Triumph");
    assert!(g.player(P1).gy.contains(&tri), "it was cast and resolved: {:?}", gy_names(&g, P1));
    assert_eq!(g.player(P0).life, life - 3, "the 3 life of its additional cost");
}

#[test]
fn gix_x_does_not_point_a_free_removal_spell_at_its_own_creature() {
    let (mut g, gx) = gix_ready(&["Swords to Plowshares", "Swamp", "Island"]);
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    let o = options(&mut g, gx, P0, Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    assert!(g.perm(gx).on_bf, "Gix was not exiled by his own free Swords");
}

// ======================================================== 3. L5: Gix's draw
fn hit(g: &mut Game, p: PlayerId, a: PermId, d: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::CombatDamage, Call::CombatDamage { p, a, d, dmg: 2 }).unwrap();
}

#[test]
fn two_gix_of_different_controllers_each_trigger_for_their_own_opponents() {
    // P0's and P2's Gix. P1's creature hits P0: only P2's Gix cares (P0 is P2's opponent); P0's does not ("your opponents")
    let mut g = gix3_table();
    perm(&mut g, P0, GIX);
    let g2 = perm(&mut g, P2, GIX);
    let a = token(&mut g, P1, 2);
    let h1 = g.player(P1).hand.len();
    hit(&mut g, P1, a, P0);
    assert_eq!(g.player(P1).hand.len(), h1 + 1, "one draw, from P2's Gix");
    // P1's creature hits P2: only P0's Gix triggers
    let h1 = g.player(P1).hand.len();
    hit(&mut g, P1, a, P2);
    assert_eq!(g.player(P1).hand.len(), h1 + 1, "one draw, from P0's Gix");
    // P2's Gix gone: P1's creature hitting P0 draws nothing
    g.perm_mut(g2).on_bf = false;
    let h1 = g.player(P1).hand.len();
    hit(&mut g, P1, a, P0);
    assert_eq!(g.player(P1).hand.len(), h1);
}

#[test]
fn two_gix_under_one_controller_trigger_twice() {
    let mut g = gix3_table();
    let a1 = perm(&mut g, P0, GIX);
    let a2 = perm(&mut g, P0, GIX);
    let on = [a1, a2].iter().filter(|&&m| g.perm(m).on_bf).count();
    let a = token(&mut g, P0, 2);
    let h0 = g.player(P0).hand.len();
    hit(&mut g, P0, a, P1);
    assert_eq!(g.player(P0).hand.len(), h0 + on, "one draw for each Gix on the battlefield ({on})");
}

#[test]
fn gix_draw_one_creature_hitting_two_opponents_draws_for_each_hit() {
    let mut g = gix3_table();
    perm(&mut g, P0, GIX);
    let a = token(&mut g, P0, 2);
    let h0 = g.player(P0).hand.len();
    hit(&mut g, P0, a, P1);
    hit(&mut g, P0, a, P2);
    assert_eq!(g.player(P0).hand.len(), h0 + 2);
}

#[test]
fn gix_draw_ai_limits_are_life_over_10_and_library_over_10() {
    let mut g = gix3_table();
    perm(&mut g, P0, GIX);
    let a = token(&mut g, P0, 2);
    g.player_mut(P0).life = 11;
    let h0 = g.player(P0).hand.len();
    hit(&mut g, P0, a, P1);
    assert_eq!(g.player(P0).hand.len(), h0 + 1, "11 life pays");
    assert_eq!(g.player(P0).life, 10);
    hit(&mut g, P0, a, P1);
    assert_eq!(g.player(P0).hand.len(), h0 + 1, "10 life does not");
    g.player_mut(P0).life = 30;
    g.player_mut(P0).library.truncate(10);
    hit(&mut g, P0, a, P1);
    assert_eq!(g.player(P0).hand.len(), h0 + 1, "a library of 10 does not");
}

#[test]
fn gix_draw_a_dead_defender_or_dead_controller_gives_nothing() {
    let mut g = gix3_table();
    perm(&mut g, P0, GIX);
    let a = token(&mut g, P1, 2);
    g.player_mut(P2).alive = false;
    let h1 = g.player(P1).hand.len();
    hit(&mut g, P1, a, P2);
    assert_eq!(g.player(P1).hand.len(), h1, "damage to a player who is out of the game");
}

#[test]
fn gix_draw_a_person_who_controls_gix_is_given_the_trigger_window_not_the_question() {
    // Gix belongs to the person, the creature to an AI: the AI decides (no question to the person), and the draw is the AI's
    let mut g = gix3_table();
    perm(&mut g, P0, GIX);
    let a = token(&mut g, P1, 2);
    let h = person(&mut g, P0, |_, _| Some(0));
    let h1 = g.player(P1).hand.len();
    hit(&mut g, P1, a, P2);
    assert_eq!(g.player(P1).hand.len(), h1 + 1);
    assert!(questions(&h).iter().all(|q| !q.contains("pay 1 life")), "{:?}", questions(&h));
}

#[test]
fn gix_draw_double_strike_attacker_draws_for_each_strike() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Combat;
    perm(&mut g, P0, GIX);
    let ace = perm(&mut g, P0, "Fencing Ace"); // 1/1 double strike
    let _ = ace;
    let n = g.player(P0).hand.len();
    let life = g.player(P1).life;
    combat::combat(&mut g, P0).unwrap();
    let dealt = life - g.player(P1).life;
    // Gix (3/3) and the Ace attack; every connecting creature, and each of the Ace's two strikes, draws one
    let expected = if dealt >= 5 {
        3
    } else if dealt >= 2 {
        2
    } else {
        0
    };
    assert!(expected > 0, "the attack connected: {dealt}");
    assert_eq!(g.player(P0).hand.len(), n + expected, "dealt {dealt}");
}

// ======================================================== 4. Mox Diamond
#[test]
fn mox_diamond_discards_one_land_card_of_two_copies_when_one_is_an_exiled_card() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
    let sw = hand(&mut g, P0, &["Swamp", "Swamp"])[0]; // the same id twice
    mark_exiled(&mut g, P0, sw);
    cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).cd == Some(mox)), "the Mox is on the battlefield");
    assert_eq!(g.player(P0).hand.iter().filter(|&&c| c == sw).count(), 1, "one copy left in the hand");
    assert_eq!(g.player(P0).gy.iter().filter(|&&c| c == sw).count(), 1, "one in the graveyard");
    assert!(g.player(P0).impulse.contains(&sw), "the exiled copy is still playable");
}

#[test]
fn mox_diamond_with_necropotence_exiles_the_discarded_land() {
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).exile.contains(&sw) && !g.player(P0).gy.contains(&sw));
}

#[test]
fn mox_diamond_discards_a_land_creature_and_a_stealing_tergrid_takes_it() {
    let mut g = gix_table();
    perm(&mut g, P1, TERGRID);
    let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
    let arbor = hand(&mut g, P0, &["Dryad Arbor"])[0];
    let n = g.player(P1).lands.len();
    cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
    assert!(!g.player(P0).hand.contains(&arbor), "the land card was the one discarded");
    assert!(!g.player(P0).gy.contains(&arbor), "and Tergrid took it");
    assert!(g.player(P1).lands.len() > n || g.player(P1).perms.iter().any(|&m| g.perm(m).cd == Some(arbor)));
}

#[test]
fn mox_diamond_with_no_hooked_card_still_discards_and_records_the_turn() {
    let mut g = gix_table();
    g.hooks.clear();
    let mox = hand(&mut g, P0, &["Mox Diamond"])[0];
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    cast::cast_card(&mut g, P0, mox, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).gy.contains(&sw));
    assert_eq!(g.player(P0).discarded_turn, Some(g.turn_stamp()));
}

// ======================================================== 5. Cryptbreaker and Zombie Infestation
#[test]
#[ignore = "B defect: gix_discards calls every land card spare while fewer than 7 lands: Cryptbreaker discards the only land in hand"]
fn cryptbreaker_ai_never_throws_away_the_land_it_needs_for_a_zombie() {
    // two lands out, one land in hand, a hand of nothing else: {1}{B} for a 2/2 would leave it with no land drop at all
    let mut g = gix_table();
    let cb = perm(&mut g, P0, CRYPT);
    lands(&mut g, P0, "Swamp", 2, false);
    hand(&mut g, P0, &["Island"]);
    let o = options(&mut g, cb, P0, Some(false));
    assert!(
        o.iter().all(|x| !x.label.contains("discard: a Zombie")),
        "it would discard its only land card with two lands out"
    );
}

#[test]
#[ignore = "B defect: gix_discards calls every land card spare while fewer than 7 lands: Infestation discards both lands in hand"]
fn zombie_infestation_ai_never_throws_away_both_lands_when_short_of_lands() {
    let mut g = gix_table();
    let zi = perm(&mut g, P0, INFEST);
    lands(&mut g, P0, "Swamp", 2, false);
    hand(&mut g, P0, &["Island", "Swamp"]);
    assert!(options(&mut g, zi, P0, Some(false)).is_empty(), "two lands out and two lands in hand: keep them");
}

#[test]
#[ignore = "B defect: gix_discards: any positive discard_bonus makes a card spare, so a 1-point payoff pays for Grave Titan and Sheoldred"]
fn outlet_ai_with_a_small_payoff_out_does_not_throw_away_good_cards_for_a_zombie() {
    // Feast of Sanity pings 1: the design's own test is that the AI never discards good spells to make a 2/2
    let mut g = gix_table();
    let zi = perm(&mut g, P0, INFEST);
    perm(&mut g, P0, FEAST);
    lands(&mut g, P0, "Swamp", 6, false);
    hand(&mut g, P0, &["Grave Titan", "Sheoldred, the Apocalypse"]);
    assert!(options(&mut g, zi, P0, Some(false)).is_empty(), "Grave Titan and Sheoldred for a 2/2 and a 1-point ping");
}

#[test]
fn cryptbreaker_person_path_refuses_a_summoning_sick_cryptbreaker_and_an_empty_hand() {
    let mut g = gix_table();
    let cb = perm(&mut g, P0, CRYPT);
    g.perm_mut(cb).sick = true;
    hand(&mut g, P0, &["Island"]);
    pool(&mut g, P0, &[('B', 2)]);
    let h = person(&mut g, P0, |_, _| Some(0));
    let abil = sim_core::human::human::abilities_of(&mut g, P0, cb).unwrap();
    let k = abil.iter().position(|a| a.0.starts_with("{1}{B}, {T}, discard a card")).expect("listed");
    let sim_core::human::human::AbilityKind::Extra(f) = abil.into_iter().nth(k).unwrap().1 else { panic!() };
    let why = f(&mut g, P0, cb).unwrap();
    assert!(why.is_some_and(|w| w.contains("summoning sickness")));
    assert_eq!(pool_total(&g, P0), 2, "nothing was paid");
    assert!(g.player(P0).gy.is_empty() && questions(&h).is_empty());
}

#[test]
fn zombie_infestation_token_is_a_2_2_black_zombie() {
    let mut g = gix_table();
    let zi = perm(&mut g, P0, INFEST);
    let cs = hand(&mut g, P0, &["Island", "Swamp"]);
    assert!(go::infestation(&mut g, zi, P0, &cs).unwrap());
    let z = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).token).expect("a token");
    assert_eq!((g.perm(z).pow, g.perm(z).tgh), (2, 2));
    assert!(values::has_type(&g, z, "zombie"));
    assert!(sim_core::engine::chars::colors(&g, z).has('B'));
}

#[test]
fn cryptbreaker_draw_is_not_offered_to_the_ai_with_a_cryptbreaker_it_does_not_control() {
    let mut g = gix_table();
    g.active = Some(P1);
    let cb = perm(&mut g, P1, CRYPT);
    for _ in 0..3 {
        zombie(&mut g, P0, false);
    }
    assert!(options(&mut g, cb, P0, None).is_empty());
}

// ======================================================== 6. Bog Witch
#[test]
#[ignore = "B defect: Pithing Needle stops Bog Witch's mana ability (ability_locked has no mana-ability exception)"]
fn bog_witch_mana_ability_is_not_stopped_by_pithing_needle() {
    // Pithing Needle: "activated abilities of sources with the chosen name can't be activated unless they're mana abilities"
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    lands(&mut g, P0, "Swamp", 1, false);
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    needle_names(&mut g, P1, WITCH);
    assert!(go::witch_go(&mut g, w, P0, hs[0].0 as i64).unwrap(), "Bog Witch's ability is a mana ability");
}

#[test]
fn bog_witch_refuses_an_exiled_card_and_a_summoning_sick_witch() {
    let mut g = gix_table();
    let w = perm(&mut g, P0, WITCH);
    lands(&mut g, P0, "Swamp", 1, false);
    let ex = hand(&mut g, P0, &["Dark Ritual"])[0];
    mark_exiled(&mut g, P0, ex);
    assert!(!go::witch_go(&mut g, w, P0, ex.0 as i64).unwrap(), "the only card is an exiled one");
    assert!(g.player(P0).hand.contains(&ex) && !g.perm(w).tapped);
    let real = hand(&mut g, P0, &["Island"])[0];
    g.perm_mut(w).sick = true;
    assert!(!go::witch_go(&mut g, w, P0, real.0 as i64).unwrap(), "summoning sick");
    g.perm_mut(w).sick = false;
    assert!(go::witch_go(&mut g, w, P0, ex.0 as i64).unwrap());
    assert!(g.player(P0).gy.contains(&real), "an exiled card named by `arg` is not taken: the real card goes");
    assert!(g.player(P0).hand.contains(&ex));
}

#[test]
fn bog_witch_person_path_refuses_a_summoning_sick_witch() {
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    g.perm_mut(w).sick = true;
    hand(&mut g, P0, &["Dark Ritual"]);
    pool(&mut g, P0, &[('B', 1)]);
    person(&mut g, P0, |_, _| Some(0));
    let abil = sim_core::human::human::abilities_of(&mut g, P0, w).unwrap();
    let k = abil.iter().position(|a| a.0.starts_with("{B}, {T}, discard a card")).expect("listed");
    let sim_core::human::human::AbilityKind::Extra(f) = abil.into_iter().nth(k).unwrap().1 else { panic!() };
    let why = f(&mut g, P0, w).unwrap();
    assert!(why.is_some_and(|w| w.contains("summoning sickness")));
    assert_eq!(pool_text(&g, P0), "{B}");
}

#[test]
fn bog_witch_mana_empties_at_the_end_of_the_step() {
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    lands(&mut g, P0, "Swamp", 1, false);
    let hs = hand(&mut g, P0, &["Dark Ritual"]);
    assert!(go::witch_go(&mut g, w, P0, hs[0].0 as i64).unwrap());
    assert_eq!(g.player(P0).mana.total(), 3);
    turn::end_step_pools(&mut g);
    assert_eq!(g.player(P0).mana.total(), 0, "unspent mana empties");
}

#[test]
fn bog_witch_alone_makes_no_mana_for_the_planner() {
    let mut g = gix_table();
    perm(&mut g, P0, WITCH);
    assert!(!sim_core::engine::mana::can_pay(&g, P0, 0, "B", false));
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 0);
}

#[test]
fn bog_witch_ai_does_not_discard_for_mana_it_cannot_use_when_the_b_payment_eats_the_only_blue_source() {
    // Watery Grave is the only land that makes {B} and the only one that makes {U}: paying the Witch's {B} with it leaves
    // {B}{B}{B} and a Mountain, which cannot cast {2}{U}
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    lands(&mut g, P0, "Watery Grave", 1, false);
    lands(&mut g, P0, "Mountain", 1, false);
    hand(&mut g, P0, &["Dark Ritual", "Divination"]); // Divination {2}{U}
    let o = options(&mut g, w, P0, Some(false));
    if let Some(opt) = o.first() {
        // it activates: afterwards the Divination must really be castable
        assert!(perform(&mut g, P0, opt));
        let div = card(&g, "Divination");
        assert!(sim_core::engine::mana::can_pay(&g, P0, 2, "U", false), "the Divination is castable now: {div:?}");
    }
}

// ======================================================== 7. Smuggler's Copter
#[test]
fn copter_is_not_crewed_by_a_tapped_creature() {
    let mut g = gix_table();
    g.active = Some(P0);
    let cop = perm(&mut g, P0, COPTER);
    let t = token(&mut g, P0, 2);
    g.perm_mut(t).tapped = true;
    sim_core::engine::hooks::fire_trigger(&mut g, Event::Crew, Call::Player { p: P0 }).unwrap();
    assert!(!g.is_creature(cop));
}

#[test]
#[ignore = "B defect: Copter discards a card although none was drawn (empty library)"]
fn copter_loot_with_an_empty_library_discards_nothing() {
    // a person may loot with an empty library: no card is drawn, so "if you do, discard a card" does not happen
    let mut g = gix_table();
    g.active = Some(P0);
    let cop = perm(&mut g, P0, COPTER);
    hand(&mut g, P0, &["Dark Ritual", "Island"]);
    g.player_mut(P0).library.clear();
    person(&mut g, P0, |_, _| Some(0));
    sim_core::engine::hooks::fire_trigger(&mut g, Event::Attack, Call::Attack { p: P0, atk: vec![cop], d: P1 })
        .unwrap();
    assert_eq!(g.player(P0).hand.len(), 2, "nothing drawn, nothing discarded");
    assert!(g.player(P0).gy.is_empty());
}

#[test]
fn copter_loot_is_one_discard_event_and_never_takes_an_exiled_card() {
    let mut g = gix_table();
    g.active = Some(P0);
    perm(&mut g, P0, PROBE);
    let cop = perm(&mut g, P0, COPTER);
    let ex = hand(&mut g, P0, &["Dark Ritual"])[0];
    mark_exiled(&mut g, P0, ex);
    sim_core::engine::hooks::fire_trigger(&mut g, Event::Attack, Call::Attack { p: P0, atk: vec![cop], d: P1 })
        .unwrap();
    assert!(g.player(P0).hand.contains(&ex), "the exiled card stays");
    assert_eq!(batches(), ["batch 1 p0"]);
}

// ======================================================== 8. Bone Shards and Bitter Triumph
#[test]
#[ignore = "B defect: prefer_discard_but: with a payoff out Bone Shards discards Grave Titan to keep a 1/1 token"]
fn bone_shards_ai_does_not_discard_its_best_card_to_save_a_token() {
    // Bone Miser out: the AI prefers the discard to the sacrifice; with a 1/1 token and Grave Titan as the spare card, it
    // should sacrifice the token
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    let shards = hand(&mut g, P0, &["Bone Shards"])[0];
    let titan = hand(&mut g, P0, &["Grave Titan"])[0];
    let t = token(&mut g, P0, 1);
    assert!(cast::additional_cost(&mut g, P0, shards, false).unwrap());
    assert!(g.player(P0).hand.contains(&titan), "Grave Titan was kept");
    assert!(!g.perm(t).on_bf, "the token was sacrificed");
}

#[test]
fn bitter_triumph_ai_pays_life_when_the_only_other_card_is_an_exiled_one() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    lands(&mut g, P0, "Swamp", 2, false);
    perm(&mut g, P0, FEAST);
    g.player_mut(P0).life = 30;
    let tr = hand(&mut g, P0, &["Bitter Triumph"])[0];
    let ex = hand(&mut g, P0, &["Dark Ritual"])[0];
    mark_exiled(&mut g, P0, ex);
    let victim = perm(&mut g, P1, "Sheoldred, the Apocalypse");
    let ctx = Ctx { target: Some(victim), ..Ctx::default() };
    assert!(sim_core::ai::brain::do_cast_with(&mut g, P0, tr, None, ctx).unwrap());
    assert!(g.player(P0).hand.contains(&ex), "the exiled card was not discarded");
    assert_eq!(g.player(P0).life, 27, "3 life paid: nothing was discarded");
}

#[test]
fn bone_shards_ai_can_be_paid_by_a_discard_when_there_is_no_creature() {
    let mut g = gix_table();
    let shards = hand(&mut g, P0, &["Bone Shards"])[0];
    let spare = hand(&mut g, P0, &["Island"])[0];
    assert!(cast::additional_cost(&mut g, P0, shards, true).unwrap(), "payable by the discard");
    assert!(cast::additional_cost(&mut g, P0, shards, false).unwrap());
    assert!(g.player(P0).gy.contains(&spare));
}

// ======================================================== 9. other decks
#[test]
fn marvin_lists_cryptbreakers_and_bog_witchs_person_abilities() {
    let mut g = gix_table();
    let marvin = perm(&mut g, P0, "Marvin, Murderous Mimic");
    perm(&mut g, P0, CRYPT);
    perm(&mut g, P0, WITCH);
    person(&mut g, P0, |_, _| Some(0));
    let labels: Vec<String> =
        sim_core::human::human::abilities_of(&mut g, P0, marvin).unwrap().into_iter().map(|a| a.0).collect();
    assert!(labels.iter().any(|l| l.contains("discard a card: add {B}{B}{B}")), "{labels:?}");
    assert!(labels.iter().any(|l| l.contains("Tap three untapped Zombies")), "{labels:?}");
}

#[test]
fn a_game_with_no_gix_card_in_it_is_unchanged_by_channelling_a_land() {
    // a deck that plays Boseiju and none of the payoffs: the channel discards the land to the graveyard
    let mut g = table_probe(&["trostani", "sheoldred"], 7);
    g.active = Some(P0);
    g.player_mut(P0).hand.clear();
    lands(&mut g, P0, "Forest", 2, false);
    perm(&mut g, P1, "Smothering Tithe");
    let c = hand(&mut g, P0, &[BOSEIJU])[0];
    let f = g.registry.get(c).and_then(|i| i.hand_options).unwrap();
    let o = f(&mut g, c, P0, Some(false)).unwrap();
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert!(g.player(P0).gy.contains(&c));
}

#[test]
fn bone_shards_and_bitter_triumph_pay_their_mana_before_the_discard() {
    for card_name in ["Bone Shards", "Bitter Triumph"] {
        let mut g = gix_table();
        g.active = Some(P0);
        g.step = sim_core::state::Step::Main1;
        let sol = perm(&mut g, P0, PROBE);
        g.perm_mut(sol).tapped = true;
        perm(&mut g, P0, FEAST);
        lands(&mut g, P0, "Swamp", 2, false);
        let c = hand(&mut g, P0, &[card_name])[0];
        hand(&mut g, P0, &["Dark Ritual"]);
        let victim = perm(&mut g, P1, "Sheoldred, the Apocalypse");
        let ctx = Ctx { target: Some(victim), ..Ctx::default() };
        assert!(sim_core::ai::brain::do_cast_with(&mut g, P0, c, None, ctx).unwrap(), "{card_name}");
        assert_eq!(discards("Dark Ritual"), 1, "{card_name}: {:?}", logged());
        assert!(
            logged().iter().any(|s| s.starts_with("discard Dark Ritual ") && !s.contains(" untapped 2 ")),
            "{card_name}: the mana was paid before the discard: {:?}",
            logged()
        );
    }
}

#[test]
fn bitter_triumph_ai_discards_exactly_one_card_with_several_to_spare() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = sim_core::state::Step::Main1;
    perm(&mut g, P0, PROBE);
    perm(&mut g, P0, FEAST);
    lands(&mut g, P0, "Swamp", 2, false);
    let c = hand(&mut g, P0, &["Bitter Triumph"])[0];
    hand(&mut g, P0, &["Dark Ritual", "Island", "Counterspell"]);
    let victim = perm(&mut g, P1, "Sheoldred, the Apocalypse");
    let ctx = Ctx { target: Some(victim), ..Ctx::default() };
    assert!(sim_core::ai::brain::do_cast_with(&mut g, P0, c, None, ctx).unwrap());
    assert_eq!(g.player(P0).hand.len(), 2, "one of the three spare cards went: {:?}", gy_names(&g, P0));
    assert_eq!(batches(), ["batch 1 p0"]);
}

#[test]
fn zombie_infestation_discards_two_copies_of_one_card() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let zi = perm(&mut g, P0, INFEST);
    lands(&mut g, P0, "Swamp", 7, false);
    hand(&mut g, P0, &["Island", "Island", "Swamp"]);
    let o = options(&mut g, zi, P0, Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).hand.len(), 1);
    assert_eq!(batches(), ["batch 2 p0"]);
    assert_eq!(zombie_tokens(&g, P0), 1);
}

#[test]
fn every_new_person_path_accepts_no() {
    // Infestation: cancelling the second card discards nothing
    let mut g = gix_table();
    let zi = perm(&mut g, P0, INFEST);
    hand(&mut g, P0, &["Island", "Swamp"]);
    let n = std::sync::atomic::AtomicUsize::new(0);
    person(
        &mut g,
        P0,
        move |_, _| if n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 { Some(0) } else { None },
    );
    let abil = sim_core::human::human::abilities_of(&mut g, P0, zi).unwrap();
    let sim_core::human::human::AbilityKind::Extra(f) = abil.into_iter().next().unwrap().1 else { panic!() };
    assert!(f(&mut g, P0, zi).unwrap().is_none());
    assert_eq!(g.player(P0).hand.len(), 2);
    assert_eq!(zombie_tokens(&g, P0), 0);
    // Cryptbreaker's token and Bog Witch: cancelling the card pays nothing and taps nothing
    let mut g = gix_table();
    g.active = Some(P0);
    let cb = perm(&mut g, P0, CRYPT);
    let w = perm(&mut g, P0, WITCH);
    hand(&mut g, P0, &["Island"]);
    pool(&mut g, P0, &[('B', 3)]);
    person(&mut g, P0, |_, _| None);
    for m in [cb, w] {
        let abil = sim_core::human::human::abilities_of(&mut g, P0, m).unwrap();
        let k = abil.iter().position(|a| a.0.contains("discard a card")).expect("listed");
        let sim_core::human::human::AbilityKind::Extra(f) = abil.into_iter().nth(k).unwrap().1 else { panic!() };
        assert!(f(&mut g, P0, m).unwrap().is_none());
        assert!(!g.perm(m).tapped, "{}", g.perm(m).name);
    }
    assert_eq!(pool_total(&g, P0), 3);
    assert_eq!(g.player(P0).hand.len(), 1);
}

#[test]
fn bog_witch_person_mana_empties_at_the_end_of_the_step_too() {
    let mut g = gix_table();
    g.active = Some(P0);
    let w = perm(&mut g, P0, WITCH);
    hand(&mut g, P0, &["Dark Ritual"]);
    pool(&mut g, P0, &[('B', 1)]);
    person(&mut g, P0, |_, _| Some(0));
    let abil = sim_core::human::human::abilities_of(&mut g, P0, w).unwrap();
    let k = abil.iter().position(|a| a.0.contains("discard a card")).unwrap();
    let sim_core::human::human::AbilityKind::Extra(f) = abil.into_iter().nth(k).unwrap().1 else { panic!() };
    assert!(f(&mut g, P0, w).unwrap().is_none());
    assert_eq!(pool_text(&g, P0), "{B}{B}{B}");
    sim_core::human::mana::empty_pools(&mut g);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn skyturtle_regrow_channel_is_one_discard_event_and_refuses_an_exiled_copy() {
    let setup = || {
        let mut g = gix_table();
        g.active = Some(P0);
        g.step = sim_core::state::Step::Main1;
        let sol = perm(&mut g, P0, PROBE);
        g.perm_mut(sol).tapped = true;
        lands(&mut g, P0, "Forest", 3, false);
        let titan = card(&g, "Grave Titan");
        g.player_mut(P0).gy.push(titan);
        let c = hand(&mut g, P0, &[TURTLE])[0];
        (g, c, titan)
    };
    let go_regrow = sim_core::impls::t6_legends2::turtle_regrow_go;
    let (mut g, c, titan) = setup();
    assert!(go_regrow(&mut g, P0, titan.0 as i64).unwrap());
    assert_eq!(discards(TURTLE), 1, "{:?}", logged());
    assert!(logged().iter().any(|s| s.starts_with("discard Colossal Skyturtle") && !s.contains(" untapped 3 ")));
    assert!(g.player(P0).hand.contains(&titan) && g.player(P0).gy.contains(&c));
    let (mut g, c, titan) = setup();
    mark_exiled(&mut g, P0, c);
    assert!(!go_regrow(&mut g, P0, titan.0 as i64).unwrap(), "an exiled Skyturtle cannot be channelled");
    assert!(g.player(P0).gy.contains(&titan) && !g.player(P0).gy.contains(&c));
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
}
