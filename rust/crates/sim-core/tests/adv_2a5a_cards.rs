//! Independent adversarial checks for T-tgt. Oracle was read through cardgen; accepted L1-L6 are not defects.
use sim_core::control::Answer;
use sim_core::engine::choice::{self, Tgt};
use sim_core::engine::stack::{flush_triggers, queue_triggers, trigger_window};
use sim_core::engine::values::{epow, etgh};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src, TrigAct, Trigger};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::testkit::*;
use std::cell::RefCell;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
thread_local! {
    static CHANGE: RefCell<Option<Box<dyn Fn(&mut Game)>>> = RefCell::new(None);
}
fn disturb(g: &mut Game, src: Src, _: PlayerId) -> Res {
    if trigger_window(g, P2, Some(src), "adversarial board change", None)? {
        CHANGE.with(|f| {
            if let Some(f) = f.borrow().as_ref() {
                f(g);
            }
        });
    }
    Ok(())
}
fn game(stack: bool, full: bool) -> Game {
    let mut g = table(&["gix", "sheoldred", "emet_selch"]);
    for q in &mut g.players {
        q.hand.clear();
    }
    g.active = Some(P0);
    g.force_stack_path = stack;
    g.ttgt_full = full;
    g.probe_audit = Some(Default::default());
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Mind Stone").unwrap().end_step = Some(disturb);
    g.registry = Arc::new(r);
    g
}
// Install a position without firing setup ETBs or choosing setup targets.
fn put(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let c = card(g, name);
    let m = g.new_perm(p, Some(c), "", 0, 0);
    g.perm_mut(m).on_bf = true;
    g.perm_mut(m).sick = false;
    g.player_mut(p).perms.push(m);
    if g.registry.get(c).is_some() {
        g.hooks.push(m);
    }
    g.bf_ver += 1;
    m
}
fn hook(g: &Game, src: PermId, event: Event, call: Call) -> Trigger {
    Trigger::new(g.perm(src).owner, Some(src), TrigAct::Hook { event, call })
}
fn etb(g: &Game, src: PermId, entrant: PermId) -> Trigger {
    hook(g, src, Event::Etb, Call::Etb { p: P0, m: entrant })
}
fn attack(g: &Game, src: PermId, atk: Vec<PermId>) -> Trigger {
    hook(g, src, Event::Attack, Call::Attack { p: P0, atk, d: P1 })
}
fn run(g: &mut Game, mut ts: Vec<Trigger>, f: impl Fn(&mut Game) + 'static) {
    CHANGE.with(|x| *x.borrow_mut() = Some(Box::new(f)));
    let stone = put(g, P2, "Mind Stone");
    ts.push(hook(g, stone, Event::EndStep, Call::Player { p: P0 }));
    queue_triggers(g, ts).unwrap();
    flush_triggers(g).unwrap();
    CHANGE.with(|x| *x.borrow_mut() = None);
}
fn clean(g: &Game) {
    let a = g.probe_audit.as_ref().unwrap();
    assert!(a.prompt_in_probe.is_empty(), "{:?}", a.prompt_in_probe);
    assert!(a.late_choice.is_empty(), "{:?}", a.late_choice);
    assert!(!g.trig_probe && !g.trig_choosing);
    assert!(g.trig_choice.is_none() && g.trig_pending.is_empty());
    assert!(g.stack.is_empty() && g.trig_queue.is_empty());
}

