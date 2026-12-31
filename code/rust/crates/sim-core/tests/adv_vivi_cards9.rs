//! Adversarial review of the ninth repair round of the Vivi branch (717aef8cd..35ea23865).
//! Every ignored test is a defect; its attribute names the cause.
use sim_core::ai::brain;
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{mana, stack, turn, zones};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{bites, card_models, doomsday};
use sim_core::state::{Ctx, Game, StackItem, StackKind, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn board() -> Game {
    let mut g = table(&["mikaeus", "cloud", "yshtola"]);
    g.round = 6;
    (g.active, g.step) = (Some(P), Step::Main1);
    g.log = Some(vec![]);
    let w = card(&g, "Wastes");
    for p in [P, Q, PlayerId(2)] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).library = vec![w; 100];
    }
    g
}

/// a person who takes the first of `words` found among a choice's labels
struct Pick(Vec<&'static str>);
impl Human for Pick {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        let labels: Vec<_> = r.choices.iter().map(ToString::to_string).collect();
        if labels.is_empty() {
            return Answer::No;
        }
        Answer::Pick(self.0.iter().find_map(|w| labels.iter().position(|s| s.contains(w))).unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

fn person(g: &mut Game, words: Vec<&'static str>) {
    g.humans.add(P, Arc::new(Pick(words)));
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && g.perm(m).cd.is_some_and(|c| &*g.db.get(c).name == name))
}

fn untapped(g: &Game, ls: &[PermId]) -> usize {
    ls.iter().filter(|&&l| !g.perm(l).tapped).count()
}

// ------------------------------------------------------------------ the Doomsday pile
/// a Doomsday pile is being played: `islands` Islands, this hand, this library (top first), 40 life
fn pile(islands: usize, hand_names: &[&str], lib_top_first: &[&str]) -> Game {
    let mut g = table_with(&["thrasios", "sauron"], 1, 40);
    g.log = Some(vec![]);
    g.active = Some(P);
    lands(&mut g, P, "Island", islands, false);
    let h: Vec<CardId> = hand_names.iter().map(|n| card(&g, n)).collect();
    let l: Vec<CardId> = lib_top_first.iter().rev().map(|n| card(&g, n)).collect();
    let pl = g.player_mut(P);
    pl.hand = h;
    pl.library = l;
    pl.gy = vec![];
    pl.stats.insert("doomsday", 1);
    g
}

fn won(g: &Game) -> bool {
    g.over && g.winner == Some(P)
}

#[test]
#[ignore = "engine audit: NEW: doomsday::cast_one takes cost_of's mana price for Gitaxian Probe, so it spends the blue mana Thassa's Oracle needs"]
fn d1_the_pile_keeps_its_blue_mana_for_the_oracle() {
    let mut g = pile(2, &["Gitaxian Probe"], &["Thassa's Oracle", "Island"]);
    doomsday::run_pile(&mut g, P).unwrap();
    assert!(won(&g), "Probe for 2 life, then Oracle for {{U}}{{U}}: {:?}", g.log);
    assert_eq!(g.player(P).life, 38);
}

#[test]
#[ignore = "engine audit: NEW: doomsday::cast_one pays cost_of's life-reduced price with pay_spell and never charges the life (Probe is free)"]
fn d2_the_pile_pays_two_life_for_a_probe_it_has_no_blue_for() {
    let mut g = pile(0, &["Gitaxian Probe"], &["Thassa's Oracle", "Island"]);
    perm(&mut g, P, "Lion's Eye Diamond");
    doomsday::run_pile(&mut g, P).unwrap();
    assert!(won(&g), "{:?}", g.log);
    assert_eq!(g.player(P).life, 38, "{:?}", g.log);
}

#[test]
#[ignore = "engine audit: NEW: the Defiler life left its cast trigger for some executors only; doomsday::cast_one (and others that pay cost_of with pay_spell) get the discount free"]
fn d3_defiler_life_is_paid_by_the_pile_too() {
    let mut g = pile(2, &["Thassa's Oracle"], &["Island", "Island", "Island"]);
    perm(&mut g, P, "Defiler of Dreams");
    doomsday::run_pile(&mut g, P).unwrap();
    assert!(won(&g), "{:?}", g.log);
    assert_eq!(g.player(P).life, 38, "{:?}", g.log);
}

// ------------------------------------------------------------------ prices
#[test]
#[ignore = "engine audit: NEW: cost_of_pipeline offers the AI Defiler life below its 15-life rule ((blue == 0 || defiler) is always true)"]
fn d4_the_ai_pays_no_defiler_life_under_fifteen() {
    let mut g = board();
    perm(&mut g, P, "Defiler of Dreams");
    lands(&mut g, P, "Island", 1, false);
    let oracle = card(&g, "Thassa's Oracle");
    g.player_mut(P).hand.push(oracle);
    g.player_mut(P).life = 12;
    assert_eq!(mana::cost_of(&g, P, oracle), (0, "UU".to_string()));
}

// ------------------------------------------------------------------ a person cancels a K'rrik payment
#[test]
#[ignore = "engine audit: NEW: card_models::bolas_flip ignores pay's false, so cancelling the K'rrik ask flips Bolas unpaid"]
fn d5_cancelling_the_payment_does_not_flip_bolas() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let bolas = perm(&mut g, P, "Nicol Bolas, the Ravager");
    g.player_mut(P).mana.add(Kind::C, 4);
    g.player_mut(P).mana.add(Kind::U, 1);
    g.player_mut(P).mana.add(Kind::R, 1);
    person(&mut g, vec!["cancel"]);
    card_models::bolas_flip(&mut g, bolas, P, 0).unwrap();
    assert!(!on_bf(&g, P, card_models::ARISEN), "{:?}", g.log);
    assert!(g.perm(bolas).on_bf);
}

#[test]
#[ignore = "engine audit: NEW: miner_crime ignores pay's false, so cancelling the K'rrik ask returns Forsaken Miner unpaid"]
fn d6_cancelling_the_payment_does_not_return_the_miner() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let miner = card(&g, "Forsaken Miner");
    g.player_mut(P).gy.push(miner);
    person(&mut g, vec!["cancel"]);
    bites::crime(&mut g, P).unwrap();
    assert!(g.player(P).gy.contains(&miner), "{:?}", g.log);
    assert_eq!(g.player(P).life, 40);
}

