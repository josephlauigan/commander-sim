//! The second review of the Vivi Ornitier list's cards (`adv_vivi_cards2.rs`), repaired by their general causes: the
//! cases here are other cards and other boards than the review's.

use sim_core::ai::{act, brain, decks, guards, lethal, search};
use sim_core::control::Answer;
use sim_core::engine::{cast, combat, life, stack, turn};
use sim_core::hooks::Opt;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::{legends, t6_counters};
use sim_core::rng::Rng;
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;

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
fn the_ai_does_not_pick_a_mode_that_comes_to_nothing_over_one_that_does_something() {
    // Kolaghan's Command, two modes, no creature card to return: the discard it is cast for happens, at whichever
    // opponent has a card
    for victim in [Q, R] {
        let mut g = game();
        mana(&mut g);
        hand(&mut g, victim, &["Ponder"]);
        hand(&mut g, P, &["Kolaghan's Command"]);
        let o = offers(&mut g, "Kolaghan's Command");
        act::perform(&mut g, P, o[0].act.as_ref().unwrap()).unwrap();
        assert!(g.player(victim).hand.is_empty(), "the card is discarded");
    }
    // Rakdos Charm: the graveyard it exiles is one with cards in it
    for victim in [Q, R] {
        let mut g = game();
        mana(&mut g);
        gy(&mut g, victim, &["Ponder"]);
        hand(&mut g, P, &["Rakdos Charm"]);
        let o = offers(&mut g, "Rakdos Charm");
        act::perform(&mut g, P, o[0].act.as_ref().unwrap()).unwrap();
        assert!(g.player(victim).gy.is_empty(), "the graveyard is exiled");
    }
}

