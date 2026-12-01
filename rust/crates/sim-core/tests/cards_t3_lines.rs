//! Tier 3's combo and alternate-win lines (impls/t3_lines.rs) on hand-built positions; each expectation follows the
//! cards' Oracle text.

use sim_core::hooks::{Action, Opt};
use sim_core::ids::PlayerId;
use sim_core::impls::{combos, t3_lines};
use sim_core::state::{DataKey, Game, Val};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const AURELIA: &str = "aurelia-boros-extra-combats";
const KORVOLD: &str = "korvold-jund-sacrifice";
const MARWYN: &str = "marwyn-mono-green-elves";
const TERGRID: &str = "tergrid-mono-black-disruption";
const ATRAXA: &str = "atraxa-infect";
const MARCHESA: &str = "marchesa";

fn tbl(first: &str) -> Game {
    let others: Vec<&str> = [AURELIA, KORVOLD, MARWYN, ATRAXA].into_iter().filter(|k| *k != first).take(3).collect();
    let mut keys = vec![first];
    keys.extend(others);
    let mut g = table(&keys);
    for p in g.players.iter_mut() {
        p.cmd_in_zone = false;
        p.hand.clear();
    }
    g
}

fn idx(part: &str) -> usize {
    combos::combo_index(part).unwrap_or_else(|| panic!("no combo named like {part:?}"))
}

// ======================================================== Helm of the Host on Aurelia (the engine's line)
#[test]
fn helm_on_aurelia_makes_a_combat_per_copy() {
    // the engine's own line: each hasty copy of Aurelia attacks for the first time and adds a combat
    let mut g = tbl(AURELIA);
    let helm = perm(&mut g, P0, "Helm of the Host");
    let aurelia = perm(&mut g, P0, "Aurelia, the Warleader");
    g.perm_mut(helm).attached = Some(aurelia);
    for q in 1..4 {
        g.players[q].life = 200;
    }
    sim_core::engine::combat::combat(&mut g, P0).unwrap();
    let copies = g.player(P0).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).token).count();
    assert!(copies >= 5, "{copies} copies: one per combat, the combats keep coming");
}

// ======================================================== Chatterfang + Pitiless Plunderer
fn chatter_board(g: &mut Game) {
    perm(g, P0, "Chatterfang, Squirrel General");
    perm(g, P0, "Pitiless Plunderer");
}

#[test]
fn chatterfang_plunderer_needs_an_outlet_a_payoff_and_a_creature() {
    let mut g = tbl(KORVOLD);
    let i = idx("Chatterfang + Pitiless Plunderer");
    chatter_board(&mut g);
    perm(&mut g, P0, "Viscera Seer");
    assert!(!combos::ready(&g, P0, i), "no payoff");
    perm(&mut g, P0, "Zulaport Cutthroat");
    assert!(!combos::ready(&g, P0, i), "nothing to sacrifice first");
    token(&mut g, P0, 1);
    assert!(combos::ready(&g, P0, i), "a creature dies: Treasure, Squirrel; the Squirrel dies: again");
}

#[test]
fn goblin_bombardment_is_outlet_and_payoff() {
    let mut g = tbl(KORVOLD);
    let i = idx("Chatterfang + Pitiless Plunderer");
    chatter_board(&mut g);
    perm(&mut g, P0, "Goblin Bombardment");
    token(&mut g, P0, 1);
    assert!(combos::ready(&g, P0, i), "each Squirrel sacrificed to Bombardment deals 1 and makes the next");
}

#[test]
fn with_korvold_out_the_loop_must_kill_before_the_library_runs_out() {
    let mut g = tbl(KORVOLD);
    let i = idx("Chatterfang + Pitiless Plunderer");
    chatter_board(&mut g);
    perm(&mut g, P0, "Viscera Seer");
    perm(&mut g, P0, "Blood Artist"); // one target per death: 120 life needs 120 Squirrels, 120 draws
    token(&mut g, P0, 1);
    perm(&mut g, P0, "Korvold, Fae-Cursed King");
    let lib: Vec<_> = g.player(P0).library.iter().copied().take(60).collect();
    g.player_mut(P0).library = lib;
    assert!(!combos::ready(&g, P0, i), "Korvold's draws deck p first");
    perm(&mut g, P0, "Zulaport Cutthroat"); // each opponent too: 40 Squirrels
    assert!(combos::ready(&g, P0, i), "Zulaport + Blood Artist kill in 40 draws");
}

