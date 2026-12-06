//! Oracle-based edge cases for the named 2a-1 hooks. Oracle text was read with the brief's cardgen command.
use sim_core::control::Answer;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::hooks::{fire_trigger, trigger_controller};
use sim_core::engine::stack::{copy_trigger, queue_triggers, trigger_window};
use sim_core::engine::zones::{bounce, draw};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src, TrigAct, Trigger};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const LINVALA: &str = "Linvala, the Preserver";
const KEEPER: &str = "Keeper of the Accord";
const RITES: &str = "Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun";

fn game(stack: bool) -> Game {
    let mut g = table(&["gix", "sheoldred", "emet_selch"]);
    g.registry = Arc::new(sim_core::impls::registry(&g.db).unwrap());
    for p in &mut g.players {
        p.hand.clear();
    }
    g.force_stack_path = stack;
    g.active = Some(P0);
    g.probe_audit = Some(Default::default());
    g
}

fn hook(g: &Game, src: PermId, event: Event, call: Call) -> Trigger {
    Trigger::new(g.perm(src).owner, Some(src), TrigAct::Hook { event, call })
}

fn creatures(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count()
}

fn fixture(g: &mut Game, f: sim_core::hooks::PlayerFn) -> PermId {
    Arc::get_mut(&mut g.registry).unwrap().card(&g.db, "Sol Ring").unwrap().upkeep = Some(f);
    perm(g, P1, "Sol Ring")
}

fn before(g: &Game, m: PermId) -> Trigger {
    hook(g, m, Event::Upkeep, Call::Player { p: P0 })
}

fn remove_source(g: &mut Game, src: Src, _: PlayerId) -> Res {
    let o = trigger_controller(g, src);
    if trigger_window(g, o, Some(src), "remove the source", None)? {
        let target =
            g.perms.iter().find(|m| m.on_bf && matches!(m.name, KEEPER | LINVALA | "Gleaming Splendor")).unwrap().id;
        bounce(g, target)?;
    }
    Ok(())
}

/// CR 603.4: all four truth combinations, on both paths; neither ability may enable or suppress the other at push.
#[test]
fn linvala_and_keeper_all_condition_masks_on_both_paths() {
    for stack in [false, true] {
        for mask in 0u32..4 {
            let mut g = game(stack);
            let m = perm(&mut g, P0, LINVALA);
            g.player_mut(P0).life = if mask & 1 != 0 { 30 } else { 40 };
            for _ in 0..if mask & 2 != 0 { 3 } else { 1 } {
                token(&mut g, P1, 1);
            }
            let life = g.player(P0).life;
            let t = hook(&g, m, Event::Etb, Call::Etb { p: P0, m });
            queue_triggers(&mut g, vec![t]).unwrap();
            assert_eq!(g.player(P0).life, life + if mask & 1 != 0 { 5 } else { 0 });
            assert_eq!(creatures(&g, P0), 1 + usize::from(mask & 2 != 0));
            if stack {
                assert_eq!(g.stack_pushes, mask.count_ones());
            }

            let mut g = game(stack);
            let m = perm(&mut g, P0, KEEPER);
            g.active = Some(P1);
            if mask & 1 != 0 {
                token(&mut g, P1, 1);
                token(&mut g, P1, 1);
            }
            if mask & 2 != 0 {
                lands(&mut g, P1, "Island", 2, false);
            }
            let plains = card(&g, "Plains");
            g.player_mut(P0).library = vec![plains; 10];
            let t = hook(&g, m, Event::EndStep, Call::Player { p: P1 });
            queue_triggers(&mut g, vec![t]).unwrap();
            assert_eq!(creatures(&g, P0), 1 + usize::from(mask & 1 != 0));
            assert_eq!(g.player(P0).lands.len(), usize::from(mask & 2 != 0));
            if stack {
                assert_eq!(g.stack_pushes, mask.count_ones());
            }
        }
    }
}