#[test]
fn a_mode_that_takes_a_players_last_life_is_a_reason_to_cast() {
    // Misery Charm: target player loses 2 life. Kolaghan's Command: 2 damage to any target
    for (name, life, want) in [
        ("Misery Charm", 2, true),
        ("Misery Charm", 3, false),
        ("Kolaghan's Command", 2, true),
        ("Kolaghan's Command", 3, false),
    ] {
        let mut g = game();
        mana(&mut g);
        g.player_mut(R).life = life;
        // where it kills: another use for the card (a Cleric to return), worth more to the mode picker than 2 life when
        // nobody dies of it
        if want {
            gy(&mut g, P, &["Ministrant of Obligation", "Elvish Mystic"]);
        }
        hand(&mut g, P, &[name]);
        let o = offers(&mut g, name);
        if name == "Misery Charm" {
            assert_eq!(!o.is_empty(), want, "{name} at {life}");
        }
        if want {
            act::perform(&mut g, P, o[0].act.as_ref().unwrap()).unwrap();
            assert!(!g.player(R).alive, "{name}");
            assert!(g.player(Q).alive, "{name}");
        }
    }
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
    (g.resolving, g.dsl_depth, g.chatter_depth, g.blink_depth, g.sphinx_depth) = (2, 3, 4, 5, 6);
    (g.cur_cast, g.cast_target, g.attach_to) = (Some((c, Ctx::default(), "hand")), Some(m), Some(m));
    (g.pay_for, g.sac_reserved, g.cleared) = (Some(c), Some(m), Some(c));
    (g.skip_etb, g.last_cast_etb, g.aura_put) = (true, true, true);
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
    (g.chump_policy, g.tolling) = (Some(true), true);
    g.log = Some(vec!["line".into()]);
    for h in [search::clone(&mut g), search::copy_of(&g)] {
        for p in &h.players {
            assert!(!p.visitor_busy && p.visitor_pending == 0 && !p.to_top);
        }
        assert_eq!(h.resolving, 0, "resolving");
        assert_eq!(h.cleared, None, "cleared");
        assert_eq!(h.dsl_depth, 0, "dsl_depth");
        assert_eq!(h.chatter_depth, 0, "chatter_depth");
        assert_eq!(h.blink_depth, 0, "blink_depth");
        assert_eq!(h.sphinx_depth, 0, "sphinx_depth");
        assert!(h.cur_cast.is_none(), "cur_cast");
        assert_eq!(h.cast_target, None, "cast_target");
        assert_eq!(h.attach_to, None, "attach_to");
        assert_eq!(h.pay_for, None, "pay_for");
        assert_eq!(h.sac_reserved, None, "sac_reserved");
        assert!(!h.skip_etb, "skip_etb");
        assert!(!h.last_cast_etb, "last_cast_etb");
        assert!(!h.aura_put, "aura_put");
        assert!(!h.no_fang, "no_fang");
        assert!(!h.spent_keep, "spent_keep");
        assert!(!h.in_rtf, "in_rtf");
        assert!(!h.noregen, "noregen");
        assert_eq!((h.chump_policy, h.tolling), (Some(true), true), "a copy made inside a play-out goes on as one");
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

// ================================================================== 2. "does this finish that player?" on random boards
const HELPERS: [&str; 5] = ["Armored Warhorse", "Wind Drake", "Giant Spider", "Elvish Mystic", "Mirran Crusader"];

/// a random creature of p's with the keywords `words`, each on it one time in five
fn random_creature(g: &mut Game, p: PlayerId, rng: &mut Rng, words: &[&'static str]) -> PermId {
    let m = perm(g, p, HELPERS[rng.below(HELPERS.len() as u64) as usize]);
    let (pow, tgh) = (rng.below(7) as i32, 1 + rng.below(6) as i32);
    let added: Vec<&'static str> = words.iter().copied().filter(|_| rng.below(5) == 0).collect();
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (pow, tgh, false);
    x.eot_kw.extend(added);
    if rng.below(6) == 0 {
        x.lifelink = true;
    }
    m
}

/// P's attackers at Q on a random board
fn random_combat(seed: u64) -> (Game, Vec<PermId>) {
    let mut rng = Rng::from_u64(seed);
    let mut g = game();
    g.player_mut(R).alive = false;
    g.active = Some(P);
    g.step = Step::Combat;
    g.player_mut(Q).life = 1 + rng.below(12) as i32;
    g.player_mut(Q).poison = rng.below(10) as _;
    g.player_mut(Q).cmd_dmg[P.index()] = rng.below(21) as _;
    g.player_mut(Q).ring_prot = rng.below(20) == 0; // protection from everything: all damage prevented
    let atk: Vec<PermId> = (0..1 + rng.below(3))
        .map(|_| {
            random_creature(&mut g, P, &mut rng, &["menace", "first strike", "double strike", "trample", "infect"])
        })
        .collect();
    if rng.below(3) == 0 {
        g.perm_mut(atk[0]).is_cmd = true;
    }
    for _ in 0..rng.below(4) {
        let b = random_creature(&mut g, Q, &mut rng, &["first strike", "reach", "flying", "deathtouch"]);
        g.perm_mut(b).tapped = rng.below(8) == 0;
    }
    if rng.below(8) == 0 {
        let gisela = perm(&mut g, Q, "Gisela, Blade of Goldnight");
        g.perm_mut(gisela).tapped = true; // halves what P's creatures deal to Q
    }
    (g, atk)
}

/// is Q out after combat with these blocks?
fn dies(g: &Game, atk: &[PermId], blocks: &[(PermId, PermId)]) -> bool {
    let mut h = g.clone();
    let mut tot = 0;
    combat::resolve_blocks(&mut h, P, atk.to_vec(), Q, blocks.to_vec(), &mut tot).unwrap();
    life::check_state(&mut h).unwrap();
    !h.player(Q).alive
}

/// every legal way Q can block: (attacker, blocker) pairs
fn all_blocks(g: &Game, atk: &[PermId]) -> Vec<Vec<(PermId, PermId)>> {
    let ready: Vec<PermId> =
        g.player(Q).perms.iter().copied().filter(|&b| g.is_creature(b) && !g.perm(b).tapped).collect();
    let mut all = vec![vec![]];
    for b in ready {
        let mut more = vec![];
        for so_far in &all {
            for &a in atk.iter().filter(|&&a| combat::can_block(g, b, a)) {
                let mut with: Vec<(PermId, PermId)> = so_far.clone();
                with.push((a, b));
                more.push(with);
            }
        }
        all.extend(more);
    }
    all.retain(|v| atk.iter().all(|&a| !combat::kw(g, a, "menace") || v.iter().filter(|x| x.0 == a).count() != 1));
    all
}

#[test]
fn a_predicted_kill_is_a_kill_whatever_the_defender_blocks() {
    let (mut wrong, mut yes, mut missed, mut missed_open) = (vec![], 0, 0, 0);
    for seed in 0..3000 {
        let (g, atk) = random_combat(seed);
        let open = lethal::finishes(&g, Q, &lethal::landed(&g, P, &atk, None));
        let dead = dies(&g, &atk, &[]);
        assert!(!open || dead, "unblocked, seed {seed}: a predicted kill the engine does not make");
        missed_open += usize::from(dead && !open);
        let sure = lethal::finishes_through(&g, P, Q, &atk, None);
        let real = all_blocks(&g, &atk).iter().all(|v| dies(&g, &atk, v));
        yes += usize::from(sure);
        missed += usize::from(real && !sure);
        if sure && !real {
            let show = |m: &PermId| {
                let x = g.perm(*m);
                format!("{}/{} {:?} dt {} ll {} cmd {}", x.pow, x.tgh, x.eot_kw, x.dt, x.lifelink, x.is_cmd)
            };
            let (a, b): (Vec<_>, Vec<_>) = (atk.iter().map(show).collect(), g.player(Q).perms.iter().map(show).collect());
            println!("seed {seed}: life {} poison {}: {a:?} into {b:?}", g.player(Q).life, g.player(Q).poison);
            wrong.push(seed);
        }
    }
    println!("predicted kills {yes}, kills not predicted {missed}, unblocked {missed_open}");
    assert!(yes > 100);
    assert_eq!(wrong, Vec::<u64>::new(), "a predicted kill the defender stops");
}

// ================================================================== 2. the Oath is cast only on a play-out that wins
const OATH: &str = "Warrior's Oath";

/// a random small board with P in its first main phase, the Oath in hand
fn oath_board(seed: u64) -> Game {
    let mut rng = Rng::from_u64(seed ^ 0x0A78);
    let mut g = table_with(&["sisay-legends-toolbox", "yshtola", "cloud"], seed, 40);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
    }
    if rng.below(3) == 0 {
        g.player_mut(R).alive = false;
    }
    lands(&mut g, P, "Mountain", 5, false);
    for q in [Q, R] {
        g.player_mut(q).life = 1 + rng.below(12) as i32;
    }
    for p in [P, Q, R] {
        let n = if p == P { 1 + rng.below(4) } else { rng.below(3) };
        for _ in 0..n {
            let m = random_creature(&mut g, p, &mut rng, &["menace", "first strike", "double strike", "trample"]);
            if p == P {
                g.perm_mut(m).sick = rng.below(3) == 0;
                if rng.below(6) == 0 {
                    g.perm_mut(m).eot_kw.clear();
                }
            }
        }
    }
    hand(&mut g, P, &[OATH]);
    g
}

/// casts the Oath as the game would and plays the two turns: did P win?
fn oath_played_out(g: &mut Game, o: &Opt) -> bool {
    assert!(act::perform(g, P, o.act.as_ref().unwrap()).unwrap());
    turn::continue_turn(g, P, Step::Main1).unwrap();
    if !g.over && g.player(P).alive {
        turn::run_extra_turns(g).unwrap();
    }
    g.winner == Some(P)
}

#[test]
fn the_oath_is_never_cast_into_a_loss_on_random_boards() {
    let (mut cast, mut lost) = (0, vec![]);
    for seed in 0..1500 {
        let mut g = oath_board(seed);
        let Some(o) = offers(&mut g, OATH).into_iter().next() else { continue };
        cast += 1;
        if !oath_played_out(&mut g, &o) {
            lost.push(seed);
        }
    }
    println!("the Oath cast on {cast} of 1500 boards, lost {}", lost.len());
    assert!(cast > 150, "{cast}");
    assert_eq!(lost, Vec::<u64>::new());
}

#[test]
fn asking_about_the_oath_changes_nothing() {
    let mut g = oath_board(1);
    g.player_mut(Q).life = 1;
    g.player_mut(R).alive = false;
    let m = perm(&mut g, P, "Armored Warhorse");
    g.perm_mut(m).sick = false;
    g.log = Some(vec![]);
    let libraries = |g: &Game| [P, Q, R].map(|p| (g.player(p).library.clone(), g.player(p).hand.clone()));
    let before = (g.rng.clone(), libraries(&g), g.player(Q).life, g.search_n, g.work);
    assert!(!offers(&mut g, OATH).is_empty(), "one attack finishes Q");
    assert!(before == (g.rng.clone(), libraries(&g), g.player(Q).life, g.search_n, g.work));
    assert_eq!(g.log.as_ref().map(Vec::len), Some(0));
    assert!(g.extra_turns.is_empty());
}

// ================================================================== 3-5. what a cast takes from its caster
/// a main phase of P's with all the mana and, on Q's side, a Serra Angel
fn short(life: i32, names: &[&str]) -> Game {
    let mut g = game();
    mana(&mut g);
    perm(&mut g, Q, "Serra Angel");
    g.player_mut(P).life = life;
    hand(&mut g, P, names);
    g
}

fn take(g: &Game, name: &str) -> guards::Toll {
    let c = g.player(P).hand[0];
    assert_eq!(&*g.db.get(c).name, name);
    guards::toll(g, P, |h| brain::do_cast(h, P, c, None))
}

#[test]
fn a_toll_is_read_from_the_cast_itself() {
    for (name, life, lost, dies) in [
        ("Sign in Blood", 10, 2, false),
        ("Sign in Blood", 2, 2, true),
        ("Night's Whisper", 10, 2, false), // it took no life at all before
        ("Night's Whisper", 2, 2, true),
        ("Read the Bones", 2, 2, true),
        ("Toxic Deluge", 10, 4, false), // X: the Angel's toughness
        ("Toxic Deluge", 4, 4, true),
    ] {
        let g = short(life, &[name]);
        let t = take(&g, name);
        assert_eq!((t.life, t.dies), (lost, dies), "{name} at {life}");
        assert_eq!(g.player(P).life, life, "{name}: the game itself is left alone");
    }
}

#[test]
fn a_damage_doubler_and_a_land_that_hurts_are_in_the_toll() {
    let mut g = short(20, &["Price of Progress"]);
    lands(&mut g, P, "Bayou", 2, false);
    let c = g.player(P).hand[0];
    let taken = |g: &Game| guards::toll(g, P, |h| cast::cast_card(h, P, c, "hand", Ctx::default())).life;
    let plain = taken(&g);
    assert_eq!(plain, 4, "two nonbasic lands");
    perm(&mut g, Q, "Gisela, Blade of Goldnight");
    assert_eq!(taken(&g), 2 * plain);
}

#[test]
fn a_modal_spell_is_cast_for_the_modes_that_leave_its_caster_alive() {
    // Rankle's Prank at 4: the mode that takes 4 life from each player is not taken, the others are
    let mut g = short(4, &["Rankle's Prank"]);
    creature(&mut g, Q, 2, 2);
    let o = offers(&mut g, "Rankle's Prank");
    assert_eq!(o.len(), 1);
    assert!(act::perform(&mut g, P, o[0].act.as_ref().unwrap()).unwrap());
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).alive && g.player(P).life == 4);
}

