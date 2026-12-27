//! Practice mode: a person casting Snuff Out from their hand may pay its alternative cost, 4 life, instead of its mana
//! cost when they control a Swamp. Oracle text: "If you control a Swamp, you may pay 4 life rather than pay this spell's
//! mana cost. Destroy target nonblack creature. It can't be regenerated." Rules checked: the choice is the person's
//! (any life total of 4 or more, unlike the AI's "above 12"), the cost increases still apply to a spell cast for its
//! alternative cost (Thalia), and nothing is paid when the person backs out. The AI's own cast is covered at the end.

mod play_common;
use play_common::*;
use sim_core::ids::CardId;

fn named(g: &Game, cs: &[CardId], name: &str) -> bool {
    cs.iter().any(|&c| &*g.db.get(c).name == name)
}
fn in_hand(g: &Game, p: PlayerId, name: &str) -> bool {
    named(g, &g.player(p).hand, name)
}
fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    named(g, &g.player(p).gy, name)
}
fn asked(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().map(|r| format!("{}: {} {:?}", r.kind, r.prompt, r.choices)).collect()
}
fn told(h: &ScriptHuman) -> Vec<String> {
    h.told().into_iter().map(|t| t.1).collect()
}
fn cast0() -> F {
    act(json!({"do": "cast", "card": 0}))
}

/// the person (P0) holds Snuff Out with `land` on the battlefield (one copy) and an opposing Llanowar Elves; empty pool
fn table_with_snuff(land: &str) -> Game {
    let mut g = table(&["sheoldred", "seph"]);
    hand(&mut g, P0, &["Snuff Out"]);
    lands(&mut g, P0, land, 1, false);
    perm(&mut g, P1, "Llanowar Elves");
    g
}

#[test]
fn snuff_out_with_a_swamp_and_no_mana_costs_4_life() {
    let mut g = table_with_snuff("Swamp");
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("life")]);
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "destroyed; asked {:?} told {:?}", asked(&h), told(&h));
    assert_eq!(g.player(P0).life, life - 4, "exactly 4 life");
    assert_eq!(pool_total(&g, P0), 0, "no mana was spent");
    assert!(in_gy(&g, P0, "Snuff Out") && !in_hand(&g, P0, "Snuff Out"));
}

#[test]
fn snuff_out_with_mana_asks_how_you_pay_and_mana_leaves_life_alone() {
    let mut g = table_with_snuff("Swamp");
    pool(&mut g, P0, &[('B', 5)]);
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("pay {3}{B}")]);
    let qs: Vec<_> = h.asked().into_iter().filter(|r| r.prompt == "Snuff Out: how do you pay?").collect();
    assert_eq!(qs.len(), 1, "asked once; asked {:?}", asked(&h));
    assert_eq!(qs[0].choices.len(), 3, "two labels and cancel: {:?}", qs[0].choices);
    assert!(qs[0].choices[0].contains("{3}{B}") && qs[0].choices[1].contains("4 life"), "{:?}", qs[0].choices);
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "told {:?}", told(&h));
    assert_eq!(g.player(P0).life, life, "life unchanged");
    assert_eq!(pool_total(&g, P0), 1, "{{3}}{{B}} spent from {{B}}x5");
}

#[test]
fn snuff_out_with_mana_the_alternative_loses_4_life_and_spends_nothing() {
    let mut g = table_with_snuff("Swamp");
    pool(&mut g, P0, &[('B', 5)]);
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("4 life")]);
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "told {:?} asked {:?}", told(&h), asked(&h));
    assert_eq!(g.player(P0).life, life - 4);
    assert_eq!(pool_total(&g, P0), 5, "pool unchanged");
    assert!(in_gy(&g, P0, "Snuff Out"));
}

#[test]
fn snuff_out_without_a_swamp_and_no_mana_is_refused() {
    let mut g = table_with_snuff("Mountain");
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0()]);
    assert!(has_perm(&g, P1, "Llanowar Elves"), "nothing destroyed");
    assert!(in_hand(&g, P0, "Snuff Out"), "still in hand; told {:?}", told(&h));
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (life, 0), "nothing paid");
}

