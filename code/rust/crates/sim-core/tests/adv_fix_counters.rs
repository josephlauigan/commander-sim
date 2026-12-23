//! Independent attacks on fix-counters. Ignored cases were run unignored and expose open defects.
mod play_common;
use play_common::*;
use sim_core::engine::{stack, zones};
use sim_core::human::{human, modes, redirect};
use sim_core::ids::CardId;
use sim_core::impls::{eldrazi_core, t6_counters};
use sim_core::state::{Ctx, StackKind};

fn game() -> Game {
    table(&["tymna_esior", "seph"])
}
fn push(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> (u32, CardId) {
    let c = take(g, p, name);
    let it = stack::spell_item(g, p, c, ctx, 10.0);
    let id = it.id;
    g.stack.push(it);
    (id, c)
}
fn x(n: i32) -> Ctx {
    Ctx { x: n, ..Ctx::default() }
}
fn countered(g: &Game, id: u32) -> bool {
    g.stack.iter().find(|s| s.id == id).unwrap().countered
}
fn rich(g: &mut Game, p: PlayerId) {
    for land in ["Island", "Plains", "Swamp", "Mountain", "Forest", "Wastes"] {
        lands(g, p, land, 8, false);
    }
}
fn allows(ctr: &str, spell: &str, ctx: Ctx, yes: bool) {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &[ctr])[0];
    rich(&mut g, P0);
    let (id, s) = push(&mut g, P1, spell, ctx);
    let it = g.stack.iter().find(|s| s.id == id).unwrap();
    assert_eq!(stack::counter_ok_item(&g, P0, c, it), yes, "{ctr} -> {spell}");
    assert_eq!(stack::pick_counter(&g, P0, s) == Some(c), yes, "AI {ctr} -> {spell}");
    assert_eq!(human::counter_cands(&g, P0, c).iter().any(|s| s.id == id), yes, "person {ctr} -> {spell}");
}

#[test]
fn restriction_matrix_legal_and_illegal() {
    for (ctr, good, bad) in [
        ("Dispel", "Brainstorm", "Demonic Tutor"),
        ("Flusterstorm", "Demonic Tutor", "Eidolon of Blossoms"),
        ("Swan Song", "Eidolon of Blossoms", "Walking Ballista"),
        ("Warping Wail", "Demonic Tutor", "Brainstorm"),
        ("Precise Redaction", "Ertai Resurrected", "Sol Ring"),
        ("Negate", "Sol Ring", "Walking Ballista"),
        ("Red Elemental Blast", "Ertai Resurrected", "Hope-Ender Coatl"),
        ("Essence Scatter", "Walking Ballista", "Sol Ring"),
        ("Stern Scolding", "Walking Ballista", "Grave Titan"),
        ("Icy Reception", "The One Ring", "Brainstorm"),
        ("Muddle the Mixture", "Brainstorm", "Rhystic Study"),
        ("Spellstutter Sprite", "Brainstorm", "Demonic Tutor"),
    ] {
        allows(ctr, good, Ctx::default(), true);
        allows(ctr, bad, Ctx::default(), false);
    }
    for ctr in [
        "Absorb",
        "Amazing Acrobatics",
        "Arcane Denial",
        "Bilbo's Gambit",
        "Brush Off",
        "Cancel",
        "Counterspell",
        "Cryptic Command",
        "Daze",
        "Deprive",
        "Desertion",
        "Dismiss",
        "Dissipate",
        "Ertai Resurrected",
        "Fatehold Charm",
        "Flare of Denial",
        "Force of Will",
        "Mana Drain",
        "Mana Leak",
        "Memory Lapse",
        "Mindbreak Trap",
        "Mystic Confluence",
        "Mystic Snake",
        "Pact of Negation",
        "Perplex",
        "Phantom Interference",
        "Statute of Denial",
        "Sudden Setback",
        "Tibalt's Trickery",
        "Undermine",
        "Wizard's Retort",
    ] {
        allows(ctr, "Walking Ballista", x(1), true);
        allows(ctr, "Demonic Tutor", Ctx::default(), true);
    }
    for ctr in [
        "An Offer You Can't Refuse",
        "Dovin's Veto",
        "Fierce Guardianship",
        "Force of Negation",
        "Louisoix's Sacrifice",
        "Negate",
        "Spell Pierce",
        "Spite // Malice",
    ] {
        allows(ctr, "The One Ring", Ctx::default(), true);
        allows(ctr, "Eidolon of Blossoms", Ctx::default(), false);
    }
    for (spell, blue) in [("Brainstorm", true), ("Demonic Tutor", false)] {
        let mut g = game();
        let c = hand(&mut g, P0, &["Pyroblast"])[0];
        rich(&mut g, P0);
        let (id, card) = push(&mut g, P1, spell, Ctx::default());
        assert_eq!(stack::counter_ok_item(&g, P0, c, &g.stack[0]), blue);
        assert_eq!(stack::pick_counter(&g, P0, card) == Some(c), blue);
        assert!(human::counter_cands(&g, P0, c).iter().any(|s| s.id == id));
        stack::resolve_counter(&mut g, P0, c, id).unwrap();
        assert_eq!(countered(&g, id), blue);
    }
}

#[test]
fn x_zero_one_large_restrictions_and_drain() {
    for n in [0, 1, 30] {
        allows("Mental Misstep", "Green Sun's Zenith", x(n), n == 0);
        allows("Disdainful Stroke", "Walking Ballista", x(n), n >= 2);
        allows("Spellstutter Sprite", "Green Sun's Zenith", x(n), n == 0);
        let mut g = game();
        let c = take(&mut g, P0, "Mana Drain");
        let (id, s) = push(&mut g, P1, "Walking Ballista", x(n));
        assert_eq!(stack::stack_mv(&g, s), (2 * n) as u32);
        stack::resolve_counter(&mut g, P0, c, id).unwrap();
        assert_eq!(g.player(P0).drain_mana, (2 * n) as u32);
        let shoal = take(&mut g, P0, "Disrupting Shoal");
        assert_eq!(stack::counter_cost(&g, shoal, Some(s), Some(P0)).0, (2 * n) as u32);
    }
}

