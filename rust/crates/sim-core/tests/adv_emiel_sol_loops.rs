//! Bounded, seeded unit positions, not deck simulations. Exercise the real AI action and end-step paths.
mod play_common;
use play_common::*;
use sim_core::ai::{act, brain};
use sim_core::engine::{stack, turn, zones};
use sim_core::hooks::Action;
use sim_core::rng::Rng;
use sim_core::settings::{AiMode, Profile, Settings};
use sim_core::state::Step;
use sim_core::sym::intern;

const EMIEL: &str = "Emiel the Blessed";
const RINGER: &str = "Village Bell-Ringer";
const WATCHER: &str = "Eyeless Watcher";
const PREDATOR: &str = "Kozilek's Predator";

fn board(maker: &str, doubler: Option<&str>, project: bool) -> (Game, PermId) {
    // Sephiroth has a deck-specific blink target scorer; use a pool seat with generic blink scoring instead.
    let mut g = table(&["marwyn-mono-green-elves", "yshtola", "sauron"]);
    g.settings = std::sync::Arc::new(Settings::new(Profile::Loose, AiMode::Adaptive, 1.0));
    g.active = Some(P0);
    g.step = Step::Main1;
    g.round = 5;
    g.rng = Rng::named("emiel-sol:20261208");
    for p in [P0, P1, P2] {
        let wastes = card(&g, "Wastes");
        let pl = g.player_mut(p);
        pl.hand.clear();
        pl.library = vec![wastes; 60];
        pl.turns = 5;
        if p != P0 {
            pl.key = intern(&format!("goldfish-{}", p.0));
        }
    }
    let emiel = perm(&mut g, P0, EMIEL);
    if let Some(d) = doubler {
        perm(&mut g, P0, d);
    }
    perm(&mut g, P0, maker);
    if maker == RINGER {
        // Extra mana lets Emiel pay for counters without exhausting the blink loop's three-mana startup.
        for _ in 0..5 {
            perm(&mut g, P0, "Llanowar Elves");
        }
    }
    stack::settle_stack(&mut g).unwrap();
    if project {
        perm(&mut g, P0, "Guardian Project");
    }
    for m in g.player(P0).perms.clone() {
        g.perm_mut(m).tapped = false;
    }
    g.log = Some(vec![]);
    (g, emiel)
}

fn blink_option(g: &mut Game, emiel: PermId, sorcery_ok: bool) -> Option<Action> {
    sim_core::dsl::ability_options(g, P0, sorcery_ok).unwrap().into_iter().find_map(|o| match o.act {
        Some(a @ Action::Dsl { src, .. }) if src == emiel => Some(a),
        _ => None,
    })
}

fn blinks(g: &Game) -> usize {
    g.log.as_ref().unwrap().iter().filter(|l| l.contains("is blinked")).count()
}

fn exhaust(g: &mut Game, emiel: PermId) {
    for i in 0..3 {
        let a = blink_option(g, emiel, true).unwrap_or_else(|| panic!("activation {i} must be available"));
        assert!(act::perform(g, P0, &a).unwrap());
        stack::settle_stack(g).unwrap();
    }
    assert_eq!(blinks(g), 3);
    assert!(blink_option(g, emiel, true).is_none(), "main-phase AI cap");
    assert!(blink_option(g, emiel, false).is_none(), "instant-speed AI cap");
}

#[test]
fn cap_survives_other_players_turns_and_seedborn_untaps() {
    for (maker, doubler) in [(RINGER, None), (WATCHER, Some("Doubling Season")), (PREDATOR, Some("Parallel Lives"))] {
        let (mut g, emiel) = board(maker, doubler, true);
        perm(&mut g, P0, "Seedborn Muse");
        exhaust(&mut g, emiel);
        for p in [P1, P2] {
            turn::play_turn(&mut g, p).expect("opponent's turn ends under the work cap");
            assert!(!g.stopped && g.player(P0).alive);
            assert!(blink_option(&mut g, emiel, false).is_none(), "{maker}: no new cap on {p:?}'s turn");
            assert_eq!(blinks(&g), 3, "{maker}: response/end-step windows cannot reset the cap");
        }
        g.round += 1;
        assert!(blink_option(&mut g, emiel, false).is_some(), "{maker}: next round replenishes the cap");
    }
}

