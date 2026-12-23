//! The second review of the Vivi Ornitier list's cards (`adv_vivi_cards2.rs`), repaired by their general causes: the
//! cases here are other cards and other boards than the review's.

use sim_core::ai::{act, brain, search};
use sim_core::engine::life;
use sim_core::hooks::Opt;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

/// P plays the deck `key`; its first main phase, empty hands
fn seat(key: &str) -> Game {
    let mut g = table(&[key, "yshtola", "cloud"]);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
    }
    g
}

fn game() -> Game {
    seat("sisay-legends-toolbox")
}

/// three of each basic land and three Wastes for P
fn mana(g: &mut Game) {
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"] {
        lands(g, P, l, 3, false);
    }
}

fn creature(g: &mut Game, p: PlayerId, pow: i32, tgh: i32) -> PermId {
    let m = perm(g, p, "Armored Warhorse");
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (pow, tgh, false);
    m
}

fn gy(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names {
        let c = card(g, n);
        g.player_mut(p).gy.push(c);
    }
}

fn offers(g: &mut Game, name: &str) -> Vec<Opt> {
    let opts = brain::main_options(g, P, false).unwrap();
    opts.into_iter().filter(|o| o.act.is_some() && o.label.contains(name)).collect()
}

/// is `name`, P's only card, offered in a main phase of the deck `key` after `set`?
fn offered(key: &str, name: &str, set: impl Fn(&mut Game)) -> bool {
    let mut g = seat(key);
    mana(&mut g);
    set(&mut g);
    hand(&mut g, P, &[name]);
    !offers(&mut g, name).is_empty()
}

