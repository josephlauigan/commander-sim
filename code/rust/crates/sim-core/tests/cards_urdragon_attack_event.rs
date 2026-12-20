//! The Ur-Dragon's attack trigger counts the Dragons in the attack event as the trigger went on the stack
//! (`CardImpl::attack_counts`), not their printed types or their controller when the ability resolves; and it
//! resolves when The Ur-Dragon has left. Written as independent regressions by an adversarial review.

use sim_core::control::Answer;
use sim_core::engine::combat::attack_triggers;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::stack::flush_triggers;
use sim_core::engine::values::has_type;
use sim_core::engine::zones::{Enter, Tokens, bounce, die, enter, enter_token_copy_with, make_tokens};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{CopyExc, Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const UR: &str = "The Ur-Dragon";
const LIB: usize = 12;

fn setup() -> (Game, PermId) {
    let mut g = table(&["ur-dragon-five-color-dragons", "urza-mono-blue-artifacts", "kinnan-simic-mana-combo"]);
    Arc::make_mut(&mut g.settings).profile = Profile::Loose;
    for p in [P0, P1, PlayerId(2)] {
        g.player_mut(p).hand.clear();
    }
    let ur = perm(&mut g, P0, UR);
    let island = card(&g, "Island");
    g.player_mut(P0).library = vec![island; LIB];
    g.step = Step::Combat;
    g.active = Some(P0);
    (g, ur)
}

fn queue(g: &mut Game, atk: &[PermId]) {
    g.resolving += 1;
    attack_triggers(g, P0, atk, P1).unwrap();
    g.resolving -= 1;
}

fn draws(g: &mut Game, expected: usize) {
    flush_triggers(g).unwrap();
    assert_eq!(LIB - g.player(P0).library.len(), expected, "draw one per Dragon in the attack event");
}

fn dragon_token(g: &mut Game) -> PermId {
    make_tokens(g, P0, Tokens { types: vec!["dragon"], sick: false, ..Tokens::new(1, 5) }).unwrap()[0]
}

#[test]
fn departed_dragon_token_keeps_its_attack_count() {
    let (mut g, ur) = setup();
    let t = dragon_token(&mut g);
    queue(&mut g, &[ur, t]);
    die(&mut g, t, "destroy").unwrap();
    assert!(g.perm(t).cd.is_none());
    draws(&mut g, 2);
}

#[test]
fn departed_changeling_keeps_its_attack_count() {
    let (mut g, ur) = setup();
    let c = perm(&mut g, P0, "Changeling Outcast");
    assert!(has_type(&g, c, "dragon"));
    queue(&mut g, &[ur, c]);
    die(&mut g, c, "destroy").unwrap();
    draws(&mut g, 2);
}

#[test]
fn departed_maskwood_dragon_uses_actual_last_known_type() {
    let (mut g, ur) = setup();
    perm(&mut g, P0, "Maskwood Nexus");
    let bird = perm(&mut g, P0, "Birds of Paradise");
    assert!(has_type(&g, bird, "dragon"));
    queue(&mut g, &[ur, bird]);
    die(&mut g, bird, "destroy").unwrap();
    draws(&mut g, 2);
}

#[test]
fn maskwood_leaving_after_declaration_does_not_shrink_attack_event() {
    let (mut g, ur) = setup();
    let nexus = perm(&mut g, P0, "Maskwood Nexus");
    let bird = perm(&mut g, P0, "Birds of Paradise");
    queue(&mut g, &[ur, bird]);
    die(&mut g, nexus, "destroy").unwrap();
    assert!(!has_type(&g, bird, "dragon"));
    draws(&mut g, 2);
}

#[test]
fn maskwood_entering_after_declaration_does_not_grow_attack_event() {
    let (mut g, ur) = setup();
    let bird = perm(&mut g, P0, "Birds of Paradise");
    queue(&mut g, &[ur, bird]);
    perm(&mut g, P0, "Maskwood Nexus");
    draws(&mut g, 1);
}

#[test]
fn non_dragon_attack_cannot_start_trigger_by_gaining_dragon_type_later() {
    let (mut g, _ur) = setup();
    let bird = perm(&mut g, P0, "Birds of Paradise");
    assert!(!has_type(&g, bird, "dragon"));
    queue(&mut g, &[bird]);
    perm(&mut g, P0, "Maskwood Nexus");
    draws(&mut g, 0);
}

#[test]
fn departed_illusion_copy_of_dragon_was_not_a_dragon() {
    let (mut g, ur) = setup();
    let c = card(&g, "Shivan Dragon");
    // Preston-style copy: the original Dragon's printed subtype is replaced by Illusion.
    let illusion =
        enter_token_copy_with(&mut g, P0, c, Some(CopyExc { only_subtype: Some("illusion"), ..CopyExc::default() }))
            .unwrap()
            .unwrap();
    assert!(!has_type(&g, illusion, "dragon"));
    queue(&mut g, &[ur, illusion]);
    die(&mut g, illusion, "destroy").unwrap();
    draws(&mut g, 1);
}

#[test]
fn source_control_change_keeps_trigger_controller_and_attack_count() {
    let (mut g, ur) = setup();
    queue(&mut g, &[ur]);
    assert!(gain_control(&mut g, P1, ur, Duration::Permanent));
    draws(&mut g, 1);
    assert!(g.player(P1).hand.is_empty(), "the original controller gets the draw");
}

#[test]
fn nonattacking_source_control_change_keeps_trigger_controller() {
    let (mut g, ur) = setup();
    let d = perm(&mut g, P0, "Shivan Dragon");
    queue(&mut g, &[d]);
    assert!(gain_control(&mut g, P1, ur, Duration::Permanent));
    draws(&mut g, 1);
    assert!(g.player(P1).hand.is_empty());
}

#[test]
fn attacking_dragon_control_change_does_not_shrink_attack_event() {
    let (mut g, ur) = setup();
    let d = perm(&mut g, P0, "Shivan Dragon");
    queue(&mut g, &[ur, d]);
    assert!(gain_control(&mut g, P1, d, Duration::Permanent));
    draws(&mut g, 2);
}

#[test]
fn borrowed_dragon_counts_for_controller_rather_than_card_owner() {
    let (mut g, ur) = setup();
    let d = perm(&mut g, P1, "Shivan Dragon");
    assert!(gain_control(&mut g, P0, d, Duration::EndOfTurn));
    assert_eq!(g.perm(d).orig, P1);
    assert_eq!(g.perm(d).owner, P0);
    queue(&mut g, &[ur, d]);
    draws(&mut g, 2);
}

#[test]
fn phased_out_attacker_still_counts() {
    let (mut g, ur) = setup();
    queue(&mut g, &[ur]);
    g.perm_mut(ur).phased = true;
    g.bf_ver += 1;
    draws(&mut g, 1);
}

#[test]
fn phased_out_source_cannot_listen_to_new_attack() {
    let (mut g, ur) = setup();
    let d = perm(&mut g, P0, "Shivan Dragon");
    g.perm_mut(ur).phased = true;
    g.bf_ver += 1;
    queue(&mut g, &[d]);
    draws(&mut g, 0);
}

#[test]
fn other_current_board_dragon_queries_ignore_phased_and_departed_creatures() {
    let (mut g, ur) = setup();
    assert!(!sim_core::impls::t45_urdragon::call_assign(&g, P0).is_empty());
    g.perm_mut(ur).phased = true;
    g.bf_ver += 1;
    assert!(sim_core::impls::t45_urdragon::call_assign(&g, P0).is_empty());
    g.perm_mut(ur).phased = false;
    die(&mut g, ur, "destroy").unwrap();
    assert!(sim_core::impls::t45_urdragon::call_assign(&g, P0).is_empty());
}

#[test]
fn token_and_changeling_on_battlefield_both_count() {
    let (mut g, ur) = setup();
    let t = dragon_token(&mut g);
    let c = perm(&mut g, P0, "Changeling Outcast");
    queue(&mut g, &[ur, t, c]);
    draws(&mut g, 3);
}

#[test]
fn blink_allocates_new_id_without_counting_the_returned_object_twice() {
    let (mut g, ur) = setup();
    let old = perm(&mut g, P0, "Shivan Dragon");
    queue(&mut g, &[ur, old]);
    bounce(&mut g, old).unwrap();
    let c = card(&g, "Shivan Dragon");
    g.player_mut(P0).hand.retain(|&x| x != c);
    let new = enter(&mut g, P0, c, Enter::default()).unwrap();
    assert_ne!(old, new, "arena slots are never reused");
    assert!(!g.perm(old).on_bf);
    draws(&mut g, 2);
}

#[test]
fn nonlegendary_ur_dragon_copy_triggers_independently() {
    let (mut g, ur) = setup();
    let c = card(&g, UR);
    let copy = enter_token_copy_with(&mut g, P0, c, Some(CopyExc { not_legendary: true, ..CopyExc::default() }))
        .unwrap()
        .unwrap();
    queue(&mut g, &[ur, copy]);
    die(&mut g, ur, "destroy").unwrap();
    draws(&mut g, 4);
}

fn swords_in_response(g: &mut Game, target: &'static str) -> Arc<ScriptHuman> {
    hand(g, P1, &["Swords to Plowshares"]);
    g.player_mut(P1).pool.add('W', 1);
    let mut cast = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !cast {
                cast = true;
                Answer::Action(serde_json::json!({"do": "cast", "card": 0}))
            } else {
                Answer::Action(serde_json::json!({"do": "pass"}))
            }
        } else if r.kind == "target" {
            Answer::Pick(
                r.choices
                    .iter()
                    .position(|s| s.to_lowercase().contains(&target.to_lowercase()))
                    .unwrap_or_else(|| panic!("Swords target {target} must be offered: {:?}", r.choices)),
            )
        } else {
            Answer::Decline
        }
    }));
    g.humans.add(P1, h.clone());
    h
}

