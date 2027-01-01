//! Planar Bridge (impls/kr_bridge.rs) for the Karn, Legacy Reforged deck: the AI pays the {8} with Karn's artifact-only
//! mana, the fetched permanent is put onto the battlefield and not cast (no cast trigger), and the AI's choice of card
//! in the situations the module's list names. A person's option is in `practice_planar_bridge.rs`.

use sim_core::ai::{act, brain};
use sim_core::engine::mana::total_mana;
use sim_core::engine::values::card_name;
use sim_core::hooks::{Call, Event};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::karn;
use sim_core::impls::kr_bridge::{BRIDGE, MIN_VALUE, best_fetch, bridge_go, context, fetch_value};
use sim_core::state::Game;
use sim_core::testkit::parts::{can_pay_spell, cost_of};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const KARN: &str = "Karn, Legacy Reforged";
const DEPTHS: &str = "Dark Depths";
const STAGE: &str = "Thespian's Stage";
const BLIGHT: &str = "Blightsteel Colossus";
const ANGEL: &str = "Platinum Angel";
const FORGE: &str = "Darksteel Forge";
const LATTICE: &str = "Mycosynth Lattice";
const KARN_GC: &str = "Karn, the Great Creator";
const EMRAKUL: &str = "Emrakul, the Exigent Doom";
const KOZILEK: &str = "Kozilek, Butcher of Truth";
const ULAMOG: &str = "Ulamog, the Defiler";
const WURM: &str = "Wurmcoil Engine";
const GREAVES: &str = "Lightning Greaves";

/// seat 0 plays the Karn, Legacy Reforged deck
fn tbl() -> Game {
    table(&["jin_gitaxias_retired", "kefka", "seph", "sauron"])
}

fn commander(g: &mut Game) -> PermId {
    let k = perm(g, P0, KARN);
    g.perm_mut(k).is_cmd = true;
    k
}

/// p's library is exactly these cards (what the Bridge can find)
fn library(g: &mut Game, names: &[&str]) {
    let ids: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    for &c in &ids {
        for q in 0..g.players.len() {
            g.players[q].library.retain(|&x| x != c);
        }
    }
    g.player_mut(P0).library = ids;
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> bool {
    let pl = g.player(p);
    pl.perms.iter().chain(pl.lands.iter()).any(|&m| g.perm(m).on_bf && card_name(g, m) == Some(name))
}

fn best(g: &Game, eot: bool, spare: u32) -> Option<String> {
    best_fetch(g, P0, &context(g, P0, eot, spare)).map(|(c, _)| g.db.get(c).name.to_string())
}

fn upkeep(g: &mut Game, p: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::Upkeep, Call::Player { p }).unwrap();
}

/// Karn out, the Bridge, and enough other artifacts that his upkeep mana is {8} or more; every one of them tapped, so
/// the only mana is Karn's
fn karn_board(g: &mut Game) -> PermId {
    commander(g);
    let bridge = perm(g, P0, BRIDGE);
    for n in [
        "Sol Ring",
        "Mind Stone",
        "Mana Vault",
        "Fellwar Stone",
        "Thought Vessel",
        "Everflowing Chalice",
        "Coalition Relic",
        "Grim Monolith",
    ] {
        let m = perm(g, P0, n);
        g.perm_mut(m).tapped = true;
    }
    bridge
}

