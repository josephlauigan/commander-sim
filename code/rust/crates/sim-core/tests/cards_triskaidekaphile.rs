//! Triskaidekaphile ({1}{U} 1/3: "You have no maximum hand size. At the beginning of your upkeep, if you have exactly
//! thirteen cards in your hand, you win the game. {3}{U}: Draw a card.") and the AI's play around it (`impls/triskaidekaphile.rs`).
//! The expected results come from the Oracle text and from the engine design (/tmp/handoff/opus-engine-design.md, unit U3), not
//! from what the engine did before. Every AI rule tested here is PROVISIONAL in the design.

mod play_common;
use play_common::*;
use sim_core::ai::{act, brain};
use sim_core::engine::{stack, turn};
use sim_core::hooks::Action;
use sim_core::human::human::{AbilityKind, abilities_of};
use sim_core::state::{DataKey, Step, Val};

const TRISK: &str = "Triskaidekaphile";
const NECRO: &str = "Necropotence";
const CRYPT: &str = "Mana Crypt";
const RING: &str = "The One Ring";
const THRASIOS: &str = "Thrasios, Triton Hero";
const GREAVES: &str = "Lightning Greaves";

/// P0 plays the tymna_thrasios_retired deck (the retired list) in its first main phase, hand empty; P1 another deck, hand empty
fn tbl() -> Game {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    g.log = Some(vec![]);
    g
}

/// P1's turn is ending: P0 is the next player, in the window before its own turn
fn before_turn(g: &mut Game) {
    g.active = Some(P1);
    g.step = Step::End;
}

fn won(g: &Game) -> bool {
    g.over && g.winner == Some(P0)
}

fn upkeep(g: &mut Game, p: PlayerId) {
    turn::upkeep(g, p).unwrap();
    stack::flush_triggers(g).unwrap();
}

/// n cards of no use (Islands) in P0's hand
fn islands(g: &mut Game, n: usize) {
    for _ in 0..n {
        hand(g, P0, &["Island"]);
    }
}

fn held(g: &Game) -> usize {
    sim_core::engine::values::hand_proper(g, P0).len()
}

fn acts(g: &Game) -> i64 {
    g.player(P0).stats.get(&sim_core::sym::intern("ty_thrasios_acts")).copied().unwrap_or(0)
}

fn opt_labels(g: &mut Game, post: Option<bool>) -> Vec<String> {
    let s = brain::Situation::new(g, P0);
    brain::hook_options(g, P0, &s, post).unwrap().into_iter().map(|o| o.label).collect()
}

// ------------------------------------------------------------------ the upkeep win and the hand size
#[test]
fn trisk_wins_with_exactly_thirteen() {
    for (n, win) in [(12, false), (13, true), (14, false), (0, false)] {
        let mut g = tbl();
        perm(&mut g, P0, TRISK);
        islands(&mut g, n);
        upkeep(&mut g, P0);
        assert_eq!(won(&g), win, "{n} cards in hand: {:?}", g.log);
        if win {
            assert_eq!(g.wintype, Some("Triskaidekaphile"));
        }
    }
}

#[test]
fn trisk_does_not_win_on_another_players_upkeep() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    islands(&mut g, 13);
    upkeep(&mut g, P1);
    assert!(!g.over);
}

/// a card held in the hand from exile (an impulse card) is not a card in the hand
#[test]
fn count_ignores_cards_held_from_exile() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    islands(&mut g, 13);
    let island = card(&g, "Island");
    g.player_mut(P0).impulse.push(island);
    assert_eq!(held(&g), 12);
    upkeep(&mut g, P0);
    assert!(!g.over, "12 real cards and one exiled card: no win");
}

#[test]
fn no_max_hand_size_while_out_and_seven_when_phased() {
    let mut g = tbl();
    let t = perm(&mut g, P0, TRISK);
    islands(&mut g, 15);
    g.step = Step::End;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 15, "no maximum hand size: nothing discarded");
    g.perm_mut(t).phased = true; // Teferi's Protection phased it out
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), 7, "phased out: discard to seven");
}

// ------------------------------------------------------------------ {3}{U}: draw a card
/// the AI's ability: offered in the window before its turn with {3}{U} (four mana, one of them blue) and under thirteen cards
#[test]
fn draw_ability_costs_3u_ai() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    islands(&mut g, 5);
    before_turn(&mut g);
    lands(&mut g, P0, "Plains", 3, false);
    assert!(opt_labels(&mut g, None).iter().all(|l| !l.contains("draw a card")), "three lands and no blue source");
    lands(&mut g, P0, "Island", 1, false);
    let s = brain::Situation::new(&mut g, P0);
    let opts = brain::hook_options(&mut g, P0, &s, None).unwrap();
    let o = opts.iter().find(|o| o.label.contains("{3}{U}: draw a card")).expect("offered with {3}{U}");
    assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert_eq!(g.player(P0).hand.len(), 6, "drew a card");
    let tapped = g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count();
    assert_eq!(tapped, 4, "four mana paid");
}

