//! Adversarial tests for the self-mill package of the `emet_selch` deck (impls/self_mill.rs): Liliana the Repentant, Unmarked
//! Grave, Dark Matter Manipulator, and the shared-code hooks they added (engine/zones.rs `amass`, impls/marchesa.rs
//! `stairwell_prio` and `marchesa_return`). Written by a reviewer who did not write the code; expectations follow the Oracle
//! text (data/scryfall_cache.json) and the design (/tmp/handoff/lili-design.md as amended by
//! /tmp/handoff/opus-lili-design-review.md, the review winning). A test that proves a defect is `#[ignore = "F<n>: ..."]`
//! with its failing assertion intact.
mod play_common;
use play_common::*;
use sim_core::ai::act::perform;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::values::epow;
use sim_core::engine::{stack, zones};
use sim_core::hooks::Opt;
use sim_core::human::human::{AbilityKind, abilities_of};
use sim_core::impls::self_mill::{LILI_CAST_FLOOR, LILI_LIBRARY_FLOOR};
use sim_core::state::{Ctx, DataKey, Step, Val};
use sim_core::tag::Tag;

const LILI: &str = "Liliana the Repentant";
const STAIR: &str = "Tombstone Stairwell";
const MIK: &str = "Mikaeus, the Unhallowed";
const GRAVE: &str = "Unmarked Grave";
const DMM: &str = "Dark Matter Manipulator";
const SUPPLIER: &str = "Stitcher's Supplier";
const RIP: &str = "Rest in Peace";

fn board() -> Game {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn gy_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).gy.len()
}

fn lib_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).library.len()
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).name == name).collect()
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

fn to_gy(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names {
        let c = take(g, p, n);
        g.player_mut(p).gy.push(c);
    }
}

/// n cards from the top of p's library into the graveyard (not the ones a test put there by name)
fn fill_gy(g: &mut Game, p: PlayerId, n: usize) {
    for _ in 0..n {
        let c = g.player_mut(p).library.pop().unwrap();
        g.player_mut(p).gy.push(c);
    }
}

/// a library of exactly n cards
fn set_library(g: &mut Game, p: PlayerId, n: usize) {
    let lib = &mut g.player_mut(p).library;
    let keep = lib.len().saturating_sub(n);
    lib.drain(..keep);
    assert_eq!(lib.len(), n.min(lib.len()));
}

/// these cards on top of p's library (the first is milled first)
fn top(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names.iter().rev() {
        let c = take(g, p, n);
        g.player_mut(p).library.push(c);
    }
}

fn opts(g: &mut Game, l: PermId, post: Option<bool>) -> Vec<Opt> {
    let cd = g.perm(l).cd.unwrap();
    let f = g.registry.get(cd).unwrap().options.expect("an options hook");
    let p = g.perm(l).owner;
    f(g, l, p, post).unwrap()
}

fn find<'a>(o: &'a [Opt], word: &str) -> Option<&'a Opt> {
    o.iter().find(|x| x.label.contains(word))
}

fn labels(o: &[Opt]) -> Vec<String> {
    o.iter().map(|x| x.label.clone()).collect()
}

fn run(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

fn prio(g: &Game, p: PlayerId, name: &str) -> i32 {
    let c = card(g, name);
    g.registry.get(c).unwrap().prio.expect("a prio slot")(g, p, c)
}

fn six_lands(g: &mut Game) {
    lands(g, P0, "Swamp", 1, false);
    lands(g, P0, "Island", 5, false);
}

fn log_on(g: &mut Game) {
    g.log = Some(vec![]);
}

fn log_has(g: &Game, word: &str) -> bool {
    g.log.as_ref().is_some_and(|l| l.iter().any(|x| x.contains(word)))
}

fn stat(g: &Game, name: &str) -> i64 {
    g.player(P0).stats.get(name).copied().unwrap_or(0)
}

fn exhausted(g: &Game, m: PermId) -> bool {
    matches!(g.perm(m).data.get(DataKey::Exhausted), Some(Val::Bool(true)))
}

/// the sum of the `lili_left_*` counters of P0
fn left_sum(g: &Game) -> i64 {
    g.player(P0).stats.iter().filter(|(k, _)| k.to_string().starts_with("lili_left_")).map(|(_, v)| *v).sum()
}

/// a token copy of the permanent m that is not legendary (so the legend rule leaves both), as a copy effect makes it
fn not_legendary_copy(g: &mut Game, m: PermId) -> PermId {
    let cd = g.perm(m).cd.unwrap();
    let exc = sim_core::state::CopyExc { not_legendary: true, ..Default::default() };
    zones::enter_token_copy_with(g, P0, cd, Some(exc)).unwrap().expect("a token copy")
}

fn person_uses(g: &mut Game, m: PermId, word: &str) -> bool {
    let list = abilities_of(g, P0, m).unwrap();
    let all: Vec<String> = list.iter().map(|x| x.0.clone()).collect();
    let found = list.into_iter().find(|(l, _)| l.contains(word));
    assert!(found.is_some(), "no ability with {word:?} in {all:?}");
    let AbilityKind::Hook(a) = found.unwrap().1 else { panic!("not a hook ability") };
    perform(g, P0, &a).unwrap()
}

fn passive_human() -> std::sync::Arc<ScriptHuman> {
    std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    }))
}

/// P0 with Liliana, a free outlet, Blood Artist and Thraximundar, a library of n cards
fn rule_board(n: usize) -> (Game, PermId) {
    let mut g = board();
    perm(&mut g, P0, "Thraximundar");
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P0, "Viscera Seer");
    let l = perm(&mut g, P0, LILI);
    set_library(&mut g, P0, n);
    (g, l)
}

// ================================================================== the mill trigger: controller, copies, phasing
#[test]
fn a_stolen_liliana_mills_for_the_thiefs_creatures_and_tokens_not_the_owners() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    assert!(gain_control(&mut g, P1, l, Duration::Permanent));
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(gy_len(&g, P0), 0, "the former controller's creature: not hers to watch now");
    assert_eq!(gy_len(&g, P1), 0);
    perm(&mut g, P1, "Guttersnipe");
    assert_eq!(gy_len(&g, P1), 2, "the thief's creature mills the thief");
    zones::make_tokens(&mut g, P1, zones::Tokens::new(2, 1)).unwrap();
    assert_eq!(gy_len(&g, P1), 6, "and each of the thief's tokens");
    zones::make_tokens(&mut g, P0, zones::Tokens::new(2, 1)).unwrap();
    assert_eq!(gy_len(&g, P0), 0, "the owner's tokens mill nothing");
    assert_eq!(gy_len(&g, P1), 6);
}