#[test]
fn a_removal_or_a_return_takes_the_target_its_caster_survives() {
    // Feed the Swarm at 4: the Angel (5) would kill, the Mystic (1) does not
    let mut g = short(4, &["Feed the Swarm"]);
    creature(&mut g, Q, 9, 9); // mana value 3, worth more than the Angel
    let labels: Vec<String> = offers(&mut g, "Feed the Swarm").into_iter().map(|o| o.label).collect();
    assert_eq!(labels, ["Feed the Swarm -> Armored Warhorse"]);
    // Reanimate takes no card its caster cannot pay for
    let mut g = short(5, &["Reanimate"]);
    gy(&mut g, P, &["Serra Angel", "Ancient Silver Dragon"]);
    let names = |g: &Game, kind: &str| -> Vec<String> {
        decks::rean_targets(g, P, kind).iter().map(|x| g.db.get(x.1).name.to_string()).collect()
    };
    assert!(names(&g, "reanimate").is_empty());
    assert!(!names(&g, "animate").is_empty(), "Animate Dead takes no life");
    g.player_mut(P).life = 6;
    assert_eq!(names(&g, "reanimate"), ["Serra Angel"]);
}

#[test]
fn a_free_cast_that_would_kill_is_not_made_and_a_person_makes_their_own() {
    let free = |g: &mut Game| {
        let c = g.player(P).hand[0];
        cast::cast_card(g, P, c, "hand", Ctx::default()).unwrap()
    };
    let mut g = short(2, &["Sign in Blood"]);
    assert!(!free(&mut g));
    assert_eq!(g.player(P).hand.len(), 1, "the card stays");
    let mut g = short(2, &["Sign in Blood"]);
    g.humans.add(P, Arc::new(ScriptHuman::from_fn(|_| Answer::Decline)));
    let c = g.player(P).hand[0];
    assert!(!guards::kills_caster(&g, P, c, |h| cast::cast_card(h, P, c, "hand", Ctx::default())));
}