// ======================================================== Karn's mana pays the {8}
#[test]
fn the_ai_pays_the_eight_with_karns_artifact_only_mana_and_the_fetched_card_enters() {
    let mut g = tbl();
    let bridge = karn_board(&mut g);
    library(&mut g, &[WURM, BLIGHT, "Sol Ring"]);
    g.active = Some(P0);
    upkeep(&mut g, P0);
    let art = g.player(P0).mana.art();
    assert_eq!(art, karn::artifacts(&g, P0), "Karn's {{C}} for each artifact");
    assert!(art >= 8, "{art}");
    assert_eq!(total_mana(&g, P0, false), art, "every source but Karn's mana is tapped");
    // it pays no nonartifact spell (Kozilek, {10}), only artifact spells and abilities ...
    let mut h = tbl();
    h.player_mut(P0).mana.add_art(12);
    let k = card(&h, KOZILEK);
    let (gn, pips) = cost_of(&h, P0, k);
    assert!(!can_pay_spell(&h, P0, k, gn, &pips, false), "artifact-only mana pays no nonartifact spell");
    let bs = card(&h, BLIGHT);
    let (gn, pips) = cost_of(&h, P0, bs);
    assert!(
        can_pay_spell(&h, P0, bs, gn, &pips, false),
        "but it pays an artifact spell (Blightsteel Colossus, {{12}})"
    );
    // ... and the AI offers the Bridge and pays for it with that mana
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    let labels: Vec<&str> = opts.iter().map(|o| o.label.as_str()).collect();
    let o = opts
        .iter()
        .find(|o| o.label.starts_with("Planar Bridge: "))
        .unwrap_or_else(|| panic!("no Bridge option in {labels:?}"));
    assert_eq!(o.label, "Planar Bridge: Wurmcoil Engine", "the best of the three: {labels:?}");
    assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert!(on_bf(&g, P0, WURM), "Wurmcoil Engine entered");
    assert!(g.perm(bridge).tapped, "{{T}} paid");
    assert_eq!(g.player(P0).mana.art(), art - 8, "the {{8}} came out of Karn's mana");
    assert_eq!(g.player(P0).library.len(), 2);
    assert!(!g.player(P0).library.contains(&card(&g, WURM)));
}

#[test]
fn the_ai_does_not_activate_without_the_eight_or_when_nothing_is_worth_it() {
    // seven mana: no
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[WURM]);
    g.active = Some(P0);
    g.player_mut(P0).mana.add_art(7);
    let ls: Vec<String> = brain::main_options(&mut g, P0, false).unwrap().iter().map(|o| o.label.clone()).collect();
    assert!(!ls.iter().any(|l| l.starts_with("Planar Bridge")), "{ls:?}");
    // eight, but only a card worth less than the threshold: no
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[FORGE, "The One Ring", "Walking Ballista"]);
    g.active = Some(P0);
    g.player_mut(P0).mana.add_art(8);
    let ls: Vec<String> = brain::main_options(&mut g, P0, false).unwrap().iter().map(|o| o.label.clone()).collect();
    assert!(!ls.iter().any(|l| l.starts_with("Planar Bridge")), "{ls:?}");
    let f = card(&g, FORGE);
    assert!(fetch_value(&g, P0, f, &context(&g, P0, false, 0)) < MIN_VALUE, "a lone Forge is not worth {{8}}");
}

// ======================================================== put onto the battlefield, not cast
#[test]
fn the_fetched_card_is_not_cast_so_no_cast_trigger_happens() {
    // Cityscape Leveler destroys a nonland permanent when it is cast: fetched, it does not
    let mut g = tbl();
    karn_board(&mut g);
    let victim = token(&mut g, P1, 3);
    library(&mut g, &["Cityscape Leveler"]);
    g.active = Some(P0);
    // the AI would not pay {8} for it (its value is under MIN_VALUE), so the fetch itself is run: the card leaves the library
    // and goes onto the battlefield as the Bridge's resolution puts it
    let c = card(&g, "Cityscape Leveler");
    g.player_mut(P0).library.retain(|&x| x != c);
    sim_core::impls::kr_bridge::put_onto_battlefield(&mut g, P0, c).unwrap();
    assert!(on_bf(&g, P0, "Cityscape Leveler"), "it entered");
    assert!(g.perm(victim).on_bf, "its cast trigger did not run");
    // Kozilek draws nothing, Ulamog's exile trigger does not happen (hand, libraries and exile are as they were)
    for name in [KOZILEK, ULAMOG, EMRAKUL] {
        let mut g = tbl();
        karn_board(&mut g);
        g.player_mut(P0).hand.clear();
        library(&mut g, &[name, "Sol Ring", "Mind Stone", "Mana Vault"]);
        if name == ULAMOG {
            // the AI fetches Ulamog only with a big card in exile
            let big = take(&mut g, P1, "Blightsteel Colossus");
            g.player_mut(P1).exile.push(big);
        }
        let lib0: Vec<usize> = g.players.iter().map(|q| q.library.len()).collect();
        let exile0: Vec<usize> = g.players.iter().map(|q| q.exile.len()).collect();
        // two of the lands are tapped: Emrakul's cast trigger would untap them
        let ls = lands(&mut g, P0, "Wastes", 2, true);
        g.player_mut(P0).mana.add_art(8);
        let bridge = g.player(P0).perms.iter().copied().find(|&m| card_name(&g, m) == Some(BRIDGE)).unwrap();
        let c = card(&g, name);
        assert!(bridge_go(&mut g, bridge, P0, c.0 as i64).unwrap());
        assert!(on_bf(&g, P0, name), "{name} entered");
        assert!(g.player(P0).hand.is_empty(), "{name}: no card drawn");
        assert!(ls.iter().all(|&l| g.perm(l).tapped), "{name}: no land untapped");
        let lib1: Vec<usize> = g.players.iter().map(|q| q.library.len()).collect();
        assert_eq!(lib1[0] + 1, lib0[0], "only the Bridge's own card left P0's library");
        assert_eq!(&lib1[1..], &lib0[1..], "{name}: no opponent's library was touched");
        let exile1: Vec<usize> = g.players.iter().map(|q| q.exile.len()).collect();
        assert_eq!(exile0, exile1, "{name}: nothing was exiled");
    }
}

