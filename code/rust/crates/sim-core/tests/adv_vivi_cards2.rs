//! Second adversarial review of the Vivi Ornitier list's branch: the rules its first repair round added for every deck
//! (`ai/guards.rs`, `ai/lethal.rs`, `impls/faces.rs`, the trigger loop). A test that shows an open defect is ignored with
//! its reason; the others are attacks that held.

use sim_core::ai::{act, brain, search};
use sim_core::engine::{cast, life, turn, zones};
use sim_core::hooks::Opt;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const OATH: &str = "Warrior's Oath";
const TURBO: &str = "rograkh-silas-turbo-breach";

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

/// three of each basic land for P
fn mana(g: &mut Game) {
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        lands(g, P, l, 3, false);
    }
}

/// a vanilla creature, able to attack or not until P's next turn
fn creature(g: &mut Game, p: PlayerId, pow: i32, tgh: i32, sick: bool) -> PermId {
    let m = perm(g, p, "Armored Warhorse");
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (pow, tgh, sick);
    m
}

fn flyer(g: &mut Game, p: PlayerId, pow: i32, tgh: i32) -> PermId {
    let m = perm(g, p, "Wind Drake");
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (pow, tgh, false);
    m
}

fn offers(g: &mut Game, name: &str) -> Vec<Opt> {
    let opts = brain::main_options(g, P, false).unwrap();
    opts.into_iter().filter(|o| o.act.is_some() && o.label.contains(name)).collect()
}

/// every way the AI has to cast `name` now, each tried on a copy: the options after which P is dead
fn deadly(g: &mut Game, name: &str) -> Vec<String> {
    let mut out = vec![];
    for o in offers(g, name) {
        let mut after = g.clone();
        act::perform(&mut after, P, o.act.as_ref().unwrap()).unwrap();
        life::check_state(&mut after).unwrap();
        if !after.player(P).alive {
            out.push(o.label);
        }
    }
    out
}

/// P's library is its last n cards
fn cut_library(g: &mut Game, n: usize) {
    let have = g.player(P).library.len();
    g.player_mut(P).library.drain(..have - n);
}

fn curiosity(g: &mut Game) {
    let host = creature(g, P, 1, 1, false);
    g.attach_to = Some(host);
    perm(g, P, "Curiosity");
    g.attach_to = None;
}

// ================================================================== Warrior's Oath: does the extra turn win?
/// if the AI is offered the Oath it takes it, and plays the turn and the extra turn out
fn oath_loses(g: &mut Game) -> bool {
    lands(g, P, "Mountain", 5, false);
    hand(g, P, &[OATH]);
    let Some(o) = offers(g, OATH).into_iter().next() else { return false };
    assert!(act::perform(g, P, o.act.as_ref().unwrap()).unwrap());
    turn::continue_turn(g, P, Step::Combat).unwrap();
    if !g.over && g.player(P).alive {
        turn::run_extra_turns(g).unwrap();
    }
    g.winner != Some(P)
}

#[test]
#[ignore = "advv2: the Oath's plan splits the attackers between two opponents, the AI attacks one player a turn, open"]
fn the_oath_is_not_cast_for_an_attack_the_ai_never_makes() {
    let mut g = game();
    for q in [Q, R] {
        g.player_mut(q).life = 2;
    }
    creature(&mut g, P, 4, 4, true); // both attack on the extra turn only
    creature(&mut g, P, 4, 4, true);
    assert!(!oath_loses(&mut g), "the AI cast the Oath, killed one opponent and lost at the end step");
}

#[test]
#[ignore = "advv2: the Oath's plan gives a ground attacker the only blocker that could stop the flyer, open"]
fn the_oath_is_not_cast_when_the_right_blocks_stop_everything() {
    let mut g = game();
    g.player_mut(R).alive = false;
    g.player_mut(Q).life = 4;
    flyer(&mut g, Q, 2, 9); // first in the list: the plan lets it block the 5/5
    creature(&mut g, Q, 1, 9, false);
    creature(&mut g, P, 5, 5, false);
    flyer(&mut g, P, 4, 4);
    assert!(!oath_loses(&mut g), "the flyer blocks the flyer, the Warhorse the other: no damage");
}

#[test]
#[ignore = "advv2: the Oath's plan counts this turn's dead attackers again on the extra turn, open"]
fn the_oath_does_not_count_attackers_that_die_this_turn() {
    let mut g = game();
    g.player_mut(R).alive = false;
    g.player_mut(Q).life = 2;
    for _ in 0..2 {
        creature(&mut g, Q, 9, 9, false);
        creature(&mut g, P, 3, 3, false);
    }
    creature(&mut g, P, 3, 3, true);
    assert!(!oath_loses(&mut g), "two attackers died this turn; the third is blocked on the extra turn");
}

