//! Molecule Man ("Nonland cards in your hand have miracle {0}") on hand-built positions, for JD's Jin-Gitaxias deck (retired 2026-12-27, seat `jin_gitaxias_retired`):
//! the grant is checked as the card is drawn (the first card of the turn, any turn), one cast window opens once the
//! draw has finished, the cast is a real one for {0} plus taxes, and the AI casts what it would cast normally.
//! The Reforge the Soul test first pins its own miracle ({1}{R}) as it was before the grant existed.

use sim_core::engine::control::{self, Duration};
use sim_core::engine::mana::cost_of;
use sim_core::engine::zones;
use sim_core::hooks::{Action, Call, Event, Opt};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::partials;
use sim_core::state::Game;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const MM: &str = "Molecule Man";

fn mm_table() -> Game {
    table(&["jin_gitaxias_retired", "seph", "cloud"])
}

/// the card goes on top of p's library
fn top(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).library.push(c);
    c
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && g.perm(m).name == name)
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).name == name).collect()
}

/// a new turn for p (a fresh turn stamp: its draw counters start over)
fn next_turn(g: &mut Game, p: PlayerId) {
    g.round += 1;
    g.active = Some(p);
}

fn run(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    match o.act.clone() {
        Some(Action::Plan { f, arg }) => f(g, p, arg).unwrap(),
        _ => panic!("not a plan"),
    }
}

// ------------------------------------------------------------------ what existed before the grant
#[test]
fn reforge_the_soul_main_phase_miracle_unchanged_without_molecule_man() {
    let mut g = mm_table();
    lands(&mut g, P0, "Mountain", 2, false);
    let c = top(&mut g, P0, "Reforge the Soul");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&c), "no grant, no window: it is still in hand");
    assert!(matches!(g.player(P0).miracle, Some((_, x, None)) if x == c), "stamped, with no granted cost");
    assert_eq!(cost_of(&g, P0, c), (3, "RR".to_string()), "the printed cost: nothing is free yet");
    let o = partials::miracle_options(&mut g, P0, Some(false)).unwrap();
    assert_eq!(o.len(), 1, "the main-phase option, {{1}}{{R}}");
    let before = g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count();
    assert!(run(&mut g, P0, &o[0]));
    let after = g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count();
    assert_eq!(after - before, 2, "it paid {{1}}{{R}}");
    assert!(!g.player(P0).hand.contains(&c));
    assert_eq!(g.player(P0).hand.len(), 7, "the wheel gave seven");
    assert!(g.player(P0).miracle.is_none());
}

// ------------------------------------------------------------------ the grant
#[test]
fn first_draw_draw_step_casts_free() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let c = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Basalt Monolith"), "cast for {{0}} with no mana at all");
    assert!(!g.player(P0).hand.contains(&c));
    assert!(g.player(P0).miracle.is_none(), "the window is gone once used");
    assert_eq!(g.player(P0).spells_this_turn, 1, "a real cast");
}

#[test]
fn only_first_card_of_turn() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let second = top(&mut g, P0, "Mana Vault");
    let first = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 2, false).unwrap();
    assert!(on_bf(&g, P0, "Basalt Monolith"), "the first card drawn is cast");
    assert!(g.player(P0).hand.contains(&second), "the second is not offered");
    assert!(!g.player(P0).hand.contains(&first));
    // a later draw the same turn gets nothing
    let later = top(&mut g, P0, "Sol Ring");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P0).hand.contains(&later));
    assert!(!on_bf(&g, P0, "Sol Ring"));
}

#[test]
fn land_first_draw_no_window() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let land = top(&mut g, P0, "Island");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&land));
    assert!(matches!(g.player(P0).miracle, Some((_, x, None)) if x == land), "revealed, with no grant");
    // the land was the first draw: the next card is not
    let c = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P0).hand.contains(&c), "a land first draw: no miracle this turn");
}

#[test]
fn opponent_turn_first_draw_instant_speed() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    g.active = Some(P1); // an opponent's turn: a creature is cast with no sorcery timing
    let c = top(&mut g, P0, "Foundry Inspector");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(on_bf(&g, P0, "Foundry Inspector"));
    assert!(!g.player(P0).hand.contains(&c));
}