/// a person's ability: always when payable, from the pool
#[test]
fn draw_ability_costs_3u_person() {
    let mut g = tbl();
    let t = perm(&mut g, P0, TRISK);
    let h = seat(&mut g, P0, vec![pass()]);
    let _ = h;
    pool(&mut g, P0, &[('U', 1), ('C', 2)]);
    let labels: Vec<String> = abilities_of(&mut g, P0, t).unwrap().into_iter().map(|a| a.0).collect();
    assert!(labels.iter().all(|l| !l.contains("draw a card")), "three mana: {labels:?}");
    pool(&mut g, P0, &[('C', 1)]);
    let list = abilities_of(&mut g, P0, t).unwrap();
    let labels: Vec<String> = list.iter().map(|a| a.0.clone()).collect();
    let Some((_, AbilityKind::Hook(a))) = list.into_iter().find(|(l, _)| l.contains("{3}{U}: draw a card")) else {
        panic!("not offered with {{3}}{{U}} in the pool: {labels:?}")
    };
    let n = g.player(P0).hand.len();
    assert!(act::perform(&mut g, P0, &a).unwrap());
    assert_eq!(g.player(P0).hand.len(), n + 1);
    assert_eq!(pool_total(&g, P0), 0, "four mana paid from the pool");
}

/// the AI never draws its last card: with one card in the library there is no {3}{U} draw and no Thrasios
#[test]
fn ai_never_draws_its_last_card() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    perm(&mut g, P0, THRASIOS);
    islands(&mut g, 5);
    lands(&mut g, P0, "Island", 8, false);
    before_turn(&mut g);
    let len = g.player(P0).library.len();
    g.player_mut(P0).library.truncate(1);
    assert!(len > 1);
    let labels = opt_labels(&mut g, None);
    assert!(labels.iter().all(|l| !l.contains("draw a card") && !l.contains("Thrasios")), "{labels:?}");
    // two cards: the draw is offered again
    let c = card(&g, "Island");
    g.player_mut(P0).library.push(c);
    let labels = opt_labels(&mut g, None);
    assert!(labels.iter().any(|l| l.contains("draw a card")), "{labels:?}");
    // and Thrasios needs three: not with two
    assert!(labels.iter().all(|l| !l.contains("Thrasios")), "{labels:?}");
}

// ------------------------------------------------------------------ Necropotence to thirteen
#[test]
fn necro_pays_to_thirteen_at_end_step() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    perm(&mut g, P0, NECRO);
    islands(&mut g, 9);
    g.player_mut(P0).life = 30;
    g.step = Step::End;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(held(&g), 13, "{:?}", g.log);
    assert_eq!(g.player(P0).life, 26, "four cards for four life");
    assert_eq!(g.player(P0).hand.len(), 13, "no discard: no maximum hand size");
}

#[test]
fn necro_target_respects_life_floor_and_library() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    perm(&mut g, P0, NECRO);
    islands(&mut g, 9);
    // the floor: the life above `necro_floor` (10 with an empty opposing board)
    g.player_mut(P0).life = 12;
    g.step = Step::End;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(held(&g), 11, "two life above the floor: two cards");
    // one card is always left in the library
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    perm(&mut g, P0, NECRO);
    islands(&mut g, 2);
    g.player_mut(P0).life = 40;
    g.player_mut(P0).library.truncate(5);
    g.step = Step::End;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).library.len(), 1, "four of five cards bought, the last kept");
    // more than thirteen: nothing bought
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    perm(&mut g, P0, NECRO);
    islands(&mut g, 14);
    g.player_mut(P0).life = 40;
    g.step = Step::End;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 40);
    // without Triskaidekaphile the old rule: up to eight cards
    let mut g = tbl();
    perm(&mut g, P0, NECRO);
    islands(&mut g, 2);
    g.player_mut(P0).life = 40;
    g.step = Step::End;
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 34, "six cards bought: the hand of 8 without Triskaidekaphile");
    assert_eq!(g.player(P0).hand.len(), 7, "and the cleanup discards one, as before");
}

// ------------------------------------------------------------------ the window before its own turn
#[test]
fn tunes_up_before_its_turn() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    perm(&mut g, P0, THRASIOS);
    islands(&mut g, 12);
    lands(&mut g, P0, "Island", 8, false);
    before_turn(&mut g);
    brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(held(&g), 13, "{:?}", g.log);
    let a = acts(&g);
    // once at thirteen, nothing more is drawn: Thrasios is not activated afterwards
    brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(held(&g), 13);
    assert_eq!(acts(&g), a, "Thrasios was not activated at thirteen cards");
}

