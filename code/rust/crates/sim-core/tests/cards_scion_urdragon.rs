//! Scion of the Ur-Dragon as the `scion` commander (impls/t6_scion.rs `urdragon_options`, routed from
//! impls/t45_urdragon.rs `scion_options`): the copy of The Ur-Dragon and of Old Gnawbone, the AI's copy and
//! reanimation-target choices, the legend-rule guard, and the decks that must not change.

use sim_core::engine::mana::cost_of;
use sim_core::hooks::Opt;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::t6_scion::{self, COPPER, GNAWBONE, SCION};
use sim_core::impls::t45_urdragon::{BRASS, UR_DRAGON};
use sim_core::state::Game;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const BAHAMUT: &str = "Summon: Bahamut";
const TIAMAT: &str = "Tiamat";
const TERROR: &str = "Terror of the Peaks";
const THUNDERMAW: &str = "Thundermaw Hellkite";

fn tbl() -> Game {
    let mut g = table(&["scion_dragons_retired", "seph"]);
    set_commander(&mut g, P0, SCION);
    let ur = card(&g, UR_DRAGON);
    g.player_mut(P0).library.push(ur);
    g.active = Some(P0);
    g
}

/// Scion on the battlefield as the commander (not summoning sick) with `mana` untapped Badlands
fn scion(g: &mut Game, mana: usize) -> PermId {
    lands(g, P0, "Badlands", mana, false);
    let s = perm(g, P0, SCION);
    g.perm_mut(s).is_cmd = true;
    let c = card(g, SCION);
    g.player_mut(P0).set_cmd_zone(c, false);
    s
}

/// p's library, exactly these cards in this order
fn set_lib(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cs;
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

/// the options the registered hook on `m`'s card gives p
fn opts_for(g: &mut Game, m: PermId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let cd = g.perm(m).cd.unwrap();
    let f = g.registry.get(cd).unwrap().options.unwrap();
    f(g, m, p, post).unwrap()
}

fn opts(g: &mut Game, s: PermId, post: Option<bool>) -> Vec<Opt> {
    opts_for(g, s, P0, post)
}

fn pairs(o: &[Opt]) -> Vec<(String, f64)> {
    o.iter().map(|x| (x.label.clone(), x.utility)).collect()
}

fn bins(o: &[Opt]) -> Vec<&Opt> {
    o.iter().filter(|x| x.label.contains("into the graveyard")).collect()
}

fn run(g: &mut Game, o: &Opt) {
    assert!(sim_core::ai::act::perform(g, P0, o.act.as_ref().unwrap()).unwrap());
}

// ------------------------------------------------------------------ the copy itself
#[test]
fn ur_dragon_copy_has_its_body_eminence_and_attack_trigger() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &[UR_DRAGON, "Plains", "Plains", "Plains", "Plains"]);
    let hk = card(&g, THUNDERMAW);
    assert_eq!(cost_of(&g, P0, hk).0, 3, "no Eminence: The Ur-Dragon is not in the command zone");
    assert!(t6_scion::activate(&mut g, s, P0, &[UR_DRAGON]).unwrap());
    assert_eq!(&*g.perm(s).name, UR_DRAGON);
    assert_eq!((g.perm(s).pow, g.perm(s).tgh), (10, 10));
    assert!(sim_core::dsl::has_kw(&g, s, "flying"));
    assert_eq!(g.perm(s).phys, Some(card(&g, SCION)));
    assert!(g.perm(s).is_cmd);
    assert_eq!(cost_of(&g, P0, hk).0, 2, "the copy has Eminence");
    // the attack trigger: draw per Dragon attacking, then a permanent card from the hand onto the battlefield
    let glory = perm(&mut g, P0, "Glorybringer");
    hand(&mut g, P0, &[GNAWBONE]);
    sim_core::engine::combat::attack_triggers(&mut g, P0, &[s, glory], P1).unwrap();
    assert_eq!(g.player(P0).hand.len(), 2, "drew 2, put Old Gnawbone onto the battlefield");
    assert!(g.player(P0).perms.iter().any(|&m| &*g.perm(m).name == GNAWBONE && g.perm(m).on_bf));
}

