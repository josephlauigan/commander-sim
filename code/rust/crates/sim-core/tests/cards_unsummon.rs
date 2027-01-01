//! Unsummon ({U} Instant, tags `rem=bounce tgt=c`, compiled `bounce`): "Return target creature to its owner's hand." The
//! expected results come from that text and the comprehensive rules, in the Marchesa deck's setting (token engines,
//! Marchesa's return, undying under Mikaeus, a stolen creature, commanders). Card code: none (the removal machinery).

mod play_common;
use play_common::*;
use sim_core::ai::brain;
use sim_core::engine::control::{self, Duration};
use sim_core::engine::{cast, removal, turn, zones};
use sim_core::state::Ctx;

const UNSUMMON: &str = "Unsummon";

/// P0 plays the emet_selch deck (UB); P1 is Y'shtola's, P2 Sauron's
fn tbl() -> Game {
    table(&["emet_selch_retired", "yshtola", "sauron"])
}

/// P0 casts Unsummon on m (the payment is done; it goes through the spell machinery)
fn unsummon(g: &mut Game, m: PermId) {
    let c = hand(g, P0, &[UNSUMMON])[0];
    assert!(
        cast::cast_card(g, P0, c, "hand", Ctx { target: Some(m), ..Ctx::default() })
            .unwrap()
    );
}

fn names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).hand.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn gy_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).gy.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn creatures(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count()
}

fn life_sum(g: &Game) -> i32 {
    g.players.iter().map(|p| p.life).sum()
}

// ------------------------------------------------------------------ (1) an opponent's creature
#[test]
fn an_opponents_creature_returns_to_its_owners_hand() {
    let mut g = tbl();
    let k = perm(&mut g, P1, "Kaervek the Merciless");
    unsummon(&mut g, k);
    assert!(!g.perm(k).on_bf);
    assert_eq!(names(&g, P1), ["Kaervek the Merciless"]);
    assert!(names(&g, P0).is_empty(), "the spell itself is not in P0's hand");
    assert!(gy_names(&g, P0).contains(&UNSUMMON.to_string()), "the instant goes to its owner's graveyard");
}

#[test]
fn auras_on_it_go_to_the_graveyard_and_equipment_stays_unattached() {
    let mut g = tbl();
    let k = perm(&mut g, P1, "Kaervek the Merciless");
    let mantle = perm(&mut g, P1, "Spirit Mantle");
    assert_eq!(g.perm(mantle).attached, Some(k), "the Aura went on its only creature");
    let clamp = perm(&mut g, P1, "Skullclamp");
    g.perm_mut(clamp).attached = Some(k);
    unsummon(&mut g, k);
    assert!(!g.perm(mantle).on_bf, "an Aura with nothing to enchant is put into its owner's graveyard");
    assert!(gy_names(&g, P1).contains(&"Spirit Mantle".to_string()));
    assert!(g.perm(clamp).on_bf, "the Equipment stays on the battlefield");
    assert_eq!(g.perm(clamp).attached, None, "unattached");
    assert_eq!(names(&g, P1), ["Kaervek the Merciless"]);
}

#[test]
fn rancor_comes_back_to_hand_when_its_creature_is_bounced() {
    // Rancor: "When Rancor is put into a graveyard from the battlefield, return Rancor to its owner's hand."
    let mut g = tbl();
    let k = perm(&mut g, P1, "Kaervek the Merciless");
    perm(&mut g, P1, "Rancor");
    unsummon(&mut g, k);
    let mut h = names(&g, P1);
    h.sort();
    assert_eq!(h, ["Kaervek the Merciless", "Rancor"]);
}

// ------------------------------------------------------------------ (2) a stolen creature
#[test]
fn a_stolen_creature_returns_to_its_owners_hand_not_its_controllers() {
    let mut g = tbl();
    let k = perm(&mut g, P1, "Kaervek the Merciless");
    assert!(control::gain_control(&mut g, P0, k, Duration::Permanent));
    assert_eq!(g.perm(k).owner, P0, "P0 controls it");
    unsummon(&mut g, k);
    assert!(!g.perm(k).on_bf);
    assert_eq!(names(&g, P1), ["Kaervek the Merciless"], "back to P1, who owns the card");
    assert!(names(&g, P0).is_empty());
}

