//! Independent adversarial checks for the Ur-Dragon attack-event snapshot.

use sim_core::control::Answer;
use sim_core::engine::combat::{attack_triggers, combat, resolve_blocks, walker_attacks};
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::hooks::attack_for;
use sim_core::engine::stack::flush_triggers;
use sim_core::engine::zones::{Tokens, bounce, die, enter_token_copy_with, make_tokens};
use sim_core::hooks::{Call, CardImpl, Event, SLOT_CLASS, SlotClass, TrigAct};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{CopyExc, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const UR: &str = "The Ur-Dragon";
const LIB: usize = 40;

fn setup() -> (Game, PermId) {
    let mut g = table_with(&["ur-dragon-five-color-dragons", "urza-mono-blue-artifacts"], 918273, 100);
    Arc::make_mut(&mut g.settings).profile = Profile::Loose;
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
    }
    let ur = perm(&mut g, P0, UR);
    // Instants avoid incidental ETBs, landfall and new attack listeners from the free permanent.
    let c = card(&g, "Counterspell");
    g.player_mut(P0).library = vec![c; LIB];
    g.step = Step::Combat;
    g.active = Some(P0);
    (g, ur)
}

fn queue(g: &mut Game, atk: &[PermId]) {
    g.resolving += 1;
    attack_triggers(g, P0, atk, P1).unwrap();
    g.resolving -= 1;
}

fn drawn(g: &Game) -> usize {
    LIB - g.player(P0).library.len()
}

fn dragon(g: &mut Game, attacking: bool) -> PermId {
    make_tokens(g, P0, Tokens { types: vec!["dragon"], attacking, sick: false, ..Tokens::new(1, 2) }).unwrap()[0]
}

fn passing_human(g: &mut Game) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do": "pass"}))
        } else if r.kind == "choose" && r.prompt.starts_with("Your triggers:") {
            Answer::Pick(0)
        } else {
            Answer::Decline
        }
    }));
    g.humans.add(P0, h.clone());
    assert!(sim_core::human::human_of(g, P0).is_some());
    h
}