#[test]
fn a_dying_copy_sends_scion_to_the_command_zone() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    assert!(t6_scion::activate(&mut g, s, P0, &[UR_DRAGON]).unwrap());
    sim_core::engine::zones::die(&mut g, s, "destroy").unwrap();
    let (sc, ur) = (card(&g, SCION), card(&g, UR_DRAGON));
    assert!(g.player(P0).cmd_zone_of(sc), "Scion is the commander and is in the command zone");
    assert_eq!(g.player(P0).gy.iter().filter(|&&c| c == ur).count(), 1, "The Ur-Dragon is in the graveyard once");
    assert_ne!(g.player(P0).cmd, ur, "not in the command zone");
    assert!(!g.player(P0).exile.contains(&ur), "not in exile");
    assert!(!g.player(P0).gy.contains(&sc), "no Scion card in the graveyard");
}

#[test]
fn the_copy_ends_next_turn() {
    let mut g = tbl();
    let s = scion(&mut g, 4);
    set_lib(&mut g, P0, &[UR_DRAGON, GNAWBONE, "Plains", "Plains"]);
    let hk = card(&g, THUNDERMAW);
    assert!(t6_scion::activate(&mut g, s, P0, &[UR_DRAGON]).unwrap());
    sim_core::engine::turn::step_start(&mut g, P1).unwrap();
    assert_eq!(&*g.perm(s).name, SCION);
    assert_eq!((g.perm(s).pow, g.perm(s).tgh), (4, 4));
    assert!(g.perm(s).phys.is_none());
    assert!(!t6_scion::is_copy(&g, s));
    assert_eq!(cost_of(&g, P0, hk).0, 3);
    g.active = Some(P0);
    assert!(!opts(&mut g, s, Some(false)).is_empty(), "the hook offers a copy again");
}

#[test]
fn gnawbone_copy_makes_treasures() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &[GNAWBONE, "Plains"]);
    assert!(t6_scion::activate(&mut g, s, P0, &[GNAWBONE]).unwrap());
    assert_eq!((g.perm(s).pow, g.perm(s).tgh), (7, 7));
    let (t0, l1) = (g.player(P0).tokens_there().treasures, g.player(P1).life);
    sim_core::engine::combat::resolve_combat(&mut g, P0, &[s], P1, &[]).unwrap();
    assert_eq!(g.player(P1).life, l1 - 7);
    assert_eq!(g.player(P0).tokens_there().treasures, t0 + 7);
}

// ------------------------------------------------------------------ AI choices
#[test]
fn a_drop_in_hand_makes_it_the_ur_dragon() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    hand(&mut g, P0, &[GNAWBONE]);
    set_lib(&mut g, P0, &[UR_DRAGON, COPPER, "Plains", "Plains", "Plains", "Plains", "Plains"]);
    let o = opts(&mut g, s, Some(false));
    assert_eq!(o.len(), 1);
    assert!(o[0].label.contains(UR_DRAGON), "{}", o[0].label);
    assert!(o[0].utility > 4.0, "{}", o[0].utility);
    run(&mut g, &o[0]);
    assert_eq!(&*g.perm(s).name, UR_DRAGON);
    assert!(in_gy(&g, P0, UR_DRAGON));
}

#[test]
fn an_empty_hand_and_no_other_dragon_makes_it_the_ur_dragon() {
    // the copy list is The Ur-Dragon, Old Gnawbone and Ancient Brass Dragon: Copper and Korvold are never chosen
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &[UR_DRAGON, COPPER, "Plains", "Plains", "Plains", "Plains", "Plains"]);
    let o = opts(&mut g, s, Some(false));
    assert_eq!(o.len(), 1);
    assert!(o[0].label.contains(UR_DRAGON), "{}", o[0].label);
    assert_eq!(o[0].utility, 3.75);
}