#[test]
fn not_on_battlefield_at_draw() {
    let mut g = mm_table();
    let mm = take(&mut g, P0, MM);
    g.player_mut(P0).hand.push(mm);
    let a = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&a), "Molecule Man was still in hand at the draw");
    // cast after the first draw: nothing more this turn
    g.player_mut(P0).hand.retain(|&x| x != mm);
    zones::enter(&mut g, P0, mm, zones::Enter { sick: false, ..Default::default() }).unwrap();
    let b = top(&mut g, P0, "Mana Vault");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P0).hand.contains(&b), "it was not the first card of the turn");
    // the next turn it counts
    next_turn(&mut g, P0);
    let c = top(&mut g, P0, "Sol Ring");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Sol Ring"));
    assert!(!g.player(P0).hand.contains(&c));
}

#[test]
fn dies_to_skullclamp_draws_no_miracle() {
    // Skullclamp's draw two comes after the equipped Molecule Man died (the engine's Skullclamp plan is "equip an X/1,
    // it dies, draw two": the draw is the same call, after the death)
    let mut g = mm_table();
    let mm = perm(&mut g, P0, MM);
    let second = top(&mut g, P0, "Mana Vault");
    let first = top(&mut g, P0, "Basalt Monolith");
    zones::die(&mut g, mm, "destroy").unwrap();
    assert!(!g.perm(mm).on_bf);
    zones::draw(&mut g, P0, 2, false).unwrap();
    assert!(
        g.player(P0).hand.contains(&first) && g.player(P0).hand.contains(&second),
        "Molecule Man was already gone at the draw: neither card has a miracle"
    );
    assert!(!on_bf(&g, P0, "Basalt Monolith"));
}

#[test]
fn leaves_after_reveal_still_casts_for_zero() {
    // the cost was recorded at the reveal: the trigger does not depend on its source
    let mut g = mm_table();
    let c = take(&mut g, P0, "Basalt Monolith");
    g.player_mut(P0).hand.push(c);
    g.player_mut(P0).miracle = Some((g.turn_stamp(), c, Some(0)));
    assert!(!partials::molecule_man_out(&g, P0), "Molecule Man is not on the battlefield");
    partials::miracle_window(&mut g, P0, c).unwrap();
    assert!(on_bf(&g, P0, "Basalt Monolith"));
    assert!(g.player(P0).miracle.is_none());
}

#[test]
fn x_spell_declined_ballista_hangarback() {
    for name in ["Walking Ballista", "Hangarback Walker"] {
        let mut g = mm_table();
        perm(&mut g, P0, MM);
        let c = top(&mut g, P0, name);
        zones::draw(&mut g, P0, 1, true).unwrap();
        assert!(g.player(P0).hand.contains(&c), "{name} dies at X = 0: declined");
        assert!(!on_bf(&g, P0, name));
        assert!(g.player(P0).miracle.is_none(), "declined: gone");
    }
}

#[test]
fn mox_diamond_needs_land() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let c = top(&mut g, P0, "Mox Diamond");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&c), "no land to discard: declined");
    // with a land in hand it is cast and discards it
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let land = take(&mut g, P0, "Island");
    g.player_mut(P0).hand.push(land);
    top(&mut g, P0, "Mox Diamond");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Mox Diamond"));
    assert!(g.player(P0).gy.contains(&land), "the land was discarded");
}

#[test]
fn tax_applies_thalia_sphere_trinisphere() {
    // Sphere of Resistance: {1} more; Trinisphere: at least {3}; Thalia: noncreature spells {1} more
    for (taxer, need) in [("Sphere of Resistance", 1usize), ("Thalia, Guardian of Thraben", 1), ("Trinisphere", 3)] {
        let mut g = mm_table();
        perm(&mut g, P0, MM);
        perm(&mut g, P1, taxer);
        let c = top(&mut g, P0, "Sol Ring"); // {1}
        zones::draw(&mut g, P0, 1, true).unwrap();
        assert!(g.player(P0).hand.contains(&c), "{taxer}: no mana, so the taxed cast is declined");
        let mut g = mm_table();
        perm(&mut g, P0, MM);
        perm(&mut g, P1, taxer);
        let ls = lands(&mut g, P0, "Mountain", need, false);
        let c = top(&mut g, P0, "Sol Ring");
        zones::draw(&mut g, P0, 1, true).unwrap();
        assert!(on_bf(&g, P0, "Sol Ring"), "{taxer}: {need} mana pays the tax");
        assert!(!g.player(P0).hand.contains(&c));
        assert_eq!(ls.iter().filter(|&&l| g.perm(l).tapped).count(), need, "{taxer}");
    }
}

#[test]
fn free_cast_is_a_cast() {
    // cast triggers fire: Aetherflux Reservoir gains 1 life per spell cast this turn (instants and sorceries)
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    perm(&mut g, P0, "Aetherflux Reservoir");
    let life = g.player(P0).life;
    let c = top(&mut g, P0, "Reforge the Soul");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).gy.contains(&c), "cast and resolved");
    assert_eq!(g.player(P0).life, life + 1, "the cast trigger fired");
    assert!(g.player(P0).cast_names.contains(&c));
}

