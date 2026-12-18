//! Grim Servant ({3}{B} Creature - Zombie Warlock 3/2, menace): "When this creature enters, search your library for a
//! card with mana value less than or equal to your devotion to black, reveal it, put it into your hand, then shuffle.
//! You lose 3 life." The expected results come from that text and the comprehensive rules (devotion, CR 700.5), not
//! from what the engine did before: the compiled version searched for any card. Card code: impls/grim_servant.rs.

mod play_common;
use play_common::*;
use sim_core::engine::{turn, zones};
use sim_core::ids::CardId;
use sim_core::impls::grim_servant::devotion_to_black;
use std::sync::Arc;

const GS: &str = "Grim Servant";
const MARCHESA: &str = "Marchesa, the Black Rose";
const ELESH: &str = "Elesh Norn, Mother of Machines";

/// P0 plays the emet_selch deck (UB); the opponents have empty boards
fn tbl() -> Game {
    table(&["emet_selch_retired", "yshtola", "sauron"])
}

/// p's library is exactly these cards, top first
fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cs;
}

fn hand_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).hand.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn lib_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).library.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

/// a Grim Servant enters for P0 with the library set first (the board is built before this)
fn enter(g: &mut Game, lib: &[&str]) -> PermId {
    library(g, P0, lib);
    perm(g, P0, GS)
}

// ------------------------------------------------------------------ what it is
#[test]
fn it_is_a_non_human_zombie_warlock_with_menace_and_card_code_for_the_trigger() {
    let g = tbl();
    let d = g.db.get(card(&g, GS));
    assert_eq!((d.pow, d.tgh, d.cmc), (3, 2, 4));
    assert!(d.creature && d.has_subtype("zombie") && d.has_subtype("warlock") && !d.has_subtype("human"));
    assert!(d.kws.iter().any(|k| &**k == "menace"));
    assert!(d.abilities.is_empty(), "the trigger is card code: the compiled search had no mana value limit");
    assert!(g.registry.get(card(&g, GS)).and_then(|i| i.etb).is_some());
}

// ------------------------------------------------------------------ devotion
#[test]
fn its_own_black_pip_counts_once_it_is_on_the_battlefield() {
    let mut g = tbl();
    let m = enter(&mut g, &["Demonic Tutor", "Swamp"]);
    assert_eq!(devotion_to_black(&g, P0), 1, "{{3}}{{B}}: one pip");
    // devotion 1: Demonic Tutor (mana value 2) is out of reach, the land (mana value 0) is not
    assert_eq!(hand_names(&g, P0), ["Swamp"]);
    assert_eq!(lib_names(&g, P0), ["Demonic Tutor"]);
    assert!(g.perm(m).on_bf);
}

#[test]
fn mana_value_at_most_the_devotion_exactly() {
    for (extra, lib, want) in [
        ("Phyrexian Arena", vec!["Diabolic Tutor", "Black Market Connections"], Some("Black Market Connections")), // 3 vs 3, 4
        ("Phyrexian Arena", vec!["Diabolic Tutor", "Grave Titan"], None), // 4 and 6
        ("Blood Artist", vec!["Black Market Connections", "Demonic Tutor"], Some("Demonic Tutor")), // devotion 2: 2 yes, 3 no
    ] {
        let mut g = tbl();
        perm(&mut g, P0, extra);
        enter(&mut g, &lib);
        assert_eq!(hand_names(&g, P0), want.map(String::from).into_iter().collect::<Vec<_>>(), "{extra} + {lib:?}");
    }
}

#[test]
fn only_black_symbols_count_and_only_your_permanents() {
    let mut g = tbl();
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Rakdos Signet"); // {1}: the Signet's colours are in its ability, not its cost
    lands(&mut g, P0, "Island", 1, false);
    perm(&mut g, P1, "Phyrexian Arena"); // an opponent's
    perm(&mut g, P0, GS);
    assert_eq!(devotion_to_black(&g, P0), 1);
    assert_eq!(devotion_to_black(&g, P1), 2, "the opponent's Arena: {{B}}{{B}}");
}