#[test]
fn kozilek_x_zero_one_large_uses_matching_discard() {
    for (n, fodder) in [(0, "Island"), (1, "Counterspell"), (5, "Kozilek, the Great Distortion")] {
        let mut g = game();
        let src = perm(&mut g, P0, eldrazi_core::DISTORTION);
        let c = hand(&mut g, P0, &[fodder])[0];
        let (id, _) = push(&mut g, P1, "Walking Ballista", x(n));
        assert!(eldrazi_core::distortion_targets(&g, P0).contains(&id));
        assert!(eldrazi_core::distort(&mut g, P0, src, id, c).unwrap());
        assert!(countered(&g, id));
        assert!(g.player(P0).gy.contains(&c));
    }
}

#[test]
fn copies_and_commanders_have_normal_restrictions() {
    let mut g = game();
    let c = take(&mut g, P0, "Essence Scatter");
    let (id, _) = push(&mut g, P1, "Grave Titan", Ctx::default());
    let mut copy = g.stack[0].clone();
    copy.id = id + 1;
    copy.zone = "copy";
    g.stack.push(copy);
    for it in &g.stack {
        assert!(stack::counter_ok_item(&g, P0, c, it));
    }
    // Creature commanders are still creature spells; token permanents are not spells at all.
    let cmd = g.player(P1).cmd;
    let it = stack::spell_item(&mut g, P1, cmd, Ctx::default(), 10.0);
    assert!(stack::counter_ok_item(&g, P0, c, &it));
    let mut ability = it;
    ability.kind = StackKind::Ability;
    assert!(!stack::counter_ok_item(&g, P0, c, &ability));
}

#[test]
fn rebuff_multiple_changed_missing_targets_and_opponent() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Rebuff the Wicked"])[0];
    let mine = perm(&mut g, P1, "Grave Titan");
    let other = perm(&mut g, P0, "Sun Titan");
    let (id, _) = push(&mut g, P0, "Swords to Plowshares", Ctx { perms: vec![other, mine], ..Ctx::default() });
    assert!(stack::counter_ok_item(&g, P1, c, &g.stack[0]));
    g.stack[0].ctx.perms = vec![other];
    assert!(!stack::counter_ok_item(&g, P1, c, &g.stack[0]));
    g.stack[0].ctx.target = Some(mine);
    g.perm_mut(mine).on_bf = false;
    assert!(!stack::counter_ok_item(&g, P1, c, &g.stack[0]));
    assert!(!countered(&g, id));
}

#[test]
#[ignore = "adv: counter_ok defaults to wrong graveyard caster, open"]
fn nobody_holds_counter_uses_wrong_player_zero() {
    let mut g = game();
    let c = take(&mut g, P1, "Rebuff the Wicked");
    g.player_mut(P1).gy.push(c);
    let t = perm(&mut g, P1, "Grave Titan");
    let (_, s) = push(&mut g, P0, "Swords to Plowshares", Ctx { target: Some(t), ..Ctx::default() });
    assert!(stack::counter_ok_by(&g, P1, c, s));
    assert!(stack::counter_ok(&g, c, s), "graveyard counter belongs to player 1, not default player 0");
}

#[test]
#[ignore = "adv: Shoal prices wrong stack instance, open"]
fn shoal_prices_selected_instance_not_topmost_same_card() {
    let mut g = game();
    let shoal = hand(&mut g, P0, &["Disrupting Shoal"])[0];
    pool(&mut g, P0, &[('U', 2)]);
    let (id, _) = push(&mut g, P1, "Walking Ballista", x(0));
    push(&mut g, P1, "Walking Ballista", x(20));
    seat(&mut g, P0, vec![pick(1)]);
    let why = human::cast_counterspell(&mut g, P0, shoal).unwrap();
    assert!(countered(&g, id), "X=0 target costs UU, got {why:?}");
}

#[test]
#[ignore = "adv: person cannot target their only spell, open"]
fn person_can_counter_their_only_spell() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    let (id, _) = push(&mut g, P0, "Demonic Tutor", Ctx::default());
    assert!(human::counter_cands(&g, P0, c).iter().any(|s| s.id == id));
}

#[test]
#[ignore = "adv: person cannot target uncounterable spell for rider, open"]
fn uncounterable_is_a_legal_counterspell_target_for_riders() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Dismiss"])[0];
    let (id, _) = push(&mut g, P1, "Dovin's Veto", Ctx::default());
    assert!(human::counter_cands(&g, P0, c).iter().any(|s| s.id == id));
}

#[test]
#[ignore = "adv: resolution ignores intrinsic uncounterability, open"]
fn intrinsic_uncounterability_survives_resolution() {
    let mut g = game();
    let c = take(&mut g, P0, "Dismiss");
    let (id, _) = push(&mut g, P1, "Dovin's Veto", Ctx::default());
    stack::resolve_counter(&mut g, P0, c, id).unwrap();
    assert!(!countered(&g, id), "uncounterable spell must survive even when targeted before protection appears");
    assert_eq!(g.player(P0).hand.len(), 1);
}

#[test]
#[ignore = "adv: counter resolution omits target restriction recheck, open"]
fn restriction_is_rechecked_after_retargeting() {
    let mut g = game();
    let c = take(&mut g, P0, "Rebuff the Wicked");
    let a = perm(&mut g, P0, "Grave Titan");
    let b = perm(&mut g, P1, "Sun Titan");
    let (id, _) = push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(a), ..Ctx::default() });
    assert!(stack::counter_ok_item(&g, P0, c, &g.stack[0]));
    g.stack[0].ctx.target = Some(b);
    stack::resolve_counter(&mut g, P0, c, id).unwrap();
    assert!(!countered(&g, id), "Rebuff's target no longer targets a permanent we control");
}

#[test]
#[ignore = "adv: Spellstutter noncast ETB does not counter, open"]
fn sprite_etb_without_cast_still_counters() {
    let mut g = game();
    let (id, _) = push(&mut g, P1, "Brainstorm", Ctx::default());
    perm(&mut g, P0, "Spellstutter Sprite");
    assert!(countered(&g, id));
}

#[test]
#[ignore = "adv: Mystic Snake noncast ETB does not counter, open"]
fn mystic_snake_etb_without_cast_still_counters() {
    let mut g = game();
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    perm(&mut g, P0, "Mystic Snake");
    assert!(countered(&g, id));
}