#[test]
fn brass_is_a_copy_only_while_a_graveyard_holds_a_creature_card() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &[BRASS, "Plains", "Plains"]);
    assert!(opts(&mut g, s, Some(false)).is_empty(), "no creature card in any graveyard");
    let c = card(&g, "Llanowar Elves");
    g.player_mut(P1).gy.push(c);
    let o = opts(&mut g, s, Some(false));
    assert_eq!(o.len(), 1);
    assert!(o[0].label.contains(BRASS), "{}", o[0].label);
    assert_eq!(o[0].utility, 4.0);
    run(&mut g, &o[0]);
    assert_eq!(&*g.perm(s).name, BRASS);
    assert!(in_gy(&g, P0, BRASS));
}

#[test]
fn brass_beats_the_ur_dragon_but_not_a_second_ready_dragon() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    let c = card(&g, "Llanowar Elves");
    g.player_mut(P1).gy.push(c);
    set_lib(&mut g, P0, &[UR_DRAGON, BRASS, "Plains", "Plains"]);
    let o = opts(&mut g, s, Some(false));
    assert!(o[0].label.contains(BRASS), "{}", o[0].label); // 4.0 against the Ur-Dragon's 3.75
    perm(&mut g, P0, "Glorybringer");
    let o = opts(&mut g, s, Some(false));
    assert!(o[0].label.contains(UR_DRAGON), "{}", o[0].label); // 4.5
}

#[test]
fn brass_copy_returns_creatures_when_it_connects() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &[BRASS, "Plains"]);
    assert!(t6_scion::activate(&mut g, s, P0, &[BRASS]).unwrap());
    let elves = card(&g, "Llanowar Elves");
    g.player_mut(P1).gy.push(elves);
    let l1 = g.player(P1).life;
    sim_core::engine::combat::resolve_combat(&mut g, P0, &[s], P1, &[]).unwrap();
    assert_eq!(g.player(P1).life, l1 - 7);
    assert!(!g.player(P1).gy.contains(&elves), "the Elves left the graveyard");
    assert!(
        g.player(P0).perms.iter().any(|&m| &*g.perm(m).name == "Llanowar Elves"),
        "and came back under Scion's controller"
    );
}

#[test]
fn a_second_ready_dragon_tips_it_to_the_ur_dragon() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    perm(&mut g, P0, "Glorybringer");
    set_lib(&mut g, P0, &[UR_DRAGON, COPPER, "Plains", "Plains", "Plains", "Plains", "Plains"]);
    let o = opts(&mut g, s, Some(false));
    assert_eq!(o.len(), 1);
    assert!(o[0].label.contains(UR_DRAGON), "{}", o[0].label);
    assert_eq!(o[0].utility, 4.5);
}

#[test]
fn gnawbone_is_a_fallback_and_korvold_is_never_chosen() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    token(&mut g, P0, 5);
    set_lib(&mut g, P0, &[GNAWBONE, "Korvold, Fae-Cursed King", "Plains"]);
    let o = opts(&mut g, s, Some(false));
    assert_eq!(o.len(), 1);
    assert!(o[0].label.contains(GNAWBONE), "{}", o[0].label);
    assert!((o[0].utility - 4.0 * 12.0 / 10.5).abs() < 1e-9, "{}", o[0].utility);
    // Korvold alone, with a Treasure to feed it: not on the list
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &["Korvold, Fae-Cursed King", "Plains"]);
    g.player_mut(P0).tokens.put("Treasure", 1);
    assert!(opts(&mut g, s, Some(false)).is_empty());
}