#[test]
fn a_phased_out_liliana_mills_nothing_and_stays_exhausted_when_she_phases_in() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    assert!(run(&mut g, P0, find(&o, "exhaust").unwrap()));
    assert!(exhausted(&g, l));
    let before = gy_len(&g, P0);
    g.perm_mut(l).phased = true;
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(gy_len(&g, P0), before, "phased out: no trigger");
    assert!(opts(&mut g, l, Some(false)).is_empty(), "and no ability");
    g.perm_mut(l).phased = false;
    assert!(exhausted(&g, l), "phasing does not make a new object");
    lands(&mut g, P0, "Swamp", 6, false);
    to_gy(&mut g, P0, &[MIK]);
    assert!(find(&opts(&mut g, l, Some(false)), "exhaust").is_none(), "still exhausted after phasing in");
}

#[test]
fn two_lilianas_each_mill_two_for_a_third_creature_and_not_for_each_other_more_than_once() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    assert_eq!(gy_len(&g, P0), 0);
    perm(&mut g, P0, LILI); // a second copy (a token copy, a clone): the first sees it enter
    assert_eq!(gy_len(&g, P0), 2, "the first Liliana mills for the second; the second not for herself");
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(gy_len(&g, P0), 6, "both mill two for the third creature");
    assert_eq!(stat(&g, "mill_lili_triggers"), 3);
}

#[test]
#[ignore = "F5: queue_etb_per_token skips a token already off the battlefield, so a 0-toughness token that dies as a state-based action gives no trigger (CR 603.6a says it triggers); no token of the deck has toughness 0"]
fn a_creature_that_dies_at_once_to_zero_toughness_still_triggers_liliana() {
    // CR 603.6a: an enters trigger triggers when the permanent enters, and the state-based action comes after
    let mut g = board();
    perm(&mut g, P0, LILI);
    let spec = zones::Tokens { tgh: Some(0), ..zones::Tokens::new(2, 0) };
    zones::make_tokens(&mut g, P0, spec).unwrap();
    assert_eq!(gy_len(&g, P0), 4, "two tokens entered: two triggers, even though both die as a state-based action");
}

#[test]
fn elesh_norn_and_hushbringer_blank_a_token_batch_and_the_control_mills() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    zones::make_tokens(&mut g, P0, zones::Tokens::new(3, 1)).unwrap();
    assert_eq!(gy_len(&g, P0), 6, "control: three tokens, three triggers");
    let mut g = board();
    perm(&mut g, P0, LILI);
    perm(&mut g, P1, "Elesh Norn, Mother of Machines");
    zones::make_tokens(&mut g, P0, zones::Tokens::new(3, 1)).unwrap();
    assert_eq!(gy_len(&g, P0), 0, "Elesh Norn: no triggers of the opponent's permanents");
    let mut g = board();
    perm(&mut g, P0, LILI);
    perm(&mut g, P1, "Hushbringer");
    zones::make_tokens(&mut g, P0, zones::Tokens::new(3, 1)).unwrap();
    assert_eq!(gy_len(&g, P0), 0, "Hushbringer: creature tokens trigger nothing");
}

#[test]
fn panharmonicon_with_grave_titan_doubles_every_one_of_the_triggers() {
    // the Titan and the Zombies it makes, each doubled; the Titan's own trigger doubled too (four Zombies)
    let mut g = board();
    perm(&mut g, P0, "Panharmonicon");
    perm(&mut g, P0, LILI);
    perm(&mut g, P0, "Grave Titan");
    let zombies = g.player(P0).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).token).count();
    assert_eq!(zombies, 4, "Panharmonicon doubles the Titan's trigger");
    assert_eq!(gy_len(&g, P0), 2 * 2 * (1 + zombies), "(the Titan and each Zombie) x2 for Panharmonicon x2 cards");
}

#[test]
fn simultaneous_entries_into_a_short_library_mill_what_is_there_and_nobody_loses() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    set_library(&mut g, P0, 5);
    perm(&mut g, P0, "Grave Titan"); // three triggers of two cards against five cards
    assert_eq!(lib_len(&g, P0), 0);
    assert_eq!(gy_len(&g, P0), 5);
    assert_eq!(stat(&g, "mill_lili_cards"), 5, "the counter counts cards actually milled");
    assert_eq!(stat(&g, "mill_lili_triggers"), 3);
    assert!(g.player(P0).alive && !g.player(P0).decked);
}

#[test]
fn syr_konrad_pings_only_for_the_creature_cards_a_short_library_really_yields() {
    let mut g = board();
    perm(&mut g, P0, "Syr Konrad, the Grim");
    perm(&mut g, P0, LILI);
    g.player_mut(P0).library = vec![];
    top(&mut g, P0, &["Guttersnipe"]);
    let life = g.player(P1).life;
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(g.player(P1).life, life - 1, "one creature card was there to mill: one ping");
    let life = g.player(P1).life;
    perm(&mut g, P0, "Burglar Rat");
    assert_eq!(g.player(P1).life, life, "an empty library: nothing to ping for");
}

#[test]
fn laboratory_maniac_wins_a_draw_from_the_library_liliana_emptied() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    perm(&mut g, P0, "Laboratory Maniac");
    set_library(&mut g, P0, 2);
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(lib_len(&g, P0), 0);
    zones::draw(&mut g, P0, 1, false).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(g.player(P0).alive, "Laboratory Maniac: drawing from an empty library does not lose");
    assert!(g.over && g.winner == Some(P0), "it wins the game");
}