#[test]
fn a_counterspell_that_costs_a_last_life_is_not_cast() {
    let mut g = game();
    hand(&mut g, P, &["Force of Will", "Ponder"]);
    let spell = card(&g, "Serra Angel");
    g.player_mut(P).life = 2;
    assert!(stack::pick_counter(&g, P, spell).is_some());
    g.player_mut(P).life = 1;
    assert_eq!(stack::pick_counter(&g, P, spell), None);
}

#[test]
fn a_counterspell_under_a_tax_on_casting_is_not_cast_into_a_last_life() {
    // Painful Quandary: casting it would cost the last 5 life. A card with no harm of its own, so only the board says so
    for (life, cast) in [(5, false), (12, true)] {
        let mut g = game();
        perm(&mut g, Q, "Painful Quandary");
        mana(&mut g);
        g.player_mut(P).life = life;
        let spell = card(&g, "Serra Angel");
        let item = stack::spell_item(&mut g, Q, spell, Ctx::default(), 1.0);
        let ctx = Ctx { counter: Some(item.id), ..Ctx::default() };
        g.stack.push(item);
        let c = hand(&mut g, P, &["Counterspell"])[0];
        assert_eq!(cast::cast_card(&mut g, P, c, "hand", ctx).unwrap(), cast, "at {life}");
        assert!(g.player(P).alive);
    }
}