#[test]
fn with_korvold_out_the_skeleton_loop_draws_two_a_pass() {
    let mut g = tbl(KORVOLD);
    let i = idx("Reassembling Skeleton / Gravecrawler + Pitiless Plunderer");
    for n in ["Pitiless Plunderer", "Reassembling Skeleton", "Phyrexian Altar", "Zulaport Cutthroat", "Blood Artist"] {
        perm(&mut g, P0, n);
    }
    assert!(combos::ready(&g, P0, i), "no Korvold: the loop is free");
    perm(&mut g, P0, "Korvold, Fae-Cursed King");
    sim_core::engine::stack::flush_triggers(&mut g).unwrap(); // its enter trigger sacrifices a permanent
    for n in ["Reassembling Skeleton", "Phyrexian Altar", "Zulaport Cutthroat", "Blood Artist", "Pitiless Plunderer"] {
        if !g.player(P0).perms.iter().any(|&m| g.perm(m).on_bf && &*g.perm(m).name == n) {
            perm(&mut g, P0, n);
        }
    }
    for q in 1..4 {
        g.players[q].life = 40;
    }
    // three opponents at 40: Zulaport + Blood Artist kill in 30 deaths; the Skeleton and its Treasure are 2 draws each
    let top = g.player(P0).library[0];
    g.player_mut(P0).library = vec![top; 50];
    assert!(!combos::ready(&g, P0, i), "60 draws from a 50-card library deck p first");
    g.player_mut(P0).library = vec![top; 70];
    assert!(combos::ready(&g, P0, i), "70 cards: the loop kills first");
}

// ======================================================== Staff of Domination + a big Elf
#[test]
fn staff_and_a_five_mana_elf_with_ezuri_in_the_library() {
    let mut g = tbl(MARWYN);
    let i = idx("Staff of Domination + an Elf");
    perm(&mut g, P0, "Staff of Domination");
    perm(&mut g, P0, "Priest of Titania");
    for n in ["Llanowar Elves", "Elvish Mystic", "Fyndhorn Elves"] {
        perm(&mut g, P0, n);
    }
    // four Elves on the battlefield (the Atraxa, Korvold and Aurelia seats have none out): Priest taps for 4
    assert!(!combos::ready(&g, P0, i), "Priest taps for four: {{3}} + {{1}} eats it all");
    perm(&mut g, P0, "Elvish Visionary");
    let ezuri_in_lib = g.player(P0).library.iter().any(|&c| &*g.db.get(c).name == "Ezuri, Renegade Leader");
    assert!(ezuri_in_lib);
    assert!(combos::ready(&g, P0, i), "five Elves: unbounded mana, the Staff draws Ezuri");
    g.player_mut(P0).library.clear();
    assert!(!combos::ready(&g, P0, i), "no finisher left to find");
}

// ======================================================== Nim Deathmantle + Ashnod's Altar + Marionette Apprentice
const P1: PlayerId = PlayerId(1);
const NIM_LINE: &str = "Nim Deathmantle + Ashnod's Altar + Marionette Apprentice";

fn nim_table() -> Game {
    let mut g = table(&[MARCHESA, KORVOLD, MARWYN, ATRAXA]);
    for p in g.players.iter_mut() {
        p.cmd_in_zone = false;
        p.hand.clear();
    }
    g
}

/// the three pieces on P0's side, no lands
fn nim_pieces(g: &mut Game) -> sim_core::ids::PermId {
    perm(g, P0, "Nim Deathmantle");
    perm(g, P0, "Ashnod's Altar");
    perm(g, P0, "Marionette Apprentice")
}

/// Marionette's fabricate made a Servo: it is a second creature, so it would start the line without mana. Remove it.
fn no_servo(g: &mut Game) {
    for m in g.player(P0).perms.clone() {
        if g.perm(m).token {
            g.perm_mut(m).on_bf = false;
        }
    }
    let keep: Vec<_> = g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).on_bf).collect();
    g.player_mut(P0).perms = keep;
}

#[test]
fn nim_altar_marionette_is_ready_with_two_mana() {
    let mut g = nim_table();
    let i = idx(NIM_LINE);
    nim_pieces(&mut g);
    no_servo(&mut g);
    assert!(!combos::ready(&g, P0, i), "no {{C}}{{C}} to start and nothing else to sacrifice");
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(!combos::ready(&g, P0, i), "one mana is not enough");
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(combos::ready(&g, P0, i), "{{2}} starts it: the loop pays for itself");
}

#[test]
fn a_spare_creature_starts_it_without_mana() {
    let mut g = nim_table();
    let i = idx(NIM_LINE);
    nim_pieces(&mut g);
    no_servo(&mut g);
    assert!(!combos::ready(&g, P0, i));
    perm(&mut g, P0, "Burglar Rat");
    assert!(combos::ready(&g, P0, i), "the Rat to the Altar is {{C}}{{C}}");
}