#[test]
fn snuff_out_at_3_life_does_not_offer_the_alternative() {
    let mut g = table_with_snuff("Swamp");
    g.player_mut(P0).life = 3;
    let h = main(&mut g, P0, vec![cast0()]);
    assert!(has_perm(&g, P1, "Llanowar Elves") && in_hand(&g, P0, "Snuff Out"), "refused; told {:?}", told(&h));
    assert_eq!(g.player(P0).life, 3);
    // with mana the cast goes through normally, with no choice of how to pay
    let mut g = table_with_snuff("Swamp");
    g.player_mut(P0).life = 3;
    pool(&mut g, P0, &[('B', 4)]);
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves")]);
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "told {:?}", told(&h));
    assert!(!asked(&h).iter().any(|a| a.contains("how do you pay")), "no choice: {:?}", asked(&h));
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (3, 0), "mana paid, life kept");
}

#[test]
fn snuff_out_at_4_or_5_life_is_the_persons_choice() {
    // the AI wants more than 12 life; a person may choose it at 5 (and at 4: rules-legal, though it loses the game)
    let mut g = table_with_snuff("Swamp");
    g.player_mut(P0).life = 5;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("life")]);
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "told {:?} asked {:?}", told(&h), asked(&h));
    assert_eq!(g.player(P0).life, 1);
    let mut g = table_with_snuff("Swamp");
    g.player_mut(P0).life = 4;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("life")]);
    assert!(!in_hand(&g, P0, "Snuff Out"), "cast; told {:?} asked {:?}", told(&h), asked(&h));
    assert_eq!(g.player(P0).life, 0, "paid 4 of 4");
    assert!(!g.player(P0).alive, "a player at 0 life is out of the game");
}

#[test]
fn snuff_out_with_a_cost_increase_needs_the_tax_in_mana() {
    // Thalia taxes noncreature spells {1}, an alternative cost included
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    pool(&mut g, P0, &[('B', 1)]);
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("life")]);
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "told {:?} asked {:?}", told(&h), asked(&h));
    assert_eq!(g.player(P0).life, life - 4, "4 life");
    assert_eq!(pool_total(&g, P0), 0, "the {{1}} tax was paid");

    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0()]);
    assert!(has_perm(&g, P1, "Llanowar Elves") && in_hand(&g, P0, "Snuff Out"), "refused; told {:?}", told(&h));
    assert_eq!(g.player(P0).life, life, "life unchanged");
}

#[test]
fn snuff_out_cancelled_at_the_target_choice_pays_nothing() {
    let mut g = table_with_snuff("Swamp");
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), cancel()]);
    assert!(asked(&h).iter().any(|a| a.contains("Snuff Out: choose a target")), "the target prompt: {:?}", asked(&h));
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (life, 0), "nothing paid");
    assert!(in_hand(&g, P0, "Snuff Out") && has_perm(&g, P1, "Llanowar Elves"));
    // with mana, also cancelling at "how do you pay?" (after the target)
    let mut g = table_with_snuff("Swamp");
    pool(&mut g, P0, &[('B', 5)]);
    main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), cancel()]);
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (40, 5), "nothing paid");
    assert!(in_hand(&g, P0, "Snuff Out") && has_perm(&g, P1, "Llanowar Elves"));
}

#[test]
fn snuff_out_offers_only_nonblack_creatures() {
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P1, "Grave Titan"); // black
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("life")]);
    let t: Vec<_> = h.asked().into_iter().filter(|r| r.prompt.contains("choose a target")).collect();
    assert_eq!(t.len(), 1, "asked {:?}", asked(&h));
    assert_eq!(t[0].choices.len(), 2, "only the Elves, and cancel: {:?}", t[0].choices);
    assert!(t[0].choices[0].contains("Llanowar Elves"), "{:?}", t[0].choices);
    assert!(has_perm(&g, P1, "Grave Titan"));
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "the chosen target died; told {:?}", told(&h));
    assert_eq!(g.player(P0).life, life - 4, "4 life paid");
    assert!(in_gy(&g, P0, "Snuff Out"));
}