#[test]
fn a_player_already_out_of_life_has_nothing_to_hold_a_card_for() {
    let mut g = short(2, &["Sign in Blood"]);
    g.player_mut(P).life = -2;
    let c = g.player(P).hand[0];
    assert!(!guards::kills_caster(&g, P, c, |h| cast::cast_card(h, P, c, "hand", Ctx::default())));
}

// ================================================================== 4. both halves of Expansion // Explosion
#[test]
fn explosion_on_the_stack_has_its_own_mana_value() {
    // {X}{U}{U}{R}{R}: 4 with X = 0, not the whole card's 6 nor Expansion's 2
    for (counters, countered) in [(4, true), (6, false), (2, false)] {
        let mut g = game();
        let chalice = perm(&mut g, Q, "Chalice of the Void");
        g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(counters));
        g.log = Some(vec![]);
        let c = hand(&mut g, P, &["Expansion // Explosion"])[0];
        let ctx = Ctx { mode: Some("explosion"), ..Ctx::default() };
        cast::cast_card(&mut g, P, c, "hand", ctx).unwrap();
        let seen = g.log.as_ref().unwrap().iter().any(|l| l.contains("is countered as it is cast"));
        assert_eq!(seen, countered, "Chalice on {counters}");
    }
}

// ================================================================== 6. a card that is then not cast
#[test]
fn a_card_not_cast_free_goes_where_its_effect_puts_it() {
    // discover: it goes to the hand
    let mut g = short(2, &[]);
    let c = card(&g, "Sign in Blood");
    g.player_mut(P).library.push(c);
    legends::discover(&mut g, P, 3, "a test").unwrap();
    assert_eq!(g.player(P).hand, [c]);
    assert!(!g.player(P).exile.contains(&c));
    // Tibalt's Trickery: to the bottom with the others
    let mut g = short(2, &[]);
    g.player_mut(P).library = vec![c; 6];
    let spell = card(&g, "Serra Angel");
    assert_eq!(t6_counters::tibalt_after(&mut g, Q, P, spell).unwrap(), None);
    let milled = g.player(P).gy.len();
    assert_eq!(g.player(P).library.len(), 6 - milled);
    assert!(!g.player(P).exile.contains(&c));
}

#[test]
fn nothing_is_paid_for_a_card_that_is_then_not_cast() {
    let mut g = short(2, &["Flashback"]);
    let c = card(&g, "Sign in Blood");
    g.player_mut(P).gy.push(c);
    let grant = g.player(P).hand[0];
    let untapped = |g: &Game| g.player(P).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
    let before = untapped(&g);
    cast::cast_card(&mut g, P, grant, "hand", Ctx::default()).unwrap();
    assert!(g.player(P).gy.contains(&c), "not cast: it stays in the graveyard");
    assert_eq!(untapped(&g), before, "and nothing is paid for it");
    assert!(g.player(P).alive);
}

