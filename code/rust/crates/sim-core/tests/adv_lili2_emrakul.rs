//! Independent tests of Emrakul's targeting, object-bound grants, ward costs and mana alternatives.
mod play_common;
use play_common::*;
use sim_core::ai::act::perform;
use sim_core::engine::{cast, mana, removal, ward, zones};
use sim_core::human::{alt, mana as hm};
use sim_core::ids::CardId;
use sim_core::impls::{exigent_doom as ed, generic_paths};
use sim_core::state::{Ctx, DataKey, Step, Val};
use std::sync::{Arc, Mutex};

const EM: &str = "Emrakul, the Exigent Doom";

fn board() -> Game {
    table(&["jin_gitaxias", "sheoldred", "gix"])
}

fn exile(g: &mut Game, p: PlayerId, land: PermId) -> (CardId, sim_core::engine::exile::ExileId) {
    let c = take(g, p, EM);
    let id = g.player_mut(p).exile.add(c, None);
    ed::grant_resolves(g, p, id, land).unwrap();
    (c, id)
}

fn person(g: &mut Game, p: PlayerId, pick: &'static str) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(vec![]));
    let record = seen.clone();
    g.humans.add(
        p,
        Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                return Answer::Action(json!({"do":"pass"}));
            }
            record.lock().unwrap().extend(r.choices.iter().cloned());
            r.choices.iter().position(|s| s.contains(pick)).map_or(Answer::Decline, Answer::Pick)
        })),
    );
    seen
}

fn activate(g: &mut Game, c: CardId) {
    let options = alt::hand_alts(g, P0, c).unwrap();
    let option = options.iter().find(|(s, _)| s.contains("exile this card")).expect("hand ability");
    assert_eq!(alt::run(g, P0, c, &option.1).unwrap(), None);
}

#[test]
fn hand_ability_cannot_target_own_shrouded_land() {
    // CR 702.18a: shroud stops its controller's targeting too.
    let mut g = board();
    let land = lands(&mut g, P0, "Wastes", 1, false)[0];
    g.perm_mut(land).eot_kw.push("shroud");
    assert!(sim_core::dsl::has_kw(&g, land, "shroud"));
    let c = hand(&mut g, P0, &[EM])[0];
    pool(&mut g, P0, &[('C', 3)]);
    let seen = person(&mut g, P0, "Wastes");
    activate(&mut g, c);
    assert!(!seen.lock().unwrap().iter().any(|s| s.contains("Wastes")), "shrouded land offered as target");
    assert!(g.player(P0).hand.contains(&c));
    assert_eq!(pool_total(&g, P0), 3);
}

#[test]
fn ai_hand_ability_cannot_target_own_shrouded_land() {
    let mut g = board();
    let land = lands(&mut g, P0, "Wastes", 1, false)[0];
    g.perm_mut(land).eot_kw.push("shroud");
    let c = hand(&mut g, P0, &[EM])[0];
    g.player_mut(P0).mana.add(sim_core::engine::pool::Kind::C, 3);
    g.step = Step::Main2;
    let options = g.registry.get(c).unwrap().hand_options.unwrap()(&mut g, c, P0, Some(true)).unwrap();
    for option in options {
        perform(&mut g, P0, option.act.as_ref().unwrap()).unwrap();
    }
    assert!(g.player(P0).hand.contains(&c), "the AI illegally targeted its shrouded land");
    assert!(!mana::exigent_grant(&g, land));
}

#[test]
fn land_gaining_shroud_in_response_fizzles_both_effects() {
    // CR 608.2b: an ability with its only target illegal does not resolve.
    let mut g = board();
    let land = lands(&mut g, P0, "Wastes", 1, false)[0];
    let c = take(&mut g, P0, EM);
    let id = g.player_mut(P0).exile.add(c, None);
    g.perm_mut(land).eot_kw.push("shroud");
    ed::grant_resolves(&mut g, P0, id, land).unwrap();
    assert!(!mana::exigent_grant(&g, land), "illegal target gained a mana ability");
    assert!(g.player(P0).exile.may_cast_ids().is_empty(), "fizzled ability granted casting permission");
}

#[test]
fn own_hexproof_land_is_a_legal_target() {
    let mut g = board();
    let land = lands(&mut g, P0, "Wastes", 1, false)[0];
    g.perm_mut(land).eot_kw.push("hexproof");
    exile(&mut g, P0, land);
    assert!(mana::exigent_grant(&g, land));
    assert_eq!(g.player(P0).exile.may_cast_ids().len(), 1);
}

