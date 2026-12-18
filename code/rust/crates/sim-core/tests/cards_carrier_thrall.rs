//! Carrier Thrall ({2}{B} Creature - Vampire 2/1): "When this creature dies, create a 1/1 colorless Eldrazi Scion
//! creature token. It has 'Sacrifice this creature: Add {C}.'" The expected results come from that text. Card code:
//! impls/common.rs `thrall` (the `self_dies` slot); the card has no compiled ability and no `tok` tag.

mod play_common;
use play_common::*;
use sim_core::engine::mana::total_mana;
use sim_core::engine::values::{colors_of, epow, etgh};
use sim_core::engine::zones;

const THRALL: &str = "Carrier Thrall";

fn tbl() -> Game {
    table(&["emet_selch_retired", "yshtola", "sauron"])
}

fn scions(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).ttypes.contains(&"scion")).collect()
}

#[test]
fn no_scion_when_it_enters_and_no_second_path() {
    let mut g = tbl();
    let d = g.db.get(card(&g, THRALL));
    assert!(!d.tag(sim_core::tag::Tag::Tok) && d.abilities.is_empty());
    assert!(g.registry.get(card(&g, THRALL)).and_then(|i| i.self_dies).is_some());
    perm(&mut g, P0, THRALL);
    assert!(scions(&g, P0).is_empty());
    assert_eq!(g.player(P0).perms.len(), 1);
}

#[test]
fn one_one_by_one_colourless_scion_when_it_dies() {
    let mut g = tbl();
    let t = perm(&mut g, P0, THRALL);
    zones::die(&mut g, t, "destroy").unwrap();
    let s = scions(&g, P0);
    assert_eq!(s.len(), 1);
    assert_eq!((epow(&g, s[0]), etgh(&g, s[0])), (1, 1));
    assert!(colors_of(&g, s[0]).is_empty());
    assert!(g.perm(s[0]).token);
}

#[test]
fn the_scion_sacrifices_for_one_colourless_mana() {
    let mut g = tbl();
    let t = perm(&mut g, P0, THRALL);
    let before = total_mana(&g, P0, false);
    zones::die(&mut g, t, "destroy").unwrap();
    assert_eq!(total_mana(&g, P0, false), before + 1);
}

#[test]
fn another_creature_dying_makes_none() {
    let mut g = tbl();
    perm(&mut g, P0, THRALL);
    let c = perm(&mut g, P0, "Gravecrawler");
    zones::die(&mut g, c, "destroy").unwrap();
    assert!(scions(&g, P0).is_empty());
}

#[test]
fn leaving_without_dying_makes_none() {
    let mut g = tbl();
    let a = perm(&mut g, P0, THRALL);
    zones::bounce(&mut g, a).unwrap();
    let b = perm(&mut g, P0, THRALL);
    zones::exile_perm(&mut g, b).unwrap();
    assert!(scions(&g, P0).is_empty());
}

#[test]
fn an_opponents_thrall_makes_its_controller_the_scion() {
    let mut g = tbl();
    let t = perm(&mut g, P1, THRALL);
    zones::die(&mut g, t, "destroy").unwrap();
    assert_eq!((scions(&g, P1).len(), scions(&g, P0).len()), (1, 0));
}

#[test]
fn two_thralls_dying_together_make_two_scions() {
    let mut g = tbl();
    let a = perm(&mut g, P0, THRALL);
    let b = perm(&mut g, P0, THRALL);
    zones::die(&mut g, a, "destroy").unwrap();
    zones::die(&mut g, b, "destroy").unwrap();
    assert_eq!(scions(&g, P0).len(), 2);
}

#[test]
fn a_thrall_that_comes_back_makes_another_when_it_dies_again() {
    let mut g = tbl();
    perm(&mut g, P0, "Mikaeus, the Unhallowed"); // the Thrall is a non-Human: undying
    let t = perm(&mut g, P0, THRALL);
    zones::die(&mut g, t, "destroy").unwrap();
    assert_eq!(scions(&g, P0).len(), 1, "the Scion, and the Thrall returned with a counter");
    let back = perms_named(&g, P0, THRALL);
    assert_eq!(back.len(), 1);
    zones::die(&mut g, back[0], "destroy").unwrap();
    assert_eq!(scions(&g, P0).len(), 2);
    assert!(perms_named(&g, P0, THRALL).is_empty());
}