#[test]
fn no_attack_copy_when_it_cannot_attack() {
    let lib = [UR_DRAGON, COPPER, "Plains", "Plains"];
    // summoning sick
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &lib);
    g.perm_mut(s).sick = true;
    assert!(opts(&mut g, s, Some(false)).is_empty(), "sick");
    // tapped
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &lib);
    g.perm_mut(s).tapped = true;
    assert!(opts(&mut g, s, Some(false)).is_empty(), "tapped");
    // main 2
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &lib);
    assert!(opts(&mut g, s, Some(true)).is_empty(), "main 2");
    // another player's turn
    g.active = Some(P1);
    assert!(opts(&mut g, s, Some(false)).is_empty(), "not its turn");
    // one land
    let mut g = tbl();
    let s = scion(&mut g, 1);
    set_lib(&mut g, P0, &lib);
    assert!(opts(&mut g, s, Some(false)).is_empty(), "one land");
    // already a copy
    let mut g = tbl();
    let s = scion(&mut g, 4);
    set_lib(&mut g, P0, &lib);
    assert!(t6_scion::activate(&mut g, s, P0, &[COPPER]).unwrap());
    assert!(t6_scion::urdragon_options(&mut g, s, P0, Some(false)).unwrap().is_empty(), "already a copy");
    // Rest in Peace: the fetched card would be exiled, and no copy happens
    let mut g = tbl();
    let s = scion(&mut g, 2);
    set_lib(&mut g, P0, &lib);
    perm(&mut g, P1, "Rest in Peace");
    assert!(opts(&mut g, s, Some(false)).is_empty(), "Rest in Peace");
}

#[test]
fn sick_scion_bins_a_nonlegendary_target_for_reanimate() {
    let mut g = tbl();
    let s = scion(&mut g, 3);
    g.perm_mut(s).sick = true;
    hand(&mut g, P0, &["Reanimate"]);
    set_lib(&mut g, P0, &[BAHAMUT, GNAWBONE, "Plains"]);
    g.player_mut(P0).life = 40;
    let o = opts(&mut g, s, Some(false));
    assert_eq!(o.len(), 1);
    assert!(o[0].label.contains(BAHAMUT), "{}", o[0].label);
    run(&mut g, &o[0]);
    assert!(in_gy(&g, P0, BAHAMUT));
    let m = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    assert!(m.iter().any(|x| x.label == "Reanimate -> Summon: Bahamut"), "{:?}", pairs(&m));
}

#[test]
fn legendary_targets_wait_for_the_end_step() {
    let mut g = tbl();
    let s = scion(&mut g, 3);
    hand(&mut g, P0, &["Reanimate"]);
    set_lib(&mut g, P0, &[UR_DRAGON, GNAWBONE, TIAMAT, "Plains"]);
    // in its own main phase: no bin of a legendary card (a copy to attack is another option)
    assert!(bins(&opts(&mut g, s, Some(false))).is_empty());
    g.active = Some(P1);
    let o = opts(&mut g, s, None);
    assert_eq!(o.len(), 1);
    assert!(o[0].label.contains(UR_DRAGON), "{}", o[0].label);
    assert_eq!(o[0].utility, 3.0);
    run(&mut g, &o[0]);
    sim_core::engine::turn::step_start(&mut g, P0).unwrap();
    assert!(!t6_scion::is_copy(&g, s), "the copy ended");
    let ur = card(&g, UR_DRAGON);
    assert!(sim_core::ai::decks::rean_targets(&g, P0, "reanimate").iter().any(|x| x.1 == ur));
}

#[test]
fn a_good_graveyard_target_means_no_bin() {
    let mut g = tbl();
    let s = scion(&mut g, 3);
    hand(&mut g, P0, &["Reanimate"]);
    set_lib(&mut g, P0, &[BAHAMUT, "Plains"]);
    // Bahamut is worth 8.33 here (8 plus a Mega Flare bonus for the board), so the graveyard card must be worth 7.34 or
    // more to hold it back: Gnawbone (7) would not, The Ur-Dragon (9) does
    let ur = card(&g, UR_DRAGON);
    g.player_mut(P0).gy.push(ur);
    assert!(bins(&opts(&mut g, s, Some(false))).is_empty());
    g.active = Some(P1);
    assert!(opts(&mut g, s, None).is_empty());
}