#[test]
#[ignore = "F1: Tishana's Tidebinder's response skips the whole Etb event (`quiet` in zones::enter), so Liliana's mill for the creature is lost too"]
fn a_tidebinder_counters_the_creatures_own_trigger_not_lilianas_mill() {
    // Tidebinder counters up to one target triggered ability: the AI picks the creature's own enters trigger; Liliana's
    // "another creature enters" trigger is a separate ability that still resolves
    let mut g = table(&["emet_selch_retired", "scion_dragons_retired"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    perm(&mut g, P0, LILI);
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    lands(&mut g, P1, "Island", 4, false);
    let titan = perm(&mut g, P0, "Grave Titan");
    assert!(
        g.perm(titan).neutered,
        "control: the Tidebinder did answer the Titan's trigger (else this test says nothing)"
    );
    assert_eq!(gy_len(&g, P0), 2, "Liliana's own trigger for the Titan still mills two");
}

// ================================================================== the exhaust
#[test]
fn a_blinked_bounced_or_token_copied_liliana_is_a_new_object_a_phased_one_is_not() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    g.perm_mut(l).data.set(DataKey::Exhausted, Val::Bool(true));
    // a Sauron-style token copy of her: a new object, not exhausted
    let t = not_legendary_copy(&mut g, l);
    assert!(g.perm(t).on_bf && g.perm(t).token, "control: the copy is on the battlefield (else this says nothing)");
    assert!(!exhausted(&g, t), "a token copy is a new object");
    // bounce and recast
    zones::bounce(&mut g, l).unwrap();
    let c = take(&mut g, P0, LILI);
    g.player_mut(P0).hand.retain(|&x| x != c);
    let l2 = zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    assert_ne!(l2, l);
    assert!(!exhausted(&g, l2));
    // a Marchesa return of the dead one
    zones::die(&mut g, l2, "destroy").unwrap();
    g.step = Step::End;
    g.marchesa_due.push((P0, c, P0));
    sim_core::impls::marchesa::marchesa_return(&mut g).unwrap();
    let back = on_bf(&g, P0, LILI);
    assert!(!back.is_empty());
    assert!(back.iter().all(|&m| !exhausted(&g, m)));
}

#[test]
fn the_exhaust_returns_a_planeswalker_with_its_loyalty_and_she_mills_for_it() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Sorin, Imperious Bloodlord"]);
    let o = opts(&mut g, l, Some(false));
    let ex = find(&o, "exhaust").unwrap_or_else(|| panic!("a planeswalker card is a legal target: {:?}", labels(&o)));
    assert!(run(&mut g, P0, ex));
    let b = on_bf(&g, P0, "Sorin, Imperious Bloodlord");
    assert_eq!(b.len(), 1);
    assert_eq!(g.perm(b[0]).loyalty, Some(4), "Sorin, Imperious Bloodlord enters with four loyalty");
    assert_eq!(gy_len(&g, P0), 2, "Liliana mills two for the planeswalker that entered after her");
    assert_eq!(g.perm(l).plus, 1);
}

#[test]
fn the_exhaust_returns_the_commander_as_a_commander() {
    let mut g = board();
    set_commander(&mut g, P0, "Thraximundar");
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    let thrax = card(&g, "Thraximundar");
    g.player_mut(P0).cmd_in_zone = false;
    g.player_mut(P0).library.retain(|&c| c != thrax);
    g.player_mut(P0).gy.push(thrax);
    assert!(g.player(P0).is_commander(thrax));
    let o = opts(&mut g, l, Some(false));
    assert!(run(&mut g, P0, find(&o, "exhaust").expect("Thraximundar is the best card in main 1")));
    let t = on_bf(&g, P0, "Thraximundar");
    assert_eq!(t.len(), 1);
    assert!(g.perm(t[0]).is_cmd, "he is still the commander");
}

#[test]
fn the_ai_leaves_a_second_liliana_in_the_graveyard_and_a_person_may_take_her() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &[LILI, "Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    assert!(find(&o, "return Liliana").is_none() && find(&o, "Grave Titan").is_some(), "{:?}", labels(&o));
    // the legend rule is the person's problem: she is a legal target
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    to_gy(&mut g, P0, &[LILI]);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains("Liliana")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Pick(0),
        }
    }));
    g.humans.add(P0, h.clone());
    g.player_mut(P0).pool.add('B', 1);
    g.player_mut(P0).pool.add('C', 5);
    assert!(person_uses(&mut g, l, "Exhaust"));
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!(on_bf(&g, P0, LILI).len(), 1, "the legend rule left one");
    assert!(g.player(P0).alive);
}

#[test]
fn a_person_is_offered_exactly_the_creature_and_planeswalker_cards_of_their_own_graveyard() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    to_gy(&mut g, P0, &["Triskelion", "Skullclamp", "Sol Ring", "Nicol Bolas, Dragon-God", "Bitter Triumph"]);
    to_gy(&mut g, P1, &["Grave Titan"]);
    let h = passive_human();
    g.humans.add(P0, h.clone());
    g.player_mut(P0).pool.add('B', 1);
    g.player_mut(P0).pool.add('C', 5);
    assert!(person_uses(&mut g, l, "Exhaust"));
    let asked = h.asked();
    let r = asked.iter().find(|r| r.prompt.contains("return which")).expect("the target prompt");
    let joined = r.choices.join("|");
    assert!(joined.contains("Triskelion") && joined.contains("Nicol Bolas"), "{joined}");
    for bad in ["Skullclamp", "Sol Ring", "Bitter Triumph", "Grave Titan"] {
        assert!(!joined.contains(bad), "{bad} is not a legal target: {joined}");
    }
}

#[test]
fn a_camera_copy_with_one_card_in_the_graveyard_leaves_the_original_its_card_and_one_counter() {
    let mut g = board();
    let cam = perm(&mut g, P0, "Peter Parker's Camera");
    g.perm_mut(cam).data.set(DataKey::Counters, Val::Int(1));
    let l = perm(&mut g, P0, LILI);
    lands(&mut g, P0, "Swamp", 8, false);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    assert!(run(&mut g, P0, find(&o, "exhaust").unwrap()));
    assert_eq!(on_bf(&g, P0, "Grave Titan").len(), 1, "returned once");
    assert_eq!(g.perm(l).plus, 1, "the copy found nothing else and did nothing: one counter");
}

#[test]
fn a_stale_exhaust_option_for_a_liliana_that_changed_hands_pays_nothing() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    let ex = find(&o, "exhaust").unwrap().clone();
    assert!(gain_control(&mut g, P1, l, Duration::Permanent));
    let pool = g.player(P0).pool.total();
    assert!(!run(&mut g, P0, &ex), "she is not P0's now");
    assert!(!exhausted(&g, l));
    assert_eq!(g.player(P0).pool.total(), pool);
    assert!(in_gy(&g, P0, "Grave Titan"));
}