// CR 113.7a: once triggered, an ability exists independently of its source.
#[test]
#[ignore = "BUG: Vito rechecks source presence before resolving an already-stacked ability (CR 113.7a)"]
fn vito_trigger_survives_its_source_leaving_before_resolution() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Vito, Thorn of the Dusk Rose");
    g.player_mut(P1).life = 5;
    let ts = vec![hook(&g, src, Event::GainLife, Call::Life { p: P0, n: 2 })];
    run(&mut g, ts, move |g| {
        sim_core::engine::zones::leave(g, src).unwrap();
    });
    assert_eq!(g.player(P1).life + g.player(P2).life, 43, "Vito's already-stacked trigger must still drain");
}
#[test]
#[ignore = "BUG: Tenacity rechecks source presence before resolving an already-stacked ability (CR 113.7a)"]
fn tenacity_trigger_survives_its_source_leaving_before_resolution() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Enduring Tenacity");
    g.player_mut(P1).life = 5;
    let ts = vec![hook(&g, src, Event::GainLife, Call::Life { p: P0, n: 2 })];
    run(&mut g, ts, move |g| {
        sim_core::engine::zones::leave(g, src).unwrap();
    });
    assert_eq!(g.player(P1).life + g.player(P2).life, 43, "Tenacity's already-stacked trigger must still drain");
}
#[test]
#[ignore = "BUG: Witch rechecks source presence before resolving an already-stacked ability (CR 113.7a)"]
fn witch_trigger_survives_its_source_leaving_before_resolution() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Witch of the Moors");
    let victim = put(&mut g, P1, "Snapcaster Mage");
    let stamp = g.turn_stamp();
    g.player_mut(P0).gained_turn = Some((stamp, 1));
    let ts = vec![hook(&g, src, Event::EndStep, Call::Player { p: P0 })];
    run(&mut g, ts, move |g| {
        sim_core::engine::zones::leave(g, src).unwrap();
    });
    assert!(!g.perm(victim).on_bf, "the untargeted edict still resolves with zero targets chosen");
}
#[test]
#[ignore = "BUG: Forerunner rechecks source presence before resolving an already-stacked ability (CR 113.7a)"]
fn forerunner_trigger_survives_its_source_leaving_before_resolution() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Forerunner of the Legion");
    let entrant = put(&mut g, P0, "Vito, Thorn of the Dusk Rose");
    g.perm_mut(entrant).plus = 3;
    let ts = vec![etb(&g, src, entrant)];
    run(&mut g, ts, move |g| {
        sim_core::engine::zones::leave(g, src).unwrap();
    });
    assert_eq!(epow(&g, entrant), 5, "the target selected at push gets +1/+1");
}
#[test]
#[ignore = "BUG: Smaug rechecks source presence before resolving an already-stacked ability (CR 113.7a)"]
fn smaug_trigger_survives_its_source_leaving_before_resolution() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Smaug the Magnificent");
    g.player_mut(P0).treasures = 2;
    let ts = vec![attack(&g, src, vec![src])];
    run(&mut g, ts, move |g| {
        sim_core::engine::zones::leave(g, src).unwrap();
    });
    assert_eq!(g.player(P1).life + g.player(P2).life, 78, "Smaug still deals two damage");
}

// Smaug's Oracle counts Treasures at resolution, and deals exactly that amount (CR 608.2h).
#[test]
#[ignore = "BUG: Smaug inflates damage to the new toughness of its stored target (Oracle; CR 608.2h)"]
fn smaug_does_not_inflate_damage_to_kill_a_target_that_grew() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Smaug the Magnificent");
    let victim = put(&mut g, P1, "Snapcaster Mage");
    g.player_mut(P0).treasures = 2;
    let ts = vec![attack(&g, src, vec![src])];
    run(&mut g, ts, move |g| {
        g.perm_mut(victim).eot_pt.1 += 10;
    });
    assert_eq!(etgh(&g, victim), 11);
    assert!(g.perm(victim).on_bf, "two damage cannot kill an eleven-toughness creature");
}
#[test]
#[ignore = "BUG: Smaug inflates reduced Treasure damage to lethal damage (Oracle; CR 608.2h)"]
fn smaug_recounts_treasures_without_making_a_small_hit_lethal() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Smaug the Magnificent");
    let victim = put(&mut g, P1, "Terror of the Peaks");
    g.player_mut(P0).treasures = 5;
    let ts = vec![attack(&g, src, vec![src])];
    run(&mut g, ts, |g| {
        g.player_mut(P0).treasures = 1;
    });
    assert!(g.perm(victim).on_bf, "one damage cannot kill a four-toughness creature");
}
#[test]
#[ignore = "BUG: Smaug wrongly requires Treasures at trigger time (Oracle; CR 603.4)"]
fn smaug_with_zero_treasures_still_triggers_and_counts_treasures_gained_in_response() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Smaug the Magnificent");
    let ts = vec![attack(&g, src, vec![src])];
    run(&mut g, ts, |g| {
        g.player_mut(P0).treasures = 3;
    });
    assert_eq!(g.player(P1).life + g.player(P2).life, 77, "zero Treasures is not an intervening if");
}