#[test]
fn tiamat_is_never_binned() {
    let mut g = tbl();
    let s = scion(&mut g, 3);
    hand(&mut g, P0, &["Reanimate"]);
    set_lib(&mut g, P0, &[TIAMAT, "Plains"]);
    assert!(opts(&mut g, s, Some(false)).is_empty());
    assert!(opts(&mut g, s, Some(true)).is_empty());
    g.active = Some(P1);
    assert!(opts(&mut g, s, None).is_empty());
}

#[test]
fn reanimate_life_filter() {
    let mut g = tbl();
    let s = scion(&mut g, 3);
    g.perm_mut(s).sick = true;
    hand(&mut g, P0, &["Reanimate"]);
    set_lib(&mut g, P0, &[BAHAMUT, TERROR, "Plains"]);
    g.player_mut(P0).life = 20;
    let o = opts(&mut g, s, Some(false));
    assert_eq!(o.len(), 1);
    assert!(o[0].label.contains(TERROR), "20 - 9 < 12 rules Bahamut out: {}", o[0].label);
}

#[test]
fn without_a_reanimation_spell_the_rivaz_branch_is_unchanged() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    perm(&mut g, P0, "Rivaz of the Claw");
    set_lib(&mut g, P0, &[COPPER, "Plains"]);
    g.active = Some(P1);
    let o = opts(&mut g, s, None);
    assert_eq!(pairs(&o), vec![("Scion of the Ur-Dragon: a Dragon into the graveyard".to_string(), 1.5)]);
}

// ------------------------------------------------------------------ the legend rule
#[test]
fn a_legendary_card_scion_copies_is_not_reanimated_or_rivaz_cast_that_turn() {
    let mut g = tbl();
    let s = scion(&mut g, 2);
    lands(&mut g, P0, "Command Tower", 12, false);
    let rv = perm(&mut g, P0, "Rivaz of the Claw");
    hand(&mut g, P0, &["Reanimate"]);
    set_lib(&mut g, P0, &[UR_DRAGON, "Plains"]);
    assert!(t6_scion::activate(&mut g, s, P0, &[UR_DRAGON]).unwrap());
    let ur = card(&g, UR_DRAGON);
    let listed = |g: &Game| sim_core::ai::decks::rean_targets(g, P0, "reanimate").iter().any(|x| x.1 == ur);
    let rivaz = |g: &mut Game| {
        opts_for(g, rv, P0, Some(true)).iter().any(|x| x.label == "Rivaz: cast The Ur-Dragon from the graveyard")
    };
    assert!(!listed(&g));
    assert!(!rivaz(&mut g));
    sim_core::engine::turn::step_start(&mut g, P1).unwrap();
    g.active = Some(P0);
    assert!(listed(&g));
    assert!(rivaz(&mut g));
}

// ------------------------------------------------------------------ other decks unchanged
#[test]
fn the_scion_retired_seat_is_unchanged() {
    let mut g = table(&[
        "scion_retired",
        "kraum-tymna-blue-breach-midrange",
        "dack-fayden-white-stax",
        "kinnan-bonder-mana-combo",
    ]);
    lands(&mut g, P0, "Badlands", 2, false);
    let s = perm(&mut g, P0, SCION);
    g.perm_mut(s).is_cmd = true;
    hand(&mut g, P0, &[GNAWBONE]);
    set_lib(&mut g, P0, &[UR_DRAGON, COPPER, "Plains"]);
    let hooked = opts(&mut g, s, Some(false));
    let direct = t6_scion::scion_options(&mut g, s, P0, Some(false)).unwrap();
    assert_eq!(pairs(&hooked), pairs(&direct));
    assert_eq!(pairs(&hooked), vec![("Scion of the Ur-Dragon: become Ancient Copper Dragon".to_string(), 4.0)]);
}

