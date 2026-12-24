//! Practice mode, cards first written for the Marchesa deck (removed 2026-10-07) that other lists still run, and the
//! sacrifice outlets your decks share: Accursed Marauder's sacrifice, Mystic Remora's upkeep, dredge, Coalition
//! Relic, and free sacrifice outlets as abilities (Python's tests/test_play_marchesa.py).

mod play_common;
use play_common::*;
use sim_core::human::cards;
use sim_core::human::human::{AbilityKind, abilities_of};
use sim_core::state::DataKey;

// ------------------------------------------------------------------ Spells
#[test]
fn accursed_marauder_you_choose_your_sacrifice() {
    let mut g = table(&["galadriel", "cloud"]);
    hand(&mut g, P0, &["Accursed Marauder"]);
    let keep = perm(&mut g, P0, "Hellkite Tyrant");
    perm(&mut g, P1, "Guttersnipe");
    pool(&mut g, P0, &[('B', 1), ('C', 1)]);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("Accursed")]);
    assert!(g.player(P0).perms.contains(&keep));
    assert!(!has_perm(&g, P1, "Guttersnipe"));
}

#[test]
fn person_deadly_dispute_treasure_drains_with_bats() {
    // a Treasure sacrificed to Deadly Dispute is a token sacrificed (Bats: 1), and the Treasure it makes a token
    // created (Bats: 1 more); the person has no creature, so the Treasure is the only thing to sacrifice
    let mut g = table(&["seph", "cloud"]);
    perm(&mut g, P0, "Mirkwood Bats");
    sim_core::engine::zones::add_treasure(&mut g, P0, 1).unwrap();
    hand(&mut g, P0, &["Deadly Dispute"]);
    pool(&mut g, P0, &[('B', 1), ('C', 2)]);
    let (life, bats_life) = (g.player(P1).life, g.player(P0).life);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("Treasure")]);
    assert_eq!(g.player(P1).life, life - 2);
    assert_eq!(g.player(P0).life, bats_life);
    assert_eq!(g.player(P0).tokens_there().treasures, 1);
}

// ------------------------------------------------------------------ Triggers
#[test]
fn mystic_remora_upkeep_declined() {
    let mut g = table(&["yshtola", "cloud"]);
    let rm = perm(&mut g, P0, "Mystic Remora");
    pool(&mut g, P0, &[('C', 1)]);
    seat(&mut g, P0, vec![pick(1)]); // "pay {1}?" no
    sim_core::impls::rules::remora_age(&mut g, rm, P0).unwrap();
    assert!(!g.player(P0).perms.contains(&rm));
}

#[test]
fn dredge_or_draw() {
    let mut g = table(&["seph", "cloud"]);
    let imp = card(&g, "Stinkweed Imp");
    g.player_mut(P0).gy.push(imp);
    seat(&mut g, P0, vec![pick(0)]); // yes
    assert!(cards::dredge(&mut g, P0).unwrap());
    assert!(g.player(P0).hand.contains(&imp));
    assert_eq!(g.player(P0).gy.len(), 5);
}

// ------------------------------------------------------------------ Outlets
#[test]
fn carrion_feeder() {
    let mut g = table(&["seph", "cloud"]);
    let f = perm(&mut g, P0, "Carrion Feeder");
    let r = perm(&mut g, P0, "Burglar Rat");
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": 0})), pick(0), by_text("Burglar")]);
    assert!(!g.player(P0).perms.contains(&r));
    assert_eq!(g.perm(f).plus, 1);
}

#[test]
fn ashnods_altar_makes_colourless() {
    let mut g = table(&["seph", "cloud"]);
    perm(&mut g, P0, "Ashnod's Altar");
    perm(&mut g, P0, "Grave Titan");
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": 0})), pick(0), by_text("Grave Titan")]);
    assert_eq!(pool_total(&g, P0), 2);
    let titan = card(&g, "Grave Titan");
    assert!(g.player(P0).gy.contains(&titan));
}