#[test]
#[ignore = "adv: Flusterstorm tax omits original spell, open"]
fn flusterstorm_original_plus_one_copy_tax_two() {
    let mut g = game();
    let tutor = take(&mut g, P1, "Demonic Tutor");
    g.player_mut(P1).turn_casts = Some((g.turn_stamp(), vec![tutor]));
    let c = hand(&mut g, P0, &["Flusterstorm"])[0];
    lands(&mut g, P0, "Island", 1, false);
    lands(&mut g, P1, "Island", 1, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(countered(&g, id), "one mana cannot pay for the original and storm copy");
}

#[test]
fn deprive_one_land_no_land_and_land_used_for_payment() {
    for n in [0, 1, 2] {
        let mut g = game();
        let c = hand(&mut g, P0, &["Deprive"])[0];
        lands(&mut g, P0, "Island", n, false);
        if n < 2 {
            pool(&mut g, P0, &[('U', 2)]);
            seat(&mut g, P0, vec![pass()]);
        }
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        assert_eq!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap(), n > 0);
        assert_eq!(g.player(P0).lands.len(), n.saturating_sub(1));
        if n == 0 {
            assert_eq!(pool_total(&g, P0), 2);
        }
        if n > 0 {
            assert!(g.player(P0).hand.iter().any(|&c| &*g.db.get(c).name == "Island"));
        }
    }
}

#[test]
fn perplex_empty_person_hand_can_decline_or_discard() {
    for discard in [true, false] {
        let mut g = game();
        let c = take(&mut g, P0, "Perplex");
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        seat(&mut g, P1, vec![by_text(if discard { "yes" } else { "no" })]);
        stack::resolve_counter(&mut g, P0, c, id).unwrap();
        assert_eq!(countered(&g, id), !discard);
    }
}

#[test]
fn ai_does_not_counter_own_spell() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    lands(&mut g, P0, "Island", 2, false);
    push(&mut g, P0, "Demonic Tutor", Ctx::default());
    stack::ai_respond(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.contains(&c));
}

#[test]
#[ignore = "adv: AI spends Perplex against an empty hand, open"]
fn ai_does_not_waste_perplex_against_empty_hand() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Perplex"])[0];
    lands(&mut g, P0, "Underground Sea", 3, false);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
    for _ in 0..64 {
        g.stack.last_mut().unwrap().passed.clear();
        stack::ai_respond(&mut g, P0).unwrap();
    }
    assert!(g.player(P0).hand.contains(&c), "empty-handed controller always discards nothing");
}

#[test]
#[ignore = "adv: priority stops without legal counter target, open"]
fn priority_silent_with_no_legal_counter_target() {
    let mut g = game();
    hand(&mut g, P0, &["Dispel"]);
    pool(&mut g, P0, &[('U', 1)]);
    push(&mut g, P1, "Grave Titan", Ctx::default());
    assert!(!human::can_respond(&g, P0), "Dispel cannot affect this stack");
}

#[test]
#[ignore = "adv: priority stops with unpayable colored cost, open"]
fn priority_silent_with_wrong_mana() {
    let mut g = game();
    hand(&mut g, P0, &["Counterspell"]);
    pool(&mut g, P0, &[('G', 2)]);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(!human::can_respond(&g, P0), "GG cannot pay UU");
}

#[test]
fn priority_offered_for_legal_counter_and_kozilek() {
    let mut g = game();
    hand(&mut g, P0, &["Counterspell"]);
    pool(&mut g, P0, &[('U', 2)]);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(human::can_respond(&g, P0));
    g.player_mut(P0).pool = Default::default();
    perm(&mut g, P0, eldrazi_core::DISTORTION);
    assert!(human::can_respond(&g, P0));
}

#[test]
fn denial_multiple_and_dead_player_declining() {
    let mut g = game();
    let c = take(&mut g, P0, "Arcane Denial");
    for _ in 0..2 {
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        stack::resolve_counter(&mut g, P0, c, id).unwrap();
    }
    let h = seat(&mut g, P1, vec![by_text("0")]);
    let a = g.player(P0).hand.len();
    let b = g.player(P1).hand.len();
    sim_core::cardcode::turn_start(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), a + 2);
    assert_eq!(g.player(P1).hand.len(), b);
    assert!(!h.asked().is_empty());
    g.player_mut(P1).may_draws = 2;
    g.player_mut(P1).alive = false;
    sim_core::cardcode::turn_start(&mut g, P0).unwrap();
    assert_eq!(g.player(P1).hand.len(), b);
}

#[test]
#[ignore = "adv: AI Louisoix never pays sacrifice cost, open"]
fn louisoix_ai_uses_legend_if_two_extra_mana_unavailable() {
    let mut g = game();
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    let c = hand(&mut g, P0, &["Louisoix's Sacrifice"])[0];
    lands(&mut g, P0, "Island", 1, false);
    let (_, s) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert_eq!(stack::pick_counter(&g, P0, s), Some(c));
}

#[test]
#[ignore = "adv: person cannot target own hexproof permanent, open"]
fn own_hexproof_can_be_bounced_by_cryptic() {
    let mut g = game();
    let m = perm(&mut g, P0, "Invisible Stalker");
    let c = hand(&mut g, P0, &["Cryptic Command"])[0];
    pool(&mut g, P0, &[('U', 4)]);
    seat(
        &mut g,
        P0,
        vec![Box::new(|r| {
            assert!(
                r.choices.iter().any(|x| x.contains("return target permanent")),
                "own hexproof must be an offered target: {:?}",
                r.choices
            );
            Answer::Decline
        })],
    );
    modes::play(&mut g, P0, c).unwrap();
    assert!(!g.perm(m).on_bf);
}

#[test]
fn veil_preserves_each_independent_rider() {
    for (name, gain, loss, cards, treasures, birds, delayed, may, drain) in [
        ("Absorb", 3, 0, 0, 0, 0, 0, 0, 0),
        ("Undermine", 0, 3, 0, 0, 0, 0, 0, 0),
        ("Dismiss", 0, 0, 1, 0, 0, 0, 0, 0),
        ("An Offer You Can't Refuse", 0, 0, 0, 2, 0, 0, 0, 0),
        ("Swan Song", 0, 0, 0, 0, 1, 0, 0, 0),
        ("Arcane Denial", 0, 0, 0, 0, 0, 1, 2, 0),
        ("Mana Drain", 0, 0, 0, 0, 0, 0, 0, 2),
    ] {
        let mut g = game();
        let c = take(&mut g, P0, name);
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        g.player_mut(P1).veil_turn = Some(g.turn_stamp());
        stack::resolve_counter(&mut g, P0, c, id).unwrap();
        assert!(!countered(&g, id), "{name}");
        assert_eq!((g.player(P0).life, g.player(P1).life), (40 + gain, 40 - loss), "{name}");
        assert_eq!(g.player(P0).hand.len(), cards, "{name}");
        assert_eq!(g.player(P1).treasures, treasures, "{name}");
        assert_eq!(g.player(P1).perms.len(), birds, "{name}");
        assert_eq!(
            (g.player(P0).delayed_draws, g.player(P1).may_draws, g.player(P0).drain_mana),
            (delayed, may, drain),
            "{name}"
        );
    }
}

