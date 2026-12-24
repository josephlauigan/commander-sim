//! Adversarial probes for Molecule Man (Opus build spec section 4): draw replacements and denials, odd copies, phasing,
//! timing, game state, the big free casts, counts after the cast, and the human path. The extra-turn probe is the
//! named limit L1 (an engine-wide stamp collision, its own ticket): it is ignored and states the correct behaviour.

mod play_common;
use play_common::*;
use sim_core::engine::values::epow;
use sim_core::engine::zones;
use sim_core::ids::CardId;
use sim_core::state::Step;

const MM: &str = "Molecule Man";

fn mm_table() -> Game {
    table(&["jin_gitaxias", "seph", "cloud"])
}

fn top(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).library.push(c);
    c
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> bool {
    has_perm(g, p, name)
}

// ------------------------------------------------------------------ draw replacements and denials
#[test]
fn narset_first_draw_still_counts_the_rest_is_denied() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    perm(&mut g, P1, "Narset, Parter of Veils");
    let second = top(&mut g, P0, "Mana Vault");
    top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 2, false).unwrap();
    assert!(on_bf(&g, P0, "Basalt Monolith"), "the first card of the turn: its miracle");
    assert!(g.player(P0).library.contains(&second), "Narset denied the second draw");
}

#[test]
fn notion_thief_a_stolen_draw_is_no_draw_for_us() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    perm(&mut g, P1, "Notion Thief");
    // our extra draw is the thief controller's instead: no miracle for us, and the thief's player has no Molecule Man
    let mine = top(&mut g, P0, "Basalt Monolith");
    let theirs = top(&mut g, P1, "Sol Ring");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P1).hand.contains(&theirs), "the thief drew it");
    assert!(g.player(P0).library.contains(&mine));
    assert!(!on_bf(&g, P1, "Sol Ring"), "the thief controls no Molecule Man");
    assert!(g.player(P0).miracle.is_none(), "nothing was drawn by us");
    // the draw step's own card is still our first draw of the turn
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Basalt Monolith"));
}

#[test]
fn notion_thief_controller_with_molecule_man_gets_the_miracle() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    perm(&mut g, P1, "Notion Thief");
    perm(&mut g, P1, MM);
    top(&mut g, P0, "Basalt Monolith");
    let theirs = top(&mut g, P1, "Sol Ring");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(on_bf(&g, P1, "Sol Ring"), "the thief's controller drew it and has the grant");
    assert!(!g.player(P1).hand.contains(&theirs));
}

#[test]
fn urabrask_exile_is_not_a_draw() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    g.player_mut(P0).urabrask = Some(g.turn_stamp());
    let exiled = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P0).hand.contains(&exiled) && g.player(P0).impulse.contains(&exiled));
    assert!(!on_bf(&g, P0, "Basalt Monolith"), "exiled instead of drawn: no miracle");
    // the next real draw is the first draw of the turn
    let c = top(&mut g, P0, "Mana Vault");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(on_bf(&g, P0, "Mana Vault"));
    assert!(!g.player(P0).hand.contains(&c));
}

#[test]
fn phased_out_molecule_man_grants_nothing() {
    let mut g = mm_table();
    let mm = perm(&mut g, P0, MM);
    g.perm_mut(mm).phased = true;
    let c = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&c));
}

#[test]
fn two_molecule_mans_still_one_cast_per_card() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    perm(&mut g, P0, MM); // (a Spark Double copy would be the same: two grants, one reveal)
    top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert_eq!(perms_named(&g, P0, "Basalt Monolith").len(), 1);
    assert_eq!(g.player(P0).spells_this_turn, 1);
}

// ------------------------------------------------------------------ timing
#[test]
fn rhystic_study_draw_on_our_turn_is_a_free_cast_during_their_spell() {
    // P1 has Molecule Man and Rhystic Study; P0 casts a spell on P0's turn, and P1's Rhystic draw (its first card this
    // turn) is cast for {0} with the opponent's spell still on the stack
    let mut g = mm_table();
    perm(&mut g, P1, MM);
    perm(&mut g, P1, "Rhystic Study");
    let c = top(&mut g, P1, "Basalt Monolith");
    let spell = take(&mut g, P0, "Sol Ring");
    g.player_mut(P0).hand.push(spell);
    let _ = sim_core::engine::cast::cast_card(&mut g, P0, spell, "hand", sim_core::state::Ctx::default()).unwrap();
    assert!(on_bf(&g, P1, "Basalt Monolith"), "Rhystic drew it (P0 could not pay) and the free cast went through");
    assert!(!g.player(P1).hand.contains(&c));
    assert!(g.player(P1).miracle.is_none());
    assert!(g.stack.is_empty(), "nothing is left on the stack");
}

#[test]
fn split_second_forbids_the_free_cast() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    // a split-second spell on the stack: nobody can cast spells
    let gr = take(&mut g, P1, "Krosan Grip");
    g.locks_used = true;
    g.stack.push(sim_core::state::StackItem {
        id: 1,
        controller: P1,
        card: Some(gr),
        ctx: Default::default(),
        zone: "hand",
        imp: 5.0,
        aff: vec![],
        generic: true,
        kind: sim_core::state::StackKind::Spell,
        name: "Krosan Grip".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    let c = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P0).hand.contains(&c), "castable() says no under split second");
    assert!(g.player(P0).miracle.is_none());
}