#[test]
fn actual_priority_removal_of_source_preserves_single_trigger() {
    let (mut g, ur) = setup();
    let h = swords_in_response(&mut g, UR);
    attack_triggers(&mut g, P0, &[ur], P1).unwrap();
    assert!(!g.perm(ur).on_bf, "Swords must actually remove the source");
    assert!(h.told_kind("invalid").is_empty(), "{:?}", h.told());
    assert_eq!(LIB - g.player(P0).library.len(), 1);
}

#[test]
fn actual_priority_token_removal_between_two_ur_dragon_triggers_preserves_both_counts() {
    let (mut g, ur) = setup();
    let c = card(&g, UR);
    let copy = enter_token_copy_with(&mut g, P0, c, Some(CopyExc { not_legendary: true, ..CopyExc::default() }))
        .unwrap()
        .unwrap();
    let token = dragon_token(&mut g);
    let h = swords_in_response(&mut g, "Token");
    attack_triggers(&mut g, P0, &[ur, copy, token], P1).unwrap();
    assert!(!g.perm(token).on_bf, "Swords must actually remove the Dragon token");
    assert!(h.told_kind("invalid").is_empty(), "{:?}", h.told());
    assert_eq!(LIB - g.player(P0).library.len(), 6, "both triggers saw three attacking Dragons");
}