// CR 608.2b: lost targets cannot be replaced. Each converted hook below uses its actual registered callback.
#[test]
fn scarecrow_targets_recheck_phasing_shroud_hexproof_and_protection() {
    for name in ["Reaper King", "The Reaper, King No More", "Dread Tiller"] {
        for defense in ["phased", "shroud", "hexproof", "pro_B"] {
            let mut g = game(true, false);
            let src = put(&mut g, P0, name);
            let entrant = if name == "Reaper King" { put(&mut g, P0, "Dread Tiller") } else { src };
            let victim = put(&mut g, P1, "Terror of the Peaks");
            let before = epow(&g, victim);
            let ts = vec![etb(&g, src, entrant)];
            run(&mut g, ts, move |g| {
                if defense == "phased" {
                    g.perm_mut(victim).phased = true;
                } else {
                    g.perm_mut(victim).eot_kw.push(defense);
                }
            });
            assert!(g.perm(victim).on_bf, "{name} {defense}");
            assert_eq!(epow(&g, victim), before, "{name} {defense}: an illegal target gets no counter");
            assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 1, "{name} {defense}");
            clean(&g);
        }
    }
}
#[test]
fn lifegain_hooks_do_not_repick_an_opponent_who_gained_hexproof() {
    for name in ["Sanguine Bond", "Vito, Thorn of the Dusk Rose", "Enduring Tenacity"] {
        let mut g = game(true, false);
        let src = put(&mut g, P0, name);
        g.player_mut(P1).life = 3;
        let ts = vec![hook(&g, src, Event::GainLife, Call::Life { p: P0, n: 3 })];
        run(&mut g, ts, |g| {
            put(g, P1, "Shalai, Voice of Plenty");
        });
        assert_eq!(g.player(P1).life, 3, "{name}");
        assert_eq!(g.player(P2).life, 40, "{name}: no new opponent");
        assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 1, "{name}");
        clean(&g);
    }
}
#[test]
fn clavileno_target_stolen_in_response_is_illegal() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Clavileño, First of the Blessed");
    let victim = put(&mut g, P0, "Vito, Thorn of the Dusk Rose");
    let ts = vec![attack(&g, src, vec![victim])];
    run(&mut g, ts, move |g| {
        sim_core::engine::control::gain_control(g, P1, victim, sim_core::engine::control::Duration::Permanent);
    });
    assert!(!g.perm(victim).ttypes.contains(&"demon"));
    assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 1);
    clean(&g);
}
#[test]
fn feast_with_an_illegal_target_gains_no_life() {
    for (stack, full) in [(true, false), (true, true), (false, true)] {
        let mut g = game(stack, full);
        let src = put(&mut g, P0, "Feast of Sanity");
        g.player_mut(P1).life = 1;
        let c = card(&g, "Swamp");
        let ts = vec![hook(&g, src, Event::Discard, Call::Discard { p: P0, c, ev: 0 })];
        run(&mut g, ts, |g| {
            g.player_mut(P1).alive = false;
        });
        assert_eq!(g.player(P0).life, 40, "stack={stack}, full={full}: entire ability fizzles");
        assert_eq!(g.player(P2).life, 40);
        clean(&g);
    }
}
#[test]
fn witch_chosen_card_gone_fizzles_the_edict_too() {
    for (stack, full) in [(true, false), (false, true)] {
        let mut g = game(stack, full);
        let src = put(&mut g, P0, "Witch of the Moors");
        let victim = put(&mut g, P1, "Snapcaster Mage");
        let c = card(&g, "Dread Tiller");
        g.player_mut(P0).gy.push(c);
        let stamp = g.turn_stamp();
        g.player_mut(P0).gained_turn = Some((stamp, 1));
        let ts = vec![hook(&g, src, Event::EndStep, Call::Player { p: P0 })];
        run(&mut g, ts, |g| {
            g.player_mut(P0).gy.clear();
        });
        assert!(g.perm(victim).on_bf, "stack={stack}");
        assert!(!g.player(P0).hand.contains(&c));
        assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 1);
        clean(&g);
    }
}
#[test]
fn mightstone_target_gone_does_not_switch_to_drawing() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "The Mightstone and Weakstone");
    let victim = put(&mut g, P1, "Terror of the Peaks");
    let ts = vec![etb(&g, src, src)];
    run(&mut g, ts, move |g| {
        g.perm_mut(victim).phased = true;
    });
    assert!(g.player(P0).hand.is_empty(), "the chosen shrink mode cannot become draw two");
    assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 1);
    clean(&g);
}
#[test]
fn mightstone_with_only_draw_mode_does_not_ask_a_mode_question() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "The Mightstone and Weakstone");
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        assert!(r.kind != "mode" && r.kind != "target", "only draw is legal: {r:?}");
        if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    let ts = vec![etb(&g, src, src)];
    queue_triggers(&mut g, ts).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), 2);
    clean(&g);
}
#[test]
fn rankle_asks_three_yes_no_questions_only_at_push() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Rankle, Master of Pranks");
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else {
            Answer::Pick(if r.prompt.contains("loses 1 life") { 0 } else { 1 })
        }
    }));
    g.humans.add(P0, h.clone());
    let ts = vec![hook(&g, src, Event::CombatDamage, Call::CombatDamage { p: P0, a: src, d: P1, dmg: 3 })];
    run(&mut g, ts, |_| {});
    let qs = h.asked();
    let modes: Vec<_> = qs.iter().filter(|r| r.prompt.starts_with("Rankle, Master of Pranks:")).collect();
    assert_eq!(modes.len(), 3, "{qs:?}");
    assert_eq!(g.player(P0).life, 39);
    assert_eq!(g.player(P0).hand.len(), 1);
    clean(&g);
}