#[test]
fn a_phyrexian_symbol_and_a_hybrid_symbol_count() {
    let mut g = tbl();
    perm(&mut g, P0, "Vault Skirge"); // {1}{B/P}
    perm(&mut g, P0, "Deathrite Shaman"); // {B/G}
    assert_eq!(devotion_to_black(&g, P0), 2);
    enter(&mut g, &["Diabolic Tutor", "Black Market Connections"]); // devotion 3: mana value 3 yes, 4 no
    assert_eq!(hand_names(&g, P0), ["Black Market Connections"]);
}

#[test]
fn a_phased_out_permanent_counts_nothing() {
    let mut g = tbl();
    let arena = perm(&mut g, P0, "Phyrexian Arena");
    perm(&mut g, P0, GS);
    assert_eq!(devotion_to_black(&g, P0), 3);
    g.perm_mut(arena).phased = true;
    assert_eq!(devotion_to_black(&g, P0), 1);
}

#[test]
fn a_permanent_that_left_counts_nothing() {
    let mut g = tbl();
    let arena = perm(&mut g, P0, "Phyrexian Arena");
    zones::die(&mut g, arena, "destroy").unwrap();
    enter(&mut g, &["Black Market Connections", "Demonic Tutor"]);
    assert_eq!(devotion_to_black(&g, P0), 1);
    assert!(hand_names(&g, P0).is_empty(), "devotion 1: neither card");
}

// ------------------------------------------------------------------ the search and the 3 life
#[test]
fn it_finds_a_card_loses_3_life_and_shuffles() {
    let mut g = tbl();
    let lib = ["Swamp", "Entomb", "Reanimate", "Sol Ring", "Skullclamp", "Vampiric Tutor", "Grave Titan", "Island"];
    let before = g.player(P0).life;
    enter(&mut g, &lib);
    assert_eq!(g.player(P0).hand.len(), 1);
    assert!(g.db.get(g.player(P0).hand[0]).cmc <= 1, "{:?}", hand_names(&g, P0));
    assert_eq!(g.player(P0).library.len(), lib.len() - 1);
    assert_eq!(g.player(P0).life, before - 3);
    assert_eq!(g.player(P0).stats.get("tutored").copied().unwrap_or(0), 1);
}

#[test]
fn nothing_found_still_shuffles_and_still_loses_3_life() {
    let mut g = tbl();
    let lib = [
        "Grave Titan",
        "Diabolic Tutor",
        "Blasphemous Act",
        "Mulldrifter",
        "Sauron, the Necromancer",
        "Triskelion",
        "Fact or Fiction",
        "Gonti, Lord of Luxury",
    ];
    let before = g.player(P0).life;
    enter(&mut g, &lib);
    assert!(g.player(P0).hand.is_empty());
    assert_eq!(g.player(P0).life, before - 3);
    let mut got = lib_names(&g, P0);
    assert_ne!(got, lib, "the library was shuffled");
    got.sort();
    let mut want: Vec<String> = lib.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(got, want, "no card left the library");
}

#[test]
fn an_empty_library_still_loses_3_life() {
    let mut g = tbl();
    let before = g.player(P0).life;
    enter(&mut g, &[]);
    assert_eq!(g.player(P0).life, before - 3);
    assert!(g.player(P0).hand.is_empty());
}

#[test]
fn the_found_card_is_revealed_in_the_log() {
    let mut g = tbl();
    g.log = Some(vec![]);
    enter(&mut g, &["Entomb"]);
    let log = g.log.clone().unwrap().join("\n");
    assert!(log.contains("reveals Entomb and puts it into their hand"), "{log}");
}

// ------------------------------------------------------------------ it triggers on every entry
#[test]
fn undying_from_mikaeus_triggers_it_again() {
    let mut g = tbl();
    perm(&mut g, P0, "Mikaeus, the Unhallowed"); // {3}{B}{B}{B}; other non-Human creatures have undying
    let before = g.player(P0).life;
    let m = enter(&mut g, &["Swamp", "Swamp", "Swamp", "Swamp"]);
    assert_eq!(hand_names(&g, P0).len(), 1);
    zones::die(&mut g, m, "destroy").unwrap();
    let back: Vec<PermId> = perms_named(&g, P0, GS);
    assert_eq!(back.len(), 1, "undying: it came back");
    assert_eq!(g.perm(back[0]).plus, 1, "with a +1/+1 counter");
    assert_eq!(hand_names(&g, P0).len(), 2, "the second entry searched again");
    assert_eq!(g.player(P0).life, before - 6);
}

