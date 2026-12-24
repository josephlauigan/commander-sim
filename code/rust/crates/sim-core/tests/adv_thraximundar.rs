//! Independent adversarial tests. Finding tests are ignored only after an observed failure;
//! see /tmp/handoff/thrax-adv.md for the captured output and attribution.
mod play_common;
use play_common::*;
use sim_core::engine::{cast, combat, control, hooks, mana, removal, stack, turn, values, zones};
use sim_core::hooks::{Call, Event, Sacrificed};
use sim_core::state::{CopyExc, Ctx, DataKey, Val};
use sim_core::testkit::parts;
use std::sync::Arc;

const THRAX: &str = "Thraximundar";
const MIK: &str = "Mikaeus, the Unhallowed";

fn board() -> (Game, PermId) {
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    Arc::make_mut(&mut g.settings).profile = sim_core::settings::Profile::Loose;
    let t = perm(&mut g, P0, THRAX);
    (g, t)
}

fn commander(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    set_commander(g, p, name);
    let c = card(g, name);
    assert!(
        cast::cast_card(g, p, c, "cmd", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
    );
    g.player(p).perms.iter().copied().find(|&m| g.perm(m).on_bf && g.perm(m).is_cmd).unwrap()
}

fn live(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| g.perm(m).on_bf && g.perm(m).name == name)
}

fn flush(g: &mut Game) {
    g.resolving -= 1;
    stack::flush_triggers(g).unwrap();
}

fn responder(g: &mut Game, p: PlayerId, take_counter: bool) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.prompt.contains("put a +1/+1 counter") {
            Answer::Pick(usize::from(!take_counter))
        } else {
            Answer::Action(json!({"do": "pass"}))
        }
    }));
    g.humans.add(p, h.clone());
    h
}

#[test]
fn queued_attack_survives_source_removal() {
    let (mut g, t) = board();
    let victim = token(&mut g, P1, 1);
    g.resolving += 1;
    combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
    assert!(!g.trig_queue.is_empty(), "attack actually triggered before removal");
    zones::exile_perm(&mut g, t).unwrap();
    flush(&mut g);
    assert!(!g.perm(victim).on_bf, "an independent attack trigger must resolve after its source leaves");
}

#[test]
fn queued_attack_survives_source_control_change() {
    let (mut g, t) = board();
    let victim = token(&mut g, P1, 1);
    g.resolving += 1;
    combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
    assert!(control::gain_control(&mut g, P2, t, control::Duration::Permanent));
    flush(&mut g);
    assert!(!g.perm(victim).on_bf, "changing control does not counter an attack trigger");
}

#[test]
#[ignore = "finding: counter choice reassigned after control change"]
fn counter_choice_belongs_to_controller_at_trigger_time() {
    let (mut g, t) = board();
    let original = responder(&mut g, P0, false);
    let thief = responder(&mut g, P1, true);
    let fodder = token(&mut g, P2, 1);
    g.resolving += 1;
    zones::die(&mut g, fodder, "sac").unwrap();
    assert!(!g.trig_queue.is_empty());
    assert!(control::gain_control(&mut g, P1, t, control::Duration::Permanent));
    flush(&mut g);
    let was_asked = |h: &ScriptHuman| h.asked().iter().any(|r| r.prompt.contains("put a +1/+1 counter"));
    assert!(
        was_asked(&original),
        "the original trigger controller must make the may choice; thief asked: {}",
        was_asked(&thief)
    );
    assert!(!was_asked(&thief));
    assert_eq!(g.perm(t).plus, 0);
}

#[test]
#[ignore = "finding: exile replacement drops sacrifice event"]
fn sacrifice_under_rest_in_peace_still_triggers() {
    let (mut g, t) = board();
    perm(&mut g, P1, "Rest in Peace");
    let fodder = token(&mut g, P2, 1);
    zones::die(&mut g, fodder, "sac").unwrap();
    assert!(!g.perm(fodder).on_bf);
    assert_eq!(g.perm(t).plus, 1, "exile replacement does not replace the sacrifice event");
}