#[test]
fn each_missing_piece_stops_the_nim_line() {
    let i = idx(NIM_LINE);
    for skip in ["Nim Deathmantle", "Ashnod's Altar", "Marionette Apprentice"] {
        let mut g = nim_table();
        lands(&mut g, P0, "Swamp", 4, false);
        for n in ["Nim Deathmantle", "Ashnod's Altar", "Marionette Apprentice"] {
            if n != skip {
                perm(&mut g, P0, n);
            }
        }
        assert!(!combos::ready(&g, P0, i), "no {skip}");
        perm(&mut g, P0, skip);
        assert!(combos::ready(&g, P0, i), "with {skip}");
    }
}

#[test]
fn elesh_norn_hushbringer_rest_in_peace_and_flute_stop_it() {
    let i = idx(NIM_LINE);
    for blocker in ["Elesh Norn, Mother of Machines", "Hushbringer", "Rest in Peace", "Disruptor Flute"] {
        let mut g = nim_table();
        lands(&mut g, P0, "Swamp", 4, false);
        nim_pieces(&mut g);
        assert!(combos::ready(&g, P0, i), "before {blocker}");
        let b = perm(&mut g, P1, blocker);
        if blocker == "Disruptor Flute" {
            // activated abilities of the named source can't be activated, mana abilities included
            let c = card(&g, "Ashnod's Altar");
            g.flutes.push((b, c));
        }
        assert!(!combos::ready(&g, P0, i), "{blocker} stops it");
    }
}

#[test]
fn a_needle_on_the_altar_and_a_flute_on_another_card_do_not_stop_it() {
    let mut g = nim_table();
    let i = idx(NIM_LINE);
    lands(&mut g, P0, "Swamp", 4, false);
    nim_pieces(&mut g);
    // Pithing Needle: "unless they're mana abilities": the Altar's {C}{C} is one, so the loop runs
    let n = perm(&mut g, P1, "Pithing Needle");
    let c = card(&g, "Ashnod's Altar");
    g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
    assert!(combos::ready(&g, P0, i), "a Needle cannot stop a mana ability");
    // a Flute naming an unrelated card
    let f = perm(&mut g, P1, "Disruptor Flute");
    let other = card(&g, "Goblin Bombardment");
    g.flutes.push((f, other));
    assert!(combos::ready(&g, P0, i), "a Flute naming another card");
}

#[test]
fn a_stolen_marionette_does_not_loop() {
    let mut g = nim_table();
    let i = idx(NIM_LINE);
    lands(&mut g, P0, "Swamp", 4, false);
    let mar = nim_pieces(&mut g);
    assert!(combos::ready(&g, P0, i));
    g.perm_mut(mar).orig = P1; // it would go to P1's graveyard: Nim sees only P0's
    assert!(!combos::ready(&g, P0, i));
}

#[test]
fn a_token_copy_of_marionette_does_not_loop() {
    // Nim returns only a nontoken creature: a token Marionette dies and is gone
    let mut g = nim_table();
    let i = idx(NIM_LINE);
    lands(&mut g, P0, "Swamp", 4, false);
    let mar = nim_pieces(&mut g);
    assert!(combos::ready(&g, P0, i));
    g.perm_mut(mar).token = true;
    assert!(!combos::ready(&g, P0, i));
}

#[test]
fn an_opponents_dauthi_voidwalker_stops_the_nim_line_but_your_own_does_not() {
    // an opponent's Dauthi exiles Marionette instead of putting it into the graveyard; your own Dauthi only affects cards
    // going to opponents' graveyards
    let mut g = nim_table();
    let i = idx(NIM_LINE);
    lands(&mut g, P0, "Swamp", 4, false);
    nim_pieces(&mut g);
    perm(&mut g, P0, "Dauthi Voidwalker");
    assert!(combos::ready(&g, P0, i), "your own Dauthi is harmless");
    let theirs = perm(&mut g, P1, "Dauthi Voidwalker");
    assert!(!combos::ready(&g, P0, i), "an opponent's Dauthi exiles Marionette");
    g.perm_mut(theirs).phased = true;
    assert!(combos::ready(&g, P0, i), "a phased-out Dauthi does nothing");
}

#[test]
fn the_nim_line_is_offered_to_a_deck_with_no_hand_ai_and_wins() {
    let mut g = nim_table();
    let i = idx(NIM_LINE);
    lands(&mut g, P0, "Swamp", 2, false);
    nim_pieces(&mut g);
    let opts = combos::combo_options(&mut g, P0, 0.0, Some(false)).unwrap();
    assert!(opts.iter().any(|o| o.label == format!("combo: {NIM_LINE}")), "the AI line is offered");
    assert!(combos::attempt(&mut g, P0, i as i64).unwrap());
    assert!(g.over && g.winner == Some(P0), "unbounded drain: P0 wins");
}