fn human(g: &mut Game, pick: Option<&'static str>) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do": "pass"}))
        } else if r.prompt.starts_with("The Ur-Dragon: put a permanent") {
            pick.map_or(Answer::Decline, |name| {
                Answer::Pick(
                    r.choices
                        .iter()
                        .position(|s| s.contains(name))
                        .unwrap_or_else(|| panic!("legal permanent {name} must be offered: {:?}", r.choices)),
                )
            })
        } else {
            Answer::Decline
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

#[test]
fn human_draws_after_source_leaves_and_can_decline_permanent() {
    let (mut g, ur) = setup();
    let h = human(&mut g, None);
    queue(&mut g, &[ur]);
    die(&mut g, ur, "destroy").unwrap();
    draws(&mut g, 1);
    assert_eq!(g.player(P0).hand.len(), 1);
    assert!(h.asked().iter().any(|r| r.prompt.starts_with("The Ur-Dragon: put a permanent")));
}

// ticket UD-1 (documents/audit/retired/scion_dragons/FINDINGS.md): The Ur-Dragon's choice leaves out every Aura, a person's too, though an Aura put
// onto the battlefield may enter attached to a legal object (CR 303.4f)
#[test]
#[ignore = "ticket UD-1: a person cannot choose an Aura for The Ur-Dragon's put-onto-the-battlefield"]
fn human_may_put_aura_onto_existing_legal_creature() {
    let (mut g, ur) = setup();
    hand(&mut g, P0, &["Rancor"]);
    human(&mut g, Some("Rancor"));
    queue(&mut g, &[ur]);
    draws(&mut g, 1);
    let aura = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).name == "Rancor");
    assert!(aura.is_some(), "an Aura entering without being cast chooses a legal attachment (CR 303.4f)");
    assert!(g.perm(aura.unwrap()).attached.is_some());
}

#[test]
fn aura_without_legal_attachment_is_left_in_hand() {
    let (mut g, ur) = setup();
    let aura = hand(&mut g, P0, &["Rancor"])[0];
    let instant = card(&g, "Counterspell");
    g.player_mut(P0).library = vec![instant; LIB];
    queue(&mut g, &[ur]);
    die(&mut g, ur, "destroy").unwrap();
    draws(&mut g, 1);
    assert!(g.player(P0).hand.contains(&aura));
}