#[test]
fn veil_statute_loot_and_trickery_decline_still_happen() {
    let mut g = game();
    perm(&mut g, P0, "Snapcaster Mage");
    let c = take(&mut g, P0, "Statute of Denial");
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.player_mut(P1).veil_turn = Some(g.turn_stamp());
    let n = g.player(P0).library.len();
    stack::resolve_counter(&mut g, P0, c, id).unwrap();
    assert_eq!(g.player(P0).library.len(), n - 1);
    assert_eq!(g.player(P0).gy.len(), 1);
    let c = take(&mut g, P0, "Tibalt's Trickery");
    let titan = take(&mut g, P1, "Grave Titan");
    let island = take(&mut g, P1, "Island");
    g.player_mut(P1).library = vec![titan, island, island, island];
    let h = seat(&mut g, P1, vec![by_text("no")]);
    stack::resolve_counter(&mut g, P0, c, id).unwrap();
    assert!(!countered(&g, id));
    assert!(!has_perm(&g, P1, "Grave Titan"));
    assert!(h.asked().iter().any(|r| r.prompt.contains("Trickery")));
}

#[test]
fn force_pitch_card_count_and_tax_gate() {
    for name in ["Force of Will", "Force of Negation", "Misdirection", "Commandeer"] {
        for blues in 0..=2 {
            let mut g = game();
            g.active = Some(P1);
            let c = hand(&mut g, P0, &[name])[0];
            for _ in 0..blues {
                hand(&mut g, P0, &["Brainstorm"]);
            }
            let (_, s) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
            let needed = if name == "Commandeer" { 2 } else { 1 };
            let ok = if name.starts_with("Force") {
                stack::counter_alt_label(&g, P0, c, Some(s)).is_some()
            } else {
                sim_core::engine::altcost::available(&g, P0, c, Some(s))
            };
            assert_eq!(ok, blues >= needed, "{name}, {blues} blue cards");
            perm(&mut g, P1, "Defense Grid");
            let taxed = if name.starts_with("Force") {
                stack::pay_counter_alt(&mut g, P0, c, Some(s)).unwrap()
            } else {
                sim_core::engine::altcost::available(&g, P0, c, Some(s))
            };
            assert!(!taxed, "{name} needs the tax even when pitched");
        }
    }
}

#[test]
#[ignore = "adv: eliminated players Force still resolves, open"]
fn force_at_one_life_does_not_resolve_after_caster_dies() {
    let mut g = table(&["tymna_esior", "seph", "lurrus"]);
    let c = hand(&mut g, P0, &["Force of Will", "Brainstorm"])[0];
    g.player_mut(P0).life = 1;
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    stack::cast_counter_spell(&mut g, P0, c, id).unwrap();
    assert!(!g.player(P0).alive);
    assert!(!countered(&g, id), "spell controlled by eliminated player leaves the game before resolving");
}

#[test]
fn commandeer_permanent_spell_preserves_owner_after_bounce() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Commandeer"])[0];
    pool(&mut g, P0, &[('U', 7)]);
    seat(&mut g, P0, vec![]);
    push(&mut g, P1, "Sol Ring", Ctx::default());
    assert_eq!(redirect::commandeer(&mut g, P0, c).unwrap(), None);
    assert_eq!(g.stack[0].controller, P0);
    stack::settle_stack(&mut g).unwrap();
    let m = perms_named(&g, P0, "Sol Ring")[0];
    zones::bounce(&mut g, m).unwrap();
    let ring = g.db.id("Sol Ring").unwrap();
    assert!(g.player(P1).hand.contains(&ring), "stolen permanent card returns to its owner");
    assert!(!g.player(P0).hand.contains(&ring));
}

#[test]
fn commandeer_x_spell_keeps_x_and_owner() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Commandeer"])[0];
    pool(&mut g, P0, &[('U', 7)]);
    seat(&mut g, P0, vec![]);
    let (_, s) = push(&mut g, P1, "Exsanguinate", x(7));
    redirect::commandeer(&mut g, P0, c).unwrap();
    assert_eq!((g.stack[0].ctx.x, g.stack[0].controller, g.stack[0].ctx.owner), (7, P0, Some(P1)));
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P1).gy.contains(&s));
    assert_eq!((g.player(P0).life, g.player(P1).life), (47, 33));
}

#[test]
#[ignore = "adv: Commandeer excludes card-code spells, open"]
fn commandeer_accepts_non_generic_spell_without_recorded_targets() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Commandeer"])[0];
    pool(&mut g, P0, &[('U', 7)]);
    seat(&mut g, P0, vec![]);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.stack[0].generic = false;
    let why = redirect::commandeer(&mut g, P0, c).unwrap();
    assert_eq!(g.stack[0].controller, P0, "all noncreature spells are legal: {why:?}");
}

#[test]
fn commandeer_counterspell_new_controller_gets_rider_original_owner_gets_card() {
    let mut g = game();
    g.active = Some(P1);
    let com = hand(&mut g, P0, &["Commandeer"])[0];
    pool(&mut g, P0, &[('U', 7)]);
    let (target, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    let drain = hand(&mut g, P1, &["Mana Drain"])[0];
    lands(&mut g, P1, "Island", 2, false);
    seat(&mut g, P0, vec![act(json!({"do":"cast","card":0})), by_text("Mana Drain"), pass()]);
    stack::cast_counter_spell(&mut g, P1, drain, target).unwrap();
    assert!(countered(&g, target));
    assert_eq!((g.player(P0).drain_mana, g.player(P1).drain_mana), (2, 0));
    assert!(g.player(P1).gy.contains(&drain));
    assert!(g.player(P0).gy.contains(&com));
}

#[test]
#[ignore = "adv: stolen commander misses original command zone, open"]
fn commandeer_noncreature_commander_keeps_command_zone_ownership() {
    let mut g = game();
    let cmd = take(&mut g, P1, "Freyalise, Llanowar's Fury");
    g.player_mut(P1).cmd = cmd;
    g.player_mut(P1).cmd_in_zone = false;
    let (id, _) = push(&mut g, P1, "Freyalise, Llanowar's Fury", Ctx::default());
    assert!(t6_counters::commandeer(&mut g, P0, id).unwrap());
    let ctr = take(&mut g, P0, "Counterspell");
    stack::resolve_counter(&mut g, P0, ctr, id).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P1).cmd_in_zone, "countered stolen commander goes to original owner's command zone");
    assert!(!g.player(P1).gy.contains(&cmd));
}