// ======================================================== Aurelia: the Sword and Aggravated Assault
#[test]
fn aurelia_casts_and_equips_sword_of_the_animist() {
    let mut g = tbl(AURELIA);
    let sword = perm(&mut g, P0, "Sword of the Animist");
    let aurelia = perm(&mut g, P0, "Aurelia, the Warleader");
    lands(&mut g, P0, "Plains", 2, false);
    let c = g.perm(sword).cd.unwrap();
    assert!(sim_core::ai::decks::deck_prio(&g, P0, c) > 0, "the Aurelia deck casts it");
    let f = g.registry.get(c).unwrap().options.unwrap();
    let opts: Vec<Opt> = f(&mut g, sword, P0, Some(false)).unwrap();
    assert!(matches!(opts[0].act, Some(Action::Equip { target, n: 2, .. }) if target == aurelia));
    g.player_mut(P0).key = "korvold-jund-sacrifice";
    assert!(f(&mut g, sword, P0, Some(false)).unwrap().is_empty(), "the Aurelia deck's alone");
}

#[test]
fn aurelia_equips_sword_of_feast_and_famine() {
    let mut g = tbl(AURELIA);
    let sword = perm(&mut g, P0, "Sword of Feast and Famine");
    let aurelia = perm(&mut g, P0, "Aurelia, the Warleader");
    perm(&mut g, P0, "Mother of Runes");
    lands(&mut g, P0, "Plains", 2, false);
    let c = g.perm(sword).cd.unwrap();
    let f = g.registry.get(c).unwrap().options.unwrap();
    let opts: Vec<Opt> = f(&mut g, sword, P0, Some(false)).unwrap();
    assert_eq!(opts.len(), 1);
    match opts[0].act {
        Some(Action::Equip { target, n, .. }) => {
            assert_eq!(target, aurelia, "on the flier");
            assert_eq!(n, 2);
        }
        _ => panic!("expected an equip"),
    }
    let prio = g.registry.get(c).unwrap().prio.unwrap();
    assert!(prio(&g, P0, c) > 0, "cast by the Aurelia deck");
}

#[test]
fn aggravated_assault_adds_a_combat_and_loops_with_the_sword() {
    let mut g = tbl(AURELIA);
    perm(&mut g, P0, "Aggravated Assault");
    let aurelia = perm(&mut g, P0, "Aurelia, the Warleader");
    perm(&mut g, P0, "Hero of Bladehold");
    lands(&mut g, P0, "Mountain", 2, false);
    lands(&mut g, P0, "Plains", 3, false);
    assert!(t3_lines::assault_again(&mut g, P0, 2, &[]).unwrap(), "seven power, five mana: one more combat");
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "{{3}}{{R}}{{R}} paid");
    for l in g.player(P0).lands.clone() {
        g.perm_mut(l).tapped = false;
    }
    assert!(!t3_lines::assault_again(&mut g, P0, 3, &[]).unwrap(), "no Sword hit: once a turn");
    let sword = perm(&mut g, P0, "Sword of Feast and Famine");
    g.perm_mut(sword).attached = Some(aurelia);
    assert!(t3_lines::assault_again(&mut g, P0, 3, &[aurelia]).unwrap(), "the Sword connected: again");
    assert!(!t3_lines::assault_again(&mut g, P0, 4, &[aurelia]).unwrap(), "no mana left");
}

#[test]
fn assault_is_the_aurelia_decks_alone() {
    let mut g = tbl(KORVOLD);
    perm(&mut g, P0, "Aggravated Assault");
    lands(&mut g, P0, "Mountain", 5, false);
    token(&mut g, P0, 8);
    assert!(!t3_lines::assault_again(&mut g, P0, 1, &[]).unwrap());
}

// ======================================================== Tergrid: Torment of Hailfire
#[test]
fn tergrid_casts_torment_of_hailfire_for_the_kill() {
    let mut g = table(&[TERGRID, KORVOLD, MARWYN, ATRAXA]);
    for p in g.players.iter_mut() {
        p.cmd_in_zone = false;
        p.hand.clear();
    }
    let t = hand(&mut g, P0, &["Torment of Hailfire"])[0];
    lands(&mut g, P0, "Swamp", 8, false);
    for q in 1..4 {
        g.players[q].life = 9;
    }
    let f = g.registry.get(t).unwrap().hand_options.unwrap();
    let opts = f(&mut g, t, P0, Some(false)).unwrap();
    assert_eq!(opts.len(), 1, "X = 6: each opponent at 9 with nothing to give dies");
}