#[test]
fn a_countered_face_left_on_a_copied_stack_is_the_printed_card_in_the_graveyard() {
    let mut g = game();
    let face = card(&g, "Spite");
    let mut item = stack::spell_item(&mut g, P, face, Ctx::default(), 1.0);
    item.countered = true;
    g.stack.push(item);
    let mut h = search::clone(&mut g);
    stack::settle_stack(&mut h).unwrap();
    let printed = card(&h, "Spite // Malice");
    assert_eq!(h.player(P).gy, [printed]);
}

// ================================================================== 8. what the review did not cover
#[test]
fn a_countered_face_goes_where_the_counter_sends_it_as_the_printed_card() {
    let mut g = game();
    let face = card(&g, "Invert");
    let printed = card(&g, "Invert // Invent");
    let lapse = card(&g, "Memory Lapse");
    cast::countered_to_zone(&mut g, P, face, "hand", &Ctx::default(), Some(lapse)).unwrap();
    assert_eq!(g.player(P).library.last(), Some(&printed), "Memory Lapse: on top");
    g.bounced_spell = true; // Remand, a bounced spell
    cast::countered_to_zone(&mut g, P, face, "hand", &Ctx::default(), None).unwrap();
    assert_eq!(g.player(P).hand, [printed], "Remand: to the hand");
    assert!(g.player(P).gy.is_empty() && g.player(P).exile.is_empty());
}

#[test]
fn a_commandeered_face_returns_to_its_owner_as_the_printed_card() {
    let mut g = game();
    let c = card(&g, "Spite");
    let item = stack::spell_item(&mut g, P, c, Ctx::default(), 1.0);
    let id = item.id;
    g.stack.push(item);
    assert!(t6_counters::commandeer(&mut g, Q, id).unwrap());
    stack::settle_stack(&mut g).unwrap();
    let printed = card(&g, "Spite // Malice");
    assert_eq!(g.player(P).gy, [printed]);
    assert!(g.player(Q).gy.is_empty());
}

#[test]
fn an_adventure_another_player_controls_gives_its_owner_no_permission() {
    // Q casts P's Petty Theft (from another player's deck): the card is P's, the recast would be Q's (CR 715.3d), which
    // a card in P's hand cannot say: it stays exiled
    let mut g = game();
    let t = creature(&mut g, P, 2, 2);
    let c = card(&g, "Petty Theft");
    let ctx = Ctx { target: Some(t), owner: Some(P), ..Ctx::default() };
    cast::cast_card(&mut g, Q, c, "lib", ctx).unwrap();
    assert!(!g.perm(t).on_bf, "it resolved");
    let printed = card(&g, "Brazen Borrower // Petty Theft");
    let warhorse = card(&g, "Armored Warhorse");
    assert_eq!(g.player(P).exile.to_vec(), [printed]);
    assert_eq!(g.player(P).hand, [warhorse], "only the bounced creature");
    assert!(g.player(P).impulse_long.is_empty() && g.player(Q).impulse_long.is_empty());
    assert!(g.player(Q).hand.is_empty());
}

#[test]
fn a_copy_of_a_face_moves_no_card() {
    for face in ["Spite", "Explosion", "Petty Theft", "Embereth Blaze", "Fertile Footsteps"] {
        let mut g = game();
        creature(&mut g, P, 2, 2);
        creature(&mut g, Q, 2, 2);
        let c = card(&g, face);
        let before: Vec<_> = [P, Q].map(|q| (g.player(q).gy.len(), g.player(q).exile.len())).into();
        cast::copy_spell(&mut g, P, c, None, false).unwrap();
        life::check_state(&mut g).unwrap();
        assert!(g.player(P).impulse_long.is_empty(), "{face}: no permission for a card that is not there");
        assert!(!g.player(P).gy.iter().chain(&g.player(P).exile).any(|&x| x == c), "{face}");
        let after: Vec<_> = [P, Q].map(|q| (g.player(q).gy.len(), g.player(q).exile.len())).into();
        assert_eq!(before[0], after[0], "{face}");
    }
}

#[test]
fn a_face_counts_once_for_storm() {
    let mut g = game();
    mana(&mut g);
    creature(&mut g, Q, 2, 2);
    for (n, name) in [(1, "Brazen Borrower // Petty Theft"), (2, "Expansion // Explosion"), (3, "Invert // Invent")] {
        let c = hand(&mut g, P, &[name])[0];
        assert!(cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap(), "{name}");
        assert_eq!(g.player(P).spells_this_turn, n, "{name}");
    }
}