#[test]
#[ignore = "engine audit: NEW: erebos_draw ignores pay's false, so cancelling the K'rrik ask still draws for 2 life and no {B}"]
fn d7_cancelling_the_payment_does_not_draw_with_erebos() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    perm(&mut g, P, "Erebos, God of the Dead");
    g.player_mut(P).mana.add(Kind::C, 1);
    person(&mut g, vec!["yes", "cancel"]);
    turn::erebos_draw(&mut g, P).unwrap();
    assert!(g.player(P).hand.is_empty(), "{:?}", g.log);
    assert_eq!(g.player(P).life, 40);
}

// ------------------------------------------------------------------ mana or life: what the AI chooses
#[test]
#[ignore = "engine audit: NEW (play quality): the AI now taps its blue mana for Mental Misstep at 40 life instead of paying 2"]
fn d8_the_ai_keeps_its_island_when_it_casts_mental_misstep() {
    let mut g = table(&["thrasios", "sauron"]);
    g.log = Some(vec![]);
    (g.active, g.step) = (Some(Q), Step::Main1);
    g.player_mut(P).hand.clear();
    let misstep = hand(&mut g, P, &["Mental Misstep"])[0];
    let islands = lands(&mut g, P, "Island", 1, false);
    let ring = card(&g, "Sol Ring");
    let id = g.stack_pushes + 1;
    g.stack_pushes = id;
    g.stack.push(StackItem {
        id,
        controller: Q,
        card: Some(ring),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: "Sol Ring".to_string(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    assert!(stack::cast_counter_spell(&mut g, P, misstep, id).unwrap());
    assert_eq!((g.player(P).life, untapped(&g, &islands)), (38, 1));
}

#[test]
#[ignore = "engine audit: NEW (play quality): the AI now taps its blue mana for Gitaxian Probe at 40 life instead of paying 2"]
fn d9_the_ai_keeps_its_island_when_it_casts_probe() {
    let mut g = board();
    let islands = lands(&mut g, P, "Island", 1, false);
    let probe = card(&g, "Gitaxian Probe");
    g.player_mut(P).hand.push(probe);
    assert!(brain::do_cast_with(&mut g, P, probe, None, Ctx::default()).unwrap());
    assert_eq!((g.player(P).life, untapped(&g, &islands)), (38, 1));
}

// ------------------------------------------------------------------ permanents without abilities
#[test]
#[ignore = "engine audit: OLDER: zones::agent_for reads the Agent tag of a permanent that has lost its abilities"]
fn d10_an_opposition_agent_without_abilities_takes_no_searches() {
    let mut g = board();
    let agent = perm(&mut g, Q, "Opposition Agent");
    g.perm_mut(agent).neutered = true;
    assert_eq!(zones::agent_for(&g, P), None);
}