// (With no mana way open, the 4 life is asked about before it is paid: `by_text("life")` below answers that.)

// ------------------------------------------------------------------ K'rrik: the {B} is not paid, so nothing is asked

const KRRIK: &str = "K'rrik, Son of Yawgmoth";

fn never_asked_about_phyrexian(h: &ScriptHuman) -> bool {
    !asked(h).iter().any(|a| a.contains("with mana or life"))
}

#[test]
fn krrik_snuff_out_for_4_life_costs_exactly_4_and_asks_nothing_more() {
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P0, KRRIK);
    let life = g.player(P0).life;
    // a trap answer: a cancel at any prompt after the life is paid would leave the card in hand
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("life"), cancel()]);
    assert!(never_asked_about_phyrexian(&h), "asked {:?}", asked(&h));
    assert!(!has_perm(&g, P1, "Llanowar Elves") && in_gy(&g, P0, "Snuff Out"), "told {:?}", told(&h));
    assert_eq!(g.player(P0).life, life - 4, "exactly 4 life (no 2 more for the {{B}})");
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn krrik_snuff_out_with_a_cost_increase_pays_the_tax_and_4_life_and_asks_nothing_more() {
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P0, KRRIK);
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    pool(&mut g, P0, &[('R', 1)]);
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("life"), cancel()]);
    assert!(never_asked_about_phyrexian(&h), "asked {:?}", asked(&h));
    assert!(!has_perm(&g, P1, "Llanowar Elves") && in_gy(&g, P0, "Snuff Out"), "told {:?}", told(&h));
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (life - 4, 0), "4 life and the {{1}} tax");
}

#[test]
fn krrik_snuff_out_cancelled_before_anything_is_paid_leaves_everything() {
    // the prompts left are the target and "how do you pay?": a cancel at either pays nothing
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P0, KRRIK);
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    pool(&mut g, P0, &[('R', 1)]);
    let life = g.player(P0).life;
    main(&mut g, P0, vec![cast0(), cancel()]);
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (life, 1));
    assert!(in_hand(&g, P0, "Snuff Out") && has_perm(&g, P1, "Llanowar Elves"));
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P0, KRRIK);
    pool(&mut g, P0, &[('B', 5)]);
    let life = g.player(P0).life;
    main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), cancel()]);
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (life, 5));
    assert!(in_hand(&g, P0, "Snuff Out") && has_perm(&g, P1, "Llanowar Elves"));
}

/// preservation: K'rrik with the generic mana but no black mana: {3} and 2 life for the {B} is still a way to pay, not
/// forced into the 4 life alternative
#[test]
fn krrik_snuff_out_may_still_pay_the_generic_mana_and_2_life_for_the_black() {
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P0, KRRIK);
    pool(&mut g, P0, &[('R', 3)]);
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("pay {3}{B}"), by_text("2 life")]);
    assert!(asked(&h).iter().any(|a| a.contains("Snuff Out: how do you pay?")), "asked {:?}", asked(&h));
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "told {:?}", told(&h));
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (life - 2, 0), "{{3}} and 2 life");
}

// ------------------------------------------------------------------ a life total that can't change

#[test]
fn snuff_out_with_a_locked_life_total_is_not_a_free_cast() {
    // Flare of Fortitude, Teferi's Protection: life_locked; losing life changes nothing, so the 4 life can't be paid
    let mut g = table_with_snuff("Swamp");
    g.player_mut(P0).life_locked = true;
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0()]);
    assert!(in_hand(&g, P0, "Snuff Out") && has_perm(&g, P1, "Llanowar Elves"), "refused; told {:?}", told(&h));
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (life, 0));
    // with mana only the mana way is offered
    let mut g = table_with_snuff("Swamp");
    g.player_mut(P0).life_locked = true;
    pool(&mut g, P0, &[('B', 5)]);
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves")]);
    assert!(!asked(&h).iter().any(|a| a.contains("how do you pay")), "no choice: {:?}", asked(&h));
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "cast for mana; told {:?}", told(&h));
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (life, 1), "{{3}}{{B}} paid");
}