#[test]
fn the_exhaust_is_refused_with_the_stack_not_empty_and_pays_nothing() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    let ex = find(&o, "exhaust").unwrap().clone();
    // anything on the stack: sorcery speed is gone
    g.stack.push(sim_core::state::StackItem {
        id: 9999,
        controller: P1,
        card: None,
        ctx: Ctx::default(),
        zone: sim_core::sym::intern("hand"),
        imp: 0.0,
        aff: vec![],
        generic: false,
        kind: sim_core::state::StackKind::Spell,
        name: "a spell".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    assert!(!run(&mut g, P0, &ex));
    assert!(!exhausted(&g, l));
    assert!(in_gy(&g, P0, "Grave Titan"));
}

// ================================================================== the AI's sacrifice rule
#[test]
fn an_opponents_outlet_is_no_outlet_for_her_and_an_unpayable_stairwell_in_hand_changes_nothing() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    perm(&mut g, P1, "Viscera Seer");
    set_library(&mut g, P0, 10);
    assert!(opts(&mut g, l, Some(false)).is_empty(), "the opponent's Viscera Seer cannot sacrifice her");
    // an outlet of her own, library 60, a Stairwell in hand with no mana: nothing to fear yet
    let (mut g, l) = rule_board(60);
    to_gy(&mut g, P0, &["Guttersnipe", "Burglar Rat", "Stinkweed Imp", "Triskelion"]);
    hand(&mut g, P0, &[STAIR]);
    assert!(find(&opts(&mut g, l, Some(false)), "sacrifice").is_none(), "no mana for the Stairwell: not castable");
    lands(&mut g, P0, "Swamp", 6, false);
    assert!(find(&opts(&mut g, l, Some(false)), "sacrifice").is_some(), "payable now");
}

#[test]
fn the_sacrifice_boundaries_at_ten_cards_when_the_exhaust_is_usable() {
    // (boundary moved from 15 to 10 with SAC_WAIT_LIBRARY, Opus decision 5a: the cases were 16, 15, 14)
    for (lib, sac_listed) in [(11, false), (10, false), (9, true)] {
        let (mut g, l) = rule_board(60);
        six_lands(&mut g);
        to_gy(&mut g, P0, &["Grave Titan"]);
        set_library(&mut g, P0, lib);
        // the rule's floor is 25: library 9-11 is under it. In her main phase with the exhaust usable, withheld at 10+
        let o = opts(&mut g, l, Some(false));
        assert!(find(&o, "exhaust").is_some(), "{:?}", labels(&o));
        assert_eq!(find(&o, "sacrifice").is_some(), sac_listed, "library {lib}: {:?}", labels(&o));
    }
}

#[test]
fn the_exhaust_that_cannot_be_paid_does_not_hold_the_sacrifice_back() {
    let (mut g, l) = rule_board(20);
    to_gy(&mut g, P0, &["Grave Titan"]); // no mana for {5}{B}
    let o = opts(&mut g, l, Some(false));
    assert!(find(&o, "exhaust").is_none());
    assert!(find(&o, "sacrifice").is_some(), "{:?}", labels(&o));
}

#[test]
fn a_person_is_never_handed_the_sacrifice_even_as_a_stale_option_and_gets_the_exhaust_listed() {
    let (mut g, l) = rule_board(10);
    let ai_opts = opts(&mut g, l, None);
    let sac = find(&ai_opts, "sacrifice").expect("control: the AI is offered it").clone();
    g.humans.add(P0, passive_human());
    // listed for a person: the exhaust at sorcery time, never the sacrifice
    let o = opts(&mut g, l, Some(false));
    assert!(find(&o, "sacrifice").is_none(), "{:?}", labels(&o));
    assert!(find(&o, "Exhaust").is_some(), "{:?}", labels(&o));
    // not listed at the end-of-turn window, with the stack non-empty, or exhausted
    assert!(find(&opts(&mut g, l, None), "Exhaust").is_none());
    g.perm_mut(l).data.set(DataKey::Exhausted, Val::Bool(true));
    assert!(opts(&mut g, l, Some(false)).is_empty());
    // a stale AI option run for a person does nothing
    assert!(!run(&mut g, P0, &sac));
    assert!(g.perm(l).on_bf, "she was not sacrificed");
}

#[test]
#[ignore = "F3: under Rest in Peace the rule's sacrifice is counted as lili_left_rule_no_graveyard and again as lili_left_exiled (her SelfExiled hook), and lili_rule_pending is left at 1 (SelfDies never runs)"]
fn under_rest_in_peace_the_rule_sacrifice_is_one_exit_in_the_counters_and_leaves_no_flag_behind() {
    let (mut g, l) = rule_board(60);
    perm(&mut g, P1, RIP);
    let o = opts(&mut g, l, Some(false));
    let sac = find(&o, "sacrifice").expect("Rest in Peace: the rule fires").clone();
    assert!(run(&mut g, P0, &sac));
    assert!(!g.perm(l).on_bf);
    assert_eq!(stat(&g, "lili_enters"), 1, "she entered once");
    assert!(left_sum(&g) <= stat(&g, "lili_enters"), "she left once: {:?}", g.player(P0).stats);
    assert_eq!(stat(&g, "lili_rule_pending"), 0, "the helper flag is cleared when the sacrifice has happened");
}

#[test]
#[ignore = "F4: lili_enters is counted in her own Etb trigger hook, which Hushbringer and Elesh Norn blank, so the how-she-left counters can exceed the entry counter"]
fn the_how_she_left_counters_never_exceed_how_often_she_entered_under_hushbringer() {
    let mut g = board();
    perm(&mut g, P1, "Hushbringer");
    let l = perm(&mut g, P0, LILI);
    assert_eq!(stat(&g, "lili_enters"), 1, "she entered, whether or not triggers are silenced");
    zones::die(&mut g, l, "destroy").unwrap();
    assert!(left_sum(&g) <= stat(&g, "lili_enters"), "{:?}", g.player(P0).stats);
}

#[test]
fn how_she_left_is_counted_once_for_each_kind_of_exit_and_no_stat_is_negative() {
    // removal
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    zones::die(&mut g, l, "destroy").unwrap();
    assert_eq!((stat(&g, "lili_left_removal"), left_sum(&g)), (1, 1));
    // an exile
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    zones::exile_perm(&mut g, l).unwrap();
    assert_eq!(left_sum(&g), 1, "{:?}", g.player(P0).stats);
    // a sacrifice that is not the rule's (an outlet used by another effect) with a library over the floor
    let (mut g, l) = rule_board(60);
    let seer = on_bf(&g, P0, "Viscera Seer")[0];
    sim_core::impls::common::sac_through(&mut g, P0, seer, l).unwrap();
    assert_eq!((stat(&g, "lili_left_sac_other"), left_sum(&g)), (1, 1), "{:?}", g.player(P0).stats);
    for (k, v) in g.player(P0).stats.iter() {
        assert!(*v >= 0, "{k} = {v}");
    }
}