/// CR 113.7a/603.4: an ETB ability survives its source, and the conditions still hold after Linvala is bounced.
#[test]
fn both_linvala_abilities_resolve_after_the_source_leaves() {
    for stack in [false, true] {
        let mut g = game(stack);
        let m = perm(&mut g, P0, LINVALA);
        g.player_mut(P0).life = 30;
        for _ in 0..3 {
            token(&mut g, P1, 1);
        }
        let f = fixture(&mut g, remove_source);
        let ts = vec![hook(&g, m, Event::Etb, Call::Etb { p: P0, m }), before(&g, f)];
        queue_triggers(&mut g, ts).unwrap();
        assert!(!g.perm(m).on_bf);
        assert_eq!((g.player(P0).life, creatures(&g, P0)), (35, 1));
    }
}

/// CR 113.7a/603.4: the Soldier and Plains abilities remain on the stack after Keeper leaves.
#[test]
fn keeper_abilities_resolve_after_the_source_leaves() {
    for stack in [true, false] {
        let mut g = game(stack);
        let m = perm(&mut g, P0, KEEPER);
        g.active = Some(P1);
        for _ in 0..3 {
            token(&mut g, P1, 1);
        }
        lands(&mut g, P1, "Island", 2, false);
        let plains = card(&g, "Plains");
        g.player_mut(P0).library = vec![plains; 10];
        let f = fixture(&mut g, remove_source);
        assert!(gain_control(&mut g, P0, f, Duration::Permanent));
        let keeper = hook(&g, m, Event::EndStep, Call::Player { p: P1 });
        let removal = before(&g, f);
        // The same controller orders removal first; stack insertion is the reverse of fast resolution order.
        let ts = if stack { vec![keeper, removal] } else { vec![removal, keeper] };
        queue_triggers(&mut g, ts).unwrap();
        assert!(!g.perm(m).on_bf);
        assert_eq!((creatures(&g, P0), g.player(P0).lands.len()), (1, 1), "stack={stack}");
    }
}

fn copy_angel(g: &mut Game, src: Src, _: PlayerId) -> Res {
    if trigger_window(g, P1, Some(src), "copy only the Angel ability", None)? {
        let id = g.stack.iter().find(|t| t.ctx.trigger.as_ref().is_some_and(|t| t.abs == 2)).unwrap().id;
        assert!(copy_trigger(g, P0, id)?);
    }
    Ok(())
}

/// CR 707.10: copying specifically ability 1 must not also copy ability 0 (unlike the builder's either-ability sum).
#[test]
fn copying_the_angel_item_copies_no_life_gain() {
    let mut g = game(true);
    let m = perm(&mut g, P0, LINVALA);
    g.player_mut(P0).life = 1;
    for _ in 0..8 {
        token(&mut g, P1, 1);
    }
    let f = fixture(&mut g, copy_angel);
    let ts = vec![hook(&g, m, Event::Etb, Call::Etb { p: P0, m }), before(&g, f)];
    queue_triggers(&mut g, ts).unwrap();
    assert_eq!((g.player(P0).life, creatures(&g, P0)), (6, 3));
}

fn steal(g: &mut Game, src: Src, _: PlayerId) -> Res {
    if trigger_window(g, P1, Some(src), "steal the source", None)? {
        let m = g
            .perms
            .iter()
            .find(|m| {
                m.on_bf
                    && matches!(
                        m.name,
                        "Tinybones, Trinket Thief" | "The Raven Man" | "Asylum Visitor" | "Pestilence" | RITES
                    )
            })
            .unwrap()
            .id;
        assert!(gain_control(g, P1, m, Duration::Permanent));
    }
    Ok(())
}

/// CR 603.3a: draw/life loss or Bird belongs to the triggering controller even after theft, on either path.
#[test]
fn tinybones_raven_and_visitor_keep_their_trigger_controller() {
    for stack in [false, true] {
        for name in ["Tinybones, Trinket Thief", "The Raven Man", "Asylum Visitor"] {
            let mut g = game(stack);
            g.active = Some(P2);
            let m = perm(&mut g, P0, name);
            let f = fixture(&mut g, steal);
            let top = card(&g, "Plains");
            g.player_mut(P0).library = vec![top; 10];
            g.player_mut(P2).discarded_turn = Some(g.turn_stamp());
            let event = if name == "Asylum Visitor" { Event::Upkeep } else { Event::EndStep };
            let ts = vec![hook(&g, m, event, Call::Player { p: P2 }), before(&g, f)];
            queue_triggers(&mut g, ts).unwrap();
            assert_eq!(g.perm(m).owner, P1);
            if name == "The Raven Man" {
                assert_eq!((creatures(&g, P0), creatures(&g, P1)), (1, 1));
            } else {
                assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (1, 39), "{name}, stack={stack}");
                assert_eq!((g.player(P1).hand.len(), g.player(P1).life), (0, 40));
            }
            assert!(g.probe_audit.as_ref().unwrap().ctl_mismatch.is_empty());
        }
    }
}

