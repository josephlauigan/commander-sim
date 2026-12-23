//! Third round on the shared-cause repairs: each class of `tests/adv_fix_shared2.rs` on further cards and lines.

use sim_core::ai::act::perform;
use sim_core::ai::brain;
use sim_core::engine::{cast, chars, combat, life, stack, zones};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::rules2;
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";

fn loose(mut g: Game) -> Game {
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g
}

fn game() -> Game {
    loose(table(&["arzakon", KRAUM]))
}

fn four() -> Game {
    loose(table(&["arzakon", KRAUM, "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"]))
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    for c in mana.chars() {
        g.player_mut(p).pool.add(c, 1);
    }
}

fn cast_now(g: &mut Game, p: PlayerId, name: &str, target: Option<PermId>) {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx { target, ..Ctx::default() }).unwrap();
    settle(g);
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).copied().filter(|&m| g.perm(m).name.contains(name)).collect()
}

fn offered(g: &mut Game, p: PlayerId, label: &str) -> Option<sim_core::hooks::Opt> {
    brain::main_options(g, p, false).unwrap().into_iter().find(|o| o.label.contains(label))
}

// ------------------------------------------------------------------ type-changing Auras

/// two such Auras: whichever leaves first, the other one's creature type stays, and the last one gives everything back
#[test]
fn stacked_type_auras_give_back_in_either_order() {
    for (first, left) in [("Kenrith's Transformation", "insect"), ("Darksteel Mutation", "elk")] {
        let mut g = game();
        let m = perm(&mut g, P, "Drannith Magistrate");
        cast_now(&mut g, Q, "Kenrith's Transformation", Some(m));
        cast_now(&mut g, Q, "Darksteel Mutation", Some(m));
        assert!(chars::has_subtype(&g, m, "insect"));
        let a = named(&g, Q, first)[0];
        zones::die(&mut g, a, "sac").unwrap();
        settle(&mut g);
        assert!(chars::has_subtype(&g, m, left) && !chars::is_human_creature(&g, m), "{first} left");
        assert!(g.perm(m).neutered);
        let other = *g.player(Q).perms.iter().find(|&&x| g.perm(x).attached == Some(m)).unwrap();
        zones::die(&mut g, other, "sac").unwrap();
        settle(&mut g);
        assert!(chars::is_human_creature(&g, m), "{first} left first");
        assert_eq!((g.perm(m).pow, g.perm(m).tgh, g.perm(m).neutered), (1, 3, false));
    }
}

#[test]
fn reprobation_leaving_gives_the_creature_back() {
    let mut g = game();
    let m = perm(&mut g, P, "Drannith Magistrate");
    cast_now(&mut g, Q, "Reprobation", Some(m));
    let a = named(&g, Q, "Reprobation")[0];
    assert!(chars::has_subtype(&g, m, "coward"));
    zones::bounce(&mut g, a).unwrap();
    settle(&mut g);
    assert!(chars::is_human_creature(&g, m) && !g.perm(m).neutered);
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (1, 3));
}

/// an Aura goes to the graveyard when the creature it changed leaves
#[test]
fn a_type_aura_falls_off_with_its_creature() {
    let mut g = game();
    let m = perm(&mut g, P, "Drannith Magistrate");
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(m));
    zones::die(&mut g, m, "destroy").unwrap();
    settle(&mut g);
    assert!(named(&g, Q, "Kenrith's Transformation").is_empty());
    assert!(g.player(Q).gy.contains(&card(&g, "Kenrith's Transformation")));
}

#[test]
fn an_elk_is_no_squirrel_for_chatterfang() {
    let mut g = game();
    perm(&mut g, P, "Chatterfang, Squirrel General");
    let spec = zones::Tokens { types: vec!["squirrel"], sick: false, ..zones::Tokens::new(1, 1) };
    let t = zones::make_tokens(&mut g, P, spec).unwrap()[0];
    assert!(rules2::squirrels(&g, P).contains(&t));
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(t));
    assert!(!rules2::squirrels(&g, P).contains(&t), "it lost its creature types");
}

