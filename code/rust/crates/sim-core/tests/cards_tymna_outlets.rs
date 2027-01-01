//! U1 acceptance assertions from the library-out design and the cards' Oracle text.
mod play_common;
use play_common::*;
use sim_core::ai::{act, brain};
use sim_core::engine::{combat, repl};
use sim_core::hooks::Action;
use sim_core::impls::{combos, doomsday, library_out as out, tymna_lines};
use sim_core::state::{DataKey, Step, Val};
use std::sync::{Arc, Mutex};

const DOOM: &str = "Doctor Doom, Unrivaled";
const FB: &str = "Fblthp, Impossibly Lost";
const CONSULT: &str = "Demonic Consultation";
const PACT: &str = "Tainted Pact";
const EXILE_LINE: &str = "combo: Doctor Doom + Demonic Consultation / Tainted Pact";
const NECRO_LINE: &str = "combo: Doctor Doom + Necropotence";

fn tbl() -> Game {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    g.log = Some(vec![]);
    g
}
fn library(g: &mut Game, n: usize) {
    g.player_mut(P0).library.truncate(n);
    assert_eq!(g.player(P0).library.len(), n);
}
fn labels(g: &mut Game) -> Vec<String> {
    brain::main_options(g, P0, false).unwrap().into_iter().map(|o| o.label).collect()
}
fn go(g: &mut Game, label: &str) {
    let o = brain::main_options(g, P0, false)
        .unwrap()
        .into_iter()
        .find(|o| o.label == label)
        .unwrap_or_else(|| panic!("missing {label}: {:?}", labels(g)));
    assert!(act::perform(g, P0, o.act.as_ref().unwrap()).unwrap());
}
fn doom_game(cards: &[&str]) -> Game {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    hand(&mut g, P0, cards);
    lands(&mut g, P0, "Swamp", 3, false);
    g
}
fn won(g: &Game, kind: &'static str) {
    assert_eq!(g.winner, Some(P0), "{:?}", g.log);
    assert_eq!(g.wintype, Some(kind));
}
fn removal(g: &mut Game, when: &'static str, spell: &'static str, mana: &[(char, u32)]) {
    hand(g, P1, &[spell]);
    pool(g, P1, mana);
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut done = done.lock().unwrap();
            if !*done && r.prompt.contains(when) {
                *done = true;
                return Answer::Action(json!({"do":"cast", "card":0}));
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        Answer::Pick(
            r.choices.iter().position(|s| s.contains(if when.starts_with("Fblthp") { FB } else { DOOM })).unwrap_or(0),
        )
    }));
    h.set_autopass("all");
    g.humans.add(P1, h);
}
#[test]
fn doom_tap_draws_loses_one_no_win_with_cards_left() {
    let mut g = doom_game(&[]);
    library(&mut g, 10);
    let life = g.player(P0).life;
    assert!(out::doom_activate(&mut g, P0).unwrap());
    assert_eq!((g.player(P0).hand.len(), g.player(P0).library.len(), g.player(P0).life), (1, 9, life - 1));
    assert!(g.perm(perms_named(&g, P0, DOOM)[0]).tapped);
    assert!(!g.over);
}
#[test]
fn doom_tap_with_one_card_left_wins() {
    let mut g = doom_game(&[]);
    library(&mut g, 1);
    out::doom_activate(&mut g, P0).unwrap();
    won(&g, "Doctor Doom");
}
#[test]
fn doom_tap_with_empty_library_at_one_life_wins() {
    let mut g = doom_game(&[]);
    library(&mut g, 0);
    g.player_mut(P0).life = 1;
    out::doom_activate(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 0);
    won(&g, "Doctor Doom");
}
#[test]
fn sick_doom_is_not_ready_greaves_makes_it_ready() {
    let mut g = doom_game(&[]);
    let d = perms_named(&g, P0, DOOM)[0];
    g.perm_mut(d).sick = true;
    assert_eq!(out::doom_ready(&g, P0), None);
    let e = perm(&mut g, P0, "Lightning Greaves");
    g.perm_mut(e).attached = Some(d);
    assert_eq!(out::doom_ready(&g, P0), Some(d));
}
#[test]
fn doom_ability_countered_by_tidebinder_does_nothing() {
    let mut g = doom_game(&[]);
    library(&mut g, 0);
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    lands(&mut g, P1, "Island", 3, false);
    let d = perms_named(&g, P0, DOOM)[0];
    let life = g.player(P0).life;
    assert!(out::doom_activate(&mut g, P0).unwrap());
    assert!(!g.over);
    assert!(g.perm(d).tapped && g.perm(d).neutered);
    assert_eq!(g.player(P0).life, life);
    assert!(has_perm(&g, P1, "Tishana's Tidebinder"));
}
#[test]
fn needle_or_flute_on_doom_is_no_outlet() {
    for name in ["Pithing Needle", "Disruptor Flute"] {
        let mut g = doom_game(&[CONSULT]);
        let n = perm(&mut g, P1, name);
        let c = card(&g, DOOM);
        g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
        if name == "Disruptor Flute" {
            g.flutes.retain(|&(m, _)| m != n);
            g.flutes.push((n, c));
        }
        assert_eq!(out::doom_ready(&g, P0), None, "{name}");
        assert!(!labels(&mut g).iter().any(|s| s == EXILE_LINE));
    }
}
#[test]
fn ai_goes_doom_plus_pact_unlocked() {
    let mut g = doom_game(&[PACT, CONSULT]);
    hand(&mut g, P1, &["Island"]);
    go(&mut g, EXILE_LINE);
    won(&g, "Doctor Doom");
    assert!(g.player(P0).gy.contains(&card(&g, PACT)));
    assert!(!g.player(P0).gy.contains(&card(&g, CONSULT)));
}
#[test]
fn ai_uses_consultation_under_silence() {
    let mut g = doom_game(&[PACT, CONSULT]);
    g.locks_used = true;
    g.silence = Some((g.turn_stamp(), P0));
    go(&mut g, EXILE_LINE);
    won(&g, "Doctor Doom");
    assert!(g.player(P0).gy.contains(&card(&g, CONSULT)));
}
#[test]
fn doom_removed_in_response_to_pact_takes_a_card() {
    let mut g = doom_game(&[PACT]);
    let n = g.player(P0).library.len();
    let top = *g.player(P0).library.last().unwrap();
    removal(&mut g, "Tainted Pact", "Swords to Plowshares", &[('W', 1)]);
    go(&mut g, EXILE_LINE);
    assert!(!has_perm(&g, P0, DOOM));
    assert_eq!(g.player(P0).library.len(), n - 1);
    assert!(g.player(P0).hand.contains(&top));
    assert!(!g.over && g.player(P0).alive);
}
#[test]
fn doom_removed_in_response_to_consultation_names_a_card() {
    let named = |reverse| {
        let mut g = doom_game(&[CONSULT]);
        if reverse {
            g.player_mut(P0).library.reverse();
        }
        let n = g.player(P0).library.len();
        removal(&mut g, "Demonic Consultation", "Swords to Plowshares", &[('W', 1)]);
        go(&mut g, EXILE_LINE);
        assert!(!has_perm(&g, P0, DOOM));
        assert!(g.player(P0).library.len() < n);
        assert!(!g.over && g.player(P0).alive);
        g.log.unwrap().into_iter().find(|s| s.contains(" names ")).unwrap()
    };
    let (a, b) = (named(false), named(true));
    assert_eq!(a, b);
    assert!(!a.contains("a card that is not"));
}
#[test]
fn necro_pays_the_library_away_then_doom_wins() {
    let mut g = doom_game(&[]);
    perm(&mut g, P0, "Necropotence");
    library(&mut g, 12);
    g.player_mut(P0).life = 20;
    go(&mut g, NECRO_LINE);
    assert_eq!(g.player(P0).life, 7);
    assert_eq!(g.player(P0).necro_wait.len(), 12);
    won(&g, "Doctor Doom");
}
#[test]
fn necro_line_not_offered_when_library_is_not_below_life() {
    let mut g = doom_game(&[]);
    perm(&mut g, P0, "Necropotence");
    library(&mut g, 25);
    g.player_mut(P0).life = 20;
    assert!(!labels(&mut g).iter().any(|s| s == NECRO_LINE));
}
#[test]
fn greaves_moves_onto_a_sick_doom_and_the_line_wins() {
    let mut g = doom_game(&[PACT]);
    let d = perms_named(&g, P0, DOOM)[0];
    g.perm_mut(d).sick = true;
    let other = token(&mut g, P0, 1);
    let e = perm(&mut g, P0, "Lightning Greaves");
    g.perm_mut(e).attached = Some(other);
    go(&mut g, EXILE_LINE);
    assert_eq!(g.perm(e).attached, Some(d));
    won(&g, "Doctor Doom");
}
#[test]
fn abolisher_and_teferi_count_as_a_lock() {
    let mut shared_missing = vec![];
    for name in ["Grand Abolisher", "Teferi, Time Raveler"] {
        let mut g = doom_game(&[PACT, CONSULT]);
        perm(&mut g, P0, name);
        let shared_lock = doomsday::silence_up(&g, P0);
        go(&mut g, EXILE_LINE);
        won(&g, "Doctor Doom");
        assert!(g.player(P0).gy.contains(&card(&g, CONSULT)), "{name}");
        if !shared_lock {
            shared_missing.push(name);
        }
    }
    assert!(shared_missing.is_empty(), "doomsday::silence_up misses {shared_missing:?}");
}
#[test]
fn exile_spell_importance_reads_the_outlet() {
    let mut g = tbl();
    let c = card(&g, CONSULT);
    let imp = g.registry.get(c).unwrap().spell_imp.unwrap();
    assert_eq!(imp(&g, P0, c), 0.0);
    perm(&mut g, P0, DOOM);
    assert_eq!(imp(&g, P0, c), 9.0);
    // the Maniac needs a draw: at the next draw step it is very likely, with a way to draw now it wins
    let mut g = table(&["karn_gilded", "sheoldred"]);
    perm(&mut g, P0, "Laboratory Maniac");
    assert_eq!(imp(&g, P0, c), 8.0);
    perm(&mut g, P0, "Mind Stone");
    lands(&mut g, P0, "Island", 1, false);
    assert_eq!(imp(&g, P0, c), 9.0);
}
fn fblthp_game() -> (Game, PermId, PermId) {
    let mut g = tbl();
    let f = perm(&mut g, P0, FB);
    g.perm_mut(f).sick = true;
    let a = token(&mut g, P0, 2);
    (g, f, a)
}
#[test]
fn fblthp_trigger_draws_two_and_shuffles_him_in() {
    let (mut g, f, _) = fblthp_game();
    library(&mut g, 20);
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 2);
    assert!(!g.perm(f).on_bf);
    assert_eq!(g.player(P0).library.len(), 19);
    assert!(g.player(P0).library.contains(&card(&g, FB)));
    assert!(!g.over);
}
#[test]
fn one_trigger_for_two_opponents_hit() {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred", "gix", "karn_gilded"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    let f = perm(&mut g, P0, FB);
    g.perm_mut(f).sick = true;
    token(&mut g, P0, 2);
    token(&mut g, P0, 2);
    // Select both tokens and split them across the first two opponents.
    seat(&mut g, P0, vec![picks(&[0, 1]), pick(3), pick(0), pick(1)]);
    combat::combat(&mut g, P0).unwrap();
    assert!(g.player(P1).life < 40 && g.player(P2).life < 40);
    assert_eq!(g.player(P0).hand.len(), 2);
}
#[test]
fn double_strike_shuffles_the_source_before_regular_damage() {
    let (mut g, f, a) = fblthp_game();
    sim_core::engine::zones::leave(&mut g, a).unwrap();
    perm(&mut g, P0, "Fencing Ace");
    library(&mut g, 20);
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 2);
    assert!(!g.perm(f).on_bf);
    assert_eq!(g.player(P0).library.len(), 19);
}
#[test]
fn planeswalker_only_or_prevented_damage_gives_no_trigger() {
    let (mut g, _, _) = fblthp_game();
    g.player_mut(P1).ring_prot = true;
    combat::combat(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.is_empty());
    // A planeswalker hit contributes no player connector to the combat batch.
    let (mut g, _, a) = fblthp_game();
    let walker = perm(&mut g, P1, "Teferi, Time Raveler");
    g.perm_mut(walker).loyalty = Some(20);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "attack" {
            Answer::Picks(vec![0])
        } else if r.kind == "priority" {
            Answer::Action(json!({"do":"pass"}))
        } else {
            Answer::Pick(r.choices.iter().position(|s| s.contains("Teferi")).unwrap_or(0))
        }
    }));
    g.humans.add(P0, h);
    combat::combat(&mut g, P0).unwrap();
    assert!(g.perm(a).tapped);
    assert!(g.perm(walker).loyalty.unwrap() < 20);
    assert!(g.player(P0).hand.is_empty());
}
#[test]
fn fblthp_with_empty_library_wins_in_combat() {
    let (mut g, _, _) = fblthp_game();
    library(&mut g, 0);
    combat::combat(&mut g, P0).unwrap();
    won(&g, "Fblthp");
}
#[test]
fn fblthp_with_one_card_wins() {
    let (mut g, _, _) = fblthp_game();
    library(&mut g, 1);
    combat::combat(&mut g, P0).unwrap();
    won(&g, "Fblthp");
}
#[test]
fn infect_damage_triggers_fblthp() {
    let (mut g, f, a) = fblthp_game();
    sim_core::engine::zones::leave(&mut g, a).unwrap();
    perm(&mut g, P0, "Blightsteel Colossus");
    // Limit the attack to one poison to observe the mandatory trigger independently of game end.
    let b = perms_named(&g, P0, "Blightsteel Colossus")[0];
    g.perm_mut(b).pow = 1;
    combat::combat(&mut g, P0).unwrap();
    assert!(g.player(P1).poison > 0);
    assert_eq!(g.player(P0).hand.len(), 2);
    assert!(!g.perm(f).on_bf);
}
#[test]
fn neutered_fblthp_does_not_trigger() {
    let (mut g, f, _) = fblthp_game();
    g.perm_mut(f).neutered = true;
    combat::combat(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.is_empty());
    assert!(g.perm(f).on_bf);
}
fn arm_game() -> Game {
    let mut g = tbl();
    hand(&mut g, P0, &[FB, CONSULT]);
    lands(&mut g, P0, "Island", 2, false);
    lands(&mut g, P0, "Swamp", 1, false);
    token(&mut g, P0, 2);
    g
}
#[test]
fn ai_arms_fblthp_and_wins() {
    let mut g = arm_game();
    go(&mut g, "Fblthp line");
    assert_eq!(g.player(P0).fblthp_armed, Some(g.player(P0).turns));
    combat::combat(&mut g, P0).unwrap();
    won(&g, "Fblthp");
    assert!(g.player(P0).gy.contains(&card(&g, CONSULT)));
}
#[test]
fn armed_turn_keeps_the_exile_spell_mana() {
    let mut g = arm_game();
    hand(&mut g, P0, &["Duress"]);
    go(&mut g, "Fblthp line");
    let duress = card(&g, "Duress");
    assert!(
        !brain::main_options(&mut g, P0, false)
            .unwrap()
            .iter()
            .any(|o| matches!(o.act,Some(Action::Cast {card,..}) if card==duress))
    );
}
#[test]
fn armed_attack_sends_a_connector() {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred", "gix"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    for q in [P1, P2] {
        g.player_mut(q).hand.clear();
    }
    hand(&mut g, P0, &[FB, CONSULT]);
    lands(&mut g, P0, "Island", 2, false);
    lands(&mut g, P0, "Swamp", 1, false);
    token(&mut g, P0, 2);
    token(&mut g, P1, 5);
    go(&mut g, "Fblthp line");
    combat::combat(&mut g, P0).unwrap();
    assert!(g.atk_targets.iter().any(|(_, q)| *q == P2));
    won(&g, "Fblthp");
}
#[test]
fn countered_consultation_trigger_still_draws_two() {
    let mut g = arm_game();
    go(&mut g, "Fblthp line");
    removal(&mut g, "Demonic Consultation", "Counterspell", &[('U', 2)]);
    let n = g.player(P0).library.len();
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 2);
    assert_eq!(g.player(P0).library.len(), n - 1);
    assert!(!has_perm(&g, P0, FB));
    assert!(g.player(P0).alive && !g.over);
    assert_eq!(g.player(P0).lib_win_pending, 0);
}
/// the plan's value-0 row (data/plans/tymna_thrasios_retired.toml) keeps both exile spells out of the AI's plain casts: neither is
/// cast as a tutor or a draw spell, with mana for both and no outlet in play. This deck is the only one that plays Tainted
/// Pact, since its Karn, Gilded Guardian row left with the card (cards_karn_gilded_selfdeck.rs checks Consultation only)
#[test]
fn the_exile_spells_are_never_plain_casts_in_this_deck() {
    let mut g = tbl();
    hand(&mut g, P0, &[CONSULT, PACT]);
    lands(&mut g, P0, "Island", 3, false);
    lands(&mut g, P0, "Swamp", 3, false);
    let casts: Vec<String> = brain::main_options(&mut g, P0, false)
        .unwrap()
        .into_iter()
        .filter(
            |o| matches!(&o.act, Some(Action::Cast { card, .. }) if [CONSULT, PACT].contains(&&*g.db.get(*card).name)),
        )
        .map(|o| o.label)
        .collect();
    assert_eq!(casts, Vec::<String>::new(), "no plain cast of either: {:?}", labels(&mut g));
}
#[test]
fn no_arming_without_an_emptier_or_a_connector() {
    for emptier in [true, false] {
        let mut g = tbl();
        hand(&mut g, P0, &[FB]);
        lands(&mut g, P0, "Island", 3, false);
        lands(&mut g, P0, "Swamp", 1, false);
        if emptier {
            hand(&mut g, P0, &[CONSULT]);
        } else {
            token(&mut g, P0, 2);
        }
        assert!(!labels(&mut g).iter().any(|s| s == "Fblthp line"));
        let c = card(&g, FB);
        assert_eq!(g.registry.get(c).unwrap().prio.unwrap()(&g, P0, c), 0);
    }
}
#[test]
fn remora_and_ring_decline_with_empty_library() {
    for key in ["tymna_thrasios_retired", "sheoldred"] {
        let mut g = table(&[key, "sheoldred"]);
        g.active = Some(P1);
        g.player_mut(P0).hand.clear();
        g.player_mut(P0).library.clear();
        perm(&mut g, P0, "Necropotence");
        perm(&mut g, P0, "Mystic Remora");
        let c = hand(&mut g, P1, &["Dark Ritual"])[0];
        pool(&mut g, P1, &[('B', 1)]);
        let _ = sim_core::engine::cast::cast_card(&mut g, P1, c, "hand", sim_core::state::Ctx::default()).unwrap();
        assert_eq!(g.player(P0).decked, key == "sheoldred");
        if key == "tymna_thrasios_retired" {
            assert!(g.player(P0).alive);
        }
    }
    let mut g = tbl();
    let r = perm(&mut g, P0, "The One Ring");
    g.player_mut(P0).library.clear();
    let opts = g.registry.get(card(&g, "The One Ring")).unwrap().options.unwrap();
    assert!(opts(&mut g, r, P0, Some(false)).unwrap().is_empty());
}
#[test]
fn other_decks_unchanged_by_the_gates() {
    for key in ["sheoldred", "gix", "karn_gilded", "scion_dragons_retired"] {
        let mut g = table(&[key, "sheoldred"]);
        g.active = Some(P0);
        g.step = Step::Main1;
        hand(&mut g, P0, &[CONSULT]);
        if key == "gix" {
            perm(&mut g, P0, "Necropotence");
        }
        if key == "karn_gilded" {
            perm(&mut g, P0, "Laboratory Maniac");
        }
        assert!(!g.player(P0).novel_outlets);
        let mut opts = brain::main_options(&mut g, P0, false).unwrap();
        let labels: Vec<_> = opts.iter().map(|o| o.label.clone()).collect();
        let before = combos::missing_pieces(&g, P0);
        assert!(!combos::is_piece_name("Necropotence"), "the Doom line is quiet for Gix");
        let appended = combos::all().len() - 2;
        assert!(combos::deck_combos(&g, P0).iter().all(|&i| i < appended));
        assert!(!before.contains(&card(&g, DOOM)));
        tymna_lines::filter_opts(&mut g, P0, &mut opts).unwrap();
        assert_eq!(labels, opts.iter().map(|o| o.label.clone()).collect::<Vec<_>>());
        assert_eq!(before, combos::missing_pieces(&g, P0));
        assert_eq!(out::outlet_live(&g, P0), repl::labman(&g, P0));
        // The appended catalogue contributes no missing piece to a deck without Doom.
        for cmb in &combos::all()[combos::all().len() - 2..] {
            assert!(!(cmb.ready)(&g, P0).0);
        }
    }
}