#[test]
fn any_permanent_card_can_be_fetched_a_land_a_planeswalker_a_creature() {
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[STAGE, KARN_GC, EMRAKUL]);
    lands(&mut g, P0, DEPTHS, 1, false); // the AI fetches the Stage only for a Dark Depths already out
    let bridge = g.player(P0).perms.iter().copied().find(|&m| card_name(&g, m) == Some(BRIDGE)).unwrap();
    for name in [STAGE, KARN_GC, EMRAKUL] {
        g.perm_mut(bridge).tapped = false;
        g.player_mut(P0).mana.add_art(8);
        let c = card(&g, name);
        assert!(bridge_go(&mut g, bridge, P0, c.0 as i64).unwrap(), "{name}");
        assert!(on_bf(&g, P0, name), "{name} entered");
    }
    // a land comes in untapped and counts as a land; a creature comes in summoning sick
    assert!(g.player(P0).lands.iter().any(|&l| card_name(&g, l) == Some(STAGE) && !g.perm(l).tapped));
    let e = g.player(P0).perms.iter().copied().find(|&m| card_name(&g, m) == Some(EMRAKUL)).unwrap();
    assert!(g.perm(e).sick, "a creature put onto the battlefield is summoning sick");
}

// ======================================================== the AI's choice
#[test]
fn it_fetches_the_missing_half_of_dark_depths_and_thespians_stage_first() {
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[EMRAKUL, BLIGHT, DEPTHS, WURM]);
    // Stage out: Dark Depths, over everything (Blightsteel would have haste with Greaves)
    perm(&mut g, P0, GREAVES);
    lands(&mut g, P0, STAGE, 1, false);
    assert_eq!(best(&g, false, 4).as_deref(), Some(DEPTHS));
    // no Stage out or in hand: Dark Depths is never fetched
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[DEPTHS, STAGE, WURM]);
    assert_eq!(best(&g, false, 0).as_deref(), Some(WURM), "neither half is out: Wurmcoil Engine, not a half");
    // Depths out: the Stage
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[EMRAKUL, STAGE, WURM]);
    lands(&mut g, P0, DEPTHS, 1, false);
    assert_eq!(best(&g, false, 0).as_deref(), Some(STAGE));
    // the other half in hand also counts, below a half on the battlefield
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[DEPTHS, WURM]);
    hand(&mut g, P0, &[STAGE]);
    assert_eq!(best(&g, false, 0).as_deref(), Some(DEPTHS));
}

#[test]
fn blightsteel_is_fetched_with_haste_available_or_at_the_end_step_before_the_turn_else_a_finisher() {
    let lib = [BLIGHT, EMRAKUL, WURM, KOZILEK];
    // Lightning Greaves on the battlefield: Blightsteel
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &lib);
    perm(&mut g, P0, GREAVES);
    assert_eq!(best(&g, false, 0).as_deref(), Some(BLIGHT));
    // Swiftfoot Boots needs {1} left over for the equip
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &lib);
    perm(&mut g, P0, "Swiftfoot Boots");
    assert_eq!(best(&g, false, 1).as_deref(), Some(BLIGHT), "Boots and {{1}} to spare");
    assert_eq!(best(&g, false, 0).as_deref(), Some(EMRAKUL), "Boots but nothing left to equip with");
    // no haste in its own turn: Emrakul; at the end step before its turn it attacks first thing: Blightsteel
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &lib);
    assert_eq!(best(&g, false, 0).as_deref(), Some(EMRAKUL));
    assert_eq!(best(&g, true, 0).as_deref(), Some(BLIGHT));
}