#[test]
fn the_pool_ur_dragon_deck_is_unchanged() {
    let mut g = table(&[
        "ur-dragon-five-color-dragons",
        "urza-mono-blue-artifacts",
        "kinnan-simic-mana-combo",
        "yawgmoth-mono-black-aristocrats",
    ]);
    lands(&mut g, P0, "Badlands", 3, false);
    let s = perm(&mut g, P0, SCION);
    perm(&mut g, P0, "Rivaz of the Claw");
    hand(&mut g, P0, &["Reanimate"]);
    set_lib(&mut g, P0, &[UR_DRAGON, "Plains"]);
    assert!(opts(&mut g, s, Some(false)).is_empty());
    assert!(opts(&mut g, s, Some(true)).is_empty());
    g.active = Some(P1);
    let o = opts(&mut g, s, None);
    assert_eq!(pairs(&o), vec![("Scion of the Ur-Dragon: a Dragon into the graveyard".to_string(), 1.5)]);
}

#[test]
fn another_deck_with_scion_gets_nothing() {
    let mut g = table(&["sheoldred", "seph"]);
    lands(&mut g, P0, "Badlands", 4, false);
    let s = perm(&mut g, P0, SCION);
    hand(&mut g, P0, &["Reanimate", "Entomb"]);
    set_lib(&mut g, P0, &[BAHAMUT, UR_DRAGON, "Plains"]);
    assert!(opts(&mut g, s, Some(false)).is_empty());
    assert!(opts(&mut g, s, Some(true)).is_empty());
    g.active = Some(P1);
    assert!(opts(&mut g, s, None).is_empty());
}

#[test]
fn the_clash_guard_is_inert_elsewhere() {
    let mut g = table(&["sheoldred", "seph"]);
    lands(&mut g, P0, "Badlands", 2, false);
    let s = perm(&mut g, P0, SCION);
    set_lib(&mut g, P0, &[UR_DRAGON, "Plains"]);
    assert!(t6_scion::activate(&mut g, s, P0, &[UR_DRAGON]).unwrap());
    let ur = card(&g, UR_DRAGON);
    assert!(sim_core::ai::decks::rean_targets(&g, P0, "reanimate").iter().any(|x| x.1 == ur));
}

// ------------------------------------------------------------------ smoke
#[test]
fn scion_commander_seat_plays_seeded_games() {
    // a set position that shows the activation: Scion ready to attack, {2} open, The Ur-Dragon in the library. On its own
    // turn the AI activates, and the copy is one made to attack
    let mut g = tbl();
    for p in &mut g.players {
        p.hand.clear();
    }
    scion(&mut g, 2);
    set_lib(&mut g, P0, &[UR_DRAGON, "Plains", "Plains", "Plains", "Plains", "Plains", "Plains", "Plains", "Plains"]);
    sim_core::engine::turn::take_turn(&mut g, P0).unwrap();
    let stat = |k: &str| g.player(P0).stats.iter().filter(|(n, _)| n.starts_with(k)).map(|(_, v)| *v).sum::<i64>();
    assert!(stat("scion|act|") > 0, "Scion did not activate: {:?}", g.player(P0).stats);
    assert!(stat("scion|urd|copy") > 0, "Scion did not copy to attack: {:?}", g.player(P0).stats);

    // and the seat plays seeded games to an end
    use sim_core::settings::{AiMode, Profile, Settings};
    let db = db();
    for seed in 1..=8u64 {
        let mut mine = seat_spec("scion_dragons_retired");
        mine.commander = db.id(SCION).unwrap();
        let mut cards: Vec<_> = mine.cards.to_vec();
        cards.retain(|&c| c != mine.commander);
        for n in [UR_DRAGON, "Reanimate", "Animate Dead", "Entomb"] {
            cards.push(db.id(n).unwrap());
        }
        mine.cards = cards.into();
        let mut seats = vec![mine];
        seats.extend(tier("t5").into_iter().take(3).map(seat_spec));
        let settings = std::sync::Arc::new(Settings::new(Profile::Loose, AiMode::Adaptive, 1.0));
        let mut g = sim_core::engine::turn::setup_game(db.clone(), registry(), settings, seed, &seats, false);
        sim_core::engine::turn::run_rounds(&mut g, 20);
        assert!(!g.stopped, "seed {seed} stopped");
    }
}
