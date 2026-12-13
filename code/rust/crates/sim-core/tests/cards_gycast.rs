//! Casting from a graveyard by permission (--- gycast, P2a): the shared model (`engine::gycast`), Emet-Selch's cost
//! reduction, flashback and escape priced as the base of the cost pipeline, Lurrus of the Dream-Den, Noctis, Prince of Lucis
//! (finality counters), Rona, Sheoldred's Faithful, and the two fixes (a countered escaped Woe Strider, a Snapcaster Mage mark
//! on a card with a printed flashback). Each test states the Oracle-correct result. The person's prompts are in
//! `practice_gycast.rs`.

mod play_common;
use play_common::*;
use sim_core::ai::brain;
use sim_core::engine::gycast::{self, Way};
use sim_core::engine::{cast, life, stack, zones};
use sim_core::hooks::Action;
use sim_core::ids::CardId;
use sim_core::state::Ctx;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const EMET: &str = "Emet-Selch of the Third Seat";
const LURRUS: &str = "Lurrus of the Dream-Den";
const NOCTIS: &str = "Noctis, Prince of Lucis";
const RONA: &str = "Rona, Sheoldred's Faithful";

fn game() -> Game {
    let mut g = table(&["thraximundar", "bontu", "ulamog"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    g.active = Some(P0);
    g
}

/// a card from p's library into its graveyard
fn grave(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    zones::put_in_gy(g, p, c);
    c
}

fn one_way(g: &Game, c: CardId) -> gycast::GyWay {
    let ways = gycast::ways(g, P0, c);
    assert_eq!(ways.len(), 1, "one permission for {}: {ways:?}", g.db.get(c).name);
    ways.into_iter().next().unwrap()
}

fn in_exile(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).exile.contains(&c)
}

fn in_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
}

fn settle(g: &mut Game) {
    stack::flush_triggers(g).unwrap();
    stack::settle_stack(g).unwrap();
}

/// the AI's graveyard options (hooks) at its main phase
fn options(g: &mut Game, p: PlayerId) -> Vec<sim_core::hooks::Opt> {
    let s = brain::Situation::new(g, p);
    brain::hook_options(g, p, &s, Some(false)).unwrap()
}

/// P1 is a person holding Force of Will and a blue card to pitch: it counters the first spell on the stack
fn counterer(g: &mut Game) -> Arc<ScriptHuman> {
    hand(g, P1, &["Force of Will", "Brainstorm"]);
    let first = Mutex::new(Some(json!({"do": "cast", "card": 0})));
    let rest = Mutex::new(VecDeque::<F>::new());
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(first.lock().unwrap().take().unwrap_or_else(|| json!({"do": "pass"})));
        }
        if let Some(mut f) = rest.lock().unwrap().pop_front() {
            return f(r);
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P1, h.clone());
    h
}

// ------------------------------------------------------------------ flashback and escape prices (601.2f)

#[test]
fn forbidden_alchemy_flashback_is_6b_and_4b_with_emet_selch() {
    let mut g = game();
    let fa = grave(&mut g, P0, "Forbidden Alchemy");
    assert_eq!(gycast::flashback_price(&g, P0, fa), Some((6, "B".to_string())), "printed flashback {{6}}{{B}}");
    perm(&mut g, P0, EMET);
    assert_eq!(
        gycast::flashback_price(&g, P0, fa),
        Some((4, "B".to_string())),
        "Emet-Selch: spells you cast from your graveyard cost {{2}} less"
    );
}

#[test]
fn an_opponents_emet_selch_does_not_reduce_my_flashback() {
    let mut g = game();
    let fa = grave(&mut g, P0, "Forbidden Alchemy");
    perm(&mut g, P1, EMET);
    assert_eq!(gycast::flashback_price(&g, P0, fa), Some((6, "B".to_string())));
}

#[test]
fn emet_selch_takes_generic_only_and_never_below_zero() {
    let mut g = game();
    // Think Twice: flashback {2}{U}; two off leaves {U}
    let tt = grave(&mut g, P0, "Think Twice");
    perm(&mut g, P0, EMET);
    assert_eq!(gycast::flashback_price(&g, P0, tt), Some((0, "U".to_string())));
}