#[test]
fn the_oath_wins_against_one_open_opponent() {
    let mut g = game();
    g.player_mut(R).alive = false;
    g.player_mut(Q).life = 8;
    creature(&mut g, P, 4, 4, false);
    lands(&mut g, P, "Mountain", 2, false);
    let mut h = g.clone();
    hand(&mut h, P, &[OATH]);
    assert!(!offers(&mut h, OATH).is_empty(), "4 now and 4 on the extra turn");
    assert!(!oath_loses(&mut g));
}

// ================================================================== removal with other modes
/// what the AI does with `name` as the only card in hand, on a table with nothing worth removing: cast in a main phase,
/// or in the end-of-turn window before its turn
fn cast_somewhere(key: &str, name: &str, set: impl Fn(&mut Game)) -> bool {
    let mut g = seat(key);
    mana(&mut g);
    lands(&mut g, P, "Wastes", 3, false);
    set(&mut g);
    hand(&mut g, P, &[name]);
    if !offers(&mut g, name).is_empty() {
        return true;
    }
    let c = card(&g, name);
    g.active = Some(R);
    g.step = Step::End;
    (0..20).any(|k| {
        let mut h = g.clone();
        for _ in 0..k {
            h.rng.next_u64();
        }
        brain::end_of_turn_window(&mut h, P).unwrap();
        !h.player(P).hand.contains(&c)
    })
}

#[test]
#[ignore = "advv2: Kozilek's Command is never cast for its cards or Spawn without a creature worth exiling, open"]
fn the_ai_still_casts_kozileks_command_for_its_other_modes() {
    assert!(cast_somewhere("molecule_man", "Kozilek's Command", |_| ()), "X Eldrazi Spawn, or scry X and draw");
}

#[test]
#[ignore = "advv2: modal cards with a removal mode are never cast for the other modes, open"]
fn the_ai_still_casts_modal_removal_for_its_other_modes() {
    let crowd = |g: &mut Game| {
        g.player_mut(Q).life = 6;
        for _ in 0..8 {
            token(g, Q, 1);
        }
    };
    let mut never = vec![];
    if !cast_somewhere("dack-fayden-white-stax", "Eldrazi Confluence", |_| ()) {
        never.push("Eldrazi Confluence (three Scions)");
    }
    if !cast_somewhere("prosper-rakdos-exile-treasure", "Rakdos Charm", crowd) {
        never.push("Rakdos Charm (8 damage to a player at 6)");
    }
    assert!(never.is_empty(), "{never:?}");
}

#[test]
fn the_ai_still_casts_mardu_charm_for_two_warriors() {
    assert!(cast_somewhere("edgar-markov-mardu-vampires", "Mardu Charm", |_| ()));
}