// The any-target helper must apply shroud to a controller's own creatures too (CR 702.18a).
#[test]
#[ignore = "BUG: any_target permits its controller to target a shrouded creature (CR 702.18a)"]
fn any_target_does_not_allow_own_shrouded_creature() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Feast of Sanity");
    let victim = put(&mut g, P0, "Snapcaster Mage");
    g.perm_mut(victim).eot_kw.push("shroud");
    assert!(!choice::any_target(&g, P0, Some(src)).contains(&Tgt::Perm(victim)), "shroud includes its controller");
    assert!(!choice::any_target_legal(&g, P0, Some(src), Tgt::Perm(victim)));
}

#[test]
fn snapcaster_two_instances_choose_distinct_cards_at_push() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Snapcaster Mage");
    let a = card(&g, "Lightning Bolt");
    let b = card(&g, "Swords to Plowshares");
    g.player_mut(P0).gy.extend([a, b]);
    let ts = vec![etb(&g, src, src), etb(&g, src, src)];
    run(&mut g, ts, move |g| {
        let chosen: Vec<_> = g
            .stack
            .iter()
            .filter_map(|s| s.ctx.trigger.as_ref())
            .filter(|t| t.src == Some(src))
            .filter_map(|t| t.choice.as_ref())
            .filter_map(|c| c.card(0))
            .collect();
        assert_eq!(chosen.len(), 2);
        assert_ne!(chosen[0], chosen[1], "the choose pass accounts for pending choices");
    });
    let marks = sim_core::impls::snapcaster::marked(&g, P0);
    assert!(marks.contains(&a) && marks.contains(&b));
    clean(&g);
}
#[test]
fn snapcaster_copy_keeps_its_graveyard_target_without_a_second_prompt() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Snapcaster Mage");
    let a = card(&g, "Lightning Bolt");
    let b = card(&g, "Swords to Plowshares");
    g.player_mut(P0).gy.extend([a, b]);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    let ts = vec![etb(&g, src, src)];
    run(&mut g, ts, move |g| {
        let id = g.stack.iter().find(|s| s.ctx.source == Some(src)).unwrap().id;
        sim_core::engine::stack::copy_trigger(g, P0, id).unwrap();
    });
    assert_eq!(h.asked_kind("target").len(), 1, "CR 707.10 and accepted L2");
    assert_eq!(sim_core::impls::snapcaster::marked(&g, P0), vec![a]);
    clean(&g);
}
#[test]
fn juri_uses_dead_source_power_and_does_not_repick_a_protected_target() {
    for protection in [false, true] {
        let mut g = game(true, false);
        let src = put(&mut g, P0, "Juri, Master of the Revue");
        g.perm_mut(src).plus = 4;
        let victim = put(&mut g, P1, "Terror of the Peaks");
        sim_core::engine::zones::leave(&mut g, src).unwrap();
        let ts = vec![hook(&g, src, Event::SelfDies, Call::Dies { m: src, cause: "destroy" })];
        run(&mut g, ts, move |g| {
            let t = g.stack.iter().find(|s| s.ctx.source == Some(src)).unwrap();
            assert_eq!(t.ctx.target, Some(victim), "target is visible before resolution despite source leaving");
            if protection {
                g.perm_mut(victim).eot_kw.push("pro_R");
            }
        });
        assert_eq!(g.perm(victim).on_bf, protection);
        clean(&g);
    }
}
#[test]
fn terror_target_gaining_shroud_fizzles_without_repick() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Terror of the Peaks");
    let entrant = put(&mut g, P0, "Smaug the Magnificent");
    let victim = put(&mut g, P1, "Terror of the Peaks");
    let ts = vec![etb(&g, src, entrant)];
    run(&mut g, ts, move |g| {
        g.perm_mut(victim).eot_kw.push("shroud");
    });
    assert!(g.perm(victim).on_bf);
    assert_eq!(g.player(P1).life + g.player(P2).life, 80);
    assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 1);
    clean(&g);
}
#[test]
fn terror_tokens_ask_same_target_once_and_do_not_reprompt_at_resolution() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Terror of the Peaks");
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.kind == "target" {
            Answer::Pick(r.choices.iter().position(|l| l.contains("sheoldred") || l.contains("Sheoldred")).unwrap())
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h.clone());
    sim_core::engine::zones::make_tokens(&mut g, P0, sim_core::engine::zones::Tokens::new(3, 2)).unwrap();
    let qs = h.asked();
    assert_eq!(qs.iter().filter(|r| r.prompt.contains("same target?")).count(), 1, "{qs:?}");
    assert_eq!(h.asked_kind("target").len(), 1);
    assert_eq!(g.player(P1).life, 34);
    assert!(g.perm(src).on_bf);
    clean(&g);
}