#[test]
#[ignore = "finding: death suppression drops sacrifice event"]
fn sacrifice_under_hushbringer_still_triggers() {
    let (mut g, t) = board();
    perm(&mut g, P1, "Hushbringer");
    let fodder = token(&mut g, P2, 1);
    zones::die(&mut g, fodder, "sac").unwrap();
    assert_eq!(g.perm(t).plus, 1, "a sacrifice trigger is not a dies trigger");
}

#[test]
#[ignore = "finding: animated land sacrifice ignored"]
fn sacrificed_animated_land_still_counts_as_a_creature() {
    let (mut g, t) = board();
    let l = lands(&mut g, P1, "Mountain", 1, false)[0];
    g.perm_mut(l).data.set(DataKey::Anim, Val::Bool(true));
    assert!(g.is_creature(l), "animated land fixture");
    let c = g.perm(l).card();
    turn::remove_land(&mut g, P1, l, Some(zones::Zone::Gy));
    // This is the existing land-sacrifice path in cast.rs (including its leaving-permanent context).
    hooks::fire_trigger_for_land(&mut g, l, Event::Sacrifice, Call::Sacrifice { p: P1, what: Sacrificed::Card(c) })
        .unwrap();
    assert_eq!(g.perm(t).plus, 1, "land status does not stop an animated creature's sacrifice from counting");
}

#[test]
#[ignore = "finding: wipe loses granted undying"]
fn commander_undying_survives_a_simultaneous_wipe_with_mikaeus() {
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    perm(&mut g, P0, MIK); // first in entry order, so this attacks the wipe's LKI handling
    let t = commander(&mut g, P0, THRAX);
    removal::apply_wipe(&mut g, P1, "destroy", None, &Ctx::default()).unwrap();
    assert!(!g.perm(t).on_bf);
    assert!(live(&g, P0, MIK).is_none());
    assert!(live(&g, P0, THRAX).is_some(), "undying granted immediately before simultaneous deaths still triggers");
}

#[test]
#[ignore = "finding: undying removes command zone choice"]
fn human_can_choose_command_zone_instead_of_undying() {
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    perm(&mut g, P0, MIK);
    let t = commander(&mut g, P0, THRAX);
    // Say yes only to a command-zone move; pass priority. Undying itself is mandatory if left in the graveyard.
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.prompt.to_lowercase().contains("command zone") {
            Answer::Pick(0)
        } else {
            Answer::Action(json!({"do": "pass"}))
        }
    }));
    g.humans.add(P0, h.clone());
    zones::die(&mut g, t, "destroy").unwrap();
    assert!(
        g.player(P0).cmd_in_zone,
        "the owner must retain the command-zone option, even with undying; requests: {:?}",
        h.asked().iter().map(|r| &r.prompt).collect::<Vec<_>>()
    );
    assert!(live(&g, P0, THRAX).is_none());
}

#[test]
#[ignore = "finding: undying overwrites doubled counter"]
fn undying_return_preserves_counter_replacement_effects() {
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    perm(&mut g, P0, MIK);
    perm(&mut g, P0, "Doubling Season");
    let t = commander(&mut g, P0, THRAX);
    zones::die(&mut g, t, "destroy").unwrap();
    let returned = live(&g, P0, THRAX).unwrap();
    assert_eq!(g.perm(returned).plus, 2, "the return's counter must be doubled, not overwritten after entry");
}

#[test]
#[ignore = "finding: undying bypasses counter prohibition"]
fn undying_return_respects_solemnity() {
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    perm(&mut g, P0, MIK);
    perm(&mut g, P1, "Solemnity");
    let t = commander(&mut g, P0, THRAX);
    zones::die(&mut g, t, "destroy").unwrap();
    let returned = live(&g, P0, THRAX).unwrap();
    assert_eq!(g.perm(returned).plus, 0, "counters cannot be put on creatures under Solemnity");
}

#[test]
#[ignore = "finding: borrowed commander cannot undie"]
fn stolen_commander_gets_undying_from_its_current_controllers_mikaeus() {
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    let t = commander(&mut g, P1, THRAX);
    perm(&mut g, P0, MIK);
    assert!(control::gain_control(&mut g, P0, t, control::Duration::Permanent));
    zones::die(&mut g, t, "destroy").unwrap();
    let back = live(&g, P1, THRAX).expect("undying returns the borrowed commander under its owner's control");
    assert_eq!(g.perm(back).plus, 1);
    assert!(g.perm(back).is_cmd && !g.player(P1).cmd_in_zone);
}

