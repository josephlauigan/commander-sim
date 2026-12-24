//! Counterspells cast from a graveyard (--- gycast, P2c): a counterspell in the graveyard that a permission lets its controller cast
//! (a Snapcaster Mage or Dralnu mark, Vohar's grant, the top card under Bösium Strip, Emet-Selch's trigger, Yawgmoth's Will) is a
//! counter the AI casts in response, for its mana cost (less Emet-Selch's {2}), exiled afterwards. Each test states the Oracle-correct
//! result. A person's prompts are in `practice_gycast.rs`.

mod play_common;
use play_common::*;
use sim_core::engine::{gycast, life, stack, zones};
use sim_core::ids::{CardId, PermId};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, StackItem, StackKind, Step};
use std::sync::Arc;

const EMET: &str = "Emet-Selch of the Third Seat";
const STRIP: &str = "Bösium Strip";

/// P0 (the emet_selch seat) answers on P1's turn; every seat's counter threshold is far below any spell's importance, so a
/// counterspell the AI can cast against a spell it was shown is cast
fn game() -> Game {
    let mut g = table(&["emet_selch_retired", "seph"]);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    s.cthresh_default = -50;
    s.cthresh.insert("emet_selch_retired".into(), -50);
    s.cthresh.insert("seph".into(), -50);
    g.settings = Arc::new(s);
    g.active = Some(P1);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    g
}

fn grave(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    zones::put_in_gy(g, p, c);
    c
}