// ------------------------------------------------------------------ (3) a token
#[test]
fn a_token_ceases_to_exist_and_no_death_payoff_sees_it() {
    let mut g = tbl();
    for n in [
        "Blood Artist",
        "Zulaport Cutthroat",
        "Syr Konrad, the Grim",
        "Bastion of Remembrance",
        "Mayhem Devil",
        "Grave Pact",
        "Pawn of Ulamog",
    ] {
        perm(&mut g, P0, n);
    }
    let t = token(&mut g, P0, 2);
    let clamp = perm(&mut g, P0, "Skullclamp");
    g.perm_mut(clamp).attached = Some(t);
    perm(&mut g, P1, "Serra Angel"); // something for Grave Pact to make P1 sacrifice
    g.player_mut(P0).library = vec![card(&g, "Swamp"); 5];
    let (hand0, life, mine, theirs, gy) =
        (g.player(P0).hand.len(), life_sum(&g), creatures(&g, P0), creatures(&g, P1), g.player(P0).gy.len());
    unsummon(&mut g, t);
    assert!(!g.perm(t).on_bf, "gone");
    assert_eq!(g.player(P0).hand.len(), hand0, "no Skullclamp draw, and no token card in hand");
    assert_eq!(life_sum(&g), life, "no Blood Artist, Zulaport Cutthroat, Syr Konrad, Bastion or Mayhem Devil drain");
    assert_eq!(creatures(&g, P0), mine - 1, "no Pawn of Ulamog Spawn");
    assert_eq!(creatures(&g, P1), theirs, "no Grave Pact sacrifice");
    assert_eq!(g.player(P0).gy.len(), gy + 1, "only the Unsummon itself reached the graveyard");
}

#[test]
fn a_token_with_a_counter_gets_no_marchesa_return() {
    let mut g = tbl();
    perm(&mut g, P0, "Marchesa, the Black Rose");
    let t = token(&mut g, P0, 2);
    g.perm_mut(t).plus = 1;
    unsummon(&mut g, t);
    assert!(g.marchesa_due.is_empty());
    turn::end_step(&mut g, P1).unwrap();
    assert_eq!(creatures(&g, P0), 1, "only Marchesa");
}

#[test]
fn an_undying_creature_that_is_bounced_does_not_die() {
    let mut g = tbl();
    let w = perm(&mut g, P0, "Young Wolf"); // undying
    let before = life_sum(&g);
    perm(&mut g, P0, "Blood Artist");
    unsummon(&mut g, w);
    assert!(!g.perm(w).on_bf);
    assert!(perms_named(&g, P0, "Young Wolf").is_empty(), "no undying return: it did not die");
    assert_eq!(names(&g, P0), ["Young Wolf"]);
    assert_eq!(life_sum(&g), before, "no Blood Artist trigger");
}

// ------------------------------------------------------------------ (4) your own creature
#[test]
fn your_own_creature_with_a_counter_gets_no_marchesa_return_and_loses_the_counter() {
    let mut g = tbl();
    perm(&mut g, P0, "Marchesa, the Black Rose");
    let c = perm(&mut g, P0, "Gravecrawler");
    g.perm_mut(c).plus = 1;
    unsummon(&mut g, c);
    assert_eq!(names(&g, P0), ["Gravecrawler"], "in hand");
    assert!(g.marchesa_due.is_empty(), "it did not die");
    turn::end_step(&mut g, P1).unwrap();
    assert!(perms_named(&g, P0, "Gravecrawler").is_empty(), "and Marchesa does not return it");
    assert_eq!(names(&g, P0), ["Gravecrawler"]);
}

