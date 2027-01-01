//! Independent Oracle-based attacks on the Emiel PR. No deck simulations or deck-name policy dependencies.
mod play_common;
use play_common::*;
use sim_core::ai::{act, brain, planner};
use sim_core::cards::Colors;
use sim_core::engine::{cast, chars, combat, control, stack, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::ids::CardId;
use sim_core::settings::{AiMode, Profile, Settings};
use sim_core::state::{Ctx, Step};
use sim_core::testkit::parts;

const RINGER: &str = "Village Bell-Ringer";
const WATCHER: &str = "Eyeless Watcher";
const PREDATOR: &str = "Kozilek's Predator";
const DEVOID: [(&str, &str, &str); 7] = [
    (WATCHER, "G", "Forest"),
    ("Eldrazi Displacer", "W", "Plains"),
    ("Hope-Ender Coatl", "U", "Island"),
    ("Sifter of Skulls", "B", "Swamp"),
    ("Sowing Mycospawn", "G", "Forest"),
    ("Spawn-Gang Commander", "R", "Mountain"),
    ("Unfathomable Truths", "U", "Island"),
];

fn board() -> Game {
    let mut g = table(&["seph", "yshtola", "sauron"]);
    g.settings = std::sync::Arc::new(Settings::new(Profile::Loose, AiMode::Adaptive, 1.0));
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
}

fn tokens(g: &Game, ty: &str) -> usize {
    g.player(P0).perms.iter().filter(|&&m| g.perm(m).token && g.perm(m).ttypes.contains(&ty)).count()
}

fn ringer_options(g: &mut Game, c: CardId) -> Vec<Opt> {
    g.registry.get(c).unwrap().hand_options.unwrap()(g, c, P0, Some(false)).unwrap()
}

fn refund_board() -> (Game, CardId, Vec<PermId>) {
    let mut g = board();
    let c = hand(&mut g, P0, &[RINGER])[0];
    lands(&mut g, P0, "Plains", 3, false);
    let dorks: Vec<_> = (0..3).map(|_| perm(&mut g, P0, "Llanowar Elves")).collect();
    for &m in &dorks {
        g.perm_mut(m).tapped = true;
    }
    (g, c, dorks)
}

#[test]
fn all_devoid_costs_still_require_the_printed_colored_mana() {
    for (name, ident, basic) in DEVOID {
        let mut g = board();
        let c = hand(&mut g, P0, &[name])[0];
        let d = g.db.get(c);
        assert_eq!(d.colors, Colors::NONE, "{name}");
        assert_eq!(d.identity, Some(Colors::from_letters(ident)), "{name}");
        assert!(d.pips.contains(ident), "{name}: devoid does not erase casting pips");
        lands(&mut g, P0, "Wastes", 10, false);
        let (generic, pips) = parts::cost_of(&g, P0, c);
        assert!(!parts::can_pay_spell(&g, P0, c, generic, &pips, false), "{name}: only colorless mana");
        lands(&mut g, P0, basic, 2, false);
        let (generic, pips) = parts::cost_of(&g, P0, c);
        assert!(parts::can_pay_spell(&g, P0, c, generic, &pips, false), "{name}: printed pips are payable");
    }
}

#[test]
fn devoid_cost_reduction_and_flash_use_color_without_erasing_pips() {
    let mut g = board();
    perm(&mut g, P0, "Ugin, the Ineffable");
    perm(&mut g, P0, "Liberator, Urza's Battlethopter");
    let c = hand(&mut g, P0, &[WATCHER])[0];
    lands(&mut g, P0, "Wastes", 1, false);
    lands(&mut g, P0, "Forest", 1, false);
    assert_eq!(parts::cost_of(&g, P0, c), (1, "G".into()));
    g.active = Some(P1);
    g.step = Step::Combat;
    assert!(cast::castable(&g, P0, c, "hand"), "Liberator grants this colorless spell flash");
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    settle(&mut g);
    assert!(has_perm(&g, P0, WATCHER));
    assert_eq!(tokens(&g, "scion"), 2);
}

#[test]
fn krrik_can_pay_devoid_black_pips_but_does_not_get_a_black_cast_trigger() {
    let mut g = board();
    let krrik = perm(&mut g, P0, "K'rrik, Son of Yawgmoth");
    let c = hand(&mut g, P0, &["Sifter of Skulls"])[0];
    lands(&mut g, P0, "Wastes", 3, false);
    let life = g.player(P0).life;
    assert_eq!(parts::cost_of(&g, P0, c), (3, "".into()));
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    settle(&mut g);
    assert_eq!(g.player(P0).life, life - 2);
    assert_eq!(g.perm(krrik).plus, 0, "a devoid spell is not black");
}

#[test]
fn every_devoid_creature_and_its_token_copy_remain_colorless() {
    for (name, _, _) in DEVOID.into_iter().filter(|(n, _, _)| *n != "Unfathomable Truths") {
        let mut g = board();
        let src = perm(&mut g, P0, name);
        settle(&mut g);
        g.perm_mut(src).plus = 5;
        let copied = zones::token_copy_of(&mut g, P0, src, &[]).unwrap();
        assert_eq!(copied.len(), 1);
        let t = copied[0];
        assert_eq!(chars::colors(&g, src), Colors::NONE, "{name}");
        assert_eq!(chars::colors(&g, t), Colors::NONE, "copy of {name}");
        assert_eq!(g.perm(t).plus, 0, "counters are not copied");
        assert!(combat::tap_sick(&g, t));
    }
}

#[test]
#[ignore = "existing engine limit EM-L10: face-down entry runs the printed enters abilities (galadriel::enter_face_down), unchanged from main"]
fn face_down_watcher_has_no_enters_trigger() {
    let mut g = board();
    let c = card(&g, WATCHER);
    let m = sim_core::impls::galadriel::enter_face_down(&mut g, P0, c).unwrap();
    settle(&mut g);
    assert_eq!(chars::colors(&g, m), Colors::NONE);
    assert_eq!(tokens(&g, "scion"), 0, "a face-down 2/2 has no Watcher token-creation ability");
}

#[test]
#[ignore = "control for EM-L10: Wall of Omens draws when entering face down on main"]
fn face_down_wall_control_does_not_draw_a_card() {
    let mut g = board();
    let c = card(&g, "Wall of Omens");
    let before = g.player(P0).library.len();
    sim_core::impls::galadriel::enter_face_down(&mut g, P0, c).unwrap();
    settle(&mut g);
    assert_eq!(g.player(P0).library.len(), before, "main already has this face-down entry path");
}

#[test]
fn courier_still_is_green_for_the_gsz_planner_despite_having_no_green_pip() {
    let g = board();
    let rule = planner::xtutor_rule(&g, card(&g, "Green Sun's Zenith")).unwrap();
    let courier = card(&g, "Transguild Courier");
    assert!(g.db.get(courier).pips.is_empty());
    assert_eq!(g.db.get(courier).colors, Colors::from_letters("WUBRG"));
    assert!(rule(courier));
    for name in [WATCHER, "Sowing Mycospawn"] {
        assert!(!rule(card(&g, name)), "{name} is colorless despite a green pip");
    }
}

#[test]
fn ringer_untaps_stolen_creatures_but_does_not_remove_control_change_sickness() {
    let mut g = board();
    let stolen = perm(&mut g, P1, "Llanowar Elves");
    assert!(control::gain_control(&mut g, P0, stolen, control::Duration::Permanent));
    g.perm_mut(stolen).tapped = true;
    let theirs = perm(&mut g, P1, "Llanowar Elves");
    g.perm_mut(theirs).tapped = true;
    perm(&mut g, P0, RINGER);
    settle(&mut g);
    assert!(!g.perm(stolen).tapped);
    assert!(combat::tap_sick(&g, stolen));
    assert!(g.perm(theirs).tapped);
}

#[test]
fn ringer_token_copy_triggers_again_and_does_not_copy_tapped_state() {
    let mut g = board();
    let r = perm(&mut g, P0, RINGER);
    settle(&mut g);
    let elf = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(elf).tapped = true;
    g.perm_mut(r).tapped = true;
    let copy = zones::token_copy_of(&mut g, P0, r, &[]).unwrap()[0];
    settle(&mut g);
    assert!(!g.perm(elf).tapped && !g.perm(r).tapped && !g.perm(copy).tapped);
    assert!(combat::tap_sick(&g, copy));
}

#[test]
fn panharmonicon_doubles_token_maker_triggers_before_both_token_doublers() {
    for (maker, ty) in [(WATCHER, "scion"), (PREDATOR, "spawn")] {
        let mut g = board();
        for name in ["Panharmonicon", "Doubling Season", "Parallel Lives"] {
            perm(&mut g, P0, name);
        }
        perm(&mut g, P0, maker);
        settle(&mut g);
        assert_eq!(tokens(&g, ty), 16, "{maker}: two triggers, eight tokens each");
    }
}

#[test]
fn hushbringer_suppresses_all_three_new_enters_triggers() {
    let mut g = board();
    perm(&mut g, P1, "Hushbringer");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(elf).tapped = true;
    for maker in [WATCHER, PREDATOR, RINGER] {
        perm(&mut g, P0, maker);
        settle(&mut g);
    }
    assert_eq!(tokens(&g, "scion") + tokens(&g, "spawn"), 0);
    assert!(g.perm(elf).tapped);
}

#[test]
fn ringer_refund_probe_preserves_board_rng_and_payment_context() {
    let (mut g, c, dorks) = refund_board();
    let rng = g.rng.clone();
    let pay_for = g.pay_for;
    for _ in 0..4 {
        assert_eq!(ringer_options(&mut g, c).len(), 1);
        assert!(dorks.iter().all(|&m| g.perm(m).tapped));
        assert!(g.player(P0).lands.iter().all(|&m| !g.perm(m).tapped));
        assert_eq!(g.rng, rng);
        assert_eq!(g.pay_for, pay_for);
    }
    let a = ringer_options(&mut g, c).remove(0).act.unwrap();
    assert!(act::perform(&mut g, P0, &a).unwrap());
    settle(&mut g);
    assert!(!act::perform(&mut g, P0, &a).unwrap(), "a stale option cannot cast a second copy");
}

#[test]
fn phased_and_sick_dorks_do_not_create_a_false_refund_option() {
    for phased in [false, true] {
        let (mut g, c, dorks) = refund_board();
        for m in dorks {
            g.perm_mut(m).phased = phased;
            g.perm_mut(m).sick = !phased;
        }
        assert!(ringer_options(&mut g, c).is_empty(), "phased={phased}");
    }
}

fn suppressed_refund(suppressor: &str) {
    let (mut g, c, dorks) = refund_board();
    perm(&mut g, P1, suppressor);
    let opts = ringer_options(&mut g, c);
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    settle(&mut g);
    assert!(dorks.iter().all(|&m| g.perm(m).tapped), "the suppressor really prevents the refund");
    assert!(
        opts.is_empty(),
        "{suppressor} prevents the entire untap refund, but the new main-phase policy offered {:?}",
        opts.iter().map(|o| (&o.label, o.utility)).collect::<Vec<_>>()
    );
}

#[test]
fn ringer_ai_does_not_offer_a_refund_that_hushbringer_prevents() {
    suppressed_refund("Hushbringer");
}

#[test]
fn ringer_ai_does_not_offer_a_refund_that_opposing_elesh_norn_prevents() {
    suppressed_refund("Elesh Norn, Mother of Machines");
}

#[test]
fn human_gsz_search_offers_predator_but_neither_green_pipped_devoid_creature() {
    let mut g = board();
    let names = [WATCHER, "Sowing Mycospawn", PREDATOR];
    g.player_mut(P0).library = names.iter().map(|n| card(&g, n)).collect();
    let h = seat(
        &mut g,
        P0,
        vec![Box::new(|r| {
            assert!(r.choices.iter().any(|s| s.contains(PREDATOR)), "{:?}", r.choices);
            for excluded in [WATCHER, "Sowing Mycospawn"] {
                assert!(!r.choices.iter().any(|s| s.contains(excluded)), "{excluded}: {:?}", r.choices);
            }
            Answer::Decline
        })],
    );
    let c = card(&g, "Green Sun's Zenith");
    g.registry.get(c).unwrap().resolve.unwrap()(&mut g, P0, c, &Ctx { x: 10, ..Ctx::default() }).unwrap();
    assert_eq!(h.asked().len(), 1);
}

#[test]
fn ringer_is_really_cast_and_paid_for_during_opponents_combat() {
    let (mut g, c, dorks) = refund_board();
    g.active = Some(P1);
    g.step = Step::Combat;
    assert!(cast::castable(&g, P0, c, "hand"));
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    settle(&mut g);
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "the full spell cost was paid");
    assert!(dorks.iter().all(|&m| !g.perm(m).tapped));
    assert!(!g.player(P0).hand.contains(&c));
}

#[test]
fn ringer_main_options_are_executable_only_once() {
    let (mut g, c, _) = refund_board();
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    let casts: Vec<_> = opts
        .iter()
        .filter_map(|o| match &o.act {
            Some(a @ Action::Cast { card, .. }) if *card == c => Some(a.clone()),
            _ => None,
        })
        .collect();
    assert!(!casts.is_empty());
    let mut successes = 0;
    for a in casts {
        successes += usize::from(act::perform(&mut g, P0, &a).unwrap());
        settle(&mut g);
    }
    assert_eq!(successes, 1);
}

#[test]
fn ringer_ai_keeps_its_refund_option_under_its_own_elesh_norn() {
    // only an OPPONENT's Elesh Norn blanks the Ringer's trigger (Opus review of the engine PR, F5)
    let (mut g, c, _dorks) = refund_board();
    perm(&mut g, P0, "Elesh Norn, Mother of Machines");
    let opts = ringer_options(&mut g, c);
    assert!(!opts.is_empty(), "the controller's own Elesh Norn does not stop the Ringer's untap");
}