#[test]
fn stolen_thraximundar_uses_its_controller_for_both_triggers() {
    let (mut g, t) = board();
    let original = responder(&mut g, P0, false);
    let thief = responder(&mut g, P1, true);
    assert!(control::gain_control(&mut g, P1, t, control::Duration::EndOfTurn));
    let fodder = token(&mut g, P2, 1);
    combat::attack_triggers(&mut g, P1, &[t], P2).unwrap();
    assert!(!g.perm(fodder).on_bf);
    assert_eq!(g.perm(t).plus, 1);
    assert!(thief.asked().iter().any(|r| r.prompt.contains("put a +1/+1 counter")));
    assert!(!original.asked().iter().any(|r| r.prompt.contains("put a +1/+1 counter")));
}

#[test]
fn nonlegendary_token_copy_hears_sacrifices_and_attacks() {
    let (mut g, t) = board();
    let c = card(&g, THRAX);
    let copy = zones::enter_token_copy_with(&mut g, P0, c, Some(CopyExc { not_legendary: true, ..Default::default() }))
        .unwrap()
        .unwrap();
    assert!(g.perm(copy).token);
    let a = token(&mut g, P1, 1);
    combat::attack_triggers(&mut g, P0, &[copy], P1).unwrap();
    assert!(!g.perm(a).on_bf);
    assert_eq!((g.perm(t).plus, g.perm(copy).plus), (1, 1));
    zones::die(&mut g, copy, "sac").unwrap();
    assert_eq!(g.perm(t).plus, 2, "the surviving original sees a token copy sacrificed");
    assert_eq!(g.perm(copy).plus, 1, "the sacrificed object cannot receive a counter");
}

#[test]
fn phased_and_face_down_sources_do_not_trigger() {
    let (mut g, t) = board();
    g.perm_mut(t).phased = true;
    let fodder = token(&mut g, P1, 1);
    zones::die(&mut g, fodder, "sac").unwrap();
    assert_eq!(g.perm(t).plus, 0);
    g.perm_mut(t).phased = false;
    zones::exile_perm(&mut g, t).unwrap();
    let c = card(&g, THRAX);
    let face_down = sim_core::impls::galadriel::enter_face_down(&mut g, P0, c).unwrap();
    let fodder = token(&mut g, P1, 1);
    zones::die(&mut g, fodder, "sac").unwrap();
    assert_eq!(g.perm(face_down).plus, 0);
}

#[test]
fn sacrificed_artifact_creature_and_spawn_both_count() {
    let (mut g, t) = board();
    let artifact = token(&mut g, P1, 1);
    g.perm_mut(artifact).data.set(DataKey::Artifact, Val::Bool(true));
    zones::die(&mut g, artifact, "sac").unwrap();
    let spawn = zones::make_tokens(
        &mut g,
        P1,
        zones::Tokens { types: vec!["eldrazi", "spawn"], tgh: Some(1), ..zones::Tokens::new(1, 0) },
    )
    .unwrap()[0];
    zones::die(&mut g, spawn, "sac").unwrap();
    assert_eq!(g.perm(t).plus, 2);
}

#[test]
fn two_sacrifice_costs_queue_two_separate_counters() {
    let (mut g, t) = board();
    let a = token(&mut g, P1, 1);
    let b = token(&mut g, P1, 1);
    g.resolving += 1; // same resolution hold used while paying a multi-creature cost
    zones::die(&mut g, a, "sac").unwrap();
    zones::die(&mut g, b, "sac").unwrap();
    assert_eq!(g.trig_queue.iter().filter(|tr| tr.src == Some(t)).count(), 2);
    assert_eq!(g.perm(t).plus, 0);
    flush(&mut g);
    assert_eq!(g.perm(t).plus, 2);
}

#[test]
fn split_attack_only_edicts_the_player_thraximundar_attacks() {
    let (mut g, t) = board();
    let other = token(&mut g, P0, 1);
    let a = token(&mut g, P1, 1);
    let b = token(&mut g, P2, 1);
    combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
    combat::attack_triggers(&mut g, P0, &[other], P2).unwrap();
    assert!(!g.perm(a).on_bf && g.perm(b).on_bf);
    assert_eq!(g.perm(t).plus, 1);
}