#[test]
fn snuff_out_with_a_locked_life_total_and_a_cost_increase_spends_nothing() {
    // the {1} tax is not paid for an alternative whose life can't be paid
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    pool(&mut g, P0, &[('R', 1)]);
    g.player_mut(P0).life_locked = true;
    let h = main(&mut g, P0, vec![cast0()]);
    assert!(in_hand(&g, P0, "Snuff Out") && has_perm(&g, P1, "Llanowar Elves"), "refused; told {:?}", told(&h));
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (40, 1), "nothing spent");
}

// ------------------------------------------------------------------ the Swamp must be one now

#[test]
fn snuff_out_counts_a_land_that_is_a_swamp_now_urborg() {
    let mut g = table_with_snuff("Urborg, Tomb of Yawgmoth");
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("life")]);
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "Urborg is a Swamp; told {:?} asked {:?}", told(&h), asked(&h));
    assert_eq!(g.player(P0).life, life - 4);
}

#[test]
fn snuff_out_does_not_count_a_swamp_dual_under_blood_moon() {
    let mut g = table_with_snuff("Godless Shrine");
    perm(&mut g, P1, "Blood Moon");
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0()]);
    assert!(in_hand(&g, P0, "Snuff Out") && has_perm(&g, P1, "Llanowar Elves"), "refused; told {:?}", told(&h));
    assert_eq!(g.player(P0).life, life);
}

#[test]
fn snuff_out_counts_a_basic_swamp_under_blood_moon() {
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P1, "Blood Moon");
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves"), by_text("life")]);
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "a basic Swamp keeps its type; told {:?}", told(&h));
}

#[test]
fn snuff_out_does_not_count_a_phased_out_swamp() {
    let mut g = table_with_snuff("Swamp");
    let l = g.player(P0).lands[0];
    g.perm_mut(l).phased = true;
    let h = main(&mut g, P0, vec![cast0()]);
    assert!(in_hand(&g, P0, "Snuff Out") && has_perm(&g, P1, "Llanowar Elves"), "refused; told {:?}", told(&h));
    assert_eq!(g.player(P0).life, 40);
}

// ------------------------------------------------------------------ the window to respond

