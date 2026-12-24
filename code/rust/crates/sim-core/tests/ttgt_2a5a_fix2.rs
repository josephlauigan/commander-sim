//! T-tgt, PR 2a-5a, final-review fixes: an AI pick that is not legal is recorded and replaced by a legal one (R1), a
//! forced slot with one candidate asks nobody (S3), an enters trigger whose removal has no target keeps its other
//! effects (S2), and an `EtbOnce` item takes its stored choice at entry (F6).
use sim_core::control::Answer;
use sim_core::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use sim_core::engine::stack::{flush_triggers, queue_triggers, trigger_window};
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

fn noop(g: &mut Game, src: Src, _: PlayerId) -> Res {
    let o = g.perm(src).owner;
    trigger_window(g, o, Some(src), "board change", None)?;
    Ok(())
}

fn game_of(keys: &[&str], stack: bool) -> Game {
    let mut g = table(keys);
    for q in &mut g.players {
        q.hand.clear();
    }
    g.active = Some(P0);
    g.force_stack_path = stack;
    g.ttgt_full = false;
    g.probe_audit = Some(Default::default());
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Mind Stone").unwrap().end_step = Some(noop);
    g.registry = Arc::new(r);
    g
}
fn game(stack: bool) -> Game {
    game_of(&["gix", "sheoldred", "emet_selch_retired"], stack)
}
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
/// the triggers go on the stack (or resolve) with a second, unrelated one, so a batch is made
fn run(g: &mut Game, mut ts: Vec<Trigger>) {
    let stone = put(g, PlayerId(g.players.len() as u8 - 1), "Mind Stone");
    ts.push(hook(g, stone, Event::EndStep, Call::Player { p: P0 }));
    queue_triggers(g, ts).unwrap();
    flush_triggers(g).unwrap();
}

// ---------------------------------------------------------------------------------------------------------- R1
/// `Spec::choose` records an AI pick that is not legal and still gives a legal choice
#[test]
fn an_illegal_ai_pick_is_recorded_and_replaced_by_a_legal_one() {
    let mut g = game(true);
    let a = put(&mut g, P1, "Snapcaster Mage");
    let b = put(&mut g, P1, "Snapcaster Mage");
    let cands = move |_: &Game| vec![Tgt::Perm(b)];
    let legal = move |_: &Game, t: Tgt| t == Tgt::Perm(b);
    let slot = Slot::one("pick one", &cands, &legal);
    let ai = move |_: &Game| Some(TrigChoice::of_perm(a));
    let ch = Spec::single(&slot).choose(&mut g, P0, &ai, "Test [pick]").unwrap().expect("a legal target exists");
    assert_eq!(ch.perm(0), Some(b));
    let bad = &g.probe_audit.as_ref().unwrap().chooser_illegal;
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad.iter().next().unwrap().starts_with("Test [pick]: "), "{bad:?}");
}

/// Feast of Sanity (1 damage to any target): a player a Shalai covers is not a legal target, so the AI hits the other
/// opponent, where the old pick (the opponent the damage kills) was illegal and the trigger did nothing
#[test]
fn feast_hits_a_legal_opponent_when_the_one_it_would_kill_has_hexproof() {
    for stack in [true, false] {
        let mut g = game(stack);
        let src = put(&mut g, P0, "Feast of Sanity");
        put(&mut g, P1, "Shalai, Voice of Plenty");
        g.player_mut(P1).life = 1;
        let c = card(&g, "Swamp");
        let t = hook(&g, src, Event::Discard, Call::Discard { p: P0, c, ev: 0 });
        run(&mut g, vec![t]);
        assert_eq!(g.player(P1).life, 1, "stack={stack}: Shalai's controller cannot be targeted");
        assert_eq!(g.player(P2).life, 39, "stack={stack}: the legal opponent takes the damage");
        let a = g.probe_audit.as_ref().unwrap();
        assert!(a.chooser_illegal.is_empty(), "stack={stack}: {:?}", a.chooser_illegal);
    }
}

/// Terror of the Peaks (red): an opposing creature with protection from red that the damage would kill is not a legal
/// target, so the damage goes to a player
#[test]
fn terror_does_not_aim_at_a_creature_with_protection_from_its_colour() {
    for stack in [true, false] {
        let mut g = game(stack);
        let src = put(&mut g, P0, "Terror of the Peaks");
        let entrant = put(&mut g, P0, "Smaug the Magnificent");
        let victim = put(&mut g, P1, "Terror of the Peaks");
        g.perm_mut(victim).eot_kw.push("pro_R");
        let t = hook(&g, src, Event::Etb, Call::Etb { p: P0, m: entrant });
        run(&mut g, vec![t]);
        assert!(g.perm(victim).on_bf, "stack={stack}");
        assert_eq!(sim_core::human::combos::marked(&g, victim), 0, "stack={stack}: protection from red");
        assert_eq!(g.player(P1).life + g.player(P2).life, 76, "stack={stack}: the damage still lands, on a player");
        let a = g.probe_audit.as_ref().unwrap();
        assert!(a.chooser_illegal.is_empty(), "stack={stack}: {:?}", a.chooser_illegal);
    }
}