#[test]
fn free_cast_can_be_countered() {
    // the table's counter decision is a roll (`wants_counter`), so look over seeds: some roll counters it, and either way
    // the spell ends on the battlefield or in the graveyard, never in hand
    let mut countered = 0;
    for seed in 1..=40u64 {
        let mut g = table_with(&["jin_gitaxias_retired", "seph", "cloud"], seed, 40);
        perm(&mut g, P0, MM);
        lands(&mut g, P1, "Island", 2, false);
        let ctr = take(&mut g, P1, "Counterspell");
        g.player_mut(P1).hand.push(ctr);
        let c = top(&mut g, P0, "Portal to Phyrexia");
        zones::draw(&mut g, P0, 1, true).unwrap();
        assert!(!g.player(P0).hand.contains(&c));
        if g.player(P0).gy.contains(&c) {
            countered += 1;
            assert!(g.player(P1).gy.contains(&ctr), "seed {seed}: the Counterspell was cast");
            assert!(!on_bf(&g, P0, "Portal to Phyrexia"));
        } else {
            assert!(on_bf(&g, P0, "Portal to Phyrexia"), "seed {seed}");
        }
    }
    assert!(countered > 0, "a free cast is a spell: the table can counter it");
}

#[test]
fn declined_window_not_reoffered_in_main() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    lands(&mut g, P0, "Mountain", 2, false);
    // five cards in hand: Reforge the Soul is declined at the window, and its own {1}{R} miracle is gone with it
    hand(&mut g, P0, &["Island", "Island", "Island", "Island"]);
    let c = top(&mut g, P0, "Reforge the Soul");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&c));
    assert!(g.player(P0).miracle.is_none());
    assert!(partials::miracle_options(&mut g, P0, Some(false)).unwrap().is_empty());
    assert_eq!(cost_of(&g, P0, c), (3, "RR".to_string()), "its cost is the printed one again");
}

#[test]
fn grant_is_controllers_only() {
    // an opponent's Molecule Man gives us nothing
    let mut g = mm_table();
    perm(&mut g, P1, MM);
    let c = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&c));
    // and it is the controller who gets it, not the owner: stolen, it grants us the miracle
    let mm = named(&g, P1, MM)[0];
    assert!(control::gain_control(&mut g, P0, mm, Duration::Permanent));
    next_turn(&mut g, P0);
    let d = top(&mut g, P0, "Mana Vault");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Mana Vault"), "the thief controls it");
    assert!(!g.player(P0).hand.contains(&d));
    // while P1, its owner, no longer has the grant
    next_turn(&mut g, P1);
    let e = top(&mut g, P1, "Sol Ring");
    zones::draw(&mut g, P1, 1, true).unwrap();
    assert!(g.player(P1).hand.contains(&e));
}

#[test]
fn reforge_the_soul_costs_zero_with_mm() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    let c = top(&mut g, P0, "Reforge the Soul");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(!g.player(P0).hand.contains(&c), "cast for {{0}} (no mana, no lands)");
    assert!(g.player(P0).gy.contains(&c));
    assert_eq!(g.player(P0).hand.len(), 7, "the wheel gave seven");
}

#[test]
fn karn_floating_mana_untouched() {
    let mut g = mm_table();
    perm(&mut g, P0, "Karn, Legacy Reforged");
    perm(&mut g, P0, MM);
    g.player_mut(P0).mana.set_art(3);
    let c = top(&mut g, P0, "Thalia, Guardian of Thraben"); // a nonartifact creature spell: Karn's mana can't pay for it
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Thalia, Guardian of Thraben"), "{:?}", g.player(P0).hand);
    assert!(!g.player(P0).hand.contains(&c));
    assert_eq!(g.player(P0).mana.art(), 3, "the free cast spent none of Karn's mana");
}

#[test]
fn scroll_rack_stages_bomb_then_free_cast() {
    let mut g = mm_table();
    perm(&mut g, P0, MM);
    lands(&mut g, P0, "Mountain", 1, false);
    perm(&mut g, P0, "Scroll Rack");
    g.perm_mut(named(&g, P0, "Scroll Rack")[0]).sick = false;
    let bomb = take(&mut g, P0, "Blightsteel Colossus");
    g.player_mut(P0).hand.push(bomb);
    let junk = top(&mut g, P0, "Island");
    // upkeep: Scroll Rack puts the stuck bomb on top (Yuriko's mode, while Molecule Man is out) ...
    sim_core::engine::hooks::fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
    assert_eq!(g.player(P0).library.last(), Some(&bomb), "the biggest card is on top");
    assert!(g.player(P0).hand.contains(&junk));
    // ... and the draw step reveals it: cast for {0}
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on_bf(&g, P0, "Blightsteel Colossus"), "{:?}", g.player(P0).hand);
}