#[test]
fn tunes_down_with_dark_ritual() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    islands(&mut g, 13);
    hand(&mut g, P0, &["Dark Ritual"]);
    lands(&mut g, P0, "Swamp", 1, false);
    before_turn(&mut g);
    assert_eq!(held(&g), 14);
    brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(held(&g), 13, "Dark Ritual leaves the hand smaller by one: {:?}", g.log);
    assert!(g.player(P0).gy.contains(&card(&g, "Dark Ritual")));
}

/// at exactly thirteen cards no option that changes the count is taken: Mystic Confluence's draw, Brainstorm, Thrasios
#[test]
fn holds_at_thirteen() {
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    perm(&mut g, P0, THRASIOS);
    islands(&mut g, 11);
    hand(&mut g, P0, &["Mystic Confluence", "Brainstorm"]);
    lands(&mut g, P0, "Island", 9, false);
    before_turn(&mut g);
    assert_eq!(held(&g), 13);
    let a = acts(&g);
    for _ in 0..2 {
        brain::end_of_turn_window(&mut g, P0).unwrap();
    }
    assert_eq!(held(&g), 13, "{:?}", g.log);
    assert!(
        g.player(P0).hand.contains(&card(&g, "Brainstorm"))
            && g.player(P0).hand.contains(&card(&g, "Mystic Confluence"))
    );
    assert_eq!(acts(&g), a, "no Thrasios");
}

// ------------------------------------------------------------------ the batch order
/// Triskaidekaphile resolves before Mana Crypt's damage and The One Ring's burden (`CardImpl::first`), on both paths of the
/// engine's trigger batch
#[test]
fn trisk_resolves_before_mana_crypt() {
    for answerer in [true, false] {
        let mut g = tbl();
        perm(&mut g, P0, CRYPT);
        let ring = perm(&mut g, P0, RING);
        g.perm_mut(ring).data.set(DataKey::Burden, Val::Int(3));
        perm(&mut g, P0, TRISK);
        islands(&mut g, 13);
        g.player_mut(P0).life = 1;
        if answerer {
            hand(&mut g, P1, &["Azorius Guildmage"]);
        }
        assert_eq!(stack::abilities_answered(&g, None), answerer);
        upkeep(&mut g, P0);
        assert!(won(&g), "answerer {answerer}: {:?}", g.log);
        assert_eq!(g.wintype, Some("Triskaidekaphile"));
    }
}

// ------------------------------------------------------------------ Lightning Greaves
#[test]
fn greaves_moves_to_trisk_when_the_plan_is_live() {
    let mut g = tbl();
    let t = perm(&mut g, P0, TRISK);
    perm(&mut g, P0, NECRO);
    let other = token(&mut g, P0, 2);
    let gv = perm(&mut g, P0, GREAVES);
    g.perm_mut(gv).attached = Some(other);
    islands(&mut g, 9);
    g.step = Step::Main2;
    let opts = brain::main_options(&mut g, P0, true).unwrap();
    let o =
        opts.iter().find(|o| o.label.contains("move Lightning Greaves onto it")).expect("offered with the plan live");
    assert!(matches!(&o.act, Some(Action::Ability { .. })));
    assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert_eq!(g.perm(gv).attached, Some(t), "Greaves is on Triskaidekaphile");
    // not again once there
    let opts = brain::main_options(&mut g, P0, true).unwrap();
    assert!(opts.iter().all(|o| !o.label.contains("move Lightning Greaves")));
    // not with fewer than nine cards, or without Necropotence
    let mut g = tbl();
    perm(&mut g, P0, TRISK);
    perm(&mut g, P0, NECRO);
    let other = token(&mut g, P0, 2);
    let gv = perm(&mut g, P0, GREAVES);
    g.perm_mut(gv).attached = Some(other);
    islands(&mut g, 8);
    g.step = Step::Main2;
    let opts = brain::main_options(&mut g, P0, true).unwrap();
    assert!(opts.iter().all(|o| !o.label.contains("move Lightning Greaves")), "H 8");
}

// ------------------------------------------------------------------ other decks
/// a deck without the card: the guards read nothing of it
#[test]
fn other_decks_unchanged() {
    let mut g = table(&["sheoldred", "tymna_thrasios_retired"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    assert!(sim_core::impls::triskaidekaphile::trisk_live(&g, P0).is_none());
    assert!(!g.player(P0).novel_outlets);
    assert_eq!(sim_core::impls::triskaidekaphile::necro_target(&g, P0, 10), None);
}