#[test]
fn marchesas_return_triggers_it_again() {
    let mut g = tbl();
    perm(&mut g, P0, MARCHESA);
    let before = g.player(P0).life;
    let m = enter(&mut g, &["Swamp", "Swamp", "Swamp"]);
    g.perm_mut(m).plus = 1; // a +1/+1 counter (dethrone): Marchesa returns it
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(perms_named(&g, P0, GS).is_empty());
    turn::end_step(&mut g, P1).unwrap();
    assert_eq!(perms_named(&g, P0, GS).len(), 1, "back at the beginning of the next end step");
    assert_eq!(hand_names(&g, P0).len(), 2);
    assert_eq!(g.player(P0).life, before - 6);
}

#[test]
fn a_reanimation_triggers_it_again() {
    let mut g = tbl();
    let before = g.player(P0).life;
    let m = enter(&mut g, &["Swamp", "Swamp", "Swamp"]);
    zones::die(&mut g, m, "destroy").unwrap();
    let c = card(&g, GS);
    let gy = &mut g.player_mut(P0).gy;
    let i = gy.iter().position(|&x| x == c).expect("in the graveyard");
    gy.remove(i);
    zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap(); // Reanimate, Victimize, Delver, Deathmantle
    assert_eq!(hand_names(&g, P0).len(), 2);
    assert_eq!(g.player(P0).life, before - 6);
}

#[test]
fn a_blink_triggers_it_again() {
    let mut g = tbl();
    let before = g.player(P0).life;
    let m = enter(&mut g, &["Swamp", "Swamp", "Swamp"]);
    let back = sim_core::impls::t2::blink(&mut g, P0, m).unwrap();
    assert!(back.is_some_and(|b| g.perm(b).on_bf));
    assert_eq!(hand_names(&g, P0).len(), 2);
    assert_eq!(g.player(P0).life, before - 6);
}

// ------------------------------------------------------------------ Elesh Norn and Hushbringer
#[test]
fn an_opponents_elesh_norn_blanks_it() {
    let mut g = tbl();
    perm(&mut g, P1, ELESH);
    let before = g.player(P0).life;
    enter(&mut g, &["Swamp", "Swamp"]);
    assert!(g.perm(perms_named(&g, P0, GS)[0]).on_bf);
    assert!(g.player(P0).hand.is_empty(), "no search");
    assert_eq!(g.player(P0).life, before, "and no life loss");
    assert_eq!(g.player(P0).library.len(), 2);
}

#[test]
fn hushbringer_blanks_it_whoever_controls_it() {
    for who in [P0, P1] {
        let mut g = tbl();
        perm(&mut g, who, "Hushbringer");
        let before = g.player(P0).life;
        enter(&mut g, &["Swamp", "Swamp"]);
        assert!(g.player(P0).hand.is_empty(), "controller {who:?}");
        assert_eq!(g.player(P0).life, before);
    }
}

#[test]
fn your_own_elesh_norn_doubles_it() {
    let mut g = tbl();
    perm(&mut g, P0, ELESH);
    let before = g.player(P0).life;
    enter(&mut g, &["Swamp", "Swamp", "Swamp"]);
    assert_eq!(hand_names(&g, P0).len(), 2, "two searches");
    assert_eq!(g.player(P0).life, before - 6, "two life losses");
}