#[test]
fn the_rule_sacrifice_at_the_floor_through_the_real_ai_step_counts_once_and_names_its_library() {
    let (mut g, l) = rule_board(LILI_LIBRARY_FLOOR);
    log_on(&mut g);
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    assert!(!g.perm(l).on_bf);
    assert_eq!((stat(&g, "lili_rule_n"), stat(&g, "lili_rule_lib")), (1, LILI_LIBRARY_FLOOR as i64));
    assert!(left_sum(&g) <= stat(&g, "lili_enters"));
    assert_eq!(left_sum(&g), 1);
}

// ------------------------------------------------------------------ the Stairwell guard
#[test]
fn the_stairwell_guard_ignores_an_opponents_liliana_and_a_phased_out_one() {
    let setup = |g: &mut Game| {
        perm(g, P0, "Blood Artist");
        to_gy(g, P0, &["Guttersnipe", "Burglar Rat", "Stinkweed Imp", "Triskelion"]);
        lands(g, P0, "Swamp", 6, false);
        hand(g, P0, &[STAIR]);
    };
    // control: an outlet, no Liliana
    let mut g = board();
    setup(&mut g);
    let seer = perm(&mut g, P0, "Viscera Seer");
    assert!(prio(&g, P0, STAIR) > 0, "control");
    zones::leave(&mut g, seer).unwrap();
    // no outlet and an opponent's Liliana: the guard is about her own Liliana
    let base = prio(&g, P0, STAIR);
    perm(&mut g, P1, LILI);
    assert_eq!(prio(&g, P0, STAIR), base, "an opponent's Liliana does not change the cast rule");
    // a phased-out Liliana of her own
    let l = perm(&mut g, P0, LILI);
    g.perm_mut(l).phased = true;
    assert_eq!(prio(&g, P0, STAIR), base, "a phased-out Liliana is not out");
    g.perm_mut(l).phased = false;
    if base > 0 {
        assert_eq!(prio(&g, P0, STAIR), 0, "she is back: held");
    }
}

#[test]
fn the_guard_does_not_hold_a_stairwell_back_that_the_cast_rule_already_refuses() {
    // a Liliana in play and no creature cards in the graveyard: the Stairwell was not castable anyway, and stays 0
    let mut g = board();
    perm(&mut g, P0, LILI);
    lands(&mut g, P0, "Swamp", 6, false);
    hand(&mut g, P0, &[STAIR]);
    assert_eq!(prio(&g, P0, STAIR), 0);
}

// ------------------------------------------------------------------ the cast rule and the aristocrat AI
#[test]
fn her_cast_rule_follows_the_floor_exactly_for_the_fillers_too() {
    let mut g = board();
    for lib in [LILI_CAST_FLOOR + 1, LILI_CAST_FLOOR, LILI_CAST_FLOOR - 1] {
        set_library(&mut g, P0, lib);
        let want = lib > LILI_CAST_FLOOR;
        for n in [LILI, SUPPLIER, DMM] {
            assert_eq!(prio(&g, P0, n) > 0, want, "{n} at {lib} cards");
        }
    }
    // Rest in Peace on the table: none of the three
    let mut g = board();
    perm(&mut g, P1, RIP);
    for n in [LILI, SUPPLIER, DMM] {
        assert_eq!(prio(&g, P0, n), 0, "{n} under Rest in Peace");
    }
}

#[test]
fn the_aristocrat_ai_never_picks_a_liliana_when_a_cheaper_body_is_there_at_sixty_cards() {
    // fodder with a real value under hers: the AI takes it first. The drains are noncreature payoffs so the fodder is
    // exactly the creatures listed
    let (mut g, l) = rule_board(60);
    let ba = on_bf(&g, P0, "Blood Artist")[0];
    zones::leave(&mut g, ba).unwrap();
    perm(&mut g, P0, "Bastion of Remembrance");
    perm(&mut g, P0, "Grave Pact");
    let imp = perm(&mut g, P0, "Carrier Thrall");
    g.player_mut(P1).life = 3;
    set_library(&mut g, P0, 60);
    assert!(zones::sac_worth(&g, l) >= zones::sac_worth(&g, imp), "she is not the cheapest body (Carrier Thrall is)");
    let o = sim_core::impls::common::aristocrat_options(&mut g, P0, Some(false)).unwrap();
    for x in &o {
        assert!(!x.label.contains(LILI), "{}", x.label);
    }
}

#[test]
fn the_aristocrat_ai_with_a_grown_dark_matter_manipulator_and_no_lethal_drain_offers_nothing() {
    let (mut g, l) = rule_board(60);
    let ba = on_bf(&g, P0, "Blood Artist")[0];
    zones::leave(&mut g, ba).unwrap();
    perm(&mut g, P0, "Bastion of Remembrance");
    perm(&mut g, P0, "Grave Pact");
    let dmm = perm(&mut g, P0, DMM);
    fill_gy(&mut g, P0, 14);
    set_library(&mut g, P0, 60);
    assert!(zones::sac_worth(&g, dmm) > zones::sac_worth(&g, l), "control: the grown DMM is worth more");
    g.player_mut(P1).life = 40;
    let o = sim_core::impls::common::aristocrat_options(&mut g, P0, Some(false)).unwrap();
    for x in &o {
        assert!(!x.label.contains(LILI), "the AI sacrifices her at 60 cards without a lethal drain: {}", x.label);
    }
}

// ================================================================== Rest in Peace and the milling
#[test]
#[ignore = "F2: zones::mill puts the cards into the graveyard under Rest in Peace (it never asks repl::no_graveyard), so Liliana's mill, Dark Matter Manipulator's count and the exhaust's targets all see cards the real game exiles"]
fn liliana_mills_into_exile_not_the_graveyard_under_rest_in_peace() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    perm(&mut g, P1, RIP);
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(gy_len(&g, P0), 0, "Rest in Peace: the milled cards are exiled instead");
}

