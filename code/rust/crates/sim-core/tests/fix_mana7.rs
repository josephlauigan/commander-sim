//! The fifth mana repair: the classes behind the review's witnesses (adv_fix_mana5.rs) and their other cards.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::mana::{next_turn_mana, pay};
use sim_core::engine::{stack, turn};
use sim_core::human::mana as hm;
use sim_core::state::Step;

fn board() -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters("WUBRG");
    g.player_mut(P0).turns = 10;
    g.step = Step::Main1;
    g
}

fn upkeep(g: &mut Game, p: PlayerId) {
    turn::upkeep(g, p).unwrap();
    stack::flush_triggers(g).unwrap();
}

fn untapped(g: &Game) -> usize {
    g.player(P0).lands.iter().filter(|&&l| !g.perm(l).tapped).count()
}

// ------------------------------------------------------------------ sources that give something up are kept

#[test]
fn the_ai_keeps_its_food_and_its_spirit_guide() {
    let mut g = board();
    lands(&mut g, P0, "Forest", 1, false);
    perm(&mut g, P0, "Gilded Goose");
    g.player_mut(P0).foods = 1;
    hand(&mut g, P0, &["Elvish Spirit Guide"]);
    assert!(pay(&mut g, P0, 0, "G", false).unwrap().ok());
    assert_eq!((g.player(P0).foods, g.player(P0).hand.len(), untapped(&g)), (1, 1, 0));
}

#[test]
fn the_ai_spends_the_food_when_nothing_else_pays() {
    let mut g = board();
    perm(&mut g, P0, "Gilded Goose");
    g.player_mut(P0).foods = 1;
    assert!(pay(&mut g, P0, 0, "G", false).unwrap().ok());
    assert_eq!(g.player(P0).foods, 0);
}

#[test]
fn a_person_keeps_the_food_and_is_asked_before_giving_it_up() {
    let mut g = board();
    lands(&mut g, P0, "Forest", 1, false);
    perm(&mut g, P0, "Gilded Goose");
    g.player_mut(P0).foods = 1;
    let mut h = g.clone();
    let s = seat(&mut h, P0, vec![]);
    assert!(hm::tap_to_pay(&mut h, P0, 0, "G").unwrap());
    assert_eq!((s.asked().len(), h.player(P0).foods), (0, 1), "the Forest pays without a question");
    let s = seat(&mut g, P0, vec![pick(1)]);
    assert!(!hm::tap_to_pay(&mut g, P0, 1, "G").unwrap());
    assert_eq!((s.asked().len(), g.player(P0).foods, untapped(&g)), (1, 1, 1), "no: nothing is tapped or eaten");
}

// ------------------------------------------------------------------ a payment that takes the last life asks

#[test]
fn a_payment_that_takes_a_person_to_0_life_asks_first() {
    let mut g = board();
    lands(&mut g, P0, "Ancient Tomb", 1, false);
    g.player_mut(P0).life = 2;
    let mut yes_g = g.clone();
    let s = seat(&mut g, P0, vec![pick(1)]);
    assert!(!hm::tap_to_pay(&mut g, P0, 2, "").unwrap());
    assert_eq!((s.asked().len(), g.player(P0).life, untapped(&g)), (1, 2, 1), "no changes nothing");
    let s = seat(&mut yes_g, P0, vec![pick(0)]);
    assert!(hm::tap_to_pay(&mut yes_g, P0, 2, "").unwrap());
    assert_eq!((s.asked().len(), yes_g.player(P0).life), (1, 0));
}

#[test]
fn a_payment_that_leaves_life_does_not_ask() {
    let mut g = board();
    lands(&mut g, P0, "Ancient Tomb", 1, false);
    g.player_mut(P0).life = 3;
    let s = seat(&mut g, P0, vec![]);
    assert!(hm::tap_to_pay(&mut g, P0, 2, "").unwrap());
    assert_eq!((s.asked().len(), g.player(P0).life), (0, 1));
}

// ------------------------------------------------------------------ "unless you pay": untapped lands may pay

/// a person with `n` untapped `land` and an empty pool takes their upkeep, saying yes: (questions, the card is still
/// there, lands untapped)
fn upkeep_cost(card: &str, land: &str, n: usize) -> (usize, bool, usize) {
    let mut g = board();
    lands(&mut g, P0, land, n, false);
    perm(&mut g, P0, card);
    let s = seat(&mut g, P0, vec![pick(0), pick(0), pick(0)]);
    upkeep(&mut g, P0);
    (s.asked().len(), has_perm(&g, P0, card), untapped(&g))
}

#[test]
fn a_person_pays_dracos_upkeep_from_untapped_lands() {
    // (domain: {10} less {2} for the one basic land type)
    let (asked, there, left) = upkeep_cost("Draco", "Forest", 10);
    assert!(asked >= 1 && there, "asked {asked}, Draco there {there}");
    assert_eq!(left, 2);
}

#[test]
fn a_person_pays_elephant_grass_and_the_echoes_from_untapped_lands() {
    for (card, land, n) in
        [("Elephant Grass", "Forest", 1), ("Urza's Blueprints", "Forest", 6), ("Mogg War Marshal", "Mountain", 2)]
    {
        let (asked, there, left) = upkeep_cost(card, land, n);
        assert!(asked >= 1 && there, "{card}: asked {asked}, still there {there}");
        assert_eq!(left, 0, "{card}");
    }
}

#[test]
fn a_person_pays_a_pact_from_untapped_lands() {
    let mut g = board();
    lands(&mut g, P0, "Forest", 4, false);
    g.player_mut(P0).pact_debts.push((2, "GG".to_string()));
    let s = seat(&mut g, P0, vec![pick(0), pick(0)]);
    upkeep(&mut g, P0);
    assert!(!s.asked().is_empty());
    assert!(g.player(P0).alive && g.player(P0).life > 0, "paid, not lost");
    assert_eq!(untapped(&g), 0);
}

#[test]
fn a_person_who_says_no_taps_nothing_for_the_echo() {
    let mut g = board();
    lands(&mut g, P0, "Forest", 6, false);
    perm(&mut g, P0, "Urza's Blueprints");
    seat(&mut g, P0, vec![pick(1)]);
    upkeep(&mut g, P0);
    assert!(!has_perm(&g, P0, "Urza's Blueprints"));
    assert_eq!(untapped(&g), 6);
}

// ------------------------------------------------------------------ next turn's mana

#[test]
fn a_signet_counts_next_turn_only_with_mana_to_activate_it() {
    let mut g = board();
    perm(&mut g, P0, "Dimir Signet");
    assert_eq!(next_turn_mana(&g, P0), 0);
    lands(&mut g, P0, "Island", 1, false);
    assert_eq!(next_turn_mana(&g, P0), 2);
}

// ------------------------------------------------------------------ the city's blessing

#[test]
fn treasures_and_lands_count_for_the_citys_blessing_and_it_stays() {
    use sim_core::impls::lands::city_blessing;
    let mut g = board();
    lands(&mut g, P0, "Forest", 5, false);
    g.player_mut(P0).treasures = 4;
    assert!(!city_blessing(&mut g, P0));
    g.player_mut(P0).foods = 1;
    assert!(city_blessing(&mut g, P0));
    g.player_mut(P0).treasures = 0;
    assert!(city_blessing(&mut g, P0), "once had, kept (CR 702.131c)");
}