#[test]
fn thalia_taxes_a_flashback_cast_and_emet_selch_takes_it_off_again() {
    let mut g = game();
    let fa = grave(&mut g, P0, "Forbidden Alchemy");
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    assert_eq!(
        gycast::flashback_price(&g, P0, fa),
        Some((7, "B".to_string())),
        "a noncreature spell costs {{1}} more, flashback included"
    );
    perm(&mut g, P0, EMET);
    assert_eq!(gycast::flashback_price(&g, P0, fa), Some((5, "B".to_string())), "7 - 2, one floor over the sum");
}

#[test]
fn woe_strider_escape_is_1bb_under_emet_selch_and_not_offered_without_the_mana() {
    let mut g = game();
    let woe = grave(&mut g, P0, "Woe Strider");
    for n in ["Sol Ring", "Arcane Signet", "Mind Stone", "Skullclamp"] {
        grave(&mut g, P0, n);
    }
    lands(&mut g, P0, "Swamp", 3, false);
    let has_escape = |g: &mut Game| options(g, P0).iter().any(|o| o.label.contains("escape Woe Strider"));
    assert!(!has_escape(&mut g), "{{3}}{{B}}{{B}} is not payable with three Swamps");
    perm(&mut g, P0, EMET);
    assert!(has_escape(&mut g), "{{1}}{{B}}{{B}} is");
    assert!(in_gy(&g, P0, woe));
}

#[test]
fn a_countered_escaped_woe_strider_goes_to_the_graveyard_and_the_fodder_stays_exiled() {
    let mut g = game();
    let woe = grave(&mut g, P0, "Woe Strider");
    let fodder: Vec<CardId> =
        ["Sol Ring", "Arcane Signet", "Mind Stone", "Skullclamp"].iter().map(|n| grave(&mut g, P0, n)).collect();
    lands(&mut g, P0, "Swamp", 5, false);
    counterer(&mut g);
    let opt = options(&mut g, P0).into_iter().find(|o| o.label.contains("escape Woe Strider")).expect("escape offered");
    let Some(Action::Plan { f, arg }) = opt.act else { panic!("a plan") };
    assert!(f(&mut g, P0, arg).unwrap(), "the escape was cast");
    assert!(in_gy(&g, P0, woe), "countered: the graveyard (it used to be exiled)");
    assert!(!in_exile(&g, P0, woe));
    assert!(fodder.iter().all(|&c| in_exile(&g, P0, c)), "the four exiled as the cost stay exiled");
    assert!(perms_named(&g, P0, "Woe Strider").is_empty());
}

// ------------------------------------------------------------------ a Snapcaster Mage mark on a printed flashback

#[test]
fn a_snapcaster_mark_on_a_card_with_printed_flashback_offers_the_cheaper_cost() {
    let mut g = game();
    let tt = grave(&mut g, P0, "Think Twice");
    assert_eq!(gycast::flashback_price(&g, P0, tt), Some((2, "U".to_string())), "printed {{2}}{{U}}");
    perm(&mut g, P0, "Snapcaster Mage");
    assert_eq!(
        gycast::flashback_price(&g, P0, tt),
        Some((1, "U".to_string())),
        "granted flashback costs the mana cost {{1}}{{U}}, the cheaper of the two"
    );
    lands(&mut g, P0, "Island", 2, false);
    let s = brain::Situation::new(&mut g, P0);
    let offered = brain::extra_options(&mut g, P0, &s, false, true)
        .iter()
        .any(|o| matches!(o.act, Some(Action::Cast { card, zone: Some("gy") }) if card == tt));
    assert!(offered, "the AI offers it with two lands");
}

// ------------------------------------------------------------------ Lurrus of the Dream-Den

#[test]
fn lurrus_casts_one_permanent_each_turn_and_the_second_is_refused() {
    let mut g = game();
    let lurrus = perm(&mut g, P0, LURRUS);
    lands(&mut g, P0, "Island", 4, false);
    let sol = grave(&mut g, P0, "Sol Ring");
    let sig = grave(&mut g, P0, "Arcane Signet");
    let w = one_way(&g, sol);
    assert!(matches!(w.way, Way::Lurrus(m) if m == lurrus));
    assert_eq!((w.life, w.discard, w.finality, w.gy_exile), (0, 0, false, false));
    assert!(gycast::ai_cast(&mut g, P0, sol, &w).unwrap());
    assert!(has_perm(&g, P0, "Sol Ring"), "cast, resolved");
    assert!(gycast::used_this_turn(&g, lurrus));
    assert!(gycast::ways(&g, P0, sig).is_empty(), "once during each of your turns");
    assert!(gycast::hint(&g, P0, sig).is_some_and(|h| h.contains("already been used")));
}