#[test]
fn a_later_combat_triggers_again_and_a_dead_defender_is_skipped() {
    let (mut g, t) = board();
    token(&mut g, P1, 1);
    token(&mut g, P1, 1);
    combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
    combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
    assert_eq!(g.perm(t).plus, 2);
    let victim = token(&mut g, P2, 1);
    g.resolving += 1;
    combat::attack_triggers(&mut g, P0, &[t], P2).unwrap();
    g.player_mut(P2).alive = false;
    flush(&mut g);
    assert!(g.perm(victim).on_bf && g.perm(t).plus == 2);
}

#[test]
fn hushbringer_does_not_suppress_the_attack_edict() {
    let (mut g, t) = board();
    perm(&mut g, P2, "Hushbringer");
    let victim = token(&mut g, P1, 1);
    combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
    assert!(!g.perm(victim).on_bf);
}

#[test]
fn blanked_or_phased_mikaeus_does_not_make_ai_decline() {
    for phase in [false, true] {
        let (mut g, t) = board();
        let mik = perm(&mut g, P0, MIK);
        if phase {
            g.perm_mut(mik).phased = true;
        } else {
            g.perm_mut(mik).neutered = true;
        }
        let fodder = token(&mut g, P1, 1);
        zones::die(&mut g, fodder, "sac").unwrap();
        assert_eq!(g.perm(t).plus, 1, "phase={phase}");
    }
}