#[test]
fn phyrexian_altar_makes_one_mana_of_any_colour() {
    let mut g = table(&["seph", "cloud"]);
    perm(&mut g, P0, "Phyrexian Altar");
    perm(&mut g, P0, "Grave Titan");
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": 0})), pick(0), by_text("Grave Titan")]);
    assert_eq!(pool_total(&g, P0), 1);
    assert_eq!(g.player(P0).pool.m[6], 1);
    let titan = card(&g, "Grave Titan");
    assert!(g.player(P0).gy.contains(&titan));
}

/// pick the choice that names P1 as a player (a damage target)
fn the_opponent() -> F {
    Box::new(|r| {
        let i = r.choices.iter().position(|x| x.contains("(player") && !x.contains("(you)")).expect("a player target");
        Answer::Pick(i)
    })
}

#[test]
fn goblin_bombardment_pings_the_player_you_choose() {
    let mut g = table(&["seph", "cloud", "kefka"]);
    perm(&mut g, P0, "Goblin Bombardment");
    let rat = perm(&mut g, P0, "Burglar Rat");
    let (l0, l1, l2) = (g.player(P0).life, g.player(P1).life, g.player(P2).life);
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": 0})), pick(0), the_opponent(), by_text("Burglar")]);
    assert!(!g.player(P0).perms.contains(&rat));
    assert_eq!((g.player(P0).life, g.player(P1).life, g.player(P2).life), (l0, l1 - 1, l2));
}

#[test]
fn goblin_bombardment_kills_a_one_toughness_creature() {
    let mut g = table(&["seph", "cloud"]);
    perm(&mut g, P0, "Goblin Bombardment");
    perm(&mut g, P0, "Burglar Rat");
    let elves = perm(&mut g, P1, "Llanowar Elves");
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": 0})), pick(0), by_text("Llanowar"), by_text("Burglar")]);
    assert!(!g.player(P1).perms.contains(&elves));
    let card = card(&g, "Llanowar Elves");
    assert!(g.player(P1).gy.contains(&card));
}

#[test]
fn goblin_bombardment_cannot_target_a_creature_with_protection_from_red() {
    // Goblin Bombardment is a red source: a creature with protection from red (Apostle's Blessing) is not a legal target
    let mut g = table(&["seph", "cloud"]);
    perm(&mut g, P0, "Goblin Bombardment");
    let rat = perm(&mut g, P0, "Burglar Rat");
    let elves = perm(&mut g, P1, "Llanowar Elves");
    g.perm_mut(elves).eot_kw.push("pro_R");
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let spy_seen = seen.clone();
    let spy: F = Box::new(move |r| {
        if r.prompt.starts_with("Goblin Bombardment: 1 damage") {
            *spy_seen.lock().unwrap() = r.choices.clone();
        }
        Answer::Decline // cancel at the target pick: nothing is sacrificed
    });
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": 0})), pick(0), spy]);
    let offered = seen.lock().unwrap().clone();
    assert!(!offered.is_empty(), "the target prompt was reached");
    assert!(offered.iter().any(|x| x.contains("Burglar")), "an unprotected creature is offered: {offered:?}");
    assert!(!offered.iter().any(|x| x.contains("Llanowar")), "protection from red: not offered: {offered:?}");
    assert!(g.player(P0).perms.contains(&rat), "cancelling pays no cost");
}

#[test]
fn goblin_bombardment_needs_a_creature() {
    let mut g = table(&["seph", "cloud"]);
    let b = perm(&mut g, P0, "Goblin Bombardment");
    let list = abilities_of(&mut g, P0, b).unwrap();
    let (label, kind) =
        list.into_iter().find(|(l, _)| l.contains("sacrifice a creature")).expect("the ability is listed");
    assert!(label.contains("1 damage to any target"), "{label}");
    let AbilityKind::Extra(act) = kind else { panic!("not an extra ability") };
    assert_eq!(act(&mut g, P0, b).unwrap().as_deref(), Some("You have no creature to sacrifice."));
}

#[test]
fn coalition_relic_charge() {
    let mut g = table(&["galadriel", "cloud"]);
    let cr = perm(&mut g, P0, "Coalition Relic");
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": 0})), pick(0)]);
    assert_eq!((g.perm(cr).data.int(DataKey::Charge), g.perm(cr).tapped), (1, true));
}