fn opponent_ability_on_stack(g: &mut Game) {
    use sim_core::state::{Ctx, StackItem, StackKind};
    let c = hand(g, P1, &["Sol Ring"])[0];
    let i = g.player(P1).hand.iter().position(|&x| x == c).unwrap();
    g.player_mut(P1).hand.remove(i);
    g.stack_pushes += 1;
    g.stack.push(StackItem {
        id: g.stack_pushes,
        controller: P1,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Ability,
        name: "Sol Ring ability".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
}

#[test]
fn snuff_out_gives_the_window_to_an_opponents_ability_with_only_a_swamp_open() {
    // default auto-pass ("respond"): a window only when the person could do something: the 4 life is something
    let mut g = table_with_snuff("Swamp");
    g.active = Some(P1);
    opponent_ability_on_stack(&mut g);
    let h = seat(&mut g, P0, vec![pass()]);
    sim_core::human::human::stack_priority(&mut g, P0).unwrap();
    assert!(asked(&h).iter().any(|a| a.contains("priority")), "the person is asked; asked {:?}", asked(&h));
    // no Swamp, no mana: nothing to do, no window
    let mut g = table_with_snuff("Mountain");
    g.active = Some(P1);
    opponent_ability_on_stack(&mut g);
    let h = seat(&mut g, P0, vec![pass()]);
    sim_core::human::human::stack_priority(&mut g, P0).unwrap();
    assert!(asked(&h).is_empty(), "no window; asked {:?}", asked(&h));
}

/// the person answers the window with a cast of card 0 (then passes) and picks the Elves as the target
fn window_person(g: &mut Game) -> std::sync::Arc<ScriptHuman> {
    let first = std::sync::Mutex::new(true);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" && std::mem::take(&mut *first.lock().unwrap()) {
            return Answer::Action(json!({"do": "cast", "card": 0}));
        }
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains("Llanowar Elves")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Pick(0),
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

#[test]
fn snuff_out_is_cast_through_the_window_for_4_life() {
    // respond -> apply -> cast: an opponent's ability on the stack, default auto-pass, one Swamp, no mana
    let mut g = table_with_snuff("Swamp");
    g.active = Some(P1);
    opponent_ability_on_stack(&mut g);
    let life = g.player(P0).life;
    let h = window_person(&mut g);
    sim_core::human::human::stack_priority(&mut g, P0).unwrap();
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "destroyed; asked {:?} told {:?}", asked(&h), told(&h));
    assert_eq!((g.player(P0).life, pool_total(&g, P0)), (life - 4, 0), "4 life, no mana");
    assert!(in_gy(&g, P0, "Snuff Out") && !in_hand(&g, P0, "Snuff Out"));
}

#[test]
fn snuff_out_gives_no_window_without_a_nonblack_target() {
    // the legal-target condition of `can_respond`: only a black creature on the table
    let mut g = table(&["sheoldred", "seph"]);
    hand(&mut g, P0, &["Snuff Out"]);
    lands(&mut g, P0, "Swamp", 1, false);
    perm(&mut g, P1, "Grave Titan");
    g.active = Some(P1);
    opponent_ability_on_stack(&mut g);
    let h = seat(&mut g, P0, vec![pass()]);
    sim_core::human::human::stack_priority(&mut g, P0).unwrap();
    assert!(asked(&h).is_empty(), "no window; asked {:?}", asked(&h));
}

#[test]
fn snuff_out_gives_no_window_at_3_life_or_with_a_locked_life_total() {
    for locked in [false, true] {
        let mut g = table_with_snuff("Swamp");
        g.active = Some(P1);
        if locked {
            g.player_mut(P0).life_locked = true;
        } else {
            g.player_mut(P0).life = 3;
        }
        opponent_ability_on_stack(&mut g);
        let h = seat(&mut g, P0, vec![pass()]);
        sim_core::human::human::stack_priority(&mut g, P0).unwrap();
        assert!(asked(&h).is_empty(), "no window (locked: {locked}); asked {:?}", asked(&h));
    }
}

// ------------------------------------------------------------------ the AI keeps its own rule

#[test]
fn the_ai_still_casts_snuff_out_for_4_life_with_a_swamp_above_12_life() {
    let mut g = table(&["sheoldred", "seph"]);
    let c = hand(&mut g, P0, &["Snuff Out"])[0];
    lands(&mut g, P0, "Swamp", 1, false);
    let elves = perm(&mut g, P1, "Llanowar Elves");
    let life = g.player(P0).life;
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, c, &[elves], 0, None).unwrap(), "cast");
    assert!(!has_perm(&g, P1, "Llanowar Elves"));
    assert_eq!(g.player(P0).life, life - 4);
    assert_eq!(pool_total(&g, P0), 0);
    assert!(in_gy(&g, P0, "Snuff Out"));
}

/// preservation: the AI's Swamp test is the printed one, as it was (the person's is the current one)
#[test]
fn the_ai_keeps_its_printed_swamp_test() {
    // Godless Shrine under Blood Moon is a Mountain now, but printed a Swamp: the AI still pays the 4 life
    let mut g = table(&["sheoldred", "seph"]);
    let c = hand(&mut g, P0, &["Snuff Out"])[0];
    lands(&mut g, P0, "Godless Shrine", 1, false);
    perm(&mut g, P1, "Blood Moon");
    let elves = perm(&mut g, P1, "Llanowar Elves");
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, c, &[elves], 0, None).unwrap());
    assert_eq!(g.player(P0).life, 36);
    // Urborg is a Swamp now, but printed no Swamp: the AI still does not use it
    let mut g = table(&["sheoldred", "seph"]);
    let c = hand(&mut g, P0, &["Snuff Out"])[0];
    lands(&mut g, P0, "Urborg, Tomb of Yawgmoth", 1, false);
    let elves = perm(&mut g, P1, "Llanowar Elves");
    assert!(!sim_core::ai::brain::cast_removal(&mut g, P0, c, &[elves], 0, None).unwrap());
    assert_eq!(g.player(P0).life, 40);
}