#[test]
fn commander_tax_cast_count_damage_and_zone_flags_survive_undying() {
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    perm(&mut g, P0, MIK);
    let t = commander(&mut g, P0, THRAX);
    let cmd = card(&g, THRAX);
    let stats = g.player(P0).stats.clone();
    values::add_cmd_dmg(&mut g, P1, P0, t, 8);
    zones::die(&mut g, t, "destroy").unwrap();
    let back = live(&g, P0, THRAX).unwrap();
    assert!(g.perm(back).is_cmd && !g.player(P0).cmd_zone_of(cmd));
    assert!(combat::has_haste(&g, back) && !g.perm(back).sick);
    assert_eq!(values::cmd_dmg_by(&g, P1, P0, back), 8);
    assert_eq!(g.player(P0).tax_of(cmd), 2);
    assert_eq!(g.player(P0).stats.get("spells_cast"), stats.get("spells_cast"));
    zones::die(&mut g, back, "destroy").unwrap();
    assert!(g.player(P0).cmd_zone_of(cmd));
    assert_eq!(mana::cost_of(&g, P0, cmd), (6, "UBR".to_string()));
    assert!(
        cast::cast_card(&mut g, P0, cmd, "cmd", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert_eq!(g.player(P0).tax_of(cmd), 4);
}

#[test]
fn partner_undying_does_not_modify_the_other_commanders_zone_or_tax() {
    // A real partner pair: the Dog gets undying, the Human does not.
    let mut g = table(&["yoshimaru", "yshtola", "sauron"]);
    let dog = card(&g, "Yoshimaru, Ever Faithful");
    let human = card(&g, "Tymna the Weaver");
    assert_eq!(g.player(P0).cmd2, Some(human));
    perm(&mut g, P0, MIK);
    assert!(
        cast::cast_card(&mut g, P0, dog, "cmd", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    let t = live(&g, P0, "Yoshimaru, Ever Faithful").unwrap();
    // Yoshimaru acquired a counter from no later legendary permanent, so undying is available.
    assert_eq!(g.perm(t).plus, 0);
    zones::die(&mut g, t, "destroy").unwrap();
    let back = live(&g, P0, "Yoshimaru, Ever Faithful").unwrap();
    assert!(g.perm(back).is_cmd && g.perm(back).sick, "a returned non-hasty commander is summoning sick");
    assert!(!g.player(P0).cmd_zone_of(dog) && g.player(P0).cmd_zone_of(human));
    assert_eq!((g.player(P0).tax_of(dog), g.player(P0).tax_of(human)), (2, 0));
}

#[test]
fn human_commanders_do_not_gain_undying_from_mikaeus() {
    for name in ["Marchesa, the Black Rose", "Meren of Clan Nel Toth", "Yawgmoth, Thran Physician"] {
        let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
        perm(&mut g, P0, MIK);
        let t = commander(&mut g, P0, name);
        zones::die(&mut g, t, "destroy").unwrap();
        assert!(live(&g, P0, name).is_none() && g.player(P0).cmd_in_zone, "{name}");
    }
}

#[test]
fn exile_bounce_and_an_existing_counter_do_not_use_mikaeus_return() {
    for method in ["exile", "bounce", "counter"] {
        let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
        perm(&mut g, P0, MIK);
        let t = commander(&mut g, P0, THRAX);
        match method {
            "exile" => zones::exile_perm(&mut g, t).unwrap(),
            "bounce" => zones::bounce(&mut g, t).unwrap(),
            _ => {
                g.perm_mut(t).plus = 1;
                zones::die(&mut g, t, "destroy").unwrap();
            }
        }
        assert!(live(&g, P0, THRAX).is_none() && g.player(P0).cmd_in_zone, "{method}");
    }
}

#[test]
fn oracle_cache_preserves_the_cards_fields() {
    let data = data_dir();
    let cache: Value = serde_json::from_slice(&std::fs::read(data.join("scryfall_cache.json")).unwrap()).unwrap();
    let c = &cache["thraximundar"];
    assert_eq!(c["mana_cost"], "{4}{U}{B}{R}");
    assert_eq!(c["type_line"], "Legendary Creature — Zombie Assassin");
    assert_eq!((c["power"].as_str(), c["toughness"].as_str()), (Some("6"), Some("6")));
    assert_eq!(c["color_identity"], json!(["B", "R", "U"]));
    assert_eq!(c["legalities"]["commander"], "legal");
    assert_eq!(
        c["oracle_text"],
        "Haste\nWhenever Thraximundar attacks, defending player sacrifices a creature of their choice.\nWhenever a player sacrifices a creature, you may put a +1/+1 counter on Thraximundar."
    );
}

fn cast_timing(seed: u64) -> (Option<(u32, usize, u32)>, String) {
    use sim_core::settings::{AiMode, Profile, Settings};
    let db = db();
    let mut me = seat_spec("emet_selch_retired");
    me.commander = db.id(THRAX).unwrap();
    // Pin the former three-colour list: the live deck now has no red mana sources.
    me.ident = sim_core::cards::Colors::from_letters("UBR");
    me.cards = include_str!("fixtures/thraximundar_deck.txt").lines().map(|n| db.id(n).unwrap()).collect();
    let seats = [me, seat_spec("yshtola"), seat_spec("sauron")];
    let mut settings = Settings::new(Profile::Loose, AiMode::Adaptive, 1.0);
    settings.rules = sim_core::format::Rules::COMMANDER;
    let mut g = turn::setup_game(db, registry(), Arc::new(settings), seed, &seats, false);
    let mut first = None;
    'rounds: for r in 1..=14 {
        g.round = r;
        for i in 0..g.players.len() {
            let p = PlayerId(i as u8);
            if g.player(p).alive && !g.over {
                turn::play_turn(&mut g, p).unwrap();
            }
            if p == P0 && !g.player(P0).cmd_in_zone {
                first = Some((r, g.player(P0).lands.len(), g.player(P0).tax));
                break 'rounds;
            }
        }
    }
    // Compare player/permanent state, RNG and queue as well as first-cast timing.
    (first, format!("{:?}|{:?}|{:?}|{:?}", g.players, g.perms, g.rng, g.trig_queue))
}

#[test]
fn cast_timing_is_repeatable_for_multiple_seeds() {
    let mut casts = 0;
    for seed in [1, 2, 3, 4, 5, 6, 7, 19, 42] {
        let a = cast_timing(seed);
        let b = cast_timing(seed);
        casts += usize::from(a.0.is_some());
        eprintln!("seed {seed}: {:?}", a.0);
        assert_eq!(a, b, "seed {seed} is not deterministic");
    }
    assert!(casts > 0, "the repeatability check must include a real commander cast");
}

#[test]
#[ignore = "finding: exile replacement drops existing sacrifice hooks"]
fn rest_in_peace_also_loses_existing_token_sacrifice_triggers() {
    let (mut g, _) = board();
    perm(&mut g, P0, "Mirkwood Bats");
    perm(&mut g, P1, "Rest in Peace");
    let fodder = token(&mut g, P0, 1);
    let before = g.player(P1).life;
    zones::die(&mut g, fodder, "sac").unwrap();
    assert_eq!(g.player(P1).life, before - 1, "an existing Sacrifice hook also misses the event");
}

#[test]
#[ignore = "finding: death suppression drops existing sacrifice hooks"]
fn hushbringer_also_loses_existing_token_sacrifice_triggers() {
    let (mut g, _) = board();
    perm(&mut g, P0, "Mirkwood Bats");
    perm(&mut g, P1, "Hushbringer");
    let fodder = token(&mut g, P0, 1);
    let before = g.player(P1).life;
    zones::die(&mut g, fodder, "sac").unwrap();
    assert_eq!(g.player(P1).life, before - 1, "an existing Sacrifice hook also misses the event");
}

#[test]
fn queued_sacrifice_finishes_with_an_empty_stack() {
    let (mut g, t) = board();
    let fodder = token(&mut g, P1, 1);
    // A queued trigger is the same event source used by sacrifices paid in a response's activation cost.
    g.resolving += 1;
    zones::die(&mut g, fodder, "sac").unwrap();
    let queued = g.trig_queue.len();
    assert!(queued > 0);
    flush(&mut g);
    assert_eq!(g.perm(t).plus, 1);
    assert!(g.trig_queue.is_empty() && g.stack.is_empty());
}

#[test]
fn actual_split_combat_edicts_thraximundars_defender() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    token(&mut g, P0, 1);
    token(&mut g, P0, 1);
    let t = perm(&mut g, P0, THRAX);
    token(&mut g, P1, 1);
    token(&mut g, P2, 1);
    let dest = AtomicUsize::new(0);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "attack" {
            return Answer::Picks(vec![0, 1, 2]);
        }
        if r.kind == "target" {
            if let Some(i) = r.choices.iter().position(|c| c == sim_core::human::combat::SPLIT) {
                return Answer::Pick(i);
            }
            // The two other attackers go to P1, Thraximundar to P2; P1 is the main defender.
            return Answer::Pick(usize::from(dest.fetch_add(1, Ordering::SeqCst) == 2));
        }
        if r.prompt.contains("put a +1/+1 counter") {
            return Answer::Pick(0);
        }
        Answer::Action(json!({"do": "pass"}))
    }));
    g.humans.add(P0, h);
    combat::combat(&mut g, P0).unwrap();
    assert!(g.atk_targets.contains(&(t, P2)), "fixture must send Thraximundar to P2");
    assert_eq!(
        g.player(P2).stats.get("creatures_sacrificed").copied().unwrap_or(0),
        1,
        "the player Thraximundar attacks must sacrifice, rather than the main defender"
    );
    assert_eq!(g.player(P1).stats.get("creatures_sacrificed").copied().unwrap_or(0), 0);
}