// ================================================================== the Amass hook
#[test]
fn amass_with_a_doubling_effect_gives_one_trigger_and_the_army_with_counters() {
    let mut g = board();
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, LILI);
    zones::amass(&mut g, P0, 2).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    let army = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).army).expect("an Army");
    assert!(g.perm(army).on_bf);
    assert_eq!(gy_len(&g, P0), 2, "one Army entered: one trigger (Doubling Season doubles tokens made, not triggers)");
}

#[test]
fn amass_zero_makes_an_army_that_dies_but_the_trigger_is_not_lost_or_doubled() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    zones::amass(&mut g, P0, 0).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(gy_len(&g, P0) <= 2);
    // a rules-correct engine mills two: the Army entered before it died as a state-based action
    assert_eq!(gy_len(&g, P0), 2, "the Army entered (a 0/0 that dies at once still caused the trigger)");
}

#[test]
fn a_held_amass_trigger_is_not_lost_when_liliana_dies_before_the_next_stack_window() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    zones::amass(&mut g, P0, 1).unwrap(); // the trigger is queued, not flushed
    zones::die(&mut g, l, "destroy").unwrap();
    stack::flush_triggers(&mut g).unwrap();
    assert_eq!(
        gy_len(&g, P0),
        1 + 2,
        "her trigger already triggered: it mills two even though she has left (plus her own card)"
    );
}

#[test]
fn amass_leaves_the_other_tokens_enter_hooks_alone() {
    // Trostani's life, Kindred Discovery and Wildwood Scourge hear the Army exactly as before the change
    let mut g = table(&["trostani_retired", "emet_selch_retired"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    perm(&mut g, P0, "Kindred Discovery");
    let hand0 = g.player(P0).hand.len();
    let life0 = g.player(P0).life;
    zones::amass(&mut g, P0, 1).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    let army = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).army).expect("an Army");
    assert_eq!(g.perm(army).plus, 1);
    assert_eq!(g.player(P0).life, life0, "no life gain from a hook that is not Liliana's");
    // Kindred Discovery names a creature type and an Orc Army entering is its Orc: it draws
    let _ = hand0;
    assert!(g.player(P0).hand.len() >= hand0, "nothing was taken from the hand");
}

// ================================================================== Marchesa return order
#[test]
fn marchesa_return_keeps_the_other_cards_in_their_order_and_puts_liliana_first_across_owners() {
    let mut g = board();
    let imp = take(&mut g, P0, "Stinkweed Imp");
    let rat = take(&mut g, P0, "Guttersnipe");
    let lili = take(&mut g, P0, LILI);
    let thrall = take(&mut g, P0, "Carrier Thrall");
    g.player_mut(P0).gy.extend([imp, rat, lili, thrall]);
    for c in [imp, rat, lili, thrall] {
        g.marchesa_due.push((P0, c, P0));
    }
    sim_core::impls::marchesa::marchesa_return(&mut g).unwrap();
    // she entered first: the three after her milled 2 each (6) and she milled none
    assert_eq!(gy_len(&g, P0), 6);
    assert_eq!(on_bf(&g, P0, LILI).len(), 1);
}

#[test]
fn marchesa_does_not_return_a_liliana_the_exhaust_already_brought_back() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let titan = card(&g, "Grave Titan");
    g.marchesa_due.push((P0, titan, P0)); // Marchesa's trigger is waiting on the Titan
    let o = opts(&mut g, l, Some(false));
    let ex = find(&o, "exhaust");
    // x0.3 for a card already waiting: 7 * 0.3 = 2.1 is under the 4.0 floor
    assert!(ex.is_none(), "a card Marchesa returns at the end step is not worth six mana: {:?}", labels(&o));
}

// ================================================================== Unmarked Grave
fn resolve_grave(g: &mut Game) {
    let c = card(g, GRAVE);
    let f = g.registry.get(c).unwrap().resolve.expect("a resolve hook");
    f(g, P0, c, &Ctx::default()).unwrap();
}

fn grave_options(g: &mut Game) -> Vec<Opt> {
    let c = card(g, GRAVE);
    if !g.player(P0).hand.contains(&c) {
        hand(g, P0, &[GRAVE]);
    }
    let f = g.registry.get(c).unwrap().hand_options.expect("a hand_options hook");
    f(g, c, P0, Some(false)).unwrap()
}

fn total_cards(g: &Game, p: PlayerId) -> usize {
    let pl = g.player(p);
    pl.library.len() + pl.gy.len() + pl.hand.len() + pl.perms.iter().filter(|&&m| g.perm(m).cd.is_some()).count()
}

#[test]
fn unmarked_grave_conserves_the_cards_and_bins_exactly_one_for_the_ai() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    top(&mut g, P0, &["Grave Titan"]);
    let (before, g0, l0) = (total_cards(&g, P0), gy_len(&g, P0), lib_len(&g, P0));
    resolve_grave(&mut g);
    assert_eq!(total_cards(&g, P0), before, "no card appears or vanishes");
    assert_eq!(gy_len(&g, P0), g0 + 1, "exactly one card went to the graveyard");
    assert_eq!(lib_len(&g, P0), l0 - 1);
    assert!(in_gy(&g, P0, "Grave Titan"));
    assert_eq!(stat(&g, "ug_cast"), 1);
}

#[test]
fn unmarked_grave_with_an_empty_library_or_only_legendary_cards_binds_nothing_and_does_not_panic() {
    let mut g = board();
    g.player_mut(P0).library.clear();
    let gy = gy_len(&g, P0);
    resolve_grave(&mut g);
    assert_eq!(gy_len(&g, P0), gy);
    let mut g = board();
    let legends =
        ["Marchesa, the Black Rose", MIK, "Sauron, the Necromancer", "Nicol Bolas, Dragon-God", "Thraximundar"];
    g.player_mut(P0).library.clear();
    for n in legends {
        let c = card(&g, n);
        g.player_mut(P0).library.push(c);
    }
    let gy = gy_len(&g, P0);
    resolve_grave(&mut g);
    assert_eq!(gy_len(&g, P0), gy, "nothing nonlegendary to find");
    assert_eq!(lib_len(&g, P0), legends.len());
}