fn ur_calls(g: &Game, src: PermId) -> Vec<Call> {
    g.trig_queue
        .iter()
        .filter_map(|t| match &t.act {
            TrigAct::Hook { event: Event::Attack, call } if t.src == Some(src) => Some(call.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn destroyed_bounced_and_phased_sources_resolve_for_ai_and_human() {
    // CR 113.7a, 702.26b: the triggered ability survives source removal or phasing.
    for human in [false, true] {
        for response in ["destroy", "bounce", "phase"] {
            let (mut g, ur) = setup();
            if human {
                passing_human(&mut g);
            }
            queue(&mut g, &[ur]);
            match response {
                "destroy" => die(&mut g, ur, "destroy").unwrap(),
                "bounce" => bounce(&mut g, ur).unwrap(),
                _ => {
                    g.perm_mut(ur).phased = true;
                    g.bf_ver += 1;
                }
            }
            flush_triggers(&mut g).unwrap();
            assert_eq!(drawn(&g), 1, "human={human}, response={response}");
        }
    }
}

#[test]
fn mixed_attack_keeps_departed_and_phased_dragons_but_excludes_late_attacker() {
    // CR 508.3a, 603.2: entering attacking is not declaring an attack; the original event remains fixed.
    let (mut g, ur) = setup();
    let gone = dragon(&mut g, false);
    let phased = dragon(&mut g, false);
    let bird = perm(&mut g, P0, "Birds of Paradise");
    queue(&mut g, &[ur, gone, phased, bird]);
    die(&mut g, gone, "destroy").unwrap();
    g.perm_mut(phased).phased = true;
    g.bf_ver += 1;
    let late = dragon(&mut g, true);
    assert!(g.perm(late).tapped);
    flush_triggers(&mut g).unwrap();
    assert_eq!(drawn(&g), 3);
}

#[test]
fn isshin_and_throne_add_snapshots_without_recounting_after_control_changes() {
    // CR 603.2d, 603.3a: additional triggers add, and retain their controller and the original attack event.
    let (mut g, ur) = setup();
    perm(&mut g, P0, "Isshin, Two Heavens as One");
    let throne = perm(&mut g, P0, "Roaming Throne");
    g.perm_mut(throne).data.set(DataKey::Ctype, Val::Str("dragon"));
    let token = dragon(&mut g, false);
    queue(&mut g, &[ur, token]);
    assert_eq!(ur_calls(&g, ur), vec![Call::Attack { p: P0, atk: vec![ur, token], d: P1 }; 3]);
    assert!(gain_control(&mut g, P1, ur, Duration::Permanent));
    die(&mut g, token, "destroy").unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(drawn(&g), 6);
    assert!(g.player(P1).hand.is_empty());
}

#[test]
fn departed_nonlegendary_token_source_keeps_its_own_trigger() {
    // CR 113.7a, 111.7: a token ceasing to exist does not remove its triggered ability.
    for human in [false, true] {
        let (mut g, ur) = setup();
        let c = card(&g, UR);
        let copy = enter_token_copy_with(&mut g, P0, c, Some(CopyExc { not_legendary: true, ..Default::default() }))
            .unwrap()
            .unwrap();
        if human {
            passing_human(&mut g);
        }
        queue(&mut g, &[ur, copy]);
        die(&mut g, copy, "destroy").unwrap();
        flush_triggers(&mut g).unwrap();
        assert_eq!(drawn(&g), 4, "human={human}");
    }
}

#[test]
fn twinflame_copy_declared_later_counts_even_if_original_has_left() {
    // CR 707.2, 508.3a: a copy retains Dragon type; declaring it as an attacker counts once.
    let (mut g, ur) = setup();
    let gold = perm(&mut g, P0, "Goldspan Dragon");
    sim_core::human::urdragon::twinflame_tokens(&mut g, P0, &[gold], None).unwrap();
    let copy = *g.player(P0).perms.iter().find(|&&m| g.perm(m).temp && g.perm(m).token).unwrap();
    die(&mut g, gold, "destroy").unwrap();
    queue(&mut g, &[ur, copy]);
    die(&mut g, copy, "destroy").unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(drawn(&g), 2);
}

#[test]
fn entering_attacking_hook_does_not_expand_the_ur_dragon_snapshot() {
    // CR 508.3a: Otharri's Rebels enter attacking without attacking for triggered abilities.
    let (mut g, ur) = setup();
    perm(&mut g, P0, "Maskwood Nexus");
    let otharri = perm(&mut g, P0, "Otharri, Suns' Glory");
    let made = attack_triggers(&mut g, P0, &[ur, otharri], P1).unwrap();
    assert_eq!(made.len(), 1);
    assert!(sim_core::engine::values::has_type(&g, made[0], "dragon"));
    assert_eq!(drawn(&g), 2);
}

#[test]
fn each_extra_combat_uses_its_own_declaration() {
    // CR 500.8, 508.3a: each extra combat has a new declare-attackers event.
    let (mut g, ur) = setup();
    let first = dragon(&mut g, false);
    attack_triggers(&mut g, P0, &[ur, first], P1).unwrap();
    assert_eq!(drawn(&g), 2);
    die(&mut g, first, "destroy").unwrap();
    let second = dragon(&mut g, false);
    let third = dragon(&mut g, false);
    g.player_mut(P0).combat_no = 2;
    attack_triggers(&mut g, P0, &[second, third], P1).unwrap();
    assert_eq!(drawn(&g), 4, "only this combat's two declared Dragons count");
}

#[test]
fn practice_extra_combat_loop_draws_once_per_declaration() {
    // CR 500.8, 508.3a: an actual extra combat generated by Combat Celebrant declares a fresh attack.
    let (mut g, _ur) = setup();
    perm(&mut g, P0, "Combat Celebrant");
    let h = Arc::new(ScriptHuman::from_fn(|r| match r.kind {
        "attack" => Answer::Picks((0..r.choices.len()).collect()),
        "priority" => Answer::Action(serde_json::json!({"do": "pass"})),
        "choose" if r.prompt.starts_with("Combat Celebrant:") => Answer::Pick(0),
        "choose" if r.prompt.starts_with("Your triggers:") => Answer::Pick(0),
        _ => Answer::Decline,
    }));
    g.humans.add(P0, h.clone());
    combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).combat_no, 2);
    assert_eq!(h.asked().iter().filter(|r| r.kind == "attack").count(), 2);
    assert_eq!(drawn(&g), 2);
    assert!(h.told_kind("invalid").is_empty(), "asked={:?}; told={:?}", h.asked(), h.told());
}

#[test]
fn first_and_double_strike_damage_do_not_retrigger_attack_draw() {
    // CR 510.4, 508.3a: additional damage steps are not additional declarations of attackers.
    for kw in ["first strike", "double strike"] {
        let (mut g, ur) = setup();
        g.perm_mut(ur).eot_kw.push(kw);
        attack_triggers(&mut g, P0, &[ur], P1).unwrap();
        let mut damage = 0;
        resolve_blocks(&mut g, P0, vec![ur], P1, vec![], &mut damage).unwrap();
        assert_eq!(damage, if kw == "double strike" { 20 } else { 10 });
        assert_eq!(drawn(&g), 1);
    }
}

#[test]
fn practice_attack_at_planeswalker_draws_once() {
    // CR 508.1b, 508.3a: an attack on a planeswalker still triggers a creature's attack ability.
    let (mut g, _ur) = setup();
    let walker = perm(&mut g, P1, "Vraska, Betrayal's Sting");
    let h = Arc::new(ScriptHuman::from_fn(|r| match r.kind {
        "attack" => Answer::Picks(vec![0]),
        "target" => Answer::Pick(r.choices.iter().position(|s| s.contains("Vraska")).expect("walker offered")),
        "priority" => Answer::Action(serde_json::json!({"do": "pass"})),
        _ => Answer::Decline,
    }));
    g.humans.add(P0, h.clone());
    combat(&mut g, P0).unwrap();
    assert_eq!(drawn(&g), 1);
    assert!(!g.perm(walker).on_bf);
    assert_eq!(g.player(P1).life, 100);
    assert!(h.told_kind("invalid").is_empty());
}

#[test]
fn battle_attack_counts_dragon_without_damaging_its_protector() {
    // CR 508.1b, 508.3a: declaring an attacker at a Battle also triggers attack abilities.
    let (mut g, ur) = setup();
    let c = card(&g, "Invasion of Ikoria // Zilortha, Apex of Ikoria");
    let battle = sim_core::impls::card_models3::battle_enter(&mut g, P0, c, 6).unwrap();
    let protector = sim_core::impls::card_models3::protector(&g, battle).unwrap();
    assert_eq!(protector, P1);
    assert_eq!(walker_attacks(&g, P0, &[ur], P1, &[]), vec![(ur, battle)]);
    attack_triggers(&mut g, P0, &[ur], P1).unwrap();
    let mut damage = 0;
    resolve_blocks(&mut g, P0, vec![ur], P1, vec![], &mut damage).unwrap();
    assert_eq!(drawn(&g), 1);
    assert!(!g.perm(battle).on_bf);
    assert_eq!(g.player(P1).life, 100);
}

#[test]
fn non_dragon_hooks_receive_the_original_ordered_attack_payload() {
    // CR 603.2: independent listeners hear the same event; opting one listener in must not narrow another.
    let (mut g, ur) = setup();
    let giant = perm(&mut g, P0, "Tectonic Giant");
    let bird = perm(&mut g, P0, "Birds of Paradise");
    let atk = [bird, ur, giant];
    let before = g.player(P1).life;
    queue(&mut g, &atk);
    let original = Call::Attack { p: P0, atk: atk.to_vec(), d: P1 };
    assert_eq!(ur_calls(&g, giant), vec![original.clone()]);
    assert_eq!(format!("{:?}", ur_calls(&g, giant)[0]).as_bytes(), format!("{original:?}").as_bytes());
    assert_eq!(ur_calls(&g, ur), vec![Call::Attack { p: P0, atk: vec![ur], d: P1 }]);
    assert_eq!(g.player(P1).life, before, "hook has not resolved at dispatch");
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(P1).life, before - 3);
    assert_eq!(drawn(&g), 1);
}

#[test]
fn ascension_copy_of_non_dragon_hook_keeps_its_whole_event() {
    // CR 707.10: copying an attack ability does not change its effect or attack event.
    let (mut g, _ur) = setup();
    let fa = perm(&mut g, P0, "Firebender Ascension");
    g.perm_mut(fa).data.set(DataKey::T12Isshin, Val::Int(3));
    let giant = perm(&mut g, P0, "Tectonic Giant");
    let bird = perm(&mut g, P0, "Birds of Paradise");
    assert!(g.registry.get(card(&g, "Tectonic Giant")).unwrap().attack_counts.is_none());
    attack_triggers(&mut g, P0, &[bird, giant], P1).unwrap();
    assert_eq!(g.player(P1).life, 94, "original and copy each deal three");
    assert_eq!(drawn(&g), 0);
}

#[test]
fn strionic_resonator_copies_the_stored_dragon_count() {
    // CR 707.10: a copied trigger keeps the event information of the original.
    let (mut g, ur) = setup();
    let resonator = perm(&mut g, P0, "Strionic Resonator");
    lands(&mut g, P0, "Island", 2, false);
    let token = dragon(&mut g, false);
    queue(&mut g, &[ur, token]);
    die(&mut g, token, "destroy").unwrap();
    flush_triggers(&mut g).unwrap();
    assert!(g.perm(resonator).tapped, "the test must exercise the copier");
    assert_eq!(drawn(&g), 4);
}

#[test]
fn slot_accounting_lists_and_classifies_the_new_rule_exactly_once() {
    // CR 603.2: dispatch-time event filtering is rule behavior; verify its registry accounting.
    let (g, _) = setup();
    let imp = g.registry.get(card(&g, UR)).unwrap();
    let filled = imp.slot_fill();
    // 108: the `damage_opp` slot (noncombat damage to an opponent, the Vivi Ornitier list, 2026-12-23), class Rule
    // 109: the `player_shroud` slot (Solitary Confinement), class Rule
    assert_eq!(filled.len(), 109);
    assert_eq!(SLOT_CLASS.len(), 109);
    assert_eq!(filled.map(|(n, _)| n), SLOT_CLASS.map(|(n, _)| n));
    assert_eq!(filled.iter().filter(|&&(n, yes)| n == "attack_counts" && yes).count(), 1);
    assert!(imp.slots_of(SlotClass::Rule).contains(&"attack_counts"));
    assert!(!imp.slots_of(SlotClass::Ai).contains(&"attack_counts"));
    assert!(CardImpl::default().slot_fill().iter().all(|&(_, filled)| !filled));
    let ur_imp = *imp;
    for c in g.db.iter() {
        if let Some(other) = g.registry.get(c.id) {
            assert_eq!(other.attack_counts.is_some(), &*c.name == UR, "{}", c.name);
        }
    }
    let call = Call::Player { p: P0 };
    assert_eq!(attack_for(&g, PermId(0), &ur_imp, &call), None);
}

#[test]
fn identical_seed_and_responses_produce_identical_game_state() {
    // CR 603.3b: identical simultaneous events and trigger order must give reproducible resolutions.
    fn run() -> Game {
        let (mut g, ur) = setup();
        g.log = Some(vec![]);
        perm(&mut g, P0, "Isshin, Two Heavens as One");
        let token = dragon(&mut g, false);
        queue(&mut g, &[ur, token]);
        die(&mut g, token, "destroy").unwrap();
        bounce(&mut g, ur).unwrap();
        flush_triggers(&mut g).unwrap();
        assert_eq!(drawn(&g), 4);
        g
    }
    let (a, b) = (run(), run());
    assert_eq!(a.rng, b.rng);
    assert_eq!(a.perms, b.perms);
    assert_eq!(a.player(P0).hand, b.player(P0).hand);
    assert_eq!(a.player(P0).library, b.player(P0).library);
    assert_eq!(a.log, b.log);
    assert_eq!(a.trig_queue, b.trig_queue);
}

#[test]
#[ignore = "BUG: UD-L2 Ascension recounts Dragons after type changes instead of copying the attack snapshot"]
fn ascension_copy_preserves_original_count_after_type_loss() {
    // CR 608.2i, 707.10: the copy uses the original attack event even if a type-changing effect ends.
    let (mut g, ur) = setup();
    let fa = perm(&mut g, P0, "Firebender Ascension");
    g.perm_mut(fa).data.set(DataKey::T12Isshin, Val::Int(3));
    let nexus = perm(&mut g, P0, "Maskwood Nexus");
    let bird = perm(&mut g, P0, "Birds of Paradise");
    queue(&mut g, &[ur, bird]);
    die(&mut g, nexus, "destroy").unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(drawn(&g), 4, "two Dragons attacked: original and copy each draw two");
}

#[test]
#[ignore = "BUG: UD-L2 Ascension recounts Dragons after control changes instead of copying the attack snapshot"]
fn ascension_copy_preserves_original_count_after_control_loss() {
    // CR 608.2i, 707.10: changing an attacker's controller does not rewrite the copied attack event.
    let (mut g, ur) = setup();
    let fa = perm(&mut g, P0, "Firebender Ascension");
    g.perm_mut(fa).data.set(DataKey::T12Isshin, Val::Int(3));
    let token = dragon(&mut g, false);
    queue(&mut g, &[ur, token]);
    assert!(gain_control(&mut g, P1, token, Duration::Permanent));
    flush_triggers(&mut g).unwrap();
    assert_eq!(drawn(&g), 4, "both triggers must keep the two declared Dragons");
}