#[test]
fn opponent_land_ward_must_be_paid() {
    // A land creature can have ward; targeting it still triggers ward (CR 702.21).
    let mut g = board();
    let land = lands(&mut g, P1, "Dryad Arbor", 1, false)[0];
    assert!(g.is_creature(land));
    // Already attached, without replaying the Aura's independent ETB exile effect.
    let cd = card(&g, "Sheltered by Ghosts");
    let aura = g.new_perm(P1, Some(cd), "", 0, 0);
    g.perm_mut(aura).on_bf = true;
    g.player_mut(P1).perms.push(aura);
    g.perm_mut(aura).attached = Some(land);
    if !g.auras.contains(&aura) {
        g.auras.push(aura);
    }
    assert_eq!(sim_core::cardcode::aura_ward(&g, land), 2);
    let c = hand(&mut g, P0, &[EM])[0];
    pool(&mut g, P0, &[('C', 3)]); // exactly the activation cost; cannot pay ward
    person(&mut g, P0, "Dryad Arbor");
    activate(&mut g, c);
    assert!(g.player(P0).exile.contains(&c), "exile is a cost");
    assert!(!mana::exigent_grant(&g, land), "unpaid ward must counter the ability");
    assert!(g.player(P0).exile.may_cast_ids().is_empty());
}

#[test]
#[ignore = "BUG: LX-D08 (accepted limit, JD 2026-12-06): animated land representation rejected as a target land"]
fn animated_mutavault_is_still_a_legal_target_land() {
    let mut g = board();
    let land = lands(&mut g, P0, "Mutavault", 1, false)[0];
    let c = take(&mut g, P0, EM);
    let id = g.player_mut(P0).exile.add(c, None);
    // Animate in response: the already-targeted land remains the same object under the rules.
    let animated = sim_core::impls::lands::animate(&mut g, P0, land, 2, 2, &[], false);
    assert!(g.is_creature(animated));
    assert_eq!(
        g.perm(animated).data.get(DataKey::Land),
        Some(&Val::Land(land)),
        "the engine's animated-land representation"
    );
    ed::grant_resolves(&mut g, P0, id, land).unwrap();
    assert_eq!(g.player(P0).exile.may_cast_ids().len(), 1, "Mutavault is still a land");
    assert!(mana::exigent_grant(&g, animated));
}

#[test]
#[ignore = "BUG: LX-D09 (accepted limit, JD 2026-12-06): grant expiration misses an animated land"]
fn animating_granted_land_does_not_restart_ended_grant() {
    let mut g = board();
    let land = lands(&mut g, P0, "Mutavault", 1, false)[0];
    let (c, _) = exile(&mut g, P0, land);
    sim_core::impls::lands::animate(&mut g, P0, land, 2, 2, &[], false);
    generic_paths::warp_leaves_exile(&mut g, P0, c);
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    assert!(!mana::exigent_grant(&g, land), "casting Emrakul ended the grant while Mutavault was animated");
}

#[test]
#[ignore = "BUG: LX-D04 (accepted limit, JD 2026-12-06): second land grant overwrites the first"]
fn two_independent_grants_on_one_land_survive_either_cast_order() {
    // CR 611.2a: each effect has its own duration. Multiplayer supplies two different owners' copies.
    for first_owner in [P0, P1] {
        let mut g = board();
        let land = lands(&mut g, P0, "Wastes", 1, false)[0];
        let (_, a) = exile(&mut g, P0, land);
        let (_, b) = exile(&mut g, P1, land);
        let c = card(&g, EM);
        generic_paths::warp_leaves_exile(&mut g, first_owner, c);
        assert!(mana::exigent_grant(&g, land), "the other card is still exiled (first cast: {first_owner:?})");
        let other = if first_owner == P0 { P1 } else { P0 };
        assert!(g.player(other).exile.find(if other == P0 { a } else { b }).is_some());
        generic_paths::warp_leaves_exile(&mut g, other, c);
        assert!(!mana::exigent_grant(&g, land));
    }
}

#[test]
fn granted_karoo_can_pay_colorless_pips_for_ai() {
    let mut g = board();
    let land = lands(&mut g, P0, "Azorius Chancery", 1, false)[0];
    exile(&mut g, P0, land);
    assert!(mana::can_pay(&g, P0, 0, "WU", false), "printed mana ability remains");
    assert!(mana::can_pay(&g, P0, 0, "CC", false), "granted ability also remains available");
    assert!(!mana::can_pay(&g, P0, 0, "WUC", false), "one tap cannot activate both abilities");
}