/// a spell of p's on the stack (cast: out of the hand), important enough to answer
fn on_stack(g: &mut Game, p: PlayerId, name: &str) -> (u32, CardId) {
    let c = hand(g, p, &[name])[0];
    let i = g.player(p).hand.iter().position(|&x| x == c).unwrap();
    g.player_mut(p).hand.remove(i);
    let id = g.stack_pushes + 1;
    g.stack_pushes = id;
    g.stack.push(StackItem {
        id,
        controller: p,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: name.to_string(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    (id, c)
}

fn countered(g: &Game, id: u32) -> bool {
    g.stack.iter().find(|x| x.id == id).unwrap().countered
}

fn in_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
}

fn in_exile(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).exile.contains(&c)
}

/// P0 has flashback on c this turn (Snapcaster Mage's or Dralnu's mark)
fn mark(g: &mut Game, c: CardId) {
    let st = g.turn_stamp();
    g.player_mut(P0).fb_grant = Some((st, vec![c]));
}

/// Bösium Strip was activated this turn (the permission is on the player: it outlives the Strip)
fn strip_on(g: &mut Game) {
    let st = g.turn_stamp();
    g.player_mut(P0).strip_turn = Some(st);
}

fn tapped(g: &Game, ls: &[PermId]) -> usize {
    ls.iter().filter(|&&l| g.perm(l).tapped).count()
}

// ------------------------------------------------------------------ the permissions

#[test]
fn a_counterspell_marked_by_snapcaster_is_cast_as_a_counter_for_its_mana_cost_and_exiled() {
    let mut g = game();
    let c = grave(&mut g, P0, "Counterspell");
    mark(&mut g, c);
    let isl = lands(&mut g, P0, "Island", 2, false);
    let (id, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(stack::pick_counter(&g, P0, spell), Some(c), "offered from the graveyard");
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(countered(&g, id), "Counterspell counters the Bolt");
    assert!(in_exile(&g, P0, c) && !in_gy(&g, P0, c), "flashback: exiled, not the graveyard");
    assert_eq!(tapped(&g, &isl), 2, "{{U}}{{U}} paid");
}

#[test]
fn a_flashback_mark_pays_the_mana_cost_only_but_a_cast_permission_keeps_force_of_wills_pitch() {
    let mut g = game();
    let fow = grave(&mut g, P0, "Force of Will");
    mark(&mut g, fow);
    let brain = hand(&mut g, P0, &["Brainstorm"])[0];
    let (id, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    // flashback is itself an alternative cost (CR 118.9a): {3}{U}{U} from the mark, no pitch, and there are no lands
    assert_eq!(stack::pick_counter(&g, P0, spell), None);
    // the top card under Bösium Strip is cast, not flashed back: the pitch is open
    g.player_mut(P0).fb_grant = None;
    strip_on(&mut g);
    assert_eq!(stack::pick_counter(&g, P0, spell), Some(fow));
    let life = g.player(P0).life;
    assert!(stack::cast_counter_spell(&mut g, P0, fow, id).unwrap());
    assert!(countered(&g, id));
    assert_eq!(g.player(P0).life, life - 1, "1 life for the pitch");
    assert!(in_exile(&g, P0, brain), "the blue card exiled from the hand");
    assert!(in_exile(&g, P0, fow), "Force of Will itself exiled by the Strip");
}

#[test]
fn a_counterspell_vohar_granted_this_turn_is_cast_and_exiled_and_the_grant_is_gone_with_the_turn() {
    let mut g = game();
    let c = grave(&mut g, P0, "Counterspell");
    lands(&mut g, P0, "Island", 2, false);
    let st = g.turn_stamp();
    g.player_mut(P0).gy_grant = Some((st, vec![c]));
    let (id, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(stack::pick_counter(&g, P0, spell), Some(c));
    let mut other = st;
    other.round += 1;
    g.player_mut(P0).gy_grant = Some((other, vec![c])); // a grant of another turn
    assert_eq!(stack::pick_counter(&g, P0, spell), None, "only this turn");
    g.player_mut(P0).gy_grant = Some((st, vec![c]));
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(countered(&g, id) && in_exile(&g, P0, c) && !in_gy(&g, P0, c));
}

#[test]
fn the_strip_chain_and_the_permission_outlives_the_strip_each_counter_is_exiled() {
    let mut g = game();
    let lapse = grave(&mut g, P0, "Memory Lapse");
    let cs = grave(&mut g, P0, "Counterspell"); // the top
    strip_on(&mut g); // no Bösium Strip on the battlefield
    lands(&mut g, P0, "Island", 4, false);
    let (id1, bolt) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(stack::pick_counter(&g, P0, bolt), Some(cs), "only the top card: Memory Lapse is under it");
    assert!(stack::cast_counter_spell(&mut g, P0, cs, id1).unwrap());
    assert!(countered(&g, id1) && in_exile(&g, P0, cs));
    assert_eq!(g.player(P0).gy.last(), Some(&lapse), "the next card is the new top");
    let (id2, ring) = on_stack(&mut g, P1, "Sol Ring");
    assert_eq!(stack::pick_counter(&g, P0, ring), Some(lapse));
    assert!(stack::cast_counter_spell(&mut g, P0, lapse, id2).unwrap());
    let it = g.stack.iter().find(|x| x.id == id2).unwrap();
    assert!(it.countered && it.countered_by == Some(lapse), "Memory Lapse counters the Sol Ring");
    assert!(in_exile(&g, P0, lapse) && !in_gy(&g, P0, lapse));
}

#[test]
fn yawgmoths_will_lets_a_counterspell_be_cast_from_the_graveyard_with_its_alternative_cost() {
    let mut g = game();
    let fow = grave(&mut g, P0, "Force of Will");
    let brain = hand(&mut g, P0, &["Brainstorm"])[0];
    g.player_mut(P0).yawg = true;
    g.player_mut(P0).yawg_gy = vec![fow];
    let (id, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(stack::pick_counter(&g, P0, spell), Some(fow), "Will permits casting, so the pitch is open");
    assert!(stack::cast_counter_spell(&mut g, P0, fow, id).unwrap());
    assert!(countered(&g, id) && in_exile(&g, P0, fow) && in_exile(&g, P0, brain));
}

#[test]
fn a_counterspell_with_no_permission_stays_in_the_graveyard() {
    let mut g = game();
    let c = grave(&mut g, P0, "Counterspell");
    lands(&mut g, P0, "Island", 2, false);
    let (id, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(stack::pick_counter(&g, P0, spell), None);
    assert!(!stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(in_gy(&g, P0, c) && !countered(&g, id));
}

#[test]
fn the_look_ahead_copy_casts_a_graveyard_counterspell_too() {
    let mut g = game();
    let c = grave(&mut g, P0, "Counterspell");
    mark(&mut g, c);
    let isl = lands(&mut g, P0, "Island", 2, false);
    let (_, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert!(stack::cast_counter(&mut g, P0, c, Some(spell)).unwrap());
    assert!(in_exile(&g, P0, c) && !in_gy(&g, P0, c), "exiled, as the real cast does");
    assert_eq!(tapped(&g, &isl), 2);
}

// ------------------------------------------------------------------ the price, the discount

#[test]
fn emet_selchs_two_less_applies_to_a_counterspell_cast_under_any_permission_and_the_card_never_leaves_the_graveyard_first()
 {
    let mut g = game();
    perm(&mut g, P0, EMET);
    let fow = grave(&mut g, P0, "Force of Will");
    let st = g.turn_stamp();
    g.player_mut(P0).gy_grant = Some((st, vec![fow])); // Vohar
    let isl = lands(&mut g, P0, "Island", 3, false);
    let (id, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(
        stack::counter_cost(&g, fow, Some(spell), Some(P0)),
        (1, "UU".to_string()),
        "{{3}}{{U}}{{U}} less {{2}}"
    );
    assert_eq!(stack::pick_counter(&g, P0, spell), Some(fow), "three Islands pay it");
    let hand_before = g.player(P0).hand.clone();
    assert!(stack::cast_counter_spell(&mut g, P0, fow, id).unwrap());
    assert_eq!(tapped(&g, &isl), 3, "{{1}}{{U}}{{U}}, not five mana");
    assert_eq!(g.player(P0).hand, hand_before, "never taken into the hand on the way");
    assert!(countered(&g, id) && in_exile(&g, P0, fow));
    // the same card in the hand pays the full cost
    let hand_fow = hand(&mut g, P0, &["Counterspell"])[0];
    assert_eq!(
        stack::counter_cost(&g, hand_fow, Some(spell), Some(P0)),
        (0, "UU".to_string()),
        "a card in the hand is not reduced"
    );
    let cancel_hand = hand(&mut g, P0, &["Cancel"])[0];
    assert_eq!(
        stack::counter_cost(&g, cancel_hand, Some(spell), Some(P0)),
        (1, "UU".to_string()),
        "{{1}}{{U}}{{U}} in the hand"
    );
    g.player_mut(P0).hand.retain(|&c| c != cancel_hand); // (a definition id: the same card is not in two zones)
    let cancel_gy = grave(&mut g, P0, "Cancel");
    assert_eq!(cancel_hand, cancel_gy);
    assert!(gycast::from_gy(&g, P0, cancel_gy));
    assert_eq!(
        stack::counter_cost(&g, cancel_gy, Some(spell), Some(P0)),
        (0, "UU".to_string()),
        "{{1}}{{U}}{{U}} less {{2}}"
    );
}

#[test]
fn an_opponents_emet_selch_does_not_cheapen_a_counterspell() {
    let mut g = game();
    perm(&mut g, P1, EMET);
    let fow = grave(&mut g, P0, "Force of Will");
    let (_, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(stack::counter_cost(&g, fow, Some(spell), Some(P0)), (3, "UU".to_string()));
}

// ------------------------------------------------------------------ what it can counter

#[test]
fn a_counterspell_that_cannot_target_the_spell_is_not_offered() {
    let mut g = game();
    let negate = grave(&mut g, P0, "Negate"); // noncreature spells only
    strip_on(&mut g);
    lands(&mut g, P0, "Island", 2, false);
    let (_, creature) = on_stack(&mut g, P1, "Mulldrifter");
    assert_eq!(stack::pick_counter(&g, P0, creature), None, "Negate can't counter a creature spell");
    let (_, bolt) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(stack::pick_counter(&g, P0, bolt), Some(negate));
}

// ------------------------------------------------------------------ where the counterspell goes when it is countered

/// P1 holds a counterspell and two Islands; P0 casts a graveyard counterspell (the Strip's top card) at P1's Bolt, and P1 counters it
fn countered_graveyard_counter(answer: &str) -> (Game, CardId) {
    let mut g = game();
    let ctr = grave(&mut g, P0, "Counterspell");
    strip_on(&mut g);
    lands(&mut g, P0, "Island", 2, false);
    lands(&mut g, P1, "Island", 2, false);
    hand(&mut g, P1, &[answer]);
    let (id, _) = on_stack(&mut g, P1, "Lightning Bolt");
    assert!(stack::cast_counter_spell(&mut g, P0, ctr, id).unwrap());
    assert!(!countered(&g, id), "the Bolt survived because P1 actually countered the graveyard counterspell");
    (g, ctr)
}

#[test]
fn a_graveyard_counterspell_that_is_countered_is_exiled_instead_of_reaching_the_graveyard() {
    let (g, ctr) = countered_graveyard_counter("Counterspell");
    assert!(in_exile(&g, P0, ctr) && !in_gy(&g, P0, ctr), "exiled");
    assert!(!g.player(P0).library.contains(&ctr));
}

#[test]
fn memory_lapse_wins_over_the_exile_instead_when_it_counters_a_graveyard_counterspell() {
    let (g, ctr) = countered_graveyard_counter("Memory Lapse");
    assert_eq!(g.player(P0).library.last(), Some(&ctr), "put on top of its owner's library instead");
    assert!(!in_exile(&g, P0, ctr) && !in_gy(&g, P0, ctr));
}

#[test]
fn a_remand_effect_returns_the_countered_graveyard_counterspell_to_its_owners_hand() {
    // Bilbo's Gambit: counter-tagged, "return target spell to its owner's hand" (the engine's `remand` tag)
    let mut g = game();
    let ctr = grave(&mut g, P0, "Counterspell");
    strip_on(&mut g);
    lands(&mut g, P0, "Island", 2, false);
    lands(&mut g, P1, "Plains", 1, false);
    lands(&mut g, P1, "Island", 1, false);
    hand(&mut g, P1, &["Bilbo's Gambit"]);
    let (id, _) = on_stack(&mut g, P1, "Lightning Bolt");
    assert!(stack::cast_counter_spell(&mut g, P0, ctr, id).unwrap());
    assert!(g.player(P0).hand.contains(&ctr), "back to its owner's hand");
    assert!(!in_exile(&g, P0, ctr) && !in_gy(&g, P0, ctr));
}

// ------------------------------------------------------------------ Emet-Selch's trigger can counter

#[test]
fn emet_selchs_trigger_counters_the_spell_an_opponents_life_loss_came_with_and_uses_the_permission() {
    let mut g = game();
    let emet = perm(&mut g, P0, EMET);
    let ctr = grave(&mut g, P0, "Counterspell");
    let isl = lands(&mut g, P0, "Island", 2, false);
    let (id, _) = on_stack(&mut g, P1, "Lightning Bolt");
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap(); // the trigger resolves at once, above the Bolt
    assert!(countered(&g, id), "the Bolt is countered from the graveyard");
    assert!(in_exile(&g, P0, ctr) && !in_gy(&g, P0, ctr), "exiled instead of the graveyard");
    assert_eq!(tapped(&g, &isl), 2);
    assert!(gycast::used_this_turn(&g, emet), "the once-each-turn permission is spent");
}

#[test]
fn emet_selchs_trigger_does_not_counter_a_spell_it_cannot_answer_and_keeps_the_permission() {
    let mut g = game();
    let emet = perm(&mut g, P0, EMET);
    let ctr = grave(&mut g, P0, "Negate"); // noncreature spells only
    lands(&mut g, P0, "Island", 2, false);
    let (id, _) = on_stack(&mut g, P1, "Mulldrifter");
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap();
    assert!(!countered(&g, id));
    assert!(in_gy(&g, P0, ctr), "nothing cast");
    assert!(!gycast::used_this_turn(&g, emet), "a trigger that casts nothing leaves the permission unused");
}

// ------------------------------------------------------------------ Bösium Strip in response

/// P0 holds a Spell Pierce it cannot use on a creature spell (so two counters are known and the AI's roll is certain), a Strip,
/// five Islands and a Counterspell on top of the graveyard; P1's creature spell is on the stack
fn strip_table(lands_n: usize) -> (Game, PermId, CardId, u32) {
    let mut g = game();
    let strip = perm(&mut g, P0, STRIP);
    let ctr = grave(&mut g, P0, "Counterspell");
    hand(&mut g, P0, &["Spell Pierce"]);
    lands(&mut g, P0, "Island", lands_n, false);
    let (id, _) = on_stack(&mut g, P1, "Mulldrifter");
    (g, strip, ctr, id)
}

#[test]
fn the_ai_activates_bosium_strip_in_response_when_that_lets_it_cast_the_counterspell_on_top() {
    let (mut g, strip, ctr, id) = strip_table(5); // {3} for the Strip and {U}{U}
    stack::ai_respond(&mut g, P0).unwrap();
    assert!(g.perm(strip).tapped, "the Strip was activated");
    assert_eq!(g.player(P0).strip_turn, Some(g.turn_stamp()));
    assert!(countered(&g, id), "and the Counterspell cast at the creature spell");
    assert!(in_exile(&g, P0, ctr) && !in_gy(&g, P0, ctr));
}

#[test]
fn the_ai_does_not_activate_the_strip_without_the_mana_for_both() {
    let (mut g, strip, ctr, id) = strip_table(4); // {3} and {U}{U} is five
    stack::ai_respond(&mut g, P0).unwrap();
    assert!(!g.perm(strip).tapped && g.player(P0).strip_turn.is_none());
    assert!(!countered(&g, id) && in_gy(&g, P0, ctr));
}

// ------------------------------------------------------------------ the adversarial review of P2c

#[test]
fn a_marked_counter_pays_taxes_and_the_final_minimum() {
    for tax in ["Trinisphere", "Defense Grid"] {
        let mut g = game(); // P1's turn: the Grid taxes P0's spell, Trinisphere sets the minimum
        perm(&mut g, P1, tax);
        let c = grave(&mut g, P0, "Counterspell");
        mark(&mut g, c);
        let ls = lands(&mut g, P0, "Island", 2, false);
        let (id, spell) = on_stack(&mut g, P1, "Lightning Bolt");
        assert_eq!(stack::pick_counter(&g, P0, spell), None, "{tax}");
        assert!(!stack::cast_counter_spell(&mut g, P0, c, id).unwrap(), "{tax}");
        assert!(in_gy(&g, P0, c) && !countered(&g, id), "{tax}");
        assert_eq!(tapped(&g, &ls), 0, "{tax}");
    }
}

#[test]
fn emet_selchs_two_less_comes_after_a_tax_in_the_graveyard_price() {
    let mut g = game();
    perm(&mut g, P0, EMET);
    perm(&mut g, P1, "Defense Grid");
    let fow = grave(&mut g, P0, "Force of Will");
    let st = g.turn_stamp();
    g.player_mut(P0).gy_grant = Some((st, vec![fow])); // Vohar
    let (_, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(
        stack::counter_cost(&g, fow, Some(spell), Some(P0)),
        (4, "UU".to_string()),
        "{{3}}{{U}}{{U}} + {{3}} - {{2}}"
    );
}

#[test]
fn emet_can_counter_the_force_whose_payment_triggered_it() {
    let mut g = game();
    let emet = perm(&mut g, P0, EMET);
    let cs = grave(&mut g, P0, "Counterspell");
    lands(&mut g, P0, "Island", 2, false);
    let (bolt_id, _) = on_stack(&mut g, P0, "Lightning Bolt");
    let fow = hand(&mut g, P1, &["Force of Will", "Brainstorm"])[0];
    assert!(stack::cast_counter_spell(&mut g, P1, fow, bolt_id).unwrap());
    assert!(!countered(&g, bolt_id), "Emet's Counterspell stopped Force");
    assert!(in_exile(&g, P0, cs));
    assert!(gycast::used_this_turn(&g, emet));
}

/// P0 casts a graveyard Counterspell at P1's Bolt under `permission`; P1 answers it with `answer`
fn counter_answered(answer: &str, permission: fn(&mut Game, CardId)) -> (Game, CardId, u32) {
    let mut g = game();
    let ctr = grave(&mut g, P0, "Counterspell");
    permission(&mut g, ctr);
    lands(&mut g, P0, "Island", 2, false);
    lands(&mut g, P1, "Plains", 1, false);
    lands(&mut g, P1, "Island", 1, false);
    hand(&mut g, P1, &[answer]);
    let (id, _) = on_stack(&mut g, P1, "Lightning Bolt");
    assert!(stack::cast_counter_spell(&mut g, P0, ctr, id).unwrap());
    assert!(!countered(&g, id), "P1 countered the graveyard counterspell");
    (g, ctr, id)
}

fn will(g: &mut Game, c: CardId) {
    g.player_mut(P0).yawg = true;
    g.player_mut(P0).yawg_gy = vec![c];
}

#[test]
fn lapse_puts_a_will_cast_counter_on_the_library_and_a_gambit_returns_it_to_hand() {
    let (g, cs, _) = counter_answered("Memory Lapse", will);
    assert_eq!(g.player(P0).library.last(), Some(&cs), "Will only replaces a move to the graveyard");
    assert!(!in_exile(&g, P0, cs) && !in_gy(&g, P0, cs));
    let (g, cs, _) = counter_answered("Bilbo's Gambit", will);
    assert!(g.player(P0).hand.contains(&cs), "returned to its owner's hand");
    assert!(!in_exile(&g, P0, cs) && !in_gy(&g, P0, cs));
}

#[test]
fn a_flashback_marked_counter_is_exiled_even_against_memory_lapse() {
    let (g, cs, _) = counter_answered("Memory Lapse", mark);
    assert!(in_exile(&g, P0, cs), "flashback exiles it whatever the counter says (CR 702.34a)");
    assert!(!g.player(P0).library.contains(&cs));
}

#[test]
fn a_marked_misstep_can_pay_its_phyrexian_symbol_with_life() {
    let mut g = game();
    let c = grave(&mut g, P0, "Mental Misstep");
    mark(&mut g, c);
    let before = g.player(P0).life;
    let (id, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(stack::pick_counter(&g, P0, spell), Some(c));
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert_eq!(g.player(P0).life, before - 2);
    assert!(countered(&g, id) && in_exile(&g, P0, c));
}

/// P0: a Bosium Strip, three Islands and the graveyard card `top` on top; P1's Counterspell is aimed at P0's own Bolt
fn strip_war(top: &str, grid: bool) -> (Game, PermId, CardId, u32, Vec<PermId>) {
    let mut g = game();
    let strip = perm(&mut g, P0, STRIP);
    if grid {
        perm(&mut g, P1, "Defense Grid");
        hand(&mut g, P0, &["Brainstorm"]);
    }
    let c = grave(&mut g, P0, top);
    let ls = lands(&mut g, P0, "Island", 3, false);
    let (own, _) = on_stack(&mut g, P0, "Lightning Bolt");
    let (answer, _) = on_stack(&mut g, P1, "Counterspell");
    g.stack.last_mut().unwrap().ctx.counter = Some(own);
    (g, strip, c, answer, ls)
}

#[test]
fn strip_can_enable_dazes_island_cost() {
    let (mut g, strip, daze, answer, _) = strip_war("Daze", false);
    stack::ai_respond(&mut g, P0).unwrap();
    assert!(g.perm(strip).tapped, "the Strip was activated: Daze's alternative cost is payable after its {{3}}");
    assert!(countered(&g, answer) && in_exile(&g, P0, daze));
    assert_eq!(g.player(P0).lands.len(), 2, "one Island returned to hand");
}

#[test]
fn strip_does_not_spend_the_mana_needed_for_a_pitch_tax() {
    let (mut g, strip, fow, answer, ls) = strip_war("Force of Will", true);
    stack::ai_respond(&mut g, P0).unwrap();
    assert!(!g.perm(strip).tapped);
    assert_eq!(tapped(&g, &ls), 0);
    assert!(in_gy(&g, P0, fow) && !countered(&g, answer));
}

#[test]
fn a_graveyard_mystic_confluence_is_not_cast_as_a_counter() {
    let mut g = game();
    let c = grave(&mut g, P0, "Mystic Confluence");
    strip_on(&mut g);
    lands(&mut g, P0, "Island", 5, false);
    let (id, spell) = on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(stack::pick_counter(&g, P0, spell), None);
    assert!(
        !stack::cast_counter_spell(&mut g, P0, c, id).unwrap(),
        "its three modes are chosen by the hand-cast code only (GYC-L11)"
    );
    assert!(in_gy(&g, P0, c) && !countered(&g, id));
}

#[test]
fn the_strips_three_leaves_the_blue_sources_the_counterspell_needs() {
    // 3 Swamps and 2 Islands: the planner pays a generic cost from the most plentiful colour, so without a hold the third of
    // the Strip's {3} would tap an Island and the Counterspell ({U}{U}) could not be cast
    for swamps_first in [true, false] {
        let mut g = game();
        let strip = perm(&mut g, P0, STRIP);
        let ctr = grave(&mut g, P0, "Counterspell");
        hand(&mut g, P0, &["Spell Pierce"]); // a second counter the creature spell makes uncastable: the AI's roll is certain
        if swamps_first {
            lands(&mut g, P0, "Swamp", 3, false);
            lands(&mut g, P0, "Island", 2, false);
        } else {
            lands(&mut g, P0, "Island", 2, false);
            lands(&mut g, P0, "Swamp", 3, false);
        }
        let (id, _) = on_stack(&mut g, P1, "Mulldrifter");
        stack::ai_respond(&mut g, P0).unwrap();
        assert!(g.perm(strip).tapped, "the Strip was activated");
        assert!(countered(&g, id) && in_exile(&g, P0, ctr), "and the Counterspell cast at the creature spell");
    }
}