#[test]
fn lurrus_works_on_its_controllers_turn_only() {
    let mut g = game();
    perm(&mut g, P0, LURRUS);
    let sol = grave(&mut g, P0, "Sol Ring");
    g.active = Some(P1);
    assert!(gycast::ways(&g, P0, sol).is_empty());
    assert!(gycast::hint(&g, P0, sol).is_some_and(|h| h.contains("only during your turn")));
    g.active = Some(P0);
    assert_eq!(gycast::ways(&g, P0, sol).len(), 1);
}

#[test]
fn lurrus_takes_permanents_of_mana_value_two_or_less_only() {
    let mut g = game();
    perm(&mut g, P0, LURRUS);
    let hart = grave(&mut g, P0, "Burnished Hart"); // mana value 3
    let island = grave(&mut g, P0, "Island"); // a land
    let counter = grave(&mut g, P0, "Counterspell"); // not a permanent
    let signet = grave(&mut g, P0, "Arcane Signet"); // mana value 2
    for c in [hart, island, counter] {
        assert!(gycast::ways(&g, P0, c).is_empty(), "{}", g.db.get(c).name);
    }
    assert_eq!(gycast::ways(&g, P0, signet).len(), 1);
}

#[test]
fn lurrus_walking_ballista_and_hangarback_walker_are_capped_at_x_one() {
    let mut g = game();
    perm(&mut g, P0, LURRUS);
    lands(&mut g, P0, "Island", 6, false);
    let ballista = grave(&mut g, P0, "Walking Ballista");
    let hangar = grave(&mut g, P0, "Hangarback Walker");
    for c in [ballista, hangar] {
        let w = one_way(&g, c);
        assert_eq!(w.x_cap, Some(1), "{{X}}{{X}} has mana value 2 on the stack at X = 1 and 4 at X = 2");
        assert_eq!(gycast::ai_x(&g, P0, c, &w), Some(1), "six lands would pay for more");
    }
    assert_eq!(gycast::price(&g, P0, ballista, 1).0, 2, "{{2}}: X = 1 twice");
    let w = one_way(&g, ballista);
    assert!(gycast::ai_cast(&mut g, P0, ballista, &w).unwrap());
    let m = perms_named(&g, P0, "Walking Ballista");
    assert_eq!(m.len(), 1);
    assert_eq!(sim_core::engine::values::epow(&g, m[0]), 1, "one counter");
    assert_eq!(g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count(), 2, "{{2}} paid");
}

#[test]
fn lurrus_cost_reductions_apply_to_the_permission_cast() {
    let mut g = game();
    perm(&mut g, P0, LURRUS);
    let sig = grave(&mut g, P0, "Arcane Signet");
    assert_eq!(gycast::price(&g, P0, sig, 0).0, 2);
    perm(&mut g, P0, EMET);
    assert_eq!(gycast::price(&g, P0, sig, 0).0, 0, "Emet-Selch: {{2}} less, down to {{0}}");
}

// ------------------------------------------------------------------ Noctis, Prince of Lucis

#[test]
fn noctis_artifacts_cost_three_life_and_three_life_is_enough() {
    let mut g = game();
    perm(&mut g, P0, NOCTIS);
    let sol = grave(&mut g, P0, "Sol Ring");
    let counter = grave(&mut g, P0, "Counterspell");
    g.player_mut(P0).life = 3;
    let w = one_way(&g, sol);
    assert!(matches!(w.way, Way::Noctis(_)));
    assert_eq!((w.life, w.finality, w.once), (3, true, None), "3 life, a finality counter, no once-a-turn");
    assert!(gycast::ways(&g, P0, counter).is_empty(), "artifact spells only");
    g.player_mut(P0).life = 2;
    assert!(gycast::ways(&g, P0, sol).is_empty());
    assert!(gycast::hint(&g, P0, sol).is_some_and(|h| h.contains("3 life")));
}

#[test]
fn noctis_works_on_any_turn_and_for_artifact_creatures() {
    let mut g = game();
    perm(&mut g, P0, NOCTIS);
    let hart = grave(&mut g, P0, "Burnished Hart");
    g.active = Some(P1);
    assert_eq!(gycast::ways(&g, P0, hart).len(), 1, "the spell keeps its own timing; the permission has none");
}