#[test]
fn granted_karoo_can_tap_for_colorless_for_person() {
    let mut g = board();
    let land = lands(&mut g, P0, "Azorius Chancery", 1, false)[0];
    exile(&mut g, P0, land);
    person(&mut g, P0, "");
    let source = hm::sources(&g, P0).into_iter().find(|s| s.land == Some(0)).unwrap();
    assert_eq!(hm::tap(&mut g, P0, source.id as i64, Some('C')).unwrap(), None);
    assert_eq!(g.player(P0).pool.text(), "{C}{C}", "chose the granted ability, not the printed pair");
}

#[test]
fn granted_mana_confluence_does_not_charge_printed_life_cost() {
    // The new {T} ability has no "pay 1 life" cost; the old ability's cost must not run.
    let mut observations = vec![];
    for person_seat in [false, true] {
        let mut g = board();
        let land = lands(&mut g, P0, "Mana Confluence", 1, false)[0];
        exile(&mut g, P0, land);
        let life = g.player(P0).life;
        if person_seat {
            person(&mut g, P0, "");
            let source = hm::sources(&g, P0).into_iter().find(|s| s.land == Some(0)).unwrap();
            assert_eq!(hm::tap(&mut g, P0, source.id as i64, Some('C')).unwrap(), None);
            assert_eq!(pool_total(&g, P0), 2);
        } else {
            assert!(mana::pay(&mut g, P0, 2, "", false).unwrap());
        }
        observations.push((person_seat, g.player(P0).life - life));
    }
    assert_eq!(observations, [(false, 0), (true, 0)], "neither payment of the grant costs life");
}

#[test]
fn granted_city_of_brass_still_deals_tap_damage() {
    // In contrast to a mana ability's cost, City's triggered ability sees tapping for ANY ability.
    let mut g = board();
    let land = lands(&mut g, P0, "City of Brass", 1, false)[0];
    exile(&mut g, P0, land);
    let life = g.player(P0).life;
    assert!(mana::pay(&mut g, P0, 2, "", false).unwrap());
    assert_eq!(g.player(P0).life, life - 1);
}

#[test]
fn ward_sacrifices_three_creatures_simultaneously() {
    // CR 603.6c/701.21a: Blood Artist dying in the same event as the other two sees all three deaths.
    let mut g = board();
    let e = perm(&mut g, P0, EM);
    let artist = perm(&mut g, P1, "Blood Artist");
    let a = token(&mut g, P1, 1);
    let b = token(&mut g, P1, 1);
    person(&mut g, P1, ""); // first permanent first: Blood Artist, then the tokens
    let life = g.player(P0).life;
    removal::apply_removal(&mut g, Some(P1), e, "destroy", None).unwrap();
    assert!([artist, a, b].iter().all(|&m| !g.perm(m).on_bf));
    assert!(!g.perm(e).on_bf, "ward paid and removal resolved");
    assert_eq!(g.player(P0).life, life - 3, "all three creatures died in one payment event");
}

#[test]
#[ignore = "BUG: T-wipe (batch look-back in hand_tag_death)"]
fn ward_sacrifice_of_two_drain_observers_drains_for_every_death_each_saw() {
    // CR 603.10a: Blood Artist and Zulaport Cutthroat sacrificed with a third permanent each see all three leave: 3 + 3 = 6
    // drains. The engine counts a death only for observers still on the battlefield, so the earlier one misses the later.
    let mut g = board();
    let e = perm(&mut g, P0, EM);
    perm(&mut g, P1, "Blood Artist");
    perm(&mut g, P1, "Zulaport Cutthroat");
    token(&mut g, P1, 1);
    person(&mut g, P1, "");
    let life = g.player(P0).life;
    removal::apply_removal(&mut g, Some(P1), e, "destroy", None).unwrap();
    assert!(!g.perm(e).on_bf, "ward paid and removal resolved");
    assert_eq!(g.player(P0).life, life - 6, "three deaths seen by two observers");
}

#[test]
fn ward_person_declining_third_choice_sacrifices_nothing() {
    let mut g = board();
    let e = perm(&mut g, P0, EM);
    g.player_mut(P1).tokens.put("Treasure", 3);
    g.humans.add(
        P1,
        Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" {
                Answer::Action(json!({"do":"pass"}))
            } else if r.prompt.contains("3 of 3") {
                Answer::Decline
            } else {
                Answer::Pick(0)
            }
        })),
    );
    assert!(!ward::pay_ward(&mut g, P1, e).unwrap());
    assert_eq!(g.player(P1).tokens_there().treasures, 3);
    assert!(g.perm(e).on_bf);
}