// ------------------------------------------------------------------ who searches
#[test]
fn a_person_chooses_the_card_among_those_in_reach() {
    let mut g = tbl();
    // devotion 2 (Blood Artist {1}{B} and the Servant's {B} make 2): Reanimate (1) and Demonic Tutor (2) are in reach
    perm(&mut g, P0, "Blood Artist");
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if &*r.kind == "search" {
            let i = r.choices.iter().position(|c| c.contains("Demonic Tutor")).expect("Demonic Tutor offered");
            assert!(
                r.choices.iter().all(|c| !c.contains("Grave Titan") && !c.contains("Black Market")),
                "{:?}",
                r.choices
            );
            Answer::Pick(i)
        } else if &*r.kind == "priority" {
            Answer::Action(json!({"do":"pass"}))
        } else {
            Answer::Decline
        }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    enter(&mut g, &["Reanimate", "Demonic Tutor", "Black Market Connections", "Grave Titan"]);
    assert_eq!(hand_names(&g, P0), ["Demonic Tutor"]);
}

#[test]
fn a_person_may_find_nothing_and_still_loses_3_life() {
    let mut g = tbl();
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if &*r.kind == "search" {
            Answer::Decline
        } else if &*r.kind == "priority" {
            Answer::Action(json!({"do":"pass"}))
        } else {
            Answer::Decline
        }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h);
    let before = g.player(P0).life;
    enter(&mut g, &["Reanimate", "Swamp"]);
    assert!(g.player(P0).hand.is_empty());
    assert_eq!(g.player(P0).life, before - 3);
}

// ------------------------------------------------------------------ the Marchesa deck's AI
#[test]
fn the_life_loss_line_counts_the_utility_land_in_play_without_wishing_for_it() {
    use sim_core::ai::plan_data;

    let mut g = tbl();
    let loaded = plan_data::active(&g, P0).unwrap();
    let swamp = card(&g, "Leechridden Swamp");
    let source_held = |g: &Game| {
        plan_data::line_status(loaded, g, P0)
            .into_iter()
            .find(|line| line.name == "Emet-Selch + a repeatable life-loss source")
            .unwrap()
            .groups[1]
            .held
    };
    perm(&mut g, P0, "Emet-Selch of the Third Seat");
    assert!(g.player(P0).library.contains(&swamp));
    assert_eq!(source_held(&g), 0, "a source still in the library is not held");
    assert!(!plan_data::derived_wish(&g, P0).contains(&swamp), "find spells rather than this land");
    hand(&mut g, P0, &["Leechridden Swamp"]);
    assert_eq!(source_held(&g), 0, "the utility land cannot drain from hand");
    g.player_mut(P0).hand.clear();
    lands(&mut g, P0, "Leechridden Swamp", 1, false);
    assert_eq!(source_held(&g), 1, "the land in play still completes the life-loss source group");
}

/// what the AI takes with Marchesa's real library, for several seeds
fn ai_picks(board: &[&str]) -> Vec<(String, u32)> {
    let mut out = vec![];
    for seed in 1..=12u64 {
        let mut g = table_with(&["emet_selch_retired", "yshtola", "sauron"], seed, 40);
        for b in board {
            perm(&mut g, P0, b);
        }
        perm(&mut g, P0, GS);
        let dev = devotion_to_black(&g, P0);
        assert_eq!(g.player(P0).hand.len(), 1, "seed {seed}: it found a card");
        let c = g.player(P0).hand[0];
        out.push((g.db.get(c).name.to_string(), dev));
        assert!(
            g.db.get(c).cmc <= dev,
            "seed {seed}: {} (mana value {}) vs devotion {dev}",
            g.db.get(c).name,
            g.db.get(c).cmc
        );
    }
    out
}

/// NAMED LIMIT (AI): the pick is `t1::tutor_named`'s, the plan's wished cards (the catalogued combos' missing pieces:
/// Gravecrawler with Blood Artist out) first, then `card_worth`. Reanimate, Entomb and Animate Dead have a worth of 0
/// with an empty graveyard and are not taken over Sol Ring, Demonic Tutor or a Signet.
#[test]
fn the_ai_takes_a_nonland_card_in_reach_from_the_real_deck() {
    for board in [&[][..], &["Blood Artist"][..], &["Phyrexian Arena", "Blood Artist"][..]] {
        for (name, dev) in ai_picks(board) {
            assert!(dev >= 1, "{name}");
            let g = tbl();
            assert!(!g.db.get(card(&g, &name)).land, "{name}: it takes a spell while one is in reach, not a land");
        }
    }
}