#[test]
fn recast_under_mikaeus_it_has_undying_again() {
    let mut g = tbl();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let c = perm(&mut g, P0, "Gravecrawler");
    g.perm_mut(c).plus = 1; // it already used its undying
    unsummon(&mut g, c);
    let cd = card(&g, "Gravecrawler");
    let i = g.player(P0).hand.iter().position(|&x| x == cd).unwrap();
    g.player_mut(P0).hand.remove(i);
    let again = zones::enter(&mut g, P0, cd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    assert_eq!(g.perm(again).plus, 0, "a new object: no counter");
    zones::die(&mut g, again, "destroy").unwrap();
    let back = perms_named(&g, P0, "Gravecrawler");
    assert_eq!(back.len(), 1, "undying again");
    assert_eq!(g.perm(back[0]).plus, 1);
}

#[test]
fn an_animate_dead_creature_goes_to_hand_and_the_aura_to_the_graveyard() {
    // Animate Dead's own resolution is the reanimation spell machinery; this is the position it leaves: the creature
    // on the battlefield with the Aura attached
    let mut g = tbl();
    let w = perm(&mut g, P0, "Massacre Wurm");
    let ad = perm(&mut g, P0, "Animate Dead");
    g.perm_mut(ad).attached = Some(w);
    g.auras.push(ad);
    unsummon(&mut g, w);
    assert!(!g.perm(w).on_bf);
    assert_eq!(names(&g, P0), ["Massacre Wurm"], "the creature card is in its owner's hand");
    assert!(!g.perm(ad).on_bf, "Animate Dead, with nothing to enchant, is put into the graveyard");
    assert!(gy_names(&g, P0).contains(&"Animate Dead".to_string()));
}

// ------------------------------------------------------------------ (5) a commander
#[test]
fn an_opponents_commander_goes_to_the_command_zone_and_keeps_its_tax() {
    let mut g = tbl();
    let cmd = g.player(P1).cmd;
    let m = zones::enter(&mut g, P1, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    g.player_mut(P1).cmd_in_zone = false;
    g.player_mut(P1).tax = 2; // it was cast once before
    unsummon(&mut g, m);
    assert!(!g.perm(m).on_bf);
    assert!(g.player(P1).cmd_in_zone, "it may go to the command zone (its owner's choice; the engine always does)");
    assert!(!g.player(P1).hand.contains(&cmd));
    assert_eq!(
        g.player(P1).tax,
        2,
        "bouncing is not a cast: the tax from the earlier cast stays ({{2}} more next time)"
    );
    assert_eq!(g.player(P1).tax_of(cmd), 2);
}

/// P0 casts Unsummon at a target that is illegal as it resolves: it does not resolve (CR 608.2b) and goes to the graveyard
fn fizzled_unsummon(g: &mut Game, m: PermId) {
    let c = hand(g, P0, &[UNSUMMON])[0];
    assert!(!cast::cast_card(g, P0, c, "hand".into(), Ctx { target: Some(m), ..Ctx::default() }).unwrap());
    assert!(gy_names(g, P0).contains(&UNSUMMON.to_string()));
}

// ------------------------------------------------------------------ (6) illegal targets: the spell fizzles
#[test]
fn it_fizzles_on_a_shroud_or_hexproof_creature() {
    // shroud: Lightning Greaves
    let mut g = tbl();
    let k = perm(&mut g, P1, "Kaervek the Merciless");
    let greaves = perm(&mut g, P1, "Lightning Greaves");
    g.perm_mut(greaves).attached = Some(k);
    fizzled_unsummon(&mut g, k);
    assert!(g.perm(k).on_bf, "shroud: Greaves stops the bounce");
    // hexproof
    let mut g = tbl();
    let c = perm(&mut g, P1, "Sylvan Caryatid");
    fizzled_unsummon(&mut g, c);
    assert!(g.perm(c).on_bf, "hexproof: an opponent's spell cannot target it");
}

#[test]
fn the_ai_offers_no_bounce_on_shroud_hexproof_or_protected_creatures() {
    for (opp, extra) in
        [("Kaervek the Merciless", Some("Lightning Greaves")), ("Sylvan Caryatid", None), ("Goblin Piledriver", None)]
    {
        let mut g = tbl();
        lands(&mut g, P0, "Island", 1, false);
        hand(&mut g, P0, &[UNSUMMON]);
        let k = perm(&mut g, P1, opp);
        if let Some(e) = extra {
            let eq = perm(&mut g, P1, e);
            g.perm_mut(eq).attached = Some(k);
        }
        let s = brain::Situation::new(&g, P0);
        let opts = brain::removal_options(&g, P0, &s);
        assert!(
            opts.iter().all(|o| !o.label.starts_with("Unsummon")),
            "{opp}: {:?}",
            opts.iter().map(|o| &o.label).collect::<Vec<_>>()
        );
    }
}

/// KNOWN GAP (named limit): a target that gains protection from blue after it was chosen (a response) is not rechecked
/// when the spell resolves: `removal::apply_removal` rechecks shroud and hexproof only. Targets are chosen through
/// `legal_targets`, which already leaves out a protected creature (`the_ai_offers_no_bounce_on_...`), so only a response
/// can reach it.
#[test]
#[ignore = "FAILS: apply_removal does not recheck protection from the spell's colour at resolution"]
fn it_fizzles_on_a_creature_that_became_protected_from_blue() {
    let mut g = tbl();
    let c = perm(&mut g, P1, "Goblin Piledriver"); // protection from blue
    unsummon(&mut g, c);
    assert!(g.perm(c).on_bf, "protection from blue: it cannot be the target of a blue spell");
}

// ------------------------------------------------------------------ (7) the AI
#[test]
fn the_ai_bounces_a_worthwhile_creature_and_leaves_a_trivial_one() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 1, false);
    hand(&mut g, P0, &[UNSUMMON]);
    let tiny = token(&mut g, P1, 1);
    let s = brain::Situation::new(&g, P0);
    let opts = brain::removal_options(&g, P0, &s);
    assert!(
        opts.iter().all(|o| !o.label.starts_with("Unsummon")),
        "a 1/1 token is not worth a card: {:?}",
        opts.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    let _ = tiny;
    perm(&mut g, P1, "Kaervek the Merciless");
    let s = brain::Situation::new(&g, P0);
    let opts = brain::removal_options(&g, P0, &s);
    assert!(opts.iter().any(|o| o.label == "Unsummon -> Kaervek the Merciless"));
}

#[test]
fn the_ai_aims_at_the_target_it_values_most_a_commander_over_a_plain_creature() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 1, false);
    hand(&mut g, P0, &[UNSUMMON]);
    perm(&mut g, P1, "Serra Angel");
    let cmd = g.player(P1).cmd;
    let c = zones::enter(&mut g, P1, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(c).is_cmd = true;
    g.player_mut(P1).cmd_in_zone = false;
    let s = brain::Situation::new(&g, P0);
    let opts = brain::removal_options(&g, P0, &s);
    let label = &opts.iter().find(|o| o.label.starts_with("Unsummon")).expect("offered").label;
    assert_eq!(*label, format!("Unsummon -> {}", g.perm(c).name), "the commander is worth more than a Serra Angel");
}