#[test]
fn removal_is_not_cast_at_nothing() {
    let mut found = vec![];
    for name in ["Murder", "Vindicate", "Beast Within", "Unsummon", "Lightning Strike", "Rapid Hybridization"] {
        for small in [false, true] {
            let mut g = game();
            mana(&mut g);
            if small {
                perm(&mut g, Q, "Elvish Mystic");
            }
            hand(&mut g, P, &[name]);
            if !offers(&mut g, name).is_empty() {
                found.push((name, small));
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
}

// ================================================================== spells that kill their caster
#[test]
#[ignore = "advv2: Feed the Swarm's life loss is not counted, open"]
fn the_ai_does_not_die_to_feed_the_swarm() {
    let mut g = game();
    mana(&mut g);
    perm(&mut g, Q, "Serra Angel"); // mana value 5
    g.player_mut(P).life = 4;
    hand(&mut g, P, &["Feed the Swarm"]);
    assert_eq!(deadly(&mut g, "Feed the Swarm"), Vec::<String>::new());
}

#[test]
#[ignore = "advv2: life loss in a mode and an X paid in life are not counted, open"]
fn the_ai_does_not_die_to_a_mode_or_an_x() {
    let mut found = vec![];
    for (name, life) in [("Rankle's Prank", 4), ("Toxic Deluge", 3)] {
        let mut g = game();
        mana(&mut g);
        perm(&mut g, Q, "Serra Angel");
        g.player_mut(P).life = life;
        hand(&mut g, P, &[name]);
        found.extend(deadly(&mut g, name));
    }
    assert_eq!(found, Vec::<String>::new());
}

#[test]
#[ignore = "advv2: aimed Bitter Triumph never discards instead of paying 3 life, and is held at 3 life or less, open"]
fn bitter_triumph_discards_when_life_is_short() {
    for life in [3, 6] {
        let mut g = game();
        mana(&mut g);
        perm(&mut g, Q, "Bloodletter of Aclazotz");
        g.player_mut(P).life = life;
        hand(&mut g, P, &["Bitter Triumph", "Island", "Island"]);
        let o = offers(&mut g, "Bitter Triumph -> ").into_iter().next();
        let o = o.unwrap_or_else(|| panic!("at {life} life: a spare card pays the cost"));
        assert!(act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
        assert_eq!(g.player(P).life, life, "a land is discarded, no life is paid");
    }
}

#[test]
#[ignore = "advv2: an opponent's damage doubler is not counted in a spell's harm to its caster, open"]
fn the_ai_does_not_die_to_a_doubled_price_of_progress() {
    let mut g = game();
    lands(&mut g, P, "Bayou", 2, false);
    lands(&mut g, P, "Mountain", 3, false);
    lands(&mut g, Q, "Bayou", 4, false);
    perm(&mut g, Q, "Gisela, Blade of Goldnight");
    g.player_mut(P).life = 7; // 2 lands: 4 damage, doubled to 8
    hand(&mut g, P, &["Price of Progress"]);
    assert_eq!(deadly(&mut g, "Price of Progress"), Vec::<String>::new());
}

#[test]
#[ignore = "advv2: Phyrexian Unlife is not read: a spell that leaves its caster at 0 is held though it is safe, open"]
fn a_player_with_phyrexian_unlife_may_go_to_zero() {
    let mut g = game();
    mana(&mut g);
    perm(&mut g, P, "Phyrexian Unlife");
    g.player_mut(P).life = 2;
    hand(&mut g, P, &["Sign in Blood"]);
    assert!(!offers(&mut g, "Sign in Blood").is_empty());
    assert_eq!(deadly(&mut g, "Sign in Blood"), Vec::<String>::new());
}

#[test]
fn the_ai_does_not_die_to_a_tag_or_compiled_loss() {
    for (name, life) in [("Sign in Blood", 2), ("Night's Whisper", 2), ("Grim Tutor", 3), ("Orcish Cannonade", 3)] {
        let mut g = game();
        mana(&mut g);
        perm(&mut g, Q, "Serra Angel");
        g.player_mut(P).life = life;
        hand(&mut g, P, &[name]);
        assert_eq!(deadly(&mut g, name), Vec::<String>::new(), "{name}");
    }
}

// ================================================================== the draw guard
#[test]
fn win_lines_that_empty_the_library_go_through_with_a_small_library() {
    for (key, cards) in [
        (TURBO, ["Thassa's Oracle", "Demonic Consultation"]),
        (TURBO, ["Thassa's Oracle", "Tainted Pact"]),
        ("kraum-tymna-blue-breach-midrange", ["Thassa's Oracle", "Demonic Consultation"]),
    ] {
        for lib in [15, 8, 1, 0] {
            for draws in [false, true] {
                let mut g = seat(key);
                mana(&mut g);
                if draws {
                    curiosity(&mut g);
                }
                hand(&mut g, P, &cards);
                cut_library(&mut g, lib);
                brain::main(&mut g, P, false).unwrap();
                assert_eq!(g.winner, Some(P), "{key} {cards:?} library {lib} curiosity {draws}");
            }
        }
    }
}

#[test]
fn a_draw_from_an_empty_library_that_wins_is_offered() {
    let mut g = seat("chulane-bant-value-combo");
    mana(&mut g);
    perm(&mut g, P, "Jace, Wielder of Mysteries");
    hand(&mut g, P, &["Brainstorm", "Ponder"]);
    cut_library(&mut g, 0);
    brain::main(&mut g, P, false).unwrap();
    assert_eq!(g.winner, Some(P));
}

#[test]
fn a_wheel_that_draws_the_caster_out_is_held_and_one_that_does_not_is_cast() {
    for (lib, cast) in [(3, false), (8, true)] {
        let mut g = seat(TURBO);
        mana(&mut g);
        hand(&mut g, P, &["Wheel of Fortune"]);
        cut_library(&mut g, lib);
        assert_eq!(!offers(&mut g, "Wheel of Fortune").is_empty(), cast, "library {lib}");
    }
}

#[test]
fn the_draw_guard_leaves_the_game_and_its_random_stream_alone() {
    let mut g = seat(TURBO);
    mana(&mut g);
    curiosity(&mut g);
    hand(&mut g, P, &["Wheel of Fortune", "Lightning Bolt"]);
    cut_library(&mut g, 10);
    g.log = Some(vec![]);
    let before = (g.rng.clone(), g.player(P).library.clone(), g.player(P).hand.clone(), g.player(Q).hand.clone());
    brain::main_options(&mut g, P, false).unwrap();
    let after = (g.rng.clone(), g.player(P).library.clone(), g.player(P).hand.clone(), g.player(Q).hand.clone());
    assert!(before == after);
    assert_eq!(g.log.as_ref().map(Vec::len), Some(0));
}

/// is the Wanderer offered with this library (the last card is the top)?
fn wanderer_offered(library: [&str; 6]) -> bool {
    let mut g = game();
    mana(&mut g);
    hand(&mut g, P, &["Maelstrom Wanderer"]);
    let lib: Vec<CardId> = library.iter().map(|n| card(&g, n)).collect();
    g.player_mut(P).library = lib;
    !offers(&mut g, "Maelstrom Wanderer").is_empty()
}

#[test]
#[ignore = "advv2: the draw guard plays the option out on the real library: the AI sees what a cascade will hit, open"]
fn the_draw_guard_does_not_read_the_order_of_the_library() {
    const WHEEL: &str = "Wheel of Fortune";
    const ELF: &str = "Elvish Mystic";
    // the same six cards in two orders, which the AI cannot tell apart: both cascades hit an Elf, or one hits the Wheel
    let deep = wanderer_offered([WHEEL, "Island", "Island", "Island", ELF, ELF]);
    let top = wanderer_offered([ELF, ELF, "Island", "Island", "Island", WHEEL]);
    assert_eq!(deep, top);
}

// ================================================================== the halves of split cards
/// P casts `name` at a Chalice of the Void with n counters: is it countered?
fn chalice_counters(name: &str, ctx: Ctx, n: i64) -> bool {
    let mut g = game();
    let ch = perm(&mut g, Q, "Chalice of the Void");
    g.perm_mut(ch).data.set(DataKey::Charge, Val::Int(n));
    g.log = Some(vec![]);
    let t = perm(&mut g, Q, if name.starts_with("Wear") { "Sol Ring" } else { "Serra Angel" });
    let c = hand(&mut g, P, &[name])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx { target: Some(t), ..ctx }).unwrap();
    g.log.as_ref().unwrap().iter().any(|l| l.contains("is countered as it is cast"))
}

#[test]
#[ignore = "advv2: Expansion on the stack has the whole card's mana value 6, not 2, open"]
fn expansion_on_the_stack_has_mana_value_two() {
    assert!(chalice_counters("Expansion // Explosion", Ctx::default(), 2));
}

#[test]
fn a_chalice_reads_the_half_that_was_cast() {
    let mode = |m| Ctx { mode: Some(m), ..Ctx::default() };
    assert!(chalice_counters("Invert // Invent", Ctx::default(), 1));
    assert!(!chalice_counters("Invert // Invent", Ctx::default(), 7), "7 is the card's, in other zones");
    assert!(chalice_counters("Invert // Invent", mode("invent"), 6));
    assert!(chalice_counters("Wear // Tear", Ctx::default(), 2));
    assert!(chalice_counters("Wear // Tear", mode("tear"), 1));
    assert!(chalice_counters("Spite // Malice", mode("malice"), 4));
}

#[test]
fn a_countered_adventure_goes_to_the_graveyard_as_the_printed_card() {
    let mut g = game();
    let ch = perm(&mut g, Q, "Chalice of the Void");
    g.perm_mut(ch).data.set(DataKey::Charge, Val::Int(2));
    let t = perm(&mut g, Q, "Serra Angel");
    let c = hand(&mut g, P, &["Brazen Borrower // Petty Theft"])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx { mode: Some("adventure"), target: Some(t), ..Ctx::default() }).unwrap();
    assert!(g.perm(t).on_bf, "countered");
    assert_eq!(g.player(P).gy, [c]);
    assert!(!g.player(P).hand.contains(&c) && !g.player(P).exile.contains(&c), "one card, in one zone");
}

// ================================================================== the trigger loop and look-ahead copies
#[test]
#[ignore = "advv2: a look-ahead copy keeps the depth of the triggers running in the real game, open"]
fn a_look_ahead_copy_starts_with_no_trigger_running() {
    let mut g = game();
    g.dsl_depth = 3; // a decision taken while the third nested trigger resolves
    assert_eq!(search::clone(&mut g).dsl_depth, 0, "or its loop leaves the triggers marked for an outer loop it lacks");
}

/// state-based actions follow a trigger that dealt damage: the legend rule keeps the card over its token copy
#[test]
fn the_legend_rule_keeps_the_card_after_a_damaging_trigger() {
    let mut g = seat("sisay-legends-toolbox");
    let garth = perm(&mut g, P, "Garth One-Eye");
    perm(&mut g, P, "Terror of the Peaks");
    let cd = g.perm(garth).cd.unwrap();
    let tok = zones::enter_token_copy(&mut g, P, cd).unwrap().unwrap();
    assert!(g.perm(garth).on_bf && !g.perm(tok).on_bf);
}