/// CR 603.3a keeps "you" at P0, but transforming a permanent does not transfer its control back from P1.
#[test]
fn stolen_growing_rites_transforms_under_its_current_controller() {
    for stack in [true, false] {
        let mut g = game(stack);
        let m = perm(&mut g, P0, RITES);
        for _ in 0..4 {
            token(&mut g, P0, 1);
        }
        let f = fixture(&mut g, steal);
        let ts = vec![hook(&g, m, Event::EndStep, Call::Player { p: P0 }), before(&g, f)];
        queue_triggers(&mut g, ts).unwrap();
        assert!(!g.perm(m).on_bf, "the old controller still has four creatures, so it transforms");
        assert_eq!((g.player(P0).lands.len(), g.player(P1).lands.len()), (0, 1), "stack={stack}");
    }
}

/// Oracle second-draw trigger persists independently of its removed source (CR 113.7a).
#[test]
fn splendor_second_draw_trigger_survives_removal_of_the_enchantment() {
    for stack in [true, false] {
        let mut g = game(stack);
        let m = perm(&mut g, P0, "Gleaming Splendor");
        g.player_mut(P1).draw_n = 2;
        let f = fixture(&mut g, remove_source);
        let ts = vec![hook(&g, m, Event::Draw, Call::Player { p: P1 }), before(&g, f)];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!(g.player(P0).treasures, 1, "stack={stack}");
    }
}

/// Oracle says "second card", not "two triggers when two draws were held until a resolution finished" (known T6b).
#[test]
#[ignore = "BUG: known T6b: two held draws both see draw_n == 2 and produce two Treasures"]
fn splendor_two_draws_in_one_resolution_create_exactly_one_treasure() {
    for stack in [true, false] {
        let mut g = game(stack);
        perm(&mut g, P0, "Gleaming Splendor");
        let c = card(&g, "Island");
        g.player_mut(P1).library = vec![c; 10];
        sim_core::engine::repl::resolving_with(&mut g, |g| draw(g, P1, 2, false)).unwrap();
        assert_eq!(g.player(P0).treasures, 1, "stack={stack}");
    }
}

/// A card played from Valakut's exile and bounced that turn is a new object; cleanup must not preserve its old link.
#[test]
#[ignore = "BUG: Valakut cleanup retains a played card that returned to hand (CR 400.7)"]
fn valakut_played_then_bounced_card_is_not_still_exiled_at_cleanup() {
    for stack in [false, true] {
        let mut g = game(stack);
        let m = perm(&mut g, P0, "Valakut Exploration");
        let c = card(&g, "Island");
        g.player_mut(P0).hand = vec![c];
        g.player_mut(P0).valakut_cards = vec![c];
        g.player_mut(P0).library.clear(); // the landfall produces no new tracked card
        g.player_mut(P0).hand.clear(); // play_land_card takes a card already removed from its zone
        sim_core::engine::turn::play_land_card(&mut g, P0, c, "plays").unwrap();
        let l = g.player(P0).lands[0];
        bounce(&mut g, l).unwrap();
        sim_core::impls::rules2::valakut_cleanup(&mut g, P0);
        assert!(g.player(P0).valakut_cards.is_empty(), "a card back in the real hand is not still exiled");
        let t = hook(&g, m, Event::EndStep, Call::Player { p: P0 });
        queue_triggers(&mut g, vec![t]).unwrap();
        assert_eq!(g.player(P0).hand, vec![c]);
        assert_eq!(g.player(P1).life, 40);
    }
}