#[test]
fn real_end_of_turn_ai_window_obeys_the_same_cap() {
    for (maker, doubler) in [(RINGER, None), (WATCHER, Some("Parallel Lives")), (PREDATOR, Some("Doubling Season"))] {
        let (mut g, emiel) = board(maker, doubler, true);
        g.active = Some(P2);
        g.step = Step::End;
        for _ in 0..8 {
            brain::end_of_turn_window(&mut g, P0).expect("the instant-speed AI window must terminate");
        }
        assert_eq!(blinks(&g), 3, "{maker}: the actual end-step AI uses, then respects, its cap");
        assert!(blink_option(&mut g, emiel, false).is_none());
        assert!(g.player(P0).alive && !g.stopped);
    }
}

#[test]
fn teferis_protection_disables_blink_until_the_source_phases_in() {
    let (mut g, emiel) = board(WATCHER, Some("Doubling Season"), true);
    zones::teferis_protection(&mut g, P0);
    assert!(g.perm(emiel).phased);
    assert!(blink_option(&mut g, emiel, true).is_none());
    g.round += 1;
    turn::play_turn(&mut g, P0).expect("phasing in and the loop finish without a work-cap trip");
    assert!(!g.perm(emiel).phased);
    assert!(g.player(P0).alive && !g.stopped);
    assert_eq!(blinks(&g), 3);
}

#[test]
fn loop_matrix_is_bounded_with_and_without_project_and_seedborn() {
    for (maker, doubler) in [
        (RINGER, None),
        (WATCHER, Some("Doubling Season")),
        (WATCHER, Some("Parallel Lives")),
        (PREDATOR, Some("Doubling Season")),
        (PREDATOR, Some("Parallel Lives")),
    ] {
        for project in [false, true] {
            for seedborn in [false, true] {
                let (mut g, _) = board(maker, doubler, project);
                if seedborn {
                    perm(&mut g, P0, "Seedborn Muse");
                }
                // Seedborn's setup entry can itself draw through Project; normalize the starting library afterward.
                let wastes = card(&g, "Wastes");
                g.player_mut(P0).library = vec![wastes; 60];
                g.round += 1;
                turn::play_turn(&mut g, P0).expect("the loop turn must finish under the engine work cap");
                assert!(!g.stopped && g.player(P0).alive, "{maker}: project={project}, seedborn={seedborn}");
                let count = blinks(&g);
                assert!(count <= 3, "{maker}: project={project}, seedborn={seedborn}, blinks={count}");
                assert!(g.player(P0).library.len() >= 56);
            }
        }
    }
}

#[test]
fn identical_seed_produces_identical_loop_log_library_and_rng() {
    let run = || {
        let (mut g, _) = board(WATCHER, Some("Doubling Season"), true);
        perm(&mut g, P0, "Seedborn Muse");
        for p in [P0, P1, P2] {
            turn::play_turn(&mut g, p).unwrap();
        }
        assert!(g.player(P0).alive && !g.stopped);
        (g.log.clone(), g.player(P0).library.clone(), g.rng.clone())
    };
    assert_eq!(run(), run());
}

#[test]
#[ignore = "existing engine limit EM-L9: the 3-a-round cap does not look at the mandatory Guardian Project draws left in a tiny library"]
fn guardian_project_loop_does_not_deck_its_ai_with_a_small_library() {
    let (mut g, _) = board(WATCHER, Some("Doubling Season"), true);
    let wastes = card(&g, "Wastes");
    g.player_mut(P0).library = vec![wastes; 3];
    g.round += 1;
    turn::play_turn(&mut g, P0).expect("the loop turn must terminate");
    assert!(
        g.player(P0).alive,
        "AI blinked {0} times and decked itself despite the cap; library={1}, log={2:#?}",
        blinks(&g),
        g.player(P0).library.len(),
        g.log
    );
}

#[test]
#[ignore = "control for EM-L9: the same decking happens with Wall of Omens on main"]
fn existing_wall_blink_control_does_not_deck_its_ai_with_a_small_library() {
    let (mut g, _) = board("Wall of Omens", None, false);
    lands(&mut g, P0, "Wastes", 9, false);
    let wastes = card(&g, "Wastes");
    g.player_mut(P0).library = vec![wastes; 3];
    g.round += 1;
    turn::play_turn(&mut g, P0).expect("the control turn must terminate");
    assert!(
        g.player(P0).alive,
        "pre-existing Wall of Omens blink also decks the AI: blinks={}, library={}",
        blinks(&g),
        g.player(P0).library.len()
    );
}