#[test]
fn a_phased_out_source_cannot_receive_a_queued_counter() {
    let (mut g, t) = board();
    let fodder = token(&mut g, P1, 1);
    g.resolving += 1;
    zones::die(&mut g, fodder, "sac").unwrap();
    g.perm_mut(t).phased = true; // e.g. a protection spell after the trigger has triggered
    flush(&mut g);
    assert_eq!(g.perm(t).plus, 0, "a phased-out object is treated as nonexistent by this effect");
}

#[test]
#[ignore = "finding: AI declines lethal commander counter"]
fn ai_accepts_a_counter_that_makes_commander_damage_lethal() {
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    perm(&mut g, P0, MIK);
    let t = commander(&mut g, P0, THRAX);
    token(&mut g, P1, 1);
    values::add_cmd_dmg(&mut g, P1, P0, t, 13);
    assert_eq!(values::epow(&g, t), 7, "Mikaeus grants +1/+1");
    combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
    combat::resolve_combat(&mut g, P0, &[t], P1, &[]).unwrap();
    assert!(
        !g.player(P1).alive,
        "accepting the optional counter deals the lethal 21st commander damage now; declining leaves {} damage",
        g.player(P1).cmd_dmg[P0.index()]
    );
}

#[test]
fn blanking_source_after_it_triggers_does_not_erase_the_counter() {
    let (mut g, t) = board();
    let fodder = token(&mut g, P1, 1);
    g.resolving += 1;
    zones::die(&mut g, fodder, "sac").unwrap();
    g.perm_mut(t).neutered = true;
    flush(&mut g);
    assert_eq!(g.perm(t).plus, 1);
}