// ------------------------------------------------------------------ returns and simultaneous deaths

#[test]
fn a_commander_with_persist_returns_as_a_commander() {
    let mut g = game();
    set_commander(&mut g, P, "Kitchen Finks");
    g.player_mut(P).cmd_in_zone = false;
    let f = perm(&mut g, P, "Kitchen Finks");
    g.perm_mut(f).is_cmd = true;
    zones::die(&mut g, f, "sac").unwrap();
    settle(&mut g);
    let back = named(&g, P, "Kitchen Finks");
    assert!(back.len() == 1 && g.perm(back[0]).is_cmd);
}

/// a death drain and another creature die at the same time: it sees both, whichever is handled first
#[test]
fn a_death_drain_sees_what_dies_with_it() {
    let mut bad = vec![];
    for (drain, artist_first) in
        [("Blood Artist", true), ("Blood Artist", false), ("Zulaport Cutthroat", true), ("Zulaport Cutthroat", false)]
    {
        for how in ["Damnation", "combat", "state-based"] {
            let mut g = game();
            let names = if artist_first { [drain, "Llanowar Elves"] } else { ["Llanowar Elves", drain] };
            let ms: Vec<PermId> = names.iter().map(|n| perm(&mut g, P, n)).collect();
            let l = g.player(Q).life;
            match how {
                "combat" => {
                    let (x, y) = (perm(&mut g, Q, "Grave Titan"), perm(&mut g, Q, "Grave Titan"));
                    g.perm_mut(x).sick = false;
                    g.perm_mut(y).sick = false;
                    g.active = Some(Q);
                    combat::resolve_blocks(&mut g, Q, vec![x, y], P, vec![(x, ms[0]), (y, ms[1])], &mut 0).unwrap();
                }
                "state-based" => {
                    for &m in &ms {
                        g.perm_mut(m).eot_pt.1 = -20;
                    }
                }
                _ => {
                    pool(&mut g, Q, "BBBB");
                    cast_now(&mut g, Q, how, None);
                }
            }
            settle(&mut g);
            if l - g.player(Q).life != 2 {
                bad.push(format!("{drain}, {how}, drain first {artist_first}: {}", l - g.player(Q).life));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ------------------------------------------------------------------ drains and pings aim at legal targets

#[test]
fn inferno_titan_does_not_aim_at_a_hexproof_player() {
    let mut g = four();
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    g.player_mut(Q).life = 2;
    perm(&mut g, P, "Inferno Titan");
    settle(&mut g);
    assert_eq!(g.player(Q).life, 2);
}

#[test]
fn goblin_bombardment_does_not_aim_at_a_hexproof_player() {
    let mut g = four();
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    g.player_mut(Q).life = 1;
    perm(&mut g, P, "Goblin Bombardment");
    token(&mut g, P, 1);
    for _ in 0..3 {
        let Some(o) = offered(&mut g, P, "Bombardment") else { break };
        perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        settle(&mut g);
    }
    assert_eq!(g.player(Q).life, 1);
    assert!(g.player(Q).alive && g.player(R).alive && g.player(S).alive);
}

// ------------------------------------------------------------------ Skullclamp

#[test]
fn ai_clamps_nothing_to_death_when_it_would_not_draw_two() {
    for stop in ["Narset, Parter of Veils", "Spirit of the Labyrinth"] {
        let mut g = loose(table(&["lurrus", KRAUM]));
        lands(&mut g, P, "Plains", 1, false);
        perm(&mut g, P, "Skullclamp");
        token(&mut g, P, 1);
        assert!(offered(&mut g, P, "Skullclamp").is_some(), "control");
        perm(&mut g, Q, stop);
        assert!(offered(&mut g, P, "Skullclamp").is_none(), "{stop}");
    }
}