#[test]
fn a_long_mandatory_loop_that_wins_is_still_a_win() {
    // Niv-Mizzet, Parun paired with Tandem Lookout: draw, ping, draw. 3,000 pings are about 6,000 trigger batches, under
    // the 10,000 at which a loop is called a draw
    let mut g = game();
    let niv = perm(&mut g, P, "Niv-Mizzet, Parun");
    let lookout = perm(&mut g, P, "Tandem Lookout");
    stack::flush_triggers(&mut g).unwrap();
    assert_eq!(sim_core::impls::bulk_white::soulbond_partner(&g, lookout), Some(niv));
    for q in [Q, R] {
        g.player_mut(q).life = 1500;
    }
    let c = card(&g, "Island");
    g.player_mut(P).library = vec![c; 3100];
    sim_core::engine::zones::draw(&mut g, P, 1, false).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.player(Q).alive && !g.player(R).alive, "{:?} {:?}", g.player(Q).life, g.wintype);
    assert!(g.wintype != Some("draw"));
}

/// the labels of P's options that play something, after checking the guard runs on this board
fn guarded(g: &mut Game) -> Vec<String> {
    assert!(guards::draw_risk(g, P), "the guard runs");
    let opts = brain::main_options(g, P, false).unwrap();
    opts.into_iter().filter(|o| o.act.is_some()).map(|o| o.label).collect()
}

#[test]
fn the_draw_guard_leaves_the_doomsday_lines_available() {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g.player_mut(P).hand.clear();
    g.player_mut(Q).hand.clear();
    perm(&mut g, P, "Doctor Doom, Unrivaled");
    perm(&mut g, P, "Necropotence");
    perm(&mut g, P, "Tandem Lookout"); // damage draws: the guard looks at every option
    hand(&mut g, P, &["Doomsday"]);
    lands(&mut g, P, "Swamp", 3, false);
    let labels = guarded(&mut g);
    assert!(labels.iter().any(|l| l.starts_with("Doomsday (Vault")), "{labels:?}");
}

#[test]
fn the_draw_guard_leaves_the_breach_and_necropotence_lines_available() {
    for (hand_, board, want) in [
        (&["Lion's Eye Diamond", "Brain Freeze", "Underworld Breach"][..], &[][..], "Brain Freeze"),
        (&["Lion's Eye Diamond", "Brain Freeze"][..], &["Underworld Breach"][..], "Brain Freeze"),
        (&["Necropotence"][..], &[][..], "Necropotence"),
    ] {
        let mut g = seat("rograkh-silas-turbo-breach");
        mana(&mut g);
        for &n in board {
            perm(&mut g, P, n);
        }
        gy(&mut g, P, &["Ponder", "Opt"]);
        gy(&mut g, P, &["Island"; 60]); // the cards its escapes exile: the line is offered only when they last
        g.player_mut(P).library.truncate(8);
        hand(&mut g, P, hand_);
        let labels = guarded(&mut g);
        assert!(labels.iter().any(|l| l.contains(want)), "{hand_:?}: {labels:?}");
    }
}

#[test]
fn ad_nauseam_and_peer_into_the_abyss_draw_nobody_out() {
    // Ad Nauseam reveals into the hand and Peer into the Abyss draws half: neither is a loss by the guard's rule
    for name in ["Ad Nauseam", "Peer into the Abyss"] {
        let mut g = seat("arzakon_retired");
        mana(&mut g);
        lands(&mut g, P, "Swamp", 2, false);
        g.player_mut(P).library.truncate(8);
        let c = hand(&mut g, P, &[name])[0];
        let a = sim_core::hooks::Action::Cast { card: c, zone: None };
        assert!(!guards::draws_out(&mut g, P, &a), "{name}");
        assert!(!guards::kills_player(&g, P, &a), "{name}");
    }
    // and the AI casts Ad Nauseam at the end of the turn before its own, on a small library
    let mut g = seat("arzakon_retired");
    mana(&mut g);
    lands(&mut g, P, "Swamp", 2, false);
    g.player_mut(P).library.truncate(30);
    hand(&mut g, P, &["Ad Nauseam"]);
    g.active = Some(Q);
    g.step = Step::End;
    brain::end_of_turn_window(&mut g, P).unwrap();
    assert!(g.player(P).hand.len() > 4 && g.player(P).alive, "{}", g.player(P).hand.len());
}