/// Exiled after the controller's end-step trigger, a card keeps its permission through an opponent's turn and cleanup.
#[test]
fn valakut_after_end_step_exile_survives_opponents_cleanup_then_damages_once() {
    for stack in [false, true] {
        let mut g = game(stack);
        perm(&mut g, P0, "Valakut Exploration");
        sim_core::engine::turn::end_step(&mut g, P0).unwrap();
        let c = card(&g, "Island");
        g.player_mut(P0).library = vec![c];
        fire_trigger(&mut g, Event::Landfall, Call::Player { p: P0 }).unwrap();
        sim_core::engine::turn::end_step(&mut g, P1).unwrap();
        assert_eq!(g.player(P0).valakut_cards, vec![c]);
        sim_core::engine::turn::end_step(&mut g, P0).unwrap(); // also the hook point used by an extra turn
        assert!(g.player(P0).valakut_cards.is_empty());
        assert_eq!((g.player(P1).life, g.player(P2).life), (39, 39));
        sim_core::engine::turn::end_step(&mut g, P0).unwrap();
        assert_eq!(g.player(P1).life, 39);
    }
}

/// Map's land-in-hand guard is resolution-time: it exists even without a land, including at a human-controlled seat.
#[test]
fn map_with_a_person_and_no_land_still_puts_a_real_trigger_on_the_stack() {
    for held in [false, true] {
        let mut g = game(false);
        let m = perm(&mut g, P0, "Archaeomancer's Map");
        lands(&mut g, P1, "Island", 2, false);
        if held {
            hand(&mut g, P0, &["Plains"]);
        }
        let h = Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { Answer::Pick(0) }
        }));
        g.humans.add(P0, h);
        let t = hook(&g, m, Event::Landfall, Call::Player { p: P1 });
        queue_triggers(&mut g, vec![t]).unwrap();
        assert_eq!(g.stack_pushes, 1);
        assert_eq!(g.player(P0).lands.len(), usize::from(held));
        assert!(g.probe_audit.as_ref().unwrap().impure.is_empty());
    }
}

fn gain_creature(g: &mut Game, src: Src, p: PlayerId, _: i32) -> Res {
    if p == P0 && trigger_window(g, P1, Some(src), "opponent gets a creature after life gain", None)? {
        token(g, P1, 1);
    }
    Ok(())
}

/// CR 603.4: even the first unprobed hook needs a snapshot of both abilities before one starts resolving.
#[test]
fn first_fast_path_linvala_cannot_enable_its_other_ability_retroactively() {
    for stack in [true, false] {
        let mut g = game(stack);
        let m = perm(&mut g, P0, LINVALA);
        g.player_mut(P0).life = 30;
        token(&mut g, P1, 1); // tied initially; no Angel ability triggers
        let r = Arc::get_mut(&mut g.registry).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().gain_life = Some(gain_creature);
        perm(&mut g, P1, "Sol Ring");
        let t = hook(&g, m, Event::Etb, Call::Etb { p: P0, m });
        queue_triggers(&mut g, vec![t]).unwrap();
        assert_eq!(creatures(&g, P1), 2, "the separate life-gain payoff resolved");
        assert_eq!(creatures(&g, P0), 1, "stack={stack}: the Angel condition was false when Linvala entered");
    }
}

fn token_gives_land(g: &mut Game, src: Src, p: PlayerId, _: &[PermId]) -> Res {
    if p == P0 && trigger_window(g, P1, Some(src), "opponent gets a land after a token", None)? {
        lands(g, P1, "Island", 1, false);
    }
    Ok(())
}

/// Keeper's mirror of the Linvala test (CR 603.4): the Plains ability's "if" is read when the trigger is made, not
/// after the Soldier ability and its nested triggers have resolved.
#[test]
fn first_fast_path_keeper_cannot_enable_its_other_ability_retroactively() {
    for stack in [true, false] {
        let mut g = game(stack);
        let m = perm(&mut g, P0, KEEPER);
        g.active = Some(P1);
        token(&mut g, P1, 1);
        token(&mut g, P1, 1); // more creatures: the Soldier ability triggers; lands are tied: the Plains one does not
        let plains = card(&g, "Plains");
        g.player_mut(P0).library = vec![plains; 10];
        let r = Arc::get_mut(&mut g.registry).unwrap();
        r.card(&g.db, "Sol Ring").unwrap().tokens_enter = Some(token_gives_land);
        perm(&mut g, P1, "Sol Ring");
        let t = hook(&g, m, Event::EndStep, Call::Player { p: P1 });
        queue_triggers(&mut g, vec![t]).unwrap();
        assert_eq!(g.player(P1).lands.len(), 1, "stack={stack}: the separate token payoff resolved");
        assert_eq!(creatures(&g, P0), 2, "stack={stack}: the Soldier was made");
        assert_eq!(g.player(P0).lands.len(), 0, "stack={stack}: the land condition was false when Keeper triggered");
    }
}