#[test]
fn doom_removed_in_response_to_its_ability_still_wins() {
    let mut g = doom_game(&[]);
    library(&mut g, 1);
    removal(&mut g, "draw a card and lose 1 life", "Swords to Plowshares", &[('W', 1)]);
    out::doom_activate(&mut g, P0).unwrap();
    assert!(!has_perm(&g, P0, DOOM));
    won(&g, "Doctor Doom");
}
#[test]
fn fblthp_removed_in_response_does_not_shuffle_another_object() {
    let mut g = arm_game();
    go(&mut g, "Fblthp line");
    removal(&mut g, FB, "Swords to Plowshares", &[('W', 1)]);
    combat::combat(&mut g, P0).unwrap();
    won(&g, "Fblthp");
    assert!(g.player(P0).library.is_empty());
    assert!(g.player(P0).exile.contains(&card(&g, FB)));
    assert_eq!(g.player(P0).lib_win_pending, 0);
}
#[test]
fn fblthp_ability_counter_leaves_an_empty_library_without_a_win() {
    let mut g = arm_game();
    go(&mut g, "Fblthp line");
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    lands(&mut g, P1, "Island", 3, false);
    combat::combat(&mut g, P0).unwrap();
    assert!(g.player(P0).library.is_empty());
    assert!(!g.over && g.player(P0).alive);
    assert!(has_perm(&g, P0, FB));
    assert_eq!(g.player(P0).lib_win_pending, 0);
}
#[test]
fn fblthp_during_another_players_turn_and_phased_fblthp_do_not_trigger() {
    for other_turn in [false, true] {
        let (mut g, f, a) = fblthp_game();
        if other_turn {
            g.active = Some(P1);
        } else {
            g.perm_mut(f).phased = true;
        }
        out::fblthp_damage(&mut g, P0, &[a]).unwrap();
        assert!(g.player(P0).hand.is_empty());
        assert!(g.perm(f).on_bf);
    }
}
#[test]
fn doom_options_draw_before_its_turn_and_upkeep_can_win() {
    let mut g = doom_game(&[]);
    let d = perms_named(&g, P0, DOOM)[0];
    let imp = *g.registry.get(card(&g, DOOM)).unwrap();
    assert!(imp.options.unwrap()(&mut g, d, P0, Some(false)).unwrap().is_empty());
    g.active = Some(P1);
    let options = imp.options.unwrap()(&mut g, d, P0, None).unwrap();
    assert_eq!(options.len(), 1);
    assert_eq!(options[0].utility, 2.5);
    g.active = Some(P0);
    g.step = Step::Start;
    library(&mut g, 1);
    imp.upkeep.unwrap()(&mut g, d, P0).unwrap();
    won(&g, "Doctor Doom");
}
#[test]
fn arming_reserves_black_instead_of_spending_it_on_fblthps_generic_cost() {
    let mut g = tbl();
    hand(&mut g, P0, &[FB, CONSULT]);
    lands(&mut g, P0, "Swamp", 1, false);
    lands(&mut g, P0, "Island", 2, false);
    token(&mut g, P0, 2);
    go(&mut g, "Fblthp line");
    combat::combat(&mut g, P0).unwrap();
    won(&g, "Fblthp");
}

#[test]
fn a_temporary_haste_grant_makes_a_sick_creature_a_connector() {
    let mut g = arm_game();
    let a = g.player(P0).perms[0];
    g.perm_mut(a).sick = true;
    assert!(!out::fblthp_armable(&g, P0, true));
    g.player_mut(P0).haste_all = true;
    assert!(out::fblthp_armable(&g, P0, true));
    go(&mut g, "Fblthp line");
    g.player_mut(P0).combat_no = 1;
    let groups = out::fblthp_groups(&g, P0, vec![], &[a]);
    assert_eq!(groups, vec![(P1, vec![a])]);
}