#[test]
#[ignore = "adv: Misdirection rejects legal unchanged-target cast, open"]
fn misdirection_allows_single_target_even_without_other_legal_target() {
    let mut g = game();
    let target = perm(&mut g, P0, "Sun Titan");
    let c = hand(&mut g, P0, &["Misdirection"])[0];
    pool(&mut g, P0, &[('U', 5)]);
    let h = seat(&mut g, P0, vec![]);
    let (_, s) = push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(target), ..Ctx::default() });
    let result = redirect::misdirection(&mut g, P0, c);
    assert!(result.is_ok(), "unexpected prompt: {:?}", h.asked());
    let why = result.unwrap();
    assert!(!g.player(P0).hand.contains(&c), "single-target spell is legal even if target cannot change: {why:?}");
    assert_eq!(g.stack[0].card, Some(s));
    assert_eq!(g.stack[0].ctx.target, Some(target));
}

#[test]
fn misdirection_rejects_multiple_targets_and_no_targets() {
    for multiple in [true, false] {
        let mut g = game();
        let a = perm(&mut g, P0, "Grave Titan");
        let b = perm(&mut g, P1, "Sun Titan");
        let c = hand(&mut g, P0, &["Misdirection"])[0];
        pool(&mut g, P0, &[('U', 5)]);
        let ctx = if multiple { Ctx { target: Some(a), perms: vec![b], ..Ctx::default() } } else { Ctx::default() };
        push(&mut g, P1, "Swords to Plowshares", ctx);
        assert!(redirect::misdirection(&mut g, P0, c).unwrap().is_some());
        assert!(g.player(P0).hand.contains(&c));
        assert_eq!(pool_total(&g, P0), 5);
    }
}

#[test]
#[ignore = "adv: Misdirection cannot change graveyard target, open"]
fn misdirection_can_redirect_graveyard_target() {
    let mut g = game();
    let a = take(&mut g, P1, "Grave Titan");
    let b = take(&mut g, P1, "Sun Titan");
    g.player_mut(P1).gy.extend([a, b]);
    let c = hand(&mut g, P0, &["Misdirection"])[0];
    pool(&mut g, P0, &[('U', 5)]);
    seat(&mut g, P0, vec![by_text("Sun Titan")]);
    push(&mut g, P1, "Reanimate", Ctx { rean_target: Some(a), ..Ctx::default() });
    let why = redirect::misdirection(&mut g, P0, c).unwrap();
    assert_eq!(g.stack[0].ctx.rean_target, Some(b), "{why:?}");
}

#[test]
#[ignore = "adv: AI redirects through protection, open"]
fn ai_misdirection_respects_protection_and_single_target() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Grave Titan");
    let protected = perm(&mut g, P1, "Mother of Runes");
    g.perm_mut(protected).eot_kw.push("pro_W");
    let (id, _) = push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(mine), ..Ctx::default() });
    assert!(!t6_counters::misdirect(&mut g, P0, id).unwrap(), "cannot redirect white removal to protection from white");
}

#[test]
fn cancel_modes_and_targets_restores_resources() {
    for answers in [
        vec![cancel()],
        vec![by_text("return target permanent"), cancel()],
        vec![by_text("return target permanent"), by_text("draw"), cancel()],
    ] {
        let mut g = game();
        perm(&mut g, P1, "Grave Titan");
        let c = hand(&mut g, P0, &["Cryptic Command"])[0];
        pool(&mut g, P0, &[('U', 4)]);
        seat(&mut g, P0, answers);
        modes::play(&mut g, P0, c).unwrap();
        assert_eq!(g.player(P0).hand, vec![c]);
        assert_eq!(pool_total(&g, P0), 4);
        assert!(g.person_modes.is_none());
    }
}

#[test]
fn cancel_counter_payment_choice_restores_resources_and_modes() {
    let mut g = game();
    let cards = hand(&mut g, P0, &["Force of Will", "Brainstorm"]);
    pool(&mut g, P0, &[('U', 5)]);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    seat(&mut g, P0, vec![cancel()]);
    human::cast_counterspell(&mut g, P0, cards[0]).unwrap();
    assert_eq!(g.player(P0).hand, cards);
    assert_eq!(pool_total(&g, P0), 5);
    assert_eq!(g.player(P0).life, 40);
    assert!(g.person_modes.is_none());
}

#[test]
fn graveyard_rebuff_uses_caster_not_player_zero_and_exiles() {
    let mut g = game();
    let c = take(&mut g, P1, "Rebuff the Wicked");
    g.player_mut(P1).gy.push(c);
    g.player_mut(P1).fb_grant = Some((g.turn_stamp(), vec![c]));
    lands(&mut g, P1, "Plains", 1, false);
    let mine = perm(&mut g, P1, "Sun Titan");
    let (id, s) = push(&mut g, P0, "Swords to Plowshares", Ctx { target: Some(mine), ..Ctx::default() });
    assert_eq!(stack::pick_counter(&g, P1, s), Some(c));
    assert!(stack::cast_counter_spell(&mut g, P1, c, id).unwrap());
    assert!(countered(&g, id));
    assert!(!g.player(P1).gy.contains(&c));
    assert!(g.player(P1).exile.contains(&c));
}

#[test]
#[ignore = "adv: devoid card accepted as blue pitch, open"]
fn card_colors_not_mana_symbols_decide_pitch_legality() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Force of Will", "Hope-Ender Coatl"])[0];
    let (_, s) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(
        stack::counter_alt_label(&g, P0, c, Some(s)).is_none(),
        "devoid card has no color and cannot be pitched as blue"
    );
}

#[test]
#[ignore = "adv: Kozilek reads only one split half in hand, open"]
fn split_card_in_hand_has_combined_mana_value_for_kozilek() {
    let mut g = game();
    perm(&mut g, P0, eldrazi_core::DISTORTION);
    let c = hand(&mut g, P0, &["Spite // Malice"])[0];
    push(&mut g, P1, "Craterhoof Behemoth", Ctx::default());
    assert!(eldrazi_core::distortion_fodder(&g, P0, &g.stack[0]).contains(&c), "split card in hand has MV 4+4=8");
}