fn bounce_named(g: &mut Game, src: Src, name: &str) -> Res {
    let o = trigger_controller(g, src);
    if trigger_window(g, o, Some(src), "bounce it", None)? {
        let target = g.perms.iter().find(|m| m.on_bf && m.name == name).unwrap().id;
        bounce(g, target)?;
    }
    Ok(())
}

fn bounce_map(g: &mut Game, src: Src, _: PlayerId) -> Res {
    bounce_named(g, src, "Archaeomancer's Map")
}

fn bounce_merchant(g: &mut Game, src: Src, _: PlayerId) -> Res {
    bounce_named(g, src, "The Cabbage Merchant")
}

/// CR 113.7a: Map's landfall ability does not depend on Map staying on the battlefield.
#[test]
fn map_landfall_puts_the_land_after_map_left_the_battlefield() {
    for stack in [false, true] {
        let mut g = game(stack);
        let m = perm(&mut g, P0, "Archaeomancer's Map");
        lands(&mut g, P1, "Island", 2, false);
        hand(&mut g, P0, &["Plains"]);
        let f = fixture(&mut g, bounce_map);
        let ts = vec![hook(&g, m, Event::Landfall, Call::Player { p: P1 }), before(&g, f)];
        queue_triggers(&mut g, ts).unwrap();
        assert!(!g.perm(m).on_bf, "stack={stack}");
        assert_eq!(g.player(P0).lands.len(), 1, "stack={stack}: the land was still put onto the battlefield");
    }
}

/// CR 113.7a: the Merchant's damage trigger sacrifices a Food even after an earlier item bounced the Merchant.
#[test]
fn merchant_damage_sacrifices_the_food_after_the_merchant_left_the_battlefield() {
    for stack in [false, true] {
        let mut g = game(stack);
        let merchant = perm(&mut g, P0, "The Cabbage Merchant");
        let a = token(&mut g, P1, 1);
        sim_core::engine::zones::make_artifact_tokens(&mut g, P0, "Food", 1).unwrap();
        assert_eq!(g.player(P0).foods, 1);
        let f = fixture(&mut g, bounce_merchant);
        let t = hook(&g, merchant, Event::CombatDamage, Call::CombatDamage { p: P1, a, d: P0, dmg: 1 });
        let ts = vec![t, before(&g, f)];
        queue_triggers(&mut g, ts).unwrap();
        assert!(!g.perm(merchant).on_bf, "stack={stack}");
        assert_eq!(g.player(P0).foods, 0, "stack={stack}: the Food was still sacrificed");
    }
}

/// Pestilence's damage kills one creature: the Artist and Konrad each hear it once; the later noncreature sacrifice
/// has exactly one sacrifice event and must not repeat the damage/death effects (Oracle, CR 603.4).
#[test]
fn pestilence_damage_death_payoffs_and_eventual_sacrifice_are_each_counted_once() {
    for stack in [false, true] {
        let mut g = game(stack);
        let pest = perm(&mut g, P0, "Pestilence");
        let artist = perm(&mut g, P0, "Blood Artist");
        g.perm_mut(artist).plus = 2; // survives the one activation
        let konrad = perm(&mut g, P0, "Syr Konrad, the Grim");
        let victim = token(&mut g, P1, 1);
        lands(&mut g, P0, "Swamp", 1, false);
        let f = g.registry.get(g.perm(pest).cd.unwrap()).unwrap().options.unwrap();
        let opts = f(&mut g, pest, P0, Some(false)).unwrap();
        let action = opts
            .iter()
            .find_map(|o| match o.act {
                Some(sim_core::hooks::Action::Ability { f, .. }) => Some(f),
                _ => None,
            })
            .expect("one mana activates Pestilence against the opposing token");
        assert!(action(&mut g, pest, P0, 1).unwrap());
        assert!(!g.perm(victim).on_bf);
        assert!(g.perm(artist).on_bf && g.perm(konrad).on_bf && g.perm(pest).on_bf);
        assert_eq!(g.player(P0).life, 40, "one damage, one Artist gain");
        assert_eq!(g.player(P1).life + g.player(P2).life, 75, "two burn, two Konrad, one Artist");
        bounce(&mut g, artist).unwrap();
        bounce(&mut g, konrad).unwrap();
        fn sacrifice(g: &mut Game, src: Src, _: PlayerId, what: sim_core::hooks::Sacrificed) -> Res {
            if matches!(what, sim_core::hooks::Sacrificed::Perm(_))
                && trigger_window(g, P0, Some(src), "sacrifice payoff", None)?
            {
                g.player_mut(P0).stat("sacrifice_heard", 1);
            }
            Ok(())
        }
        Arc::get_mut(&mut g.registry).unwrap().card(&g.db, "Sol Ring").unwrap().sacrifice = Some(sacrifice);
        perm(&mut g, P0, "Sol Ring");
        fire_trigger(&mut g, Event::EndStep, Call::Player { p: P0 }).unwrap();
        sim_core::engine::stack::flush_triggers(&mut g).unwrap();
        assert!(!g.perm(pest).on_bf);
        assert_eq!(g.player(P0).stats.get("sacrifice_heard"), Some(&1));
        assert_eq!(g.player(P1).life + g.player(P2).life, 75);
    }
}