#[test]
fn noctis_cast_pays_mana_then_life_and_the_artifact_enters_with_finality() {
    let mut g = game();
    perm(&mut g, P0, NOCTIS);
    lands(&mut g, P0, "Island", 3, false);
    let sol = grave(&mut g, P0, "Sol Ring");
    let life = g.player(P0).life;
    let w = one_way(&g, sol);
    assert!(gycast::ai_cast(&mut g, P0, sol, &w).unwrap());
    assert_eq!(g.player(P0).life, life - 3);
    let m = perms_named(&g, P0, "Sol Ring");
    assert_eq!(m.len(), 1);
    assert!(zones::finality(&g, m[0]), "it entered with a finality counter");
}

#[test]
fn a_finality_creature_that_is_destroyed_or_sacrificed_is_exiled() {
    for cause in ["destroy", "sac"] {
        let mut g = game();
        let c = take(&mut g, P0, "Burnished Hart");
        let m = zones::enter(&mut g, P0, c, zones::Enter { sick: false, finality: true, ..Default::default() }).unwrap();
        zones::die(&mut g, m, cause).unwrap();
        assert!(!g.perm(m).on_bf, "{cause}");
        assert!(in_exile(&g, P0, c), "{cause}: exiled instead");
        assert!(!in_gy(&g, P0, c), "{cause}: not in the graveyard");
    }
}