// L5 bundles distinct tag abilities; the chosen removal must fizzle without selecting a replacement.
#[test]
fn etb_once_removal_with_target_gone_does_not_choose_another() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Shriekmaw");
    let victim = put(&mut g, P1, "Terror of the Peaks");
    let backup = put(&mut g, P1, "Snapcaster Mage");
    let mut t = Trigger::new(P0, Some(src), TrigAct::EtbOnce { p: P0, m: src });
    t.known = true;
    let ts = vec![t];
    run(&mut g, ts, move |g| {
        assert_eq!(g.stack.iter().find(|s| s.ctx.source == Some(src)).unwrap().ctx.target, Some(victim));
        sim_core::engine::zones::leave(g, victim).unwrap();
    });
    assert!(g.perm(backup).on_bf);
    assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 1);
    clean(&g);
}
#[test]
fn bowmasters_target_gone_keeps_amass_under_the_approved_etb_once_design() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Orcish Bowmasters");
    let victim = put(&mut g, P1, "Snapcaster Mage");
    let mut t = Trigger::new(P0, Some(src), TrigAct::EtbOnce { p: P0, m: src });
    t.known = true;
    let ts = vec![t];
    run(&mut g, ts, move |g| {
        assert_eq!(g.stack.iter().find(|s| s.ctx.source == Some(src)).unwrap().ctx.target, Some(victim));
        sim_core::engine::zones::leave(g, victim).unwrap();
    });
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).army && g.perm(m).on_bf));
    assert_eq!(g.player(P1).life + g.player(P2).life, 80);
    clean(&g);
}
#[test]
#[ignore = "BUG: Bowmasters unconditionally destroys its stored creature target after one damage (Oracle)"]
fn bowmasters_one_damage_cannot_kill_a_target_that_grew_in_response() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Orcish Bowmasters");
    let victim = put(&mut g, P1, "Snapcaster Mage");
    let mut t = Trigger::new(P0, Some(src), TrigAct::EtbOnce { p: P0, m: src });
    t.known = true;
    let ts = vec![t];
    run(&mut g, ts, move |g| {
        g.perm_mut(victim).eot_pt.1 += 4;
    });
    assert!(g.perm(victim).on_bf, "Bowmasters deals one damage, not a destroy instruction");
}