/// With no Food at trigger time, a different ability can create one before this damage trigger resolves (Oracle).
#[test]
fn cabbage_damage_trigger_can_sacrifice_food_created_by_an_earlier_item() {
    for stack in [false, true] {
        let mut g = game(stack);
        let merchant = perm(&mut g, P0, "The Cabbage Merchant");
        let a = token(&mut g, P1, 1);
        fn food(g: &mut Game, src: Src, _: PlayerId) -> Res {
            if trigger_window(g, P1, Some(src), "create Food", None)? {
                sim_core::engine::zones::make_artifact_tokens(g, P0, "Food", 1)?;
            }
            Ok(())
        }
        let f = fixture(&mut g, food);
        let t = hook(&g, merchant, Event::CombatDamage, Call::CombatDamage { p: P1, a, d: P0, dmg: 1 });
        let ts = vec![t, before(&g, f)];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!(g.player(P0).foods, 0);
        assert!(g.probe_audit.as_ref().unwrap().stack_dropped.is_empty());
    }
}

/// Bookkeeping happens even while a spell/ability is resolving, before a queued batch could resolve (Oracle).
#[test]
fn merchant_untap_and_marvin_hit_are_immediate_inside_a_resolution() {
    use sim_core::state::{DataKey, Val};
    for stack in [false, true] {
        let mut g = game(stack);
        let merchant = perm(&mut g, P0, "The Cabbage Merchant");
        let marvin = perm(&mut g, P0, "Marvin, Murderous Mimic");
        g.perm_mut(merchant).data.set(DataKey::Burden, Val::Int(2));
        g.resolving = 1;
        fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P1 }).unwrap();
        assert_eq!(g.perm(merchant).data.get(DataKey::Burden).map(Val::int), Some(2));
        fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
        assert_eq!(g.perm(merchant).data.get(DataKey::Burden).map(Val::int), Some(0));
        fire_trigger(&mut g, Event::CombatDamage, Call::CombatDamage { p: P0, a: marvin, d: P1, dmg: 2 }).unwrap();
        assert!(g.perm(marvin).data.get(DataKey::Hit).is_some());
        assert_eq!(g.stack_pushes, 0);
        assert!(g.trig_queue.iter().all(|t| t.src != Some(marvin)));
    }
}

/// CR 603.3a/701.21a: an old controller's sacrifice instruction cannot sacrifice a permanent another player now controls.
#[test]
fn pestilence_trigger_cannot_sacrifice_the_now_opponents_enchantment() {
    for stack in [true, false] {
        let mut g = game(stack);
        let m = perm(&mut g, P0, "Pestilence");
        let f = fixture(&mut g, steal);
        let ts = vec![hook(&g, m, Event::EndStep, Call::Player { p: P0 }), before(&g, f)];
        queue_triggers(&mut g, ts).unwrap();
        assert_eq!(g.perm(m).owner, P1);
        assert!(g.perm(m).on_bf, "stack={stack}: P0 cannot sacrifice P1's enchantment");
    }
}