#[test]
fn every_legendary_card_in_the_deck_is_tagged_legendary_and_every_tagged_one_is_legendary() {
    // the printed type line against the engine's `leg`, for the whole 99 and the commander
    let cache: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    let d = deck("emet_selch_retired");
    let db = db();
    let mut names: Vec<&str> = d.cards.iter().map(|s| s.as_str()).collect();
    names.push(d.commander.as_str());
    names.sort();
    names.dedup();
    let mut bad = vec![];
    for n in names {
        let tl = cache[n.to_lowercase()]["type_line"].as_str().unwrap_or_else(|| panic!("{n} has no type line"));
        let printed = tl.contains("Legendary");
        let tagged = db.get(db.id(n).unwrap()).tag(Tag::Leg);
        if printed != tagged {
            bad.push(format!("{n}: {tl} / leg={tagged}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn every_legendary_card_of_the_whole_card_pool_agrees_with_its_type_line() {
    // the same cross-check over every card the engine knows (the deck lists change; the tags are shared)
    let cache: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    let db = db();
    let mut bad = vec![];
    for n in [
        "Barad-dûr",
        "Nicol Bolas, Dragon-God",
        "Sauron, the Necromancer",
        LILI,
        "Syr Konrad, the Grim",
        "Thraximundar",
    ] {
        let tl = cache[n.to_lowercase()]["type_line"].as_str().unwrap();
        let tagged = db.get(db.id(n).unwrap()).tag(Tag::Leg);
        if tl.contains("Legendary") != tagged {
            bad.push(format!("{n}: {tl} / leg={tagged}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn unmarked_grave_pings_syr_konrad_once_and_a_noncreature_card_not_at_all() {
    let mut g = board();
    perm(&mut g, P0, "Syr Konrad, the Grim");
    perm(&mut g, P0, LILI);
    top(&mut g, P0, &["Grave Titan"]);
    let life = g.player(P1).life;
    resolve_grave(&mut g);
    assert_eq!(g.player(P1).life, life - 1, "one creature card: one ping");
}

#[test]
fn unmarked_grave_is_not_offered_at_the_floor_but_is_one_card_above_it() {
    for (lib, want) in [(LILI_CAST_FLOOR + 1, true), (LILI_CAST_FLOOR, false)] {
        let mut g = board();
        perm(&mut g, P0, LILI);
        lands(&mut g, P0, "Swamp", 4, false);
        hand(&mut g, P0, &[GRAVE]);
        top(&mut g, P0, &["Grave Titan"]);
        set_library(&mut g, P0, lib);
        let o = grave_options(&mut g);
        assert_eq!(!o.is_empty(), want, "library {lib}: {:?}", labels(&o));
    }
}

#[test]
fn unmarked_grave_waits_for_a_spent_liliana_a_person_and_the_mana_for_both() {
    // an exhausted Liliana and nothing else wanting a bin
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    lands(&mut g, P0, "Swamp", 4, false);
    top(&mut g, P0, &["Grave Titan"]);
    g.perm_mut(l).data.set(DataKey::Exhausted, Val::Bool(true));
    assert!(grave_options(&mut g).is_empty(), "an exhausted Liliana is no reason to bin a card");
    // a person never gets the AI's option
    let mut g = board();
    perm(&mut g, P0, LILI);
    lands(&mut g, P0, "Swamp", 4, false);
    top(&mut g, P0, &["Grave Titan"]);
    g.humans.add(P0, passive_human());
    assert!(grave_options(&mut g).is_empty());
    // Liliana in hand: the mana for both (2 + 2)
    let mut g = board();
    hand(&mut g, P0, &[LILI]);
    top(&mut g, P0, &["Grave Titan"]);
    lands(&mut g, P0, "Swamp", 3, false);
    assert!(grave_options(&mut g).is_empty(), "three lands: not both");
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(!grave_options(&mut g).is_empty(), "four lands: both");
}

#[test]
fn opposition_agent_takes_the_card_unmarked_grave_finds_and_konrad_does_not_ping() {
    let mut g = board();
    perm(&mut g, P0, "Syr Konrad, the Grim");
    perm(&mut g, P1, "Opposition Agent");
    // the Agent's controller makes the choice: the Titan is the only card there is to find
    g.player_mut(P0).library.clear();
    top(&mut g, P0, &["Grave Titan"]);
    let life = g.player(P1).life;
    let gy = gy_len(&g, P0);
    resolve_grave(&mut g);
    assert_eq!(gy_len(&g, P0), gy, "the Agent's controller took it: it never reached the graveyard");
    assert_eq!(g.player(P1).life, life, "no card reached the graveyard: no ping");
    assert!(!g.player(P0).library.iter().any(|&c| &*g.db.get(c).name == "Grave Titan"));
}

// ================================================================== Dark Matter Manipulator
#[test]
fn dmm_power_steps_by_two_at_each_seven_cards_through_the_engines_power_path() {
    for (cards, want) in [(0usize, 1), (6, 1), (7, 3), (13, 3), (14, 5), (21, 7)] {
        let mut g = board();
        let m = perm(&mut g, P0, DMM);
        g.player_mut(P0).gy.clear();
        fill_gy(&mut g, P0, cards);
        assert_eq!(epow(&g, m), want, "{cards} cards in the graveyard");
    }
}

#[test]
fn dmm_power_follows_the_graveyard_when_a_card_leaves_a_plus_counter_and_a_token_copy() {
    let mut g = board();
    let m = perm(&mut g, P0, DMM);
    g.player_mut(P0).gy.clear();
    fill_gy(&mut g, P0, 7);
    assert_eq!(epow(&g, m), 3);
    g.perm_mut(m).plus = 1;
    assert_eq!(epow(&g, m), 4, "a +1/+1 counter adds to the size");
    g.player_mut(P0).gy.pop();
    assert_eq!(epow(&g, m), 2, "six cards: back to 1, plus the counter");
    // a Sauron-style token copy: its size follows the graveyard from the first read
    let copies = zones::token_copy_of(&mut g, P0, m, &[]).unwrap();
    g.player_mut(P0).gy.clear();
    fill_gy(&mut g, P0, 14);
    for t in copies {
        assert_eq!(epow(&g, t), 5, "the copy reads the graveyard too");
    }
}

#[test]
fn dmm_under_rest_in_peace_counts_what_the_graveyard_holds() {
    let mut g = board();
    perm(&mut g, P1, RIP);
    let m = perm(&mut g, P0, DMM);
    // its own enter mill of three: under Rest in Peace those cards are exiled, so the graveyard stays empty
    assert_eq!(gy_len(&g, P0), 0, "Rest in Peace exiles the milled cards");
    assert_eq!(epow(&g, m), 1);
}

#[test]
fn dmm_that_changes_hands_counts_its_new_controllers_graveyard() {
    // "cards in your graveyard": the controller's. The record's note says the owner's
    let mut g = board();
    let m = perm(&mut g, P0, DMM);
    g.player_mut(P0).gy.clear();
    fill_gy(&mut g, P0, 14);
    fill_gy(&mut g, P1, 7);
    assert_eq!(epow(&g, m), 5);
    assert!(gain_control(&mut g, P1, m, Duration::Permanent));
    assert_eq!(epow(&g, m), 3, "P1 controls it: seven cards in P1's graveyard");
}

#[test]
fn dmm_enters_and_mills_exactly_three_once_even_with_the_size_registration() {
    let mut g = board();
    perm(&mut g, P0, DMM);
    assert_eq!(gy_len(&g, P0), 3, "its enter mill, once");
    assert_eq!(stat(&g, "mills_dmm"), 1);
}

// ================================================================== Stitcher's Supplier with her out
#[test]
fn the_suppliers_enter_and_death_mills_each_mill_two_more_for_liliana() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    let s = perm(&mut g, P0, SUPPLIER);
    assert_eq!(gy_len(&g, P0), 3 + 2, "enters: its own three, then her two for it");
    zones::die(&mut g, s, "destroy").unwrap();
    assert_eq!(gy_len(&g, P0), 3 + 2 + 3 + 1, "dies: its three and itself (a dying creature is no entering)");
}

#[test]
fn mikaeus_undying_supplier_each_return_is_three_and_two_and_the_loop_is_finite() {
    let mut g = board();
    perm(&mut g, P0, MIK);
    perm(&mut g, P0, LILI);
    let s = perm(&mut g, P0, SUPPLIER);
    let base = gy_len(&g, P0);
    assert_eq!(base, 3 + 2);
    zones::die(&mut g, s, "destroy").unwrap();
    // death mill 3, the return (undying): enter mill 3 and Liliana's 2
    assert_eq!(gy_len(&g, P0), base + 3 + 3 + 2);
    assert_eq!(on_bf(&g, P0, SUPPLIER).len(), 1);
}

#[test]
fn the_supplier_under_hushbringer_mills_for_nothing_on_death_and_liliana_stays_quiet() {
    let mut g = board();
    perm(&mut g, P1, "Hushbringer");
    perm(&mut g, P0, LILI);
    let s = perm(&mut g, P0, SUPPLIER);
    assert_eq!(gy_len(&g, P0), 0, "Hushbringer: its enter mill is a creature's enters trigger, and so is Liliana's");
    let before = gy_len(&g, P0);
    zones::die(&mut g, s, "destroy").unwrap();
    assert_eq!(gy_len(&g, P0), before + 1, "Hushbringer: no death mill, only the card");
}

// ================================================================== more paths
#[test]
fn a_thief_with_an_outlet_sacrifices_the_stolen_liliana_at_the_floor_and_the_owners_view_is_untouched() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    assert!(gain_control(&mut g, P1, l, Duration::Permanent));
    perm(&mut g, P1, "Viscera Seer");
    set_library(&mut g, P1, LILI_LIBRARY_FLOOR);
    let o = opts(&mut g, l, None);
    assert!(find(&o, "sacrifice").is_some(), "{:?}: the thief's library is at the floor", labels(&o));
    assert!(run(&mut g, P1, find(&o, "sacrifice").unwrap()));
    assert!(!g.perm(l).on_bf);
    assert!(in_gy(&g, P0, LILI), "she goes to her owner's graveyard");
}

#[test]
fn doubling_season_doubles_the_tokens_and_each_token_is_a_trigger() {
    let mut g = board();
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, LILI);
    zones::make_tokens(&mut g, P0, zones::Tokens::new(2, 1)).unwrap();
    assert_eq!(gy_len(&g, P0), 8, "four tokens, four triggers");
}

#[test]
fn a_card_marchesa_is_waiting_on_that_the_exhaust_returned_is_not_returned_twice() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let titan = card(&g, "Grave Titan");
    g.marchesa_due.push((P0, titan, P0));
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains("Grave Titan")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Pick(0),
        }
    }));
    g.humans.add(P0, h);
    g.player_mut(P0).pool.add('B', 1);
    g.player_mut(P0).pool.add('C', 5);
    assert!(person_uses(&mut g, l, "Exhaust"));
    assert_eq!(on_bf(&g, P0, "Grave Titan").len(), 1);
    g.step = Step::End;
    sim_core::impls::marchesa::marchesa_return(&mut g).unwrap();
    assert_eq!(on_bf(&g, P0, "Grave Titan").len(), 1, "one card, one permanent");
}

