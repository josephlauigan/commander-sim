//! Pawn of Ulamog ({1}{B}{B} Creature - Vampire Shaman 2/2): "Whenever this creature or another nontoken creature you
//! control dies, you may create a 0/1 colorless Eldrazi Spawn creature token with 'Sacrifice this creature: Add {C}.'"
//! The expected results come from that text, not from what the engine did before. Card code: impls/common.rs `pawn`
//! (the `dies` slot); the card has no compiled ability and no `tok` tag (data/card_overrides.toml: with the tag it made
//! a Spawn as it entered as well, and `cardgen export` refuses a card that runs through two paths).

mod play_common;
use play_common::*;
use sim_core::engine::mana::total_mana;
use sim_core::engine::zones;

const PAWN: &str = "Pawn of Ulamog";

fn tbl() -> Game {
    table(&["emet_selch_retired", "yshtola", "sauron"])
}

fn spawns(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).ttypes.contains(&"spawn")).collect()
}

fn kill(g: &mut Game, m: PermId) {
    zones::die(g, m, "destroy").unwrap();
}

/// a person at P0 who answers the Spawn question `yes`
fn person(g: &mut Game, yes: bool) -> std::sync::Arc<ScriptHuman> {
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if &*r.kind == "priority" {
            Answer::Action(json!({"do":"pass"}))
        } else if r.prompt.contains("Pawn of Ulamog") {
            Answer::Pick(if yes { 0 } else { 1 })
        } else {
            Answer::Decline
        }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    h
}

#[test]
fn it_has_no_enter_path_the_tag_and_the_code_are_not_both_there() {
    let g = tbl();
    let d = g.db.get(card(&g, PAWN));
    assert!(!d.tag(sim_core::tag::Tag::Tok), "no tok tag in a deck that plays it");
    assert!(d.abilities.is_empty());
    assert!(g.registry.get(card(&g, PAWN)).and_then(|i| i.dies).is_some(), "the death trigger is card code");
}

#[test]
fn no_spawn_when_it_enters() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    assert!(spawns(&g, P0).is_empty());
    assert_eq!(g.player(P0).perms.len(), 1, "only the Pawn");
    let c = take(&mut g, P0, PAWN);
    zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap(); // a second one, as cast
    assert!(spawns(&g, P0).is_empty());
}

#[test]
fn one_spawn_when_it_dies() {
    let mut g = tbl();
    let p = perm(&mut g, P0, PAWN);
    kill(&mut g, p);
    let s = spawns(&g, P0);
    assert_eq!(s.len(), 1);
    assert_eq!((g.perm(s[0]).tgh, g.perm(s[0]).token), (1, true));
    assert_eq!(sim_core::engine::values::epow(&g, s[0]), 0, "a 0/1");
    assert!(sim_core::engine::values::colors_of(&g, s[0]).is_empty(), "colourless");
}

#[test]
fn one_spawn_when_another_nontoken_creature_you_control_dies() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let c = perm(&mut g, P0, "Gravecrawler");
    kill(&mut g, c);
    assert_eq!(spawns(&g, P0).len(), 1);
}

#[test]
fn none_for_a_token_dying() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let t = token(&mut g, P0, 1);
    kill(&mut g, t);
    assert!(spawns(&g, P0).is_empty());
}

#[test]
fn none_for_a_creature_you_do_not_control_dying() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let o = perm(&mut g, P1, "Serra Angel");
    kill(&mut g, o);
    assert!(spawns(&g, P0).is_empty() && spawns(&g, P1).is_empty());
}

#[test]
fn none_for_a_noncreature_permanent_leaving() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let r = perm(&mut g, P0, "Sol Ring");
    kill(&mut g, r);
    assert!(spawns(&g, P0).is_empty());
}

#[test]
fn a_creature_bounced_or_exiled_does_not_die() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let c = perm(&mut g, P0, "Gravecrawler");
    zones::bounce(&mut g, c).unwrap();
    let d = perm(&mut g, P0, "Gravecrawler");
    zones::exile_perm(&mut g, d).unwrap();
    assert!(spawns(&g, P0).is_empty());
}

#[test]
fn two_pawns_make_two_spawns_per_death_and_a_dying_pawn_sees_the_other() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    perm(&mut g, P0, PAWN);
    let c = perm(&mut g, P0, "Gravecrawler");
    kill(&mut g, c);
    assert_eq!(spawns(&g, P0).len(), 2, "each Pawn triggers");
    let mut g = tbl();
    let a = perm(&mut g, P0, PAWN);
    perm(&mut g, P0, PAWN);
    kill(&mut g, a);
    assert_eq!(spawns(&g, P0).len(), 2, "the dying Pawn's own trigger and the other Pawn's");
}

#[test]
fn it_is_a_may_a_person_chooses() {
    for yes in [true, false] {
        let mut g = tbl();
        perm(&mut g, P0, PAWN);
        let c = perm(&mut g, P0, "Gravecrawler");
        let h = person(&mut g, yes);
        kill(&mut g, c);
        assert_eq!(spawns(&g, P0).len(), usize::from(yes), "answered {yes}");
        assert!(h.asked().iter().any(|r| r.prompt.contains("Pawn of Ulamog")), "the person was asked");
    }
}

#[test]
fn the_ai_says_yes() {
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    let c = perm(&mut g, P0, "Gravecrawler");
    kill(&mut g, c);
    assert_eq!(spawns(&g, P0).len(), 1);
}

#[test]
fn the_spawn_sacrifices_for_one_colourless_mana() {
    let mut g = tbl();
    let p = perm(&mut g, P0, PAWN);
    let before = total_mana(&g, P0, false);
    kill(&mut g, p);
    assert_eq!(spawns(&g, P0).len(), 1);
    assert_eq!(
        total_mana(&g, P0, false),
        before + 1,
        "{{C}} from sacrificing the Spawn (a token creature: no summoning-sickness limit)"
    );
}

#[test]
fn hushbringer_stops_it() {
    // "Creatures entering the battlefield or dying don't cause abilities to trigger."
    let mut g = tbl();
    perm(&mut g, P0, PAWN);
    perm(&mut g, P1, "Hushbringer");
    let c = perm(&mut g, P0, "Gravecrawler");
    kill(&mut g, c);
    assert!(spawns(&g, P0).is_empty());
}
