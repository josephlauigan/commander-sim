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
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves")]);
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
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves")]);
    assert!(!has_perm(&g, P1, "Llanowar Elves"), "told {:?} asked {:?}", told(&h), asked(&h));
    assert_eq!(g.player(P0).life, 1);
    let mut g = table_with_snuff("Swamp");
    g.player_mut(P0).life = 4;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves")]);
    assert!(!in_hand(&g, P0, "Snuff Out"), "cast; told {:?} asked {:?}", told(&h), asked(&h));
    assert_eq!(g.player(P0).life, 0, "paid 4 of 4");
}

#[test]
fn snuff_out_with_a_cost_increase_needs_the_tax_in_mana() {
    // Thalia taxes noncreature spells {1}, an alternative cost included
    let mut g = table_with_snuff("Swamp");
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    pool(&mut g, P0, &[('B', 1)]);
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves")]);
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
    main(&mut g, P0, vec![cast0(), cancel()]);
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
    let h = main(&mut g, P0, vec![cast0(), by_text("Llanowar Elves")]);
    let t: Vec<_> = h.asked().into_iter().filter(|r| r.prompt.contains("choose a target")).collect();
    assert_eq!(t.len(), 1, "asked {:?}", asked(&h));
    assert_eq!(t[0].choices.len(), 2, "only the Elves, and cancel: {:?}", t[0].choices);
    assert!(t[0].choices[0].contains("Llanowar Elves"), "{:?}", t[0].choices);
    assert!(has_perm(&g, P1, "Grave Titan"));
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