#[test]
fn actual_priest_activation_counts_both_cost_creatures_and_both_edicts() {
    let (mut g, t) = board();
    let priest = perm(&mut g, P0, "Priest of Forgotten Gods");
    token(&mut g, P0, 1);
    token(&mut g, P0, 1);
    token(&mut g, P1, 1);
    token(&mut g, P2, 1);
    let options = g.registry.get(card(&g, "Priest of Forgotten Gods")).unwrap().options.unwrap();
    let opts = options(&mut g, priest, P0, None).unwrap();
    let sim_core::hooks::Action::Ability { src, f, arg } = opts[0].act.clone().unwrap() else {
        panic!("Priest did not offer its activation");
    };
    assert!(f(&mut g, src, P0, arg).unwrap());
    assert_eq!(g.perm(t).plus, 4);
}

#[test]
fn pawn_spawn_sacrificed_for_mana_gives_a_counter() {
    let (mut g, t) = board();
    perm(&mut g, P0, "Pawn of Ulamog");
    let fodder = perm(&mut g, P0, "Priest of Forgotten Gods");
    zones::die(&mut g, fodder, "sac").unwrap();
    assert_eq!(g.perm(t).plus, 1);
    let spawn = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).ttypes.contains(&"spawn")).unwrap();
    assert!(parts::pay(&mut g, P0, 1, "", false).unwrap());
    assert!(!g.perm(spawn).on_bf);
    assert_eq!(g.perm(t).plus, 2);
}

#[test]
fn attacking_a_planeswalker_edicts_its_controller() {
    let (mut g, t) = board();
    let walker = perm(&mut g, P1, "Jace, the Mind Sculptor");
    token(&mut g, P1, 1);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "attack" {
            return Answer::Picks(vec![0]);
        }
        if r.kind == "target" {
            return Answer::Pick(r.choices.iter().position(|c| c.contains("planeswalker")).unwrap());
        }
        if r.prompt.contains("put a +1/+1 counter") {
            return Answer::Pick(0);
        }
        Answer::Action(json!({"do": "pass"}))
    }));
    g.humans.add(P0, h);
    combat::combat(&mut g, P0).unwrap();
    assert!(g.human_walker_atk.contains(&(t, walker)));
    assert_eq!(g.player(P1).stats.get("creatures_sacrificed"), Some(&1));
}

#[test]
fn commander_can_undie_again_after_its_counter_is_removed() {
    let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
    perm(&mut g, P0, MIK);
    let t = commander(&mut g, P0, THRAX);
    zones::die(&mut g, t, "destroy").unwrap();
    let returned = live(&g, P0, THRAX).unwrap();
    g.perm_mut(returned).plus = 0; // an effect removed the counter; undying has no once-per-card restriction
    zones::die(&mut g, returned, "sac").unwrap();
    assert!(live(&g, P0, THRAX).is_some(), "a previous undying return does not disable the granted keyword");
}

#[test]
fn a_token_copy_of_mikaeus_is_recognized_by_the_counter_policy() {
    let (mut g, t) = board();
    let c = card(&g, MIK);
    let copy = zones::enter_token_copy_with(&mut g, P0, c, Some(CopyExc { not_legendary: true, ..Default::default() }))
        .unwrap()
        .unwrap();
    let fodder = token(&mut g, P1, 1);
    zones::die(&mut g, fodder, "sac").unwrap();
    assert_eq!(g.perm(t).plus, 0);
    g.perm_mut(copy).neutered = true;
    let fodder = token(&mut g, P1, 1);
    zones::die(&mut g, fodder, "sac").unwrap();
    assert_eq!(g.perm(t).plus, 1);
}