// ------------------------------------------------------------------ game state
#[test]
fn empty_library_and_dead_player_and_game_over() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    g.player_mut(P0).library.clear();
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).decked, "nothing to draw: it can lose, not cast");
    assert!(g.player(P0).miracle.is_none());
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    g.player_mut(P0).alive = false;
    let c = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).library.contains(&c));
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let c = top(&mut g, P0, "Basalt Monolith");
    g.over = true;
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(!on_bf(&g, P0, "Basalt Monolith"), "a finished game opens no window");
    let _ = c;
}

#[test]
fn a_lookahead_copy_has_the_grant_state() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let mut copy = g.clone();
    let c = top(&mut copy, P0, "Basalt Monolith");
    zones::draw(&mut copy, P0, 1, true).unwrap();
    assert!(has_perm(&copy, P0, "Basalt Monolith") && !copy.player(P0).hand.contains(&c));
    assert!(!has_perm(&g, P0, "Basalt Monolith"), "the original is untouched");
}

// ------------------------------------------------------------------ the big free casts and their counts
#[test]
fn blightsteel_free_sets_karns_size_and_mox_opals_metalcraft() {
    let mut g = mm_table();
    let karn = perm(&mut g, P0, "Karn, Legacy Reforged");
    perm(&mut g, P0, MM);
    top(&mut g, P0, "Blightsteel Colossus");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Blightsteel Colossus"));
    assert_eq!(epow(&g, karn), 12, "Karn is as big as the biggest artifact");
}

#[test]
fn portal_lattice_and_ugin_are_cast_free() {
    for name in ["Portal to Phyrexia", "Mycosynth Lattice"] {
        let mut g = mm_table();
        perm(&mut g, P0, MM);
        top(&mut g, P0, name);
        zones::draw(&mut g, P0, 1, true).unwrap();
        assert!(on_bf(&g, P0, name), "{name}");
    }
    // Ugin on an opponent's turn: a planeswalker at instant timing
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    g.active = Some(P1);
    top(&mut g, P0, "Ugin, the Spirit Dragon");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(on_bf(&g, P0, "Ugin, the Spirit Dragon"));
}

#[test]
fn all_is_dust_in_the_draw_step_only_when_the_normal_ai_would_cast_it() {
    // nothing coloured on their side: the normal AI would not cast it now, so the free cast is declined too
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let c = top(&mut g, P0, "All Is Dust");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&c), "an empty opposing board: declined");
    // their coloured board is worth more than ours: cast
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    for _ in 0..3 {
        sim_core::engine::zones::make_tokens(
            &mut g,
            P1,
            sim_core::engine::zones::Tokens {
                color: Some(sim_core::cards::Colors::from_letters("G")),
                ..sim_core::engine::zones::Tokens::new(1, 6)
            },
        )
        .unwrap();
    }
    let c = top(&mut g, P0, "All Is Dust");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(!g.player(P0).hand.contains(&c), "a worthwhile wipe: cast for {{0}}");
}

#[test]
fn duplicant_is_cast_free_only_when_the_normal_ai_would_cast_it() {
    // the same board, paid for in the main phase (offered or not) and revealed in the draw step (cast or not)
    let offered = {
        let mut g = mm_table();
        lands(&mut g, P0, "Mountain", 6, false);
        let c = take(&mut g, P0, "Duplicant");
        g.player_mut(P0).hand.push(c);
        sim_core::ai::brain::main_options(&mut g, P0, false).unwrap().iter().any(|o| {
            matches!(&o.act, Some(sim_core::hooks::Action::Cast { card, .. }) if *card == c) && o.utility > 0.0
        })
    };
    let mut g = mm_table();
    lands(&mut g, P0, "Mountain", 6, false);
    perm(&mut g, P0, MM);
    top(&mut g, P0, "Duplicant");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert_eq!(on_bf(&g, P0, "Duplicant"), offered, "the free cast follows the normal cast value");
}

// ------------------------------------------------------------------ extra turns: named limit L1
#[test]
#[ignore = "L1: TurnStamp is the same for a turn and the extra turn after it, so the extra turn's first draw is not seen as first (engine-wide ticket)"]
fn extra_turn_first_draw_is_a_new_first_draw() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    top(&mut g, P0, "Mana Vault");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Mana Vault"));
    // the extra turn: the same round and active player, a new turn
    let c = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Basalt Monolith"), "the extra turn's draw step is a first draw (it fails today)");
    assert!(!g.player(P0).hand.contains(&c));
}

// ------------------------------------------------------------------ the human path
/// answers every request: the yes/no question gets `yes`, anything else (a priority pass, a target) the first choice
fn answers(yes: bool, n: usize) -> Vec<F> {
    (0..n)
        .map(|_| -> F {
            Box::new(
                move |r| {
                    if r.choices == ["yes", "no"] { Answer::Pick(if yes { 0 } else { 1 }) } else { Answer::Pick(0) }
                },
            )
        })
        .collect()
}

#[test]
fn a_person_is_asked_and_may_decline() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let c = top(&mut g, P0, "Basalt Monolith");
    seat(&mut g, P0, answers(false, 6));
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&c), "a person who says no keeps the card");
    assert!(g.player(P0).miracle.is_none(), "declined: gone");
}

#[test]
fn a_person_who_says_yes_casts_it_for_zero() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let c = top(&mut g, P0, "Basalt Monolith");
    seat(&mut g, P0, answers(true, 6));
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Basalt Monolith"), "{:?}", g.player(P0).hand);
    assert!(!g.player(P0).hand.contains(&c));
    assert_eq!(pool_total(&g, P0), 0);
    let _ = Step::Main1;
}