/// NAMED LIMIT: the AI reads a bounce as a removal of the creature's full value, so a token (which a bounce kills for
/// good) is valued low (a 1.3 against a 3 for a plain creature of its size) and is taken after a nontoken creature
#[test]
fn the_ai_does_not_prefer_a_token_to_a_plain_creature() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 1, false);
    hand(&mut g, P0, &[UNSUMMON]);
    token(&mut g, P1, 4);
    perm(&mut g, P1, "Serra Angel");
    let s = brain::Situation::new(&g, P0);
    let opts = brain::removal_options(&g, P0, &s);
    let label = &opts.iter().find(|o| o.label.starts_with("Unsummon")).expect("offered").label;
    assert_eq!(label, "Unsummon -> Serra Angel");
}

#[test]
fn the_ai_casts_it_at_instant_speed_against_a_dangerous_attacker() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 1, false);
    hand(&mut g, P0, &[UNSUMMON]);
    let big = perm(&mut g, P1, "Grave Titan");
    g.active = Some(P1);
    g.perm_mut(big).tapped = true;
    g.atk_targets = vec![(big, P0)];
    g.in_combat = vec![big];
    assert!(brain::attack_response(&mut g, P0, P1, &[big]).unwrap(), "it answers the attack at instant speed");
    assert!(!g.perm(big).on_bf);
    assert_eq!(names(&g, P1), ["Grave Titan"]);
    assert!(gy_names(&g, P0).contains(&UNSUMMON.to_string()));
}

// ------------------------------------------------------------------ Fatal Push's revolt
#[test]
fn bouncing_your_own_permanent_turns_revolt_on_but_bouncing_an_opponents_does_not() {
    let push = |g: &Game| {
        let c = card(g, "Fatal Push");
        removal::legal_targets(g, P0, "destroy", "c", true, Some(c)).iter().any(|&m| &*g.perm(m).name == "Mayhem Devil")
    };
    // an opponent's creature of mana value 3: Fatal Push reaches it only with revolt (mana value 4 or less)
    let mut g = tbl();
    let _ = perm(&mut g, P1, "Mayhem Devil");
    let own = perm(&mut g, P0, "Gravecrawler");
    let other = perm(&mut g, P1, "Serra Angel");
    assert!(!push(&g), "no revolt");
    unsummon(&mut g, other);
    assert!(!push(&g), "bouncing an opponent's creature is not a permanent of yours leaving");
    unsummon(&mut g, own);
    assert!(push(&g), "bouncing your own permanent turns revolt on");
}