// ================================================================== 1. removal with something else to do
#[test]
fn a_modal_removal_card_is_offered_for_a_mode_that_is_possible_now() {
    let nothing = |_: &mut Game| ();
    let own = |g: &mut Game| {
        creature(g, P, 2, 2);
    };
    let dead = |g: &mut Game| gy(g, P, &["Elvish Mystic"]);
    let mut wrong = vec![];
    for (key, name, set, want) in [
        ("sisay-legends-toolbox", "Methods of the Mighty", &nothing as &dyn Fn(&mut Game), false),
        ("sisay-legends-toolbox", "Methods of the Mighty", &own, true), // a counter on each of your creatures
        ("sisay-legends-toolbox", "Kolaghan's Command", &nothing, false),
        ("sisay-legends-toolbox", "Kolaghan's Command", &dead, true), // the Mystic comes back
        ("sisay-legends-toolbox", "Fiery Confluence", &nothing, true), // 2 damage to each opponent
        ("sisay-legends-toolbox", "Surgical Precision", &nothing, true), // draw and gain 2
        ("dack-fayden-white-stax", "Eldrazi Confluence", &nothing, true), // Scions
    ] {
        if offered(key, name, set) != want {
            wrong.push(format!("{name}: {}", if want { "held" } else { "offered" }));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn a_spell_that_needs_its_target_is_not_cast_for_a_rider() {
    let own = |g: &mut Game| {
        creature(g, P, 2, 2);
        perm(g, P, "Sol Ring");
        gy(g, P, &["Elvish Mystic"]);
    };
    for name in ["Deadly Embrace", "Rending Vines", "Reprieve", "Callous Dismissal", "Grapple with Death", "Rip Apart"]
    {
        assert!(!offered("sisay-legends-toolbox", name, own), "{name}");
    }
    // a response mode is no use in a main phase with nothing to answer
    assert!(!offered("sisay-legends-toolbox", "Valorous Stance", own), "indestructible until end of turn");
}

#[test]
fn a_modal_card_offered_for_a_mode_does_that_mode() {
    let mut g = game();
    mana(&mut g);
    let m = creature(&mut g, P, 2, 2);
    let ring = perm(&mut g, P, "Sol Ring");
    let c = hand(&mut g, P, &["Methods of the Mighty"])[0];
    let o = offers(&mut g, "Methods of the Mighty").remove(0);
    assert!(act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    assert!(!g.player(P).hand.contains(&c));
    assert_eq!(g.perm(m).plus, 1, "a +1/+1 counter");
    assert!(g.perm(ring).on_bf && g.perm(m).on_bf, "nothing of the caster's is destroyed");
}

#[test]
fn massive_raid_is_read_as_the_damage_it_deals() {
    let army = |n: usize, life: i32| {
        let mut g = seat("krenko-mono-red-goblins");
        mana(&mut g);
        for _ in 0..n {
            token(&mut g, P, 1);
        }
        g.player_mut(Q).life = life;
        hand(&mut g, P, &["Massive Raid"]);
        g
    };
    assert!(offers(&mut army(0, 6), "Massive Raid").is_empty(), "no creature: no damage");
    assert!(offers(&mut army(5, 6), "Massive Raid").is_empty(), "5 damage does not finish a player at 6");
    let mut g = army(6, 6);
    let o = offers(&mut g, "Massive Raid").remove(0);
    assert!(act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    life::check_state(&mut g).unwrap();
    assert!(!g.player(Q).alive, "6 creatures, 6 damage");
    // and it is aimed at a creature only that damage kills
    let mut g = army(5, 40);
    let angel = perm(&mut g, Q, "Serra Angel"); // toughness 4
    let o = offers(&mut g, "Massive Raid ->").remove(0);
    assert!(act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(angel).on_bf);
}

// ================================================================== 8. a copy owns a new call stack
#[test]
fn a_look_ahead_copy_is_not_inside_anything_the_game_is_inside() {
    let mut g = game();
    let m = creature(&mut g, P, 1, 1);
    let c = card(&g, "Sol Ring");
    for p in &mut g.players {
        (p.visitor_busy, p.visitor_pending, p.to_top) = (true, 2, true);
    }
    (g.resolving, g.dsl_depth, g.chatter_depth, g.blink_depth, g.sphinx_depth, g.bond_depth) = (2, 3, 4, 5, 6, 7);
    (g.cur_cast, g.cast_target, g.attach_to) = (Some((c, Ctx::default(), "hand")), Some(m), Some(m));
    (g.pay_for, g.sac_reserved) = (Some(c), Some(m));
    (g.skip_etb, g.last_cast_etb, g.aura_put, g.uro_escaping) = (true, true, true, true);
    (g.no_fang, g.spent_keep, g.in_rtf, g.noregen) = (true, true, true, true);
    g.entering_spent = 4;
    g.keep_untapped = vec![m];
    g.thief_chain = vec![m];
    (g.cur_batch, g.dying, g.exiling, g.leaving) = (Some(1), Some(m), Some(m), Some(m));
    (g.rem_src, g.destroyer, g.t6_going) = (Some(m), Some(Q), Some(Q));
    (g.trig_probe, g.trig_choosing, g.probe_chooses) = (true, true, true);
    (g.trig_current, g.trig_ctl) = (Some(1), Some((m, P)));
    (g.trig_abs, g.discard_ev, g.draw_ord, g.responding) = (1, 2, 3, 4);
    // what the copy must keep
    (g.exile_intent, g.gifts_intent, g.combo_spell, g.plan_for) = (Some((P, c)), Some((P, c)), true, Some(P));
    g.gy_now = Some((P, c, None));
    g.extra_turns = vec![(P, true)];
    g.doomed_turn = Some(P);
    g.log = Some(vec!["line".into()]);
    for h in [search::clone(&mut g), search::copy_of(&g)] {
        for p in &h.players {
            assert!(!p.visitor_busy && p.visitor_pending == 0 && !p.to_top);
        }
        assert_eq!(h.resolving, 0, "resolving");
        assert_eq!(h.dsl_depth, 0, "dsl_depth");
        assert_eq!(h.chatter_depth, 0, "chatter_depth");
        assert_eq!(h.blink_depth, 0, "blink_depth");
        assert_eq!(h.sphinx_depth, 0, "sphinx_depth");
        assert_eq!(h.bond_depth, 0, "bond_depth");
        assert!(h.cur_cast.is_none(), "cur_cast");
        assert_eq!(h.cast_target, None, "cast_target");
        assert_eq!(h.attach_to, None, "attach_to");
        assert_eq!(h.pay_for, None, "pay_for");
        assert_eq!(h.sac_reserved, None, "sac_reserved");
        assert!(!h.skip_etb, "skip_etb");
        assert!(!h.last_cast_etb, "last_cast_etb");
        assert!(!h.aura_put, "aura_put");
        assert!(!h.uro_escaping, "uro_escaping");
        assert!(!h.no_fang, "no_fang");
        assert!(!h.spent_keep, "spent_keep");
        assert!(!h.in_rtf, "in_rtf");
        assert!(!h.noregen, "noregen");
        assert_eq!(h.entering_spent, 0, "entering_spent");
        assert!(h.keep_untapped.is_empty(), "keep_untapped");
        assert!(h.thief_chain.is_empty(), "thief_chain");
        assert_eq!(h.cur_batch, None, "cur_batch");
        assert_eq!(h.dying, None, "dying");
        assert_eq!(h.exiling, None, "exiling");
        assert_eq!(h.leaving, None, "leaving");
        assert_eq!(h.rem_src, None, "rem_src");
        assert_eq!(h.destroyer, None, "destroyer");
        assert_eq!(h.t6_going, None, "t6_going");
        assert!(!h.trig_probe, "trig_probe");
        assert!(!h.trig_choosing, "trig_choosing");
        assert!(!h.probe_chooses, "probe_chooses");
        assert_eq!(h.trig_current, None, "trig_current");
        assert_eq!(h.trig_ctl, None, "trig_ctl");
        assert_eq!(h.trig_abs, 0, "trig_abs");
        assert_eq!(h.discard_ev, 0, "discard_ev");
        assert_eq!(h.draw_ord, 0, "draw_ord");
        assert_eq!(h.responding, 0, "responding");
        assert_eq!(h.exile_intent, Some((P, c)), "exile_intent is kept");
        assert_eq!(h.gifts_intent, Some((P, c)), "gifts_intent is kept");
        assert!(h.combo_spell, "combo_spell is kept");
        assert_eq!(h.plan_for, Some(P), "plan_for is kept");
        assert_eq!(h.gy_now, Some((P, c, None)), "gy_now is kept");
        assert_eq!(h.extra_turns, vec![(P, true)], "extra_turns are kept");
        assert_eq!(h.doomed_turn, Some(P), "doomed_turn is kept");
        assert!(h.log.is_none(), "no log");
    }
    assert_eq!((g.dsl_depth, g.log.as_ref().map(Vec::len)), (3, Some(1)), "the game itself is as it was");
}