#[test]
#[ignore = "adv: modal front face loses X in card data, open"]
fn modal_front_face_x_counts_for_mana_value() {
    let mut g = game();
    let (_, c) = push(&mut g, P1, "Agadeem's Awakening // Agadeem, the Undercrypt", x(5));
    assert_eq!(stack::stack_mv(&g, c), 8, "front face is XBBB on the stack");
}

#[test]
#[ignore = "adv: Malice half retains Spite color, open"]
fn malice_is_black_on_the_stack() {
    let mut g = game();
    let ctr = take(&mut g, P0, "Precise Redaction");
    push(&mut g, P1, "Spite // Malice", Ctx { mode: Some("malice"), ..Ctx::default() });
    assert!(stack::counter_ok_item(&g, P0, ctr, &g.stack[0]), "casting the Malice half yields a black spell");
}

#[test]
#[ignore = "adv: Coatl cast trigger incorrectly dies with spell, open"]
fn hope_ender_cast_trigger_survives_creature_being_countered() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Hope-Ender Coatl"])[0];
    hand(&mut g, P1, &["Counterspell"]);
    lands(&mut g, P0, "Island", 3, false);
    lands(&mut g, P1, "Island", 2, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(countered(&g, id), "countering a creature spell does not counter its independent cast trigger");
}

#[test]
#[ignore = "adv: AI has no Stormtamer activation path, open"]
fn ai_siren_stormtamer_protects_its_creature() {
    let mut g = game();
    perm(&mut g, P0, "Siren Stormtamer");
    let mine = perm(&mut g, P0, "Consecrated Sphinx");
    lands(&mut g, P0, "Island", 1, false);
    let (id, _) = push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(mine), ..Ctx::default() });
    g.stack.last_mut().unwrap().aff = vec![(P0, 10.0)];
    stack::ai_respond(&mut g, P0).unwrap();
    assert!(countered(&g, id), "AI should use U+sacrifice to save its Sphinx");
}

#[test]
fn stormtamer_targets_player_creature_ability_but_not_artifact() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Sun Titan");
    let artifact = perm(&mut g, P0, "Sol Ring");
    for (ctx, want) in [
        (Ctx { target: Some(mine), ..Ctx::default() }, true),
        (Ctx { target: Some(artifact), ..Ctx::default() }, false),
        (Ctx { face: Some(P0), ..Ctx::default() }, true),
        (Ctx { face: Some(P1), ..Ctx::default() }, false),
        (Ctx::default(), false),
    ] {
        let (id, _) = push(&mut g, P1, "Swords to Plowshares", ctx);
        g.stack.last_mut().unwrap().kind = StackKind::Ability;
        assert_eq!(sim_core::human::abilities::stormtamer_targets(&g, P0).contains(&id), want);
        g.stack.clear();
    }
}

#[test]
#[ignore = "adv: Stormtamer omits target restriction recheck, open"]
fn stormtamer_rechecks_changed_spell_targets() {
    let mut g = game();
    perm(&mut g, P0, "Siren Stormtamer");
    let mine = perm(&mut g, P0, "Sun Titan");
    perm(&mut g, P1, "Mother of Runes");
    hand(&mut g, P1, &["Misdirection"]);
    pool(&mut g, P0, &[('U', 1)]);
    pool(&mut g, P1, &[('U', 5)]);
    let (id, _) = push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(mine), ..Ctx::default() });
    let mut a = vec![by_text("sacrifice")];
    a.extend((0..10).map(|_| pass()));
    seat(&mut g, P0, a);
    let mut b = vec![act(json!({"do":"cast","card":0})), by_text("Mother")];
    b.extend((0..10).map(|_| pass()));
    seat(&mut g, P1, b);
    human::apply(&mut g, P0, &json!({"do":"use","perm":0})).unwrap();
    assert_eq!(g.stack[0].ctx.target.map(|t| g.perm(t).owner), Some(P1));
    assert!(!countered(&g, id), "Stormtamer target no longer targets us or our creature");
}

#[test]
#[ignore = "adv: AI blast excludes blue lands, open"]
fn blast_ai_can_destroy_land_made_blue() {
    let mut g = game();
    let land = lands(&mut g, P1, "Island", 1, false)[0];
    g.perm_mut(land).exc.colors = Some(sim_core::cards::Colors::from_letters("U"));
    let c = hand(&mut g, P0, &["Red Elemental Blast"])[0];
    let ai = sim_core::engine::removal::legal_targets(&g, P0, "destroy", "blue", false, Some(c));
    assert!(ai.contains(&land), "blue permanent includes a land made blue");
}

#[test]
#[ignore = "adv: Mana Drain misses same-turn main phase, open"]
fn mana_drain_is_due_at_this_turns_next_main_phase() {
    use std::sync::{Arc, Mutex};
    struct AtMain(Arc<Mutex<Vec<u32>>>);
    impl Human for AtMain {
        fn tell(&self, _: PlayerId, _: sim_core::sym::Sym, _: &str) {}
        fn ask(&self, g: &Game, p: PlayerId, _req: Request) -> Answer {
            if g.step == sim_core::state::Step::Main2 {
                self.0.lock().unwrap().push(g.player(p).pool.total() + g.player(p).mana.spell());
            }
            Answer::Action(json!({"do":"pass"}))
        }
    }
    let mut g = game();
    let seen = Arc::new(Mutex::new(vec![]));
    g.humans.add(P0, Arc::new(AtMain(seen.clone())));
    g.player_mut(P0).drain_mana = 4;
    sim_core::engine::turn::continue_turn(&mut g, P0, sim_core::state::Step::Main2).unwrap();
    assert!(seen.lock().unwrap().iter().any(|&n| n >= 4), "Mana Drain must add its mana in postcombat main this turn");
}

#[test]
fn misdirection_cannot_retarget_counter_to_itself_when_rebuff_restriction_fails() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Sun Titan");
    let c = hand(&mut g, P0, &["Misdirection"])[0];
    pool(&mut g, P0, &[('U', 5)]);
    let (swords, _) = push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(mine), ..Ctx::default() });
    let (rebuff, _) = push(&mut g, P0, "Rebuff the Wicked", Ctx { counter: Some(swords), ..Ctx::default() });
    seat(&mut g, P0, vec![by_text("Rebuff")]);
    assert!(redirect::misdirection(&mut g, P0, c).unwrap().is_some());
    assert_eq!(g.stack.iter().find(|s| s.id == rebuff).unwrap().ctx.counter, Some(swords));
}