/// Smaug and Orcish Bowmasters choose among legal targets too
#[test]
fn smaug_does_not_name_a_player_it_cannot_target() {
    for stack in [true, false] {
        let mut g = game(stack);
        let src = put(&mut g, P0, "Smaug the Magnificent");
        g.player_mut(P0).tokens.put("Treasure", 3);
        put(&mut g, P1, "Shalai, Voice of Plenty");
        g.player_mut(P1).life = 3; // the opponent Smaug's three damage kills, but cannot be targeted
        let t = hook(&g, src, Event::Attack, Call::Attack { p: P0, atk: vec![src], d: P1 });
        run(&mut g, vec![t]);
        assert_eq!(g.player(P1).life, 3, "stack={stack}");
        assert_eq!(g.player(P2).life, 37, "stack={stack}: the legal opponent takes it");
        let a = g.probe_audit.as_ref().unwrap();
        assert!(a.chooser_illegal.is_empty(), "stack={stack}: {:?}", a.chooser_illegal);
    }
}

// ---------------------------------------------------------------------------------------------------------- S3
/// 1v1 practice: Sanguine Bond, Vito and Enduring Tenacity have one opponent to name, so nobody is asked
#[test]
fn a_life_gain_drain_asks_nothing_in_a_two_player_game() {
    for name in ["Sanguine Bond", "Vito, Thorn of the Dusk Rose", "Enduring Tenacity"] {
        let mut g = game_of(&["gix", "sheoldred"], true);
        let src = put(&mut g, P0, name);
        let h = Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { Answer::Pick(0) }
        }));
        g.humans.add(P0, h.clone());
        let t = hook(&g, src, Event::GainLife, Call::Life { p: P0, n: 3 });
        run(&mut g, vec![t]);
        assert_eq!(h.asked_kind("target").len(), 0, "{name}: {:?}", h.asked());
        assert_eq!(g.player(P1).life, 37, "{name}");
    }
}
/// with two opponents the person is asked which one
#[test]
fn a_life_gain_drain_asks_which_opponent_with_two() {
    let mut g = game(true);
    let src = put(&mut g, P0, "Sanguine Bond");
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    let t = hook(&g, src, Event::GainLife, Call::Life { p: P0, n: 3 });
    run(&mut g, vec![t]);
    assert_eq!(h.asked_kind("target").len(), 1, "{:?}", h.asked());
    assert_eq!(g.player(P1).life + g.player(P2).life, 77);
}

// ---------------------------------------------------------------------------------------------------------- F6
/// an `EtbOnce` item takes the choice stored for it at entry: the untargeted effects it runs cannot read it
#[test]
fn etb_once_takes_its_stored_choice_at_entry() {
    let mut g = game(false);
    let m = put(&mut g, P0, "Grave Titan");
    g.trig_choice = Some(Box::new(TrigChoice::none()));
    sim_core::engine::zones::etb_once(&mut g, P0, m).unwrap();
    assert!(g.trig_choice.is_none(), "the stored choice is taken when etb_once starts");
}

// ---------------------------------------------------------------------------------------------------------- S2
/// a removal-enters card that also has an untargeted effect from `etb_triggers`' other tags (here a Scryfall-sourced
/// Treasure tag) and no legal removal target: the item stays and the untargeted effect happens (CR 603.3d removes only
/// the targeted ability)
#[test]
fn an_enters_removal_with_no_target_keeps_its_untargeted_scryfall_effect() {
    use sim_core::cards::CardDb;
    use sim_core::export::{TagValue, load_cards};
    let mut g = game(false);
    let mut raw = load_cards(&data_dir().join("cards.json")).unwrap();
    let mut r = raw.iter().find(|c| c.name == "Shriekmaw").unwrap().clone();
    r.name = "Shriekmaw (treasure fixture)".into();
    r.source = "scryfall".into();
    r.tags.insert("treas".into(), TagValue::Value("1".into()));
    r.derived = r.compute_derived();
    raw.push(r);
    g.db = Arc::new(CardDb::from_raw(&raw).unwrap());
    let c = card(&g, "Shriekmaw (treasure fixture)");
    let m = g.new_perm(P0, Some(c), "", 0, 0);
    g.perm_mut(m).on_bf = true;
    g.player_mut(P0).perms.push(m);
    let before = g.player(P0).tokens_there().treasures;
    let ch = sim_core::engine::zones::etb_once_choice(&mut g, P0, m).unwrap();
    assert!(ch.keep, "its Treasure is a separate effect: the item is kept though the removal has no target");
    assert!(ch.choice.is_some_and(|c| c.targets.is_empty()), "the removal chose nothing");
    sim_core::engine::zones::etb_once(&mut g, P0, m).unwrap();
    assert_eq!(g.player(P0).tokens_there().treasures, before + 1);
}