#[test]
fn scroll_rack_without_molecule_man_keeps_its_old_mode() {
    // no Molecule Man and no Yuriko mode: the bomb is not staged on top
    let mut g = mm_table();
    lands(&mut g, P0, "Mountain", 1, false);
    perm(&mut g, P0, "Scroll Rack");
    let bomb = take(&mut g, P0, "Blightsteel Colossus");
    g.player_mut(P0).hand.push(bomb);
    // a library whose top cards are wanted no more than the bomb, so the old mode's swap rule (which puts the least wanted
    // hand card on top when the top cards are wanted more) does not depend on the deck list's shuffle
    let want = |g: &Game, c| sim_core::ai::topdeck::desire(g, P0, c);
    let dud = g
        .player(P0)
        .library
        .iter()
        .copied()
        .filter(|&c| !g.db.get(c).land)
        .min_by(|&a, &b| want(&g, a).partial_cmp(&want(&g, b)).unwrap())
        .unwrap();
    assert!(want(&g, dud) <= want(&g, bomb), "the least wanted card is no more wanted than the bomb");
    g.player_mut(P0).library = vec![dud; 6];
    sim_core::engine::hooks::fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P0 }).unwrap();
    assert_ne!(g.player(P0).library.last(), Some(&bomb));
}

#[test]
fn molecule_man_is_cast_by_the_ai_from_hand() {
    // its own priority: a 6-drop the AI casts once it can pay for it
    let mut g = mm_table();
    lands(&mut g, P0, "Mountain", 6, false);
    let mm = take(&mut g, P0, MM);
    g.player_mut(P0).hand.push(mm);
    let f = g.registry.get(mm).unwrap().prio.expect("a cast priority");
    let p = f(&g, P0, mm);
    assert!((40..85).contains(&p), "below Karn (85) and the mana, above nothing: {p}");
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    assert!(on_bf(&g, P0, MM), "the AI casts it: {:?}", g.player(P0).hand);
}

// ------------------------------------------------------------------ Darksteel Forge (no tags, no abilities the AI played)
#[test]
fn darksteel_forge_is_cast_when_nothing_better_is_payable() {
    let mut g = mm_table();
    lands(&mut g, P0, "Mountain", 9, false);
    let c = take(&mut g, P0, "Darksteel Forge");
    g.player_mut(P0).hand.push(c);
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    assert!(on_bf(&g, P0, "Darksteel Forge"), "{:?}", g.player(P0).hand);
    assert!(!g.player(P0).hand.contains(&c));
}

#[test]
#[ignore = "the 2026-12-20 Jin-Gitaxias rebuild removed the Darksteel Forge row (and the Forge) from the Jin-Gitaxias plan; re-pin it if the Forge row returns (open for JD)"]
fn darksteel_forge_waits_for_a_threat_and_is_worth_more_with_karn_out() {
    use sim_core::ai::decks::deck_prio_f;
    let mut g = mm_table();
    let c = take(&mut g, P0, "Darksteel Forge");
    g.player_mut(P0).hand.push(c);
    let without = deck_prio_f(&g, P0, c);
    assert!(without > 0.0 && without < 60.0, "castable, but below the threats: {without}");
    let karn = perm(&mut g, P0, "Karn, Legacy Reforged");
    g.perm_mut(karn).is_cmd = true; // the plan's `commander-out` row (data/plans/jin_gitaxias_retired.toml) reads the commander flag
    let with = deck_prio_f(&g, P0, c);
    assert!(with > without && with < 60.0, "{with} vs {without}");
}

// ------------------------------------------------------------------ a real turn
#[test]
fn a_whole_turn_draw_step_casts_the_top_card_for_free() {
    let mut g = mm_table();
    g.log = Some(vec![]);
    perm(&mut g, P0, MM);
    next_turn(&mut g, P0);
    top(&mut g, P0, "Mana Vault"); // {1}: no land to pay it with
    sim_core::engine::turn::take_turn(&mut g, P0).unwrap();
    assert!(on_bf(&g, P0, "Mana Vault"), "the draw step's card was cast for {{0}}");
    let log = g.log.clone().unwrap().join("\n");
    assert!(log.contains("for its miracle cost {0} (Molecule Man)"), "{log}");
}