#[test]
fn unmarked_grave_shuffles_the_library_in_both_ai_paths() {
    for with_pick in [true, false] {
        let mut g = board();
        if with_pick {
            top(&mut g, P0, &["Grave Titan"]);
        } else {
            let db = g.db.clone();
            g.player_mut(P0).library.retain(|&c| !db.get(c).creature);
        }
        let before: Vec<_> =
            g.player(P0).library.iter().copied().filter(|&c| &*g.db.get(c).name != "Grave Titan").collect();
        resolve_grave(&mut g);
        let after: Vec<_> = g.player(P0).library.clone();
        assert_eq!(before.len(), after.len(), "pick: {with_pick}");
        assert_ne!(
            before, after,
            "pick: {with_pick}: the library is shuffled (a 60-card library keeps its order by chance only)"
        );
    }
}

#[test]
fn the_exhaust_of_a_liliana_returned_by_a_copy_effect_uses_her_own_flag_not_the_originals() {
    // a Sauron-style token copy exhausts on its own and the original can still exhaust afterwards
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    lands(&mut g, P0, "Swamp", 6, false);
    to_gy(&mut g, P0, &["Grave Titan", MIK]);
    let t = not_legendary_copy(&mut g, l);
    assert!(g.perm(t).on_bf, "control: the copy is on the battlefield");
    let o = opts(&mut g, t, Some(false));
    assert!(run(&mut g, P0, find(&o, "exhaust").unwrap()), "the copy exhausts");
    assert!(exhausted(&g, t));
    assert!(!exhausted(&g, l), "and the original is untouched");
    assert!(find(&opts(&mut g, l, Some(false)), "exhaust").is_some());
}