#[test]
#[ignore = "adv: AI Misdirection accepts multiple targets, open"]
fn misdirection_ai_rejects_a_spell_with_two_targets() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Sun Titan");
    let a = perm(&mut g, P1, "Mother of Runes");
    let b = perm(&mut g, P1, "Llanowar Elves");
    let (id, _) =
        push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(mine), perms: vec![b], ..Ctx::default() });
    assert!(!t6_counters::misdirect(&mut g, P0, id).unwrap(), "spell with several targets is illegal for Misdirection");
    assert_ne!(g.stack[0].ctx.target, Some(a));
}

#[test]
#[ignore = "adv: Trap exiles wrong instance of same card, open"]
fn mindbreak_additional_target_tracks_stack_item_not_card_definition() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Mindbreak Trap"])[0];
    pool(&mut g, P0, &[('U', 4)]);
    let (old, _) = push(&mut g, P1, "Walking Ballista", x(0));
    let (new, _) = push(&mut g, P1, "Walking Ballista", x(4));
    let (tutor, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    // Initial target Tutor, then the newer Ballista, then done: the older one was not chosen.
    seat(&mut g, P0, vec![by_text("Demonic Tutor"), pick(0), cancel()]);
    human::cast_counterspell(&mut g, P0, c).unwrap();
    assert!(countered(&g, tutor));
    assert!(countered(&g, new), "the selected newer Ballista must be exiled");
    assert!(!countered(&g, old), "the unselected older Ballista must survive");
}

#[test]
fn opponent_hexproof_shroud_and_protection_are_not_offered() {
    for protection in ["hexproof", "shroud", "pro_U"] {
        let mut g = game();
        let t = perm(&mut g, P1, "Sun Titan");
        g.perm_mut(t).eot_kw.push(protection);
        let c = hand(&mut g, P0, &["Cryptic Command"])[0];
        pool(&mut g, P0, &[('U', 4)]);
        let h = seat(&mut g, P0, vec![by_text("tap all"), by_text("draw")]);
        modes::play(&mut g, P0, c).unwrap();
        assert!(g.perm(t).on_bf);
        assert!(!h.asked()[0].choices.iter().any(|s| s.contains("return target")), "{protection}");
    }
}

#[test]
#[ignore = "adv: Flusterstorm creates no independent copies, open"]
fn flusterstorm_has_independent_storm_copies() {
    use std::sync::{Arc, Mutex};
    struct Watch(Arc<Mutex<usize>>);
    impl Human for Watch {
        fn ask(&self, g: &Game, _: PlayerId, _: Request) -> Answer {
            let n = g.stack.iter().filter(|s| s.name == "Flusterstorm").count();
            let mut max = self.0.lock().unwrap();
            *max = (*max).max(n);
            Answer::Action(json!({"do":"pass"}))
        }
        fn tell(&self, _: PlayerId, _: sim_core::sym::Sym, _: &str) {}
    }
    let mut g = game();
    let c = hand(&mut g, P0, &["Flusterstorm"])[0];
    lands(&mut g, P0, "Island", 1, false);
    hand(&mut g, P1, &["Brainstorm"]);
    pool(&mut g, P1, &[('U', 1)]);
    let (id, tutor) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.player_mut(P1).turn_casts = Some((g.turn_stamp(), vec![tutor]));
    let seen = Arc::new(Mutex::new(0));
    g.humans.add(P1, Arc::new(Watch(seen.clone())));
    stack::cast_counter_spell(&mut g, P0, c, id).unwrap();
    assert!(*seen.lock().unwrap() >= 2, "original plus storm copy need separate stack objects and targets");
}

#[test]
fn person_modes_are_cleared_after_counterwar_and_opponents_next_counter() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Phantom Interference"])[0];
    hand(&mut g, P1, &["Counterspell"]);
    pool(&mut g, P0, &[('U', 5)]);
    lands(&mut g, P1, "Island", 2, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    let mut answers = vec![by_text("both")];
    answers.extend((0..10).map(|_| pass()));
    let h = seat(&mut g, P0, answers);
    let r = modes::play(&mut g, P0, c);
    assert!(r.is_ok(), "unexpected prompts: {:?}", h.asked());
    assert!(!countered(&g, id));
    assert!(g.player(P0).perms.is_empty(), "countered Phantom creates no Spirit");
    assert!(g.person_modes.is_none());
    let ctr = hand(&mut g, P1, &["Cancel"])[0];
    lands(&mut g, P1, "Island", 3, false);
    let (other, _) = push(&mut g, P0, "Brainstorm", Ctx::default());
    assert!(stack::cast_counter_spell(&mut g, P1, ctr, other).unwrap());
    assert!(g.player(P1).perms.is_empty(), "opponent's counter does not inherit Spirit mode");
    assert!(g.person_modes.is_none());
}

#[test]
fn cancel_redirect_spell_and_payment_prompts_restores_cards_and_mana() {
    for name in ["Commandeer", "Misdirection"] {
        for target_cancel in [true, false] {
            let mut g = game();
            let cards = hand(&mut g, P0, &[name, "Brainstorm", "Ponder"]);
            pool(&mut g, P0, &[('U', 7)]);
            let mine = perm(&mut g, P0, "Sun Titan");
            perm(&mut g, P1, "Mother of Runes");
            for _ in 0..if target_cancel { 2 } else { 1 } {
                push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(mine), ..Ctx::default() });
            }
            seat(&mut g, P0, vec![cancel()]);
            let result = if name == "Commandeer" {
                redirect::commandeer(&mut g, P0, cards[0])
            } else {
                redirect::misdirection(&mut g, P0, cards[0])
            };
            result.unwrap();
            assert_eq!(g.player(P0).hand, cards, "{name}, target cancel: {target_cancel}");
            assert_eq!(pool_total(&g, P0), 7);
            assert!(g.player(P0).exile.is_empty());
            assert!(g.person_modes.is_none());
        }
    }
}

#[test]
fn ai_uses_counter_for_threat_and_holds_wrong_restriction() {
    for (name, use_it) in [("Counterspell", true), ("Dispel", false)] {
        let mut g = game();
        let c = hand(&mut g, P0, &[name])[0];
        lands(&mut g, P0, "Island", 2, false);
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
        for _ in 0..64 {
            g.stack.last_mut().unwrap().passed.clear();
            stack::ai_respond(&mut g, P0).unwrap();
            if countered(&g, id) {
                break;
            }
        }
        assert_eq!(countered(&g, id), use_it);
        assert_eq!(g.player(P0).hand.contains(&c), !use_it);
    }
}