#[test]
fn a_finality_creature_in_a_wrath_is_exiled_and_the_rest_go_to_the_graveyard() {
    let mut g = game();
    let (a, b) = (take(&mut g, P0, "Burnished Hart"), take(&mut g, P0, "Ornithopter"));
    let fin = zones::enter(&mut g, P0, a, zones::Enter { sick: false, finality: true, ..Default::default() }).unwrap();
    let plain = zones::enter(&mut g, P0, b, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.batch += 1;
    let prev = g.cur_batch.replace(g.batch);
    g.resolving += 1;
    for m in [fin, plain] {
        zones::die(&mut g, m, "destroy").unwrap();
    }
    g.cur_batch = prev;
    g.resolving -= 1;
    assert!(in_exile(&g, P0, a) && !in_gy(&g, P0, a), "the finality creature");
    assert!(in_gy(&g, P0, b), "the other one dies as usual");
}

#[test]
fn a_finality_creature_does_not_die_so_grave_pact_does_not_trigger() {
    let mut g = game();
    perm(&mut g, P0, "Grave Pact");
    token(&mut g, P1, 1);
    token(&mut g, P1, 1);
    let live = |g: &Game| g.player(P1).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count();
    // control: an ordinary creature dying is an edict
    let a = take(&mut g, P0, "Burnished Hart");
    let plain = zones::enter(&mut g, P0, a, zones::Enter { sick: false, ..Default::default() }).unwrap();
    zones::die(&mut g, plain, "destroy").unwrap();
    settle(&mut g);
    assert_eq!(live(&g), 1, "Grave Pact: the opponents sacrifice a creature");
    // a finality creature is exiled: nothing triggers
    let b = take(&mut g, P0, "Ornithopter");
    let fin = zones::enter(&mut g, P0, b, zones::Enter { sick: false, finality: true, ..Default::default() }).unwrap();
    zones::die(&mut g, fin, "destroy").unwrap();
    settle(&mut g);
    assert_eq!(live(&g), 1, "no second edict");
    assert!(in_exile(&g, P0, b));
}

#[test]
fn the_legend_rule_exiles_a_finality_legend() {
    let mut g = game();
    let first = take(&mut g, P0, "Thalia, Guardian of Thraben");
    zones::enter(&mut g, P0, first, zones::Enter { sick: false, ..Default::default() }).unwrap();
    let second = take(&mut g, P0, "Thalia, Guardian of Thraben");
    let _ = zones::enter(&mut g, P0, second, zones::Enter { sick: false, finality: true, ..Default::default() }).unwrap();
    life::check_state(&mut g).unwrap();
    assert_eq!(perms_named(&g, P0, "Thalia, Guardian of Thraben").len(), 1, "one Thalia is left");
    // whichever one the AI kept, the finality Thalia is never put into the graveyard
    assert!(!in_gy(&g, P0, second), "a finality Thalia is on the battlefield or exiled");
    if !g.player(P0).perms.iter().any(|&m| zones::finality(&g, m) && g.perm(m).on_bf) {
        assert!(in_exile(&g, P0, second), "the finality Thalia was the one that left: exiled");
        assert!(!in_exile(&g, P0, first));
    } else {
        assert!(in_gy(&g, P0, first), "the ordinary Thalia was the one that left: graveyard");
    }
}

#[test]
fn a_metamorph_that_copies_something_keeps_its_finality_counter() {
    let mut g = game();
    perm(&mut g, P1, "Burnished Hart");
    let meta = take(&mut g, P0, "Phyrexian Metamorph");
    let m = zones::enter(
        &mut g,
        P0,
        meta,
        zones::Enter { sick: false, was_cast: true, finality: true, ..Default::default() },
    )
    .unwrap();
    assert!(zones::finality(&g, m), "the counter is on the object, not on what it copies");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(in_exile(&g, P0, meta), "exiled");
    assert!(!in_gy(&g, P0, meta));
}

// ------------------------------------------------------------------ Rona, Sheoldred's Faithful

#[test]
fn rona_needs_two_cards_in_hand_to_discard() {
    let mut g = game();
    g.player_mut(P0).hand.clear();
    let rona = grave(&mut g, P0, RONA);
    hand(&mut g, P0, &["Island"]);
    assert!(gycast::ways(&g, P0, rona).is_empty());
    assert!(gycast::hint(&g, P0, rona).is_some_and(|h| h.contains("two other cards")));
    hand(&mut g, P0, &["Swamp"]);
    let w = one_way(&g, rona);
    assert_eq!((w.way, w.discard, w.life), (Way::Rona, 2, 0));
}

#[test]
fn rona_is_cast_from_the_graveyard_with_the_normal_cost_and_emet_selch_reduces_it() {
    let mut g = game();
    g.player_mut(P0).hand.clear();
    let rona = grave(&mut g, P0, RONA);
    assert_eq!(gycast::price(&g, P0, rona, 0).0, 1, "{{1}}{{U}}{{B}}{{B}}");
    perm(&mut g, P0, EMET);
    assert_eq!(gycast::price(&g, P0, rona, 0).0, 0);
}

// ------------------------------------------------------------------ where a countered or exile-marked spell goes

#[test]
fn a_spell_cast_from_the_graveyard_that_is_countered_goes_where_any_spell_does() {
    let mut g = game();
    let bs = grave(&mut g, P0, "Brainstorm");
    counterer(&mut g);
    let resolved = cast::cast_card(&mut g, P0, bs, "mgy", Ctx::default()).unwrap();
    assert!(!resolved, "countered");
    assert!(in_gy(&g, P0, bs) && !in_exile(&g, P0, bs));
}

#[test]
fn a_spell_marked_exile_instead_is_exiled_when_countered() {
    let mut g = game();
    let bs = grave(&mut g, P0, "Brainstorm");
    counterer(&mut g);
    let ctx = Ctx { gy_exile: true, ..Ctx::default() };
    let resolved = cast::cast_card(&mut g, P0, bs, "mgy", ctx).unwrap();
    assert!(!resolved, "countered");
    assert!(in_exile(&g, P0, bs), "exiled instead of the graveyard");
    assert!(!in_gy(&g, P0, bs));
}

#[test]
fn a_spell_marked_exile_instead_is_exiled_after_it_resolves() {
    let mut g = game();
    let bs = grave(&mut g, P0, "Brainstorm");
    let ctx = Ctx { gy_exile: true, ..Ctx::default() };
    assert!(cast::cast_card(&mut g, P0, bs, "mgy", ctx).unwrap());
    assert!(in_exile(&g, P0, bs) && !in_gy(&g, P0, bs));
}

#[test]
fn memory_lapse_puts_a_graveyard_cast_spell_on_top_of_the_library() {
    let mut g = game();
    let bs = grave(&mut g, P0, "Brainstorm");
    hand(&mut g, P1, &["Memory Lapse"]);
    pool(&mut g, P1, &[('U', 2)]);
    let first = Mutex::new(Some(json!({"do": "cast", "card": 0})));
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(first.lock().unwrap().take().unwrap_or_else(|| json!({"do": "pass"})));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P1, h);
    let resolved = cast::cast_card(&mut g, P0, bs, "mgy", Ctx::default()).unwrap();
    assert!(!resolved, "countered");
    assert!(!in_gy(&g, P0, bs), "not the graveyard: Memory Lapse puts it on top of its owner's library");
    assert!(g.player(P0).library.contains(&bs));
}