#[test]
fn ward_person_with_two_permanents_cannot_partially_pay() {
    let mut g = board();
    let e = perm(&mut g, P0, EM);
    g.player_mut(P1).tokens.put("Treasure", 2);
    person(&mut g, P1, "Treasure");
    assert!(!ward::pay_ward(&mut g, P1, e).unwrap());
    assert_eq!(g.player(P1).tokens_there().treasures, 2);
}

#[test]
fn ward_treasure_sacrifices_add_no_mana() {
    for person_seat in [false, true] {
        let mut g = board();
        let e = perm(&mut g, P0, EM);
        g.player_mut(P1).tokens.put("Treasure", 3);
        if person_seat {
            person(&mut g, P1, "Treasure");
        }
        assert!(ward::pay_ward(&mut g, P1, e).unwrap());
        assert_eq!(g.player(P1).tokens_there().treasures, 0);
        assert_eq!(g.player(P1).mana.total() + pool_total(&g, P1), 0);
    }
}

#[test]
fn cast_from_hand_library_and_exile_untaps_only_casters_lands() {
    for zone in ["hand", "lib", "exile"] {
        let mut g = board();
        let mine = lands(&mut g, P0, "Wastes", 1, true)[0];
        let theirs = lands(&mut g, P1, "Swamp", 1, true)[0];
        let rock = perm(&mut g, P0, "Sol Ring");
        g.perm_mut(rock).tapped = true;
        let c = hand(&mut g, P0, &[EM])[0];
        // cast_card is the post-payment engine entry; its `zone` selects the cast event's origin.
        cast::cast_card(&mut g, P0, c, zone, Ctx::default()).unwrap();
        assert!(!g.perm(mine).tapped, "cast from {zone}");
        assert!(g.perm(theirs).tapped && g.perm(rock).tapped);
    }
}

#[test]
fn cast_trigger_does_not_untap_a_phased_out_land() {
    // CR 702.26b: phased-out permanents are treated as though they do not exist.
    let mut g = board();
    let land = lands(&mut g, P0, "Wastes", 1, true)[0];
    sim_core::engine::zones::phase_out(&mut g, &[land]);
    let c = hand(&mut g, P0, &[EM])[0];
    cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(g.perm(land).tapped, "untap all lands ignores phased-out lands");
}

#[test]
fn person_casts_from_exile_and_ends_grant() {
    let mut g = board();
    let land = lands(&mut g, P0, "Wastes", 1, true)[0];
    let (c, _) = exile(&mut g, P0, land);
    pool(&mut g, P0, &[('C', 10)]);
    person(&mut g, P0, "");
    assert_eq!(sim_core::human::legal::check_cast_warp(&g, P0, c), None);
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "warp").unwrap(), None);
    assert!(!g.player(P0).exile.contains(&c));
    assert!(!mana::exigent_grant(&g, land));
    assert!(!g.perm(land).tapped);
}

#[test]
fn exile_cast_uses_grant_to_pay_then_ends_it_even_if_countered() {
    let mut g = board();
    let ls = lands(&mut g, P0, "Wastes", 9, false);
    let (c, _) = exile(&mut g, P0, ls[0]);
    perm(&mut g, P1, "Void Mirror");
    // Force the post-payment cast, since the AI sensibly declines a countered spell.
    assert!(mana::pay_spell(&mut g, P0, c, 10, "", false).unwrap());
    generic_paths::warp_leaves_exile(&mut g, P0, c);
    cast::cast_card(&mut g, P0, c, "lib", Ctx::default()).unwrap();
    assert!(!mana::exigent_grant(&g, ls[0]));
    assert!(g.player(P0).gy.contains(&c));
    assert!(ls.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
fn new_exile_object_cannot_end_old_objects_permanent_grant() {
    let mut g = board();
    let land = lands(&mut g, P0, "Wastes", 1, false)[0];
    let (c, old) = exile(&mut g, P0, land);
    let pos = g.player(P0).exile.find(old).unwrap();
    g.player_mut(P0).exile.remove(pos);
    let new = g.player_mut(P0).exile.add(c, None);
    g.player_mut(P0).exile.set_may_cast(new);
    generic_paths::warp_leaves_exile(&mut g, P0, c);
    assert!(mana::exigent_grant(&g, land), "a different exile object was cast");
    assert_eq!(
        g.perm(land).data.get(DataKey::ExigentGrant),
        Some(&Val::List(vec![Val::Player(P0), Val::Int(old.0 as i64)]))
    );
}

#[test]
fn putting_emrakul_onto_battlefield_does_not_run_cast_trigger() {
    let mut g = board();
    let land = lands(&mut g, P0, "Wastes", 1, true)[0];
    let c = take(&mut g, P0, EM);
    zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
    assert!(g.perm(land).tapped);
}