#[test]
#[ignore = "adv: AI Ertai noncast ETB cannot counter, open"]
fn ertai_ai_can_counter_when_entering_without_cast() {
    let mut g = game();
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
    perm(&mut g, P0, "Ertai Resurrected");
    assert!(countered(&g, id), "Ertai's ETB includes spell/ability counter mode even when reanimated");
}

#[test]
fn person_can_destroy_land_made_blue() {
    let mut g = game();
    let t = lands(&mut g, P1, "Island", 1, false)[0];
    g.perm_mut(t).exc.colors = Some(sim_core::cards::Colors::from_letters("U"));
    let c = hand(&mut g, P0, &["Red Elemental Blast"])[0];
    pool(&mut g, P0, &[('R', 1)]);
    seat(&mut g, P0, vec![by_text("Island")]);
    modes::play(&mut g, P0, c).unwrap();
    assert!(!g.perm(t).on_bf);
}

#[test]
fn hope_ender_restriction_distinguishes_self_and_opponent_items() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Hope-Ender Coatl"])[0];
    push(&mut g, P1, "Brainstorm", Ctx::default());
    push(&mut g, P0, "Brainstorm", Ctx::default());
    assert!(stack::counter_ok_item(&g, P0, c, &g.stack[0]));
    assert!(!stack::counter_ok_item(&g, P0, c, &g.stack[1]));
}

#[test]
fn shoal_actual_mana_casts_at_x_zero_one_large() {
    for n in [0, 1, 30] {
        let mut g = game();
        let c = hand(&mut g, P0, &["Disrupting Shoal"])[0];
        pool(&mut g, P0, &[('U', (2 * n + 2) as u32)]);
        seat(&mut g, P0, vec![]);
        let (id, _) = push(&mut g, P1, "Walking Ballista", x(n));
        assert_eq!(human::cast_counterspell(&mut g, P0, c).unwrap(), None);
        assert!(countered(&g, id));
        assert_eq!(pool_total(&g, P0), 0);
    }
}

#[test]
#[ignore = "adv: Shoal ignores chosen X after retargeting, open"]
fn shoal_retargeted_to_different_mana_value_does_nothing() {
    let mut g = game();
    let shoal = hand(&mut g, P0, &["Disrupting Shoal"])[0];
    lands(&mut g, P0, "Island", 4, false);
    hand(&mut g, P1, &["Misdirection"]);
    pool(&mut g, P1, &[('U', 5)]);
    let (other, _) = push(&mut g, P1, "Brainstorm", Ctx::default());
    let (original, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    seat(&mut g, P1, vec![act(json!({"do":"cast","card":0})), by_text("Brainstorm"), pass()]);
    assert!(stack::cast_counter_spell(&mut g, P0, shoal, original).unwrap());
    assert!(!countered(&g, original));
    assert!(!countered(&g, other), "Shoal was cast with X=2, so cannot counter the new MV1 target");
}

#[test]
#[ignore = "adv: person cannot choose legal nonmatching Shoal X, open"]
fn shoal_person_may_choose_zero_for_nonzero_target() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Disrupting Shoal"])[0];
    pool(&mut g, P0, &[('U', 2)]);
    let (id, _) = push(&mut g, P1, "Grave Titan", Ctx::default());
    // Oracle says "if its mana value is X", so X=0 is legal and simply fails to counter MV6.
    seat(&mut g, P0, vec![pick(0)]);
    let why = human::cast_counterspell(&mut g, P0, c).unwrap();
    assert!(!g.player(P0).hand.contains(&c), "must allow legal X=0 cast for UU: {why:?}");
    assert!(!countered(&g, id));
}

#[test]
#[ignore = "adv: duplicate target bookkeeping rejects one target, open"]
fn misdirection_recognizes_one_distinct_target_recorded_twice() {
    let mut g = game();
    let a = perm(&mut g, P0, "Sun Titan");
    let b = perm(&mut g, P1, "Mother of Runes");
    let c = hand(&mut g, P0, &["Misdirection"])[0];
    pool(&mut g, P0, &[('U', 5)]);
    // modes::run(Way::Tap) records the first target both in target and in perms.
    push(&mut g, P1, "Amazing Acrobatics", Ctx { target: Some(a), perms: vec![a], ..Ctx::default() });
    seat(&mut g, P0, vec![by_text("Mother")]);
    let why = redirect::misdirection(&mut g, P0, c).unwrap();
    assert_eq!(g.stack[0].ctx.target, Some(b), "one distinct target is eligible: {why:?}");
}

#[test]
#[ignore = "adv: person Commandeer bypasses cast lock, open"]
fn redirects_obey_cast_locks() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Commandeer"])[0];
    pool(&mut g, P0, &[('U', 7)]);
    seat(&mut g, P0, vec![]);
    push(&mut g, P1, "Sol Ring", Ctx::default());
    sim_core::engine::cast::lock_this_turn(&mut g, P0, sim_core::state::LockKind::AllSpells);
    redirect::commandeer(&mut g, P0, c).unwrap();
    assert!(g.player(P0).hand.contains(&c), "can't cast Commandeer through an all-spells cast lock");
    assert_eq!(pool_total(&g, P0), 7);
}

#[test]
#[ignore = "adv: normal hand counter cost omits taxes, open"]
fn ordinary_counter_pays_defense_grid_tax_too() {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Counterspell"])[0];
    lands(&mut g, P0, "Island", 2, false);
    perm(&mut g, P1, "Defense Grid");
    let (_, s) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert_ne!(stack::pick_counter(&g, P0, s), Some(c), "normal mana cost must also include the extra 3");
}

#[test]
#[ignore = "adv: priority misses free Force pitch, open"]
fn priority_offered_for_force_of_will_pitch_with_no_mana() {
    let mut g = game();
    hand(&mut g, P0, &["Force of Will", "Brainstorm"]);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(human::can_respond(&g, P0), "Force pitch is a real action even with zero mana");
}

#[test]
#[ignore = "adv: Veil drops Ertai controller draw, open"]
fn veil_does_not_drop_ertais_controller_draw() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Ertai Resurrected"])[0];
    lands(&mut g, P0, "Underground Sea", 4, false);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.player_mut(P1).veil_turn = Some(g.turn_stamp());
    assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    assert!(!countered(&g, id));
    assert!(has_perm(&g, P0, "Ertai Resurrected"));
    assert_eq!(g.player(P1).hand.len(), 1, "controller still draws when Ertai cannot counter the legal target");
}