// Accepted L4 defers the UI for retargeting, but promises to honor changed stack mirrors.
#[test]
#[ignore = "BUG: changed ctx.face is ignored at resolution (T-tgt mirror contract; CR 608.2b)"]
fn changed_player_mirror_is_written_back_to_the_trigger_choice() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Sanguine Bond");
    g.player_mut(P1).life = 2;
    let ts = vec![hook(&g, src, Event::GainLife, Call::Life { p: P0, n: 2 })];
    run(&mut g, ts, move |g| {
        let item = g.stack.iter_mut().find(|s| s.ctx.source == Some(src)).unwrap();
        assert_eq!(item.ctx.face, Some(P1));
        item.ctx.face = Some(P2);
    });
    assert_eq!(g.player(P1).life, 2, "the old target is no longer targeted");
    assert_eq!(g.player(P2).life, 38);
}

// CR 704.3: separate token triggers need state-based actions between resolutions. The first ping eliminates the
// controller of an opposing -2/-2 anthem; subsequent entrants' power is five, not three (Terror, CR 608.2h).
#[test]
#[ignore = "BUG: queued Terror token triggers omit state-based actions between resolutions (CR 704.3)"]
fn terror_token_triggers_eliminate_a_dead_player_before_the_next_damage() {
    let mut outcomes = vec![];
    for stack in [false, true] {
        let mut g = game(stack, false);
        put(&mut g, P0, "Terror of the Peaks");
        let norn = put(&mut g, P1, "Elesh Norn, Grand Cenobite");
        g.player_mut(P1).life = 3;
        sim_core::engine::zones::make_tokens(&mut g, P0, sim_core::engine::zones::Tokens::new(3, 5)).unwrap();
        outcomes.push((stack, g.player(P1).alive, g.perm(norn).on_bf, g.player(P2).life));
    }
    assert_eq!(
        outcomes,
        vec![(false, false, false, 30), (true, false, false, 30)],
        "dead player and its anthem must leave before the remaining two five-power pings"
    );
}

#[test]
#[ignore = "BUG: targetability uses source current controller instead of trigger controller (CR 603.3a; 702.11b)"]
fn tiller_trigger_uses_its_controller_for_own_hexproof_after_source_is_stolen() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Dread Tiller");
    let victim = put(&mut g, P0, "Snapcaster Mage");
    g.perm_mut(src).eot_kw.push("shroud");
    g.perm_mut(victim).eot_kw.push("hexproof");
    let ts = vec![etb(&g, src, src)];
    run(&mut g, ts, move |g| {
        let item = g.stack.iter().find(|s| s.ctx.source == Some(src)).unwrap();
        assert_eq!(item.ctx.target, Some(victim));
        sim_core::engine::control::gain_control(g, P1, src, sim_core::engine::control::Duration::Permanent);
    });
    assert_eq!(epow(&g, victim), 1, "the ability's controller P0 can still target their own hexproof creature");
}

#[test]
fn witch_zero_chosen_targets_still_edicts() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Witch of the Moors");
    let victim = put(&mut g, P1, "Snapcaster Mage");
    let stamp = g.turn_stamp();
    g.player_mut(P0).gained_turn = Some((stamp, 1));
    let ts = vec![hook(&g, src, Event::EndStep, Call::Player { p: P0 })];
    run(&mut g, ts, |_| {});
    assert!(!g.perm(victim).on_bf);
    assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 0);
    clean(&g);
}
#[test]
fn forerunner_target_gaining_shroud_fizzles() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Forerunner of the Legion");
    let entrant = put(&mut g, P0, "Vito, Thorn of the Dusk Rose");
    g.perm_mut(entrant).plus = 3;
    let ts = vec![etb(&g, src, entrant)];
    run(&mut g, ts, move |g| {
        g.perm_mut(entrant).eot_kw.push("shroud");
    });
    assert_eq!(epow(&g, entrant), 4);
    assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 1);
    clean(&g);
}
#[test]
#[ignore = "BUG: strict AI chooser changes no-response behavior with ttgt_full false (approved inertness contract)"]
fn legacy_feast_no_response_target_choice_matches_the_pre_pr_zero_life_rule() {
    let mut g = game(false, false);
    let src = put(&mut g, P0, "Feast of Sanity");
    g.player_mut(P1).life = 1;
    let c = card(&g, "Swamp");
    let ts = vec![hook(&g, src, Event::Discard, Call::Discard { p: P0, c, ev: 0 })];
    run(&mut g, ts, |g| {
        g.player_mut(P1).life = 0;
    });
    // Base t2::best_target_any_dealt: opps.find(life <= n), without the new strict left > 0 condition.
    assert_eq!(g.player(P2).life, 40, "ttgt_full=false must retain the previous chooser");
    assert_eq!(g.player(P1).life, -1);
}
#[test]
fn terror_retains_entrant_power_after_that_creature_leaves() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Terror of the Peaks");
    let entrant = put(&mut g, P0, "Smaug the Magnificent");
    let ts = vec![etb(&g, src, entrant)];
    run(&mut g, ts, move |g| {
        sim_core::engine::zones::leave(g, entrant).unwrap();
    });
    assert_eq!(g.player(P1).life + g.player(P2).life, 76, "CR 608.2h uses the departed entrant's last known power");
}