#[test]
fn ai_can_put_drawn_land_with_initially_empty_hand() {
    let (mut g, ur) = setup();
    let before = g.player(P0).lands_played;
    queue(&mut g, &[ur]);
    draws(&mut g, 1);
    assert!(g.player(P0).hand.is_empty());
    assert_eq!(g.player(P0).lands.len(), 1);
    assert_eq!(g.player(P0).lands_played, before, "not a land play");
}

#[test]
fn human_can_put_drawn_land_after_source_leaves() {
    let (mut g, ur) = setup();
    human(&mut g, Some("Island"));
    queue(&mut g, &[ur]);
    die(&mut g, ur, "destroy").unwrap();
    draws(&mut g, 1);
    assert_eq!(g.player(P0).lands.len(), 1);
    assert!(g.player(P0).hand.is_empty());
}

#[test]
fn no_permanent_in_hand_still_draws() {
    let (mut g, ur) = setup();
    let instant = card(&g, "Counterspell");
    g.player_mut(P0).library = vec![instant; LIB];
    queue(&mut g, &[ur]);
    draws(&mut g, 1);
    assert_eq!(g.player(P0).hand, vec![instant]);
}

#[test]
fn drawing_from_empty_library_records_loss() {
    let (mut g, ur) = setup();
    g.player_mut(P0).library.clear();
    queue(&mut g, &[ur]);
    flush_triggers(&mut g).unwrap();
    assert!(g.player(P0).decked, "the next state-based check eliminates this player");
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(!g.player(P0).alive);
}

#[test]
fn same_seed_same_response_produces_identical_result() {
    let (mut a, ur) = setup();
    let mut b = a.clone();
    for g in [&mut a, &mut b] {
        queue(g, &[ur]);
        die(g, ur, "destroy").unwrap();
        draws(g, 1);
    }
    assert_eq!(a.rng, b.rng);
    assert_eq!(a.perms, b.perms);
    assert_eq!(a.player(P0).hand, b.player(P0).hand);
    assert_eq!(a.player(P0).library, b.player(P0).library);
    assert_eq!(a.log, b.log);
}

// ------------------------------------------------------------------ the slot is opt-in and Firebender Ascension's copy follows it
/// only The Ur-Dragon narrows its attack event; a card with another attack hook keeps getting every declared attacker
#[test]
fn only_the_ur_dragon_narrows_its_attack_event() {
    let (g, _ur) = setup();
    let slot = |name: &str| g.registry.get(card(&g, name)).copied().unwrap().attack_counts.is_some();
    assert!(slot(UR));
    for other in ["Goldspan Dragon", "Captain Lannery Storm", "Firebender Ascension", "Terror of the Peaks"] {
        assert!(!slot(other), "{other} must keep the whole declaration");
    }
}

/// Firebender Ascension at four counters copies The Ur-Dragon's trigger: the copy counts the Dragons as the attack
/// declared them (two), not every attacker (three)
#[test]
fn a_firebender_ascension_copy_of_the_ur_dragon_trigger_counts_only_the_dragons() {
    let (mut g, ur) = setup();
    let fa = perm(&mut g, P0, "Firebender Ascension");
    g.perm_mut(fa).data.set(sim_core::state::DataKey::T12Isshin, sim_core::state::Val::Int(3));
    let gold = perm(&mut g, P0, "Goldspan Dragon");
    let bird = perm(&mut g, P0, "Birds of Paradise");
    attack_triggers(&mut g, P0, &[ur, gold, bird], P1).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(LIB - g.player(P0).library.len(), 4, "two Dragons attacked: two cards, and two more from the copy");
}

/// two Ur-Dragon triggers (a token copy of it) resolve with nobody to respond: the first one's permanent (Maskwood Nexus,
/// which makes the Birds a Dragon) does not change what the second counts
#[test]
fn a_permanent_the_first_trigger_puts_in_does_not_change_the_second_count() {
    let (mut g, ur) = setup();
    let c = card(&g, UR);
    let copy = enter_token_copy_with(&mut g, P0, c, Some(CopyExc { not_legendary: true, ..CopyExc::default() }))
        .unwrap()
        .unwrap();
    let bird = perm(&mut g, P0, "Birds of Paradise");
    hand(&mut g, P0, &["Maskwood Nexus"]);
    attack_triggers(&mut g, P0, &[ur, copy, bird], P1).unwrap();
    flush_triggers(&mut g).unwrap();
    let nexus = g.player(P0).perms.iter().any(|&m| g.perm(m).on_bf && &*g.perm(m).name == "Maskwood Nexus");
    assert!(nexus, "the scenario needs the Nexus to come in off the first trigger");
    assert_eq!(LIB - g.player(P0).library.len(), 4, "two Dragons declared (the Ur-Dragons): two cards per trigger");
}