#[test]
fn platinum_angel_when_the_table_threatens_to_win_else_a_finisher() {
    let lib = [ANGEL, EMRAKUL, WURM];
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &lib);
    g.player_mut(P0).life = 40;
    assert_eq!(best(&g, false, 0).as_deref(), Some(EMRAKUL), "no threat: the finisher");
    // an opposing army that outruns P0's life
    for _ in 0..3 {
        token(&mut g, P1, 12);
    }
    g.player_mut(P0).life = 8;
    assert_eq!(best(&g, false, 0).as_deref(), Some(ANGEL), "the table threatens to win");
}

#[test]
fn darksteel_forge_before_a_destroy_wipe_else_not() {
    let lib = [FORGE, WURM];
    let mut g = tbl();
    karn_board(&mut g); // nine artifacts
    library(&mut g, &lib);
    assert_eq!(best(&g, false, 0).as_deref(), Some(WURM), "no wipe in sight");
    // a destroy sweeper in an opponent's graveyard
    let w = take(&mut g, P1, "Wrath of God");
    g.player_mut(P1).gy.push(w);
    assert_eq!(best(&g, false, 0).as_deref(), Some(FORGE), "an opponent has a destroy wipe: Forge");
    // with too few artifacts there is nothing to protect
    let mut g = tbl();
    commander(&mut g);
    perm(&mut g, P0, BRIDGE);
    library(&mut g, &lib);
    let w = take(&mut g, P1, "Wrath of God");
    g.player_mut(P1).gy.push(w);
    assert_eq!(best(&g, false, 0).as_deref(), Some(WURM), "two artifacts: not worth a Forge");
}

#[test]
fn the_lock_when_the_other_half_is_out_and_ulamog_only_with_a_big_card_in_exile() {
    // Karn, the Great Creator out: Mycosynth Lattice (75) over a hasteless finisher (56)
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[EMRAKUL, LATTICE, WURM]);
    perm(&mut g, P0, KARN_GC);
    assert_eq!(best(&g, false, 0).as_deref(), Some(LATTICE));
    // and the other way round
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[EMRAKUL, KARN_GC, WURM]);
    perm(&mut g, P0, LATTICE);
    assert_eq!(best(&g, false, 0).as_deref(), Some(KARN_GC));
    // Lattice alone is not fetched
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[LATTICE, WURM]);
    assert_eq!(best(&g, false, 0).as_deref(), Some(WURM));
    // Ulamog: nothing big in exile, Emrakul; a mana value 10 card in exile, Ulamog
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[ULAMOG, EMRAKUL, WURM]);
    assert_eq!(best(&g, false, 0).as_deref(), Some(EMRAKUL), "no big card in exile: not Ulamog");
    let big = take(&mut g, P1, KOZILEK);
    g.player_mut(P1).exile.push(big);
    assert_eq!(
        best(&g, false, 0).as_deref(),
        Some(ULAMOG),
        "a mana value 10 card in exile: Ulamog's counters are large"
    );
}

#[test]
fn the_one_ring_and_walking_ballista_are_never_fetched_nor_is_a_legendary_twin() {
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &["The One Ring", "Walking Ballista"]);
    assert_eq!(best(&g, false, 0), None);
    // Karn is already out (the legend rule would take one): not fetched again
    let mut g = tbl();
    karn_board(&mut g);
    library(&mut g, &[KARN, WURM]);
    assert_eq!(best(&g, false, 0).as_deref(), Some(WURM));
}

// ======================================================== a phased-out artifact land is not counted
#[test]
fn a_phased_out_artifact_land_adds_nothing_to_karns_upkeep_mana() {
    let mut g = tbl();
    karn_board(&mut g);
    g.active = Some(P0);
    let citadel = lands(&mut g, P0, "Darksteel Citadel", 1, false)[0];
    let n = karn::artifacts(&g, P0);
    g.perm_mut(citadel).phased = true;
    assert_eq!(karn::artifacts(&g, P0), n - 1, "a phased-out land is not an artifact the player controls");
    upkeep(&mut g, P0);
    assert_eq!(g.player(P0).mana.art(), n - 1, "Karn's {{C}} for each artifact that is phased in");
}