#[test]
fn a_new_ward_is_paid_at_resolution_under_accepted_limit_l3() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Reaper King");
    let entrant = put(&mut g, P0, "Dread Tiller");
    let victim = put(&mut g, P1, "Snapcaster Mage");
    g.perm_mut(victim).plus = 5;
    let ts = vec![etb(&g, src, entrant)];
    run(&mut g, ts, |g| {
        put(g, P1, "Hexing Squelcher");
    });
    assert!(!g.perm(victim).on_bf);
    assert_eq!(g.player(P0).life, 38, "new ward is handled at resolution, as L3 currently specifies");
    assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 0, "ward does not make a target illegal");
    clean(&g);
}
#[test]
#[ignore = "BUG: EtbOnce ignores its changed target mirror (T-tgt mirror contract; CR 608.2b)"]
fn etb_once_honors_a_changed_permanent_target_mirror() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Shriekmaw");
    let old = put(&mut g, P1, "Terror of the Peaks");
    let new = put(&mut g, P1, "Snapcaster Mage");
    let mut t = Trigger::new(P0, Some(src), TrigAct::EtbOnce { p: P0, m: src });
    t.known = true;
    run(&mut g, vec![t], move |g| {
        let s = g.stack.iter_mut().find(|s| s.ctx.source == Some(src)).unwrap();
        assert_eq!(s.ctx.target, Some(old));
        s.ctx.target = Some(new);
    });
    assert!(g.perm(old).on_bf, "the original target was changed");
    assert!(!g.perm(new).on_bf, "the new legal target is destroyed");
}

#[test]
fn reaper_partial_fizzle_skips_a_phased_target_but_counters_the_other() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "The Reaper, King No More");
    let a = put(&mut g, P1, "Terror of the Peaks");
    let b = put(&mut g, P1, "Snapcaster Mage");
    let ts = vec![etb(&g, src, src)];
    run(&mut g, ts, move |g| {
        g.perm_mut(b).phased = true;
    });
    assert_eq!(epow(&g, a), 4);
    assert_eq!(g.perm(b).plus, 0);
    assert_eq!(g.probe_audit.as_ref().unwrap().partial, 1);
    assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 0);
    clean(&g);
}
#[test]
fn reaper_zero_targets_is_a_valid_push_choice() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "The Reaper, King No More");
    let ts = vec![etb(&g, src, src)];
    queue_triggers(&mut g, ts).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.perm(src).plus, 0);
    assert_eq!(g.probe_audit.as_ref().unwrap().choose_passes, 1);
    assert_eq!(g.probe_audit.as_ref().unwrap().fizzled, 0);
    clean(&g);
}
#[test]
#[ignore = "BUG: Forerunner rechecks entrant presence and loses an already-stacked token trigger (Oracle; CR 603.2)"]
fn forerunner_token_trigger_survives_the_entering_token_leaving() {
    let mut g = game(true, false);
    let src = put(&mut g, P0, "Forerunner of the Legion");
    let target = put(&mut g, P0, "Vito, Thorn of the Dusk Rose");
    g.perm_mut(target).plus = 5;
    let token = g.new_perm(P0, None, "Vampire token", 1, 1);
    g.perm_mut(token).ttypes.push("vampire");
    g.perm_mut(token).on_bf = true;
    g.player_mut(P0).perms.push(token);
    let ts = vec![etb(&g, src, token)];
    run(&mut g, ts, move |g| {
        assert_eq!(g.stack.iter().find(|s| s.ctx.source == Some(src)).unwrap().ctx.target, Some(target));
        sim_core::engine::zones::leave(g, token).unwrap();
    });
    assert_eq!(epow(&g, target), 7, "the entering token is not a target or an intervening if");
}
