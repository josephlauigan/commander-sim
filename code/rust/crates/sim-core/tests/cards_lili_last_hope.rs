//! Liliana, the Last Hope (impls/lili_last_hope.rs; the `marchesa` deck): the +1 (-2/-1 until your next turn), the -2 (mill
//! two, then return a creature card) and the -7 emblem, the AI's use of them and a person's. Each expectation follows the
//! Oracle text (data/scryfall_cache.json), not the simulator: "+1: Up to one target creature gets -2/-1 until your next
//! turn. -2: Mill two cards, then you may return a creature card from your graveyard to your hand. -7: You get an emblem
//! with 'At the beginning of your end step, create X 2/2 black Zombie creature tokens, where X is two plus the number of
//! Zombies you control.'" The AI's numbers are PROVISIONAL; the tests pin the rules.
mod play_common;
use play_common::*;
use sim_core::ai::act::perform;
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::{life, turn, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::human::human::{AbilityKind, abilities_of};
use sim_core::impls::lili_last_hope as lh;
use sim_core::state::Step;

const LH: &str = "Liliana, the Last Hope";
const LILI: &str = "Liliana the Repentant";

fn board() -> Game {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn opts(g: &mut Game, l: PermId) -> Vec<Opt> {
    let cd = g.perm(l).cd.unwrap();
    let f = g.registry.get(cd).unwrap().options.expect("an options hook");
    f(g, l, P0, Some(false)).unwrap()
}

fn arg_of(o: &Opt) -> i64 {
    match &o.act {
        Some(Action::Ability { arg, .. }) => *arg,
        other => panic!("not a walker ability: {other:?}"),
    }
}

fn offered(g: &mut Game, l: PermId) -> Vec<i64> {
    opts(g, l).iter().map(arg_of).collect()
}

/// the AI uses loyalty ability `i` (0: +1, 1: -2, 2: -7)
fn ai_uses(g: &mut Game, l: PermId, i: i64) {
    let o = opts(g, l);
    let found = o.iter().find(|o| arg_of(o) == i);
    assert!(
        found.is_some(),
        "ability {i} is not offered: {:?}",
        o.iter().map(|x| (&x.label, x.utility)).collect::<Vec<_>>()
    );
    assert!(perform(g, P0, found.unwrap().act.as_ref().unwrap()).unwrap());
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

fn in_hand(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).hand.iter().any(|&c| &*g.db.get(c).name == name)
}

/// put the named cards on top of p's library, the last one named on top
fn stack_top(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names {
        let c = take(g, p, n);
        g.player_mut(p).library.push(c);
    }
}

fn to_gy(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names {
        let c = take(g, p, n);
        g.player_mut(p).gy.push(c);
    }
}

fn zombie_tokens(g: &mut Game, p: PlayerId, n: u32) {
    let spec = zones::Tokens { sick: false, types: vec!["zombie"], tgh: Some(2), ..zones::Tokens::new(n, 2) };
    zones::make_tokens(g, p, spec).unwrap();
}

fn zombies(g: &Game, p: PlayerId) -> usize {
    lh::zombies(g, p)
}

fn bf_names(g: &Game, p: PlayerId, name: &str) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).name == name).count()
}

// ================================================================== +1
#[test]
fn plus_shrinks_until_casters_next_turn() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    assert_eq!(g.perm(l).loyalty, Some(3));
    let t = perm(&mut g, P1, "Serra Angel"); // 4/4
    ai_uses(&mut g, l, 0);
    assert_eq!((epow(&g, t), etgh(&g, t)), (2, 3), "-2/-1");
    assert_eq!(g.perm(l).loyalty, Some(4));
    // the rest of the caster's turn and every opponent's turn: still shrunk
    g.player_mut(P1).turns += 1;
    assert_eq!((epow(&g, t), etgh(&g, t)), (2, 3), "through the opponents' turns");
    // as the caster's next turn begins (`Player::turns` goes up) it is over
    g.player_mut(P0).turns += 1;
    assert_eq!((epow(&g, t), etgh(&g, t)), (4, 4), "until your next turn");
}

#[test]
fn two_activations_in_two_turns_stack_until_each_ends() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let t = perm(&mut g, P1, "Grave Titan"); // 6/6
    ai_uses(&mut g, l, 0);
    // her next turn begins, she +1s again: only the new one holds
    g.player_mut(P0).turns += 1;
    g.perm_mut(l).loyalty_used = None;
    assert_eq!((epow(&g, t), etgh(&g, t)), (6, 6));
    ai_uses(&mut g, l, 0);
    assert_eq!((epow(&g, t), etgh(&g, t)), (4, 5));
    // two Lilianas on the same turn add up
    lh::pt_until_next_turn(&mut g, P0, t, -2, -1);
    assert_eq!((epow(&g, t), etgh(&g, t)), (2, 4));
}

#[test]
fn plus_kills_toughness_one_even_indestructible() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let small = token(&mut g, P1, 1); // 1/1
    ai_uses(&mut g, l, 0);
    assert!(!g.perm(small).on_bf, "a 1/1 gets -2/-1: toughness 0, state-based");

    // indestructible does not help against toughness 0 (it is not destruction)
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let t = token(&mut g, P1, 2);
    g.perm_mut(t).tgh = 1;
    g.perm_mut(t).eot_kw.push("indestructible");
    assert!(sim_core::dsl::has_kw(&g, t, "indestructible"));
    ai_uses(&mut g, l, 0);
    assert!(!g.perm(t).on_bf, "an indestructible 2/1 dies to toughness 0");
    assert_eq!(g.perm(l).loyalty, Some(4));
}

#[test]
fn plus_without_target_adds_loyalty() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let mine = perm(&mut g, P0, "Serra Angel");
    assert_eq!(offered(&mut g, l), [0], "an empty opposing board: only the +1");
    ai_uses(&mut g, l, 0);
    assert_eq!(g.perm(l).loyalty, Some(4), "the loyalty counter is added with no target");
    assert_eq!((epow(&g, mine), etgh(&g, mine)), (4, 4), "never aimed at the AI's own creature");
}

#[test]
fn plus_skips_hexproof_and_protection_and_pays_ward() {
    // hexproof: never picked, even when the -1 would kill it
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let hex = perm(&mut g, P1, "Sylvan Caryatid"); // hexproof
    g.perm_mut(hex).tgh = 1;
    ai_uses(&mut g, l, 0);
    assert!(g.perm(hex).on_bf && epow(&g, hex) == 0 && etgh(&g, hex) == 1, "hexproof is not targetable");
    assert_eq!(g.perm(l).loyalty, Some(4));
    // protection from black: a 2/1 she could kill is not a legal target
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let prot = perm(&mut g, P1, "Nightwind Glider");
    let t = perm(&mut g, P1, "Serra Angel");
    ai_uses(&mut g, l, 0);
    assert!(g.perm(prot).on_bf && etgh(&g, prot) == 1, "protection from black: not targeted");
    assert_eq!(epow(&g, t), 2, "the Angel is the target instead");

    // ward {2}: the AI pays when it can
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let lands = lands(&mut g, P0, "Swamp", 2, false);
    let w = perm(&mut g, P1, "Frost Titan"); // ward {2}
    g.perm_mut(w).tgh = 1;
    ai_uses(&mut g, l, 0);
    assert!(!g.perm(w).on_bf, "the AI paid ward {{2}}");
    assert!(lands.iter().all(|&m| g.perm(m).tapped), "with the two Swamps");

    // and does not target it when it cannot
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let w = perm(&mut g, P1, "Frost Titan");
    g.perm_mut(w).tgh = 1;
    ai_uses(&mut g, l, 0);
    assert!(g.perm(w).on_bf && etgh(&g, w) == 1, "no mana for the ward: not targeted");
    assert_eq!(g.perm(l).loyalty, Some(4));
}

#[test]
fn plus_target_gone_does_nothing() {
    // the target left (bounced in response): nothing happens to any other creature, and no panic
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let gone = perm(&mut g, P1, "Serra Angel");
    let other = perm(&mut g, P1, "Grave Titan");
    sim_core::engine::removal::apply_removal(&mut g, Some(P1), gone, "bounce", None).unwrap();
    lh::plus_resolve(&mut g, P0, l, gone).unwrap();
    assert_eq!((epow(&g, other), etgh(&g, other)), (6, 6), "no other creature is shrunk");
    // gained hexproof in response: not a legal target any more
    let hex = perm(&mut g, P1, "Sylvan Caryatid");
    g.perm_mut(hex).eot_kw.push("hexproof");
    g.perm_mut(hex).tgh = 1;
    lh::plus_resolve(&mut g, P0, l, hex).unwrap();
    assert!(g.perm(hex).on_bf, "a hexproof creature is not shrunk");
}

#[test]
fn shrink_lasts_until_the_departed_casters_next_turn_would_begin() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let t = perm(&mut g, P1, "Serra Angel");
    ai_uses(&mut g, l, 0);
    assert_eq!(epow(&g, t), 2);
    life::eliminate(&mut g, P0);
    assert!(!g.player(P0).alive);
    assert_eq!((epow(&g, t), etgh(&g, t)), (2, 3), "the caster left the game, but its next turn has not begun");
    // the other seats take their turns in the round the shrink was made in (CR 800.4m): it still holds
    g.active = Some(P1);
    assert_eq!((epow(&g, t), etgh(&g, t)), (2, 3), "P1's turn, same round: the caster's next turn has not begun");
    // the next round begins (`round` moves on first) but no turn has: the end-of-turn window ahead of seat 0
    g.round += 1;
    assert_eq!((epow(&g, t), etgh(&g, t)), (2, 3), "the window before the caster's would-be turn: it still holds");
    // the next round reaches the caster's seat (P0 is first): the turn that would have begun now
    g.active = Some(P0);
    g.turn_round = g.round;
    assert_eq!((epow(&g, t), etgh(&g, t)), (4, 4), "the caster's next turn would have begun: the effect is over");
}

#[test]
fn shrink_by_a_caster_at_seat_one_lasts_until_its_seat_comes_round_again() {
    let mut g = table(&["emet_selch_retired", "sheoldred", "gix"]);
    g.step = Step::Main1;
    let t = perm(&mut g, P0, "Serra Angel");
    lh::pt_until_next_turn(&mut g, P1, t, -2, -1);
    assert_eq!((epow(&g, t), etgh(&g, t)), (2, 3));
    life::eliminate(&mut g, P1);
    assert!(!g.player(P1).alive);
    for a in [P0, P1, P2] {
        g.active = Some(a);
        assert_eq!((epow(&g, t), etgh(&g, t)), (2, 3), "round 1, {a:?}'s turn: P1's next turn has not begun");
    }
    // round 2 begins: the window ahead of P0's turn (P2's turn is the last one begun), the shrink still holds
    g.round += 1;
    assert_eq!((epow(&g, t), etgh(&g, t)), (2, 3), "round 2, the window before P0's turn");
    // P0 (before the caster's seat) takes its turn, the shrink still holds
    g.active = Some(P0);
    g.turn_round = g.round;
    assert_eq!((epow(&g, t), etgh(&g, t)), (2, 3), "round 2, P0's turn comes before the caster's seat");
    // round 2 reaches the caster's seat: the turn that would have begun now
    g.active = Some(P1);
    assert_eq!((epow(&g, t), etgh(&g, t)), (4, 4), "the caster's next turn would have begun: the effect is over");
}

// ================================================================== -2
#[test]
fn minus_two_mills_then_returns_best_creature() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    // the top two cards are a land and Grave Titan; the graveyard holds Mikaeus
    to_gy(&mut g, P0, &["Mikaeus, the Unhallowed"]);
    stack_top(&mut g, P0, &["Swamp", "Grave Titan"]);
    let lib = g.player(P0).library.len();
    ai_uses(&mut g, l, 1);
    assert_eq!(g.player(P0).library.len(), lib - 2, "mill two");
    assert!(in_hand(&g, P0, "Grave Titan"), "the best creature card, one just milled, goes to hand");
    assert!(in_gy(&g, P0, "Mikaeus, the Unhallowed") && in_gy(&g, P0, "Swamp"));
    assert_eq!(g.perm(l).loyalty, Some(1));
}

#[test]
fn minus_two_may_return_a_card_it_milled() {
    // a person, an empty graveyard: the card milled by this ability can be the one returned
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    stack_top(&mut g, P0, &["Swamp", "Grave Titan"]);
    let asked = person_picking(&mut g, "Grave Titan");
    assert_eq!(use_ability(&mut g, l, "mill two"), None);
    assert!(in_hand(&g, P0, "Grave Titan"));
    assert_eq!(g.perm(l).loyalty, Some(1));
    let q = asked.lock().unwrap().clone();
    assert_eq!(q.len(), 1, "one question: {q:?}");
    assert!(q[0].contains("return none"), "the person may return none: {q:?}");
}

#[test]
fn minus_two_person_may_return_none() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    stack_top(&mut g, P0, &["Swamp", "Grave Titan"]);
    person_picking(&mut g, "nothing matches"); // declines
    assert_eq!(use_ability(&mut g, l, "mill two"), None);
    assert!(!in_hand(&g, P0, "Grave Titan") && in_gy(&g, P0, "Grave Titan"));
}

#[test]
fn minus_two_declines_with_no_creature() {
    // the AI does not offer it with no creature card worth returning
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    assert!(!offered(&mut g, l).contains(&1), "an empty graveyard");
    to_gy(&mut g, P0, &["Swamp"]);
    assert!(!offered(&mut g, l).contains(&1), "no creature card");
    // a person: two lands milled and no creature card anywhere: no question, nothing returned, no panic
    stack_top(&mut g, P0, &["Swamp", "Island"]);
    let asked = person_picking(&mut g, "x");
    let hand = g.player(P0).hand.len();
    assert_eq!(use_ability(&mut g, l, "mill two"), None);
    assert!(asked.lock().unwrap().is_empty(), "nothing to choose");
    assert_eq!(g.player(P0).hand.len(), hand);
}

#[test]
fn minus_two_mill_pings_with_syr_konrad() {
    let mut g = board();
    perm(&mut g, P0, "Syr Konrad, the Grim");
    let l = perm(&mut g, P0, LH);
    to_gy(&mut g, P0, &["Mikaeus, the Unhallowed"]);
    stack_top(&mut g, P0, &["Guttersnipe", "Triskelion"]);
    let life = g.player(P1).life;
    ai_uses(&mut g, l, 1);
    assert_eq!(g.player(P1).life, life - 2, "one ping for each creature card milled");
}

#[test]
fn minus_two_at_two_loyalty_resolves_after_she_dies() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    g.perm_mut(l).loyalty = Some(2);
    to_gy(&mut g, P0, &["Grave Titan"]);
    ai_uses(&mut g, l, 1);
    assert!(!g.perm(l).on_bf, "0 loyalty: she is put into the graveyard");
    assert!(in_gy(&g, P0, LH), "in the graveyard");
    assert!(in_hand(&g, P0, "Grave Titan"), "the ability still resolves");
}

// ================================================================== -7
#[test]
fn ultimate_emblem_makes_two_plus_zombies_each_end_step() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    g.perm_mut(l).loyalty = Some(7);
    ai_uses(&mut g, l, 2);
    assert_eq!(g.player(P0).emblems.iter().filter(|&&e| e == lh::EMBLEM).count(), 1);
    assert!(!g.perm(l).on_bf, "at 0 loyalty");
    zombie_tokens(&mut g, P0, 1);
    // no tokens at an opponent's end step
    turn::end_step(&mut g, P1).unwrap();
    assert_eq!(zombies(&g, P0), 1, "only your own end step");
    // 2 + 1 Zombie = 3 tokens; the next end step counts all four
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(zombies(&g, P0), 1 + 3);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(zombies(&g, P0), 4 + 6);
    let t = g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).token).last().unwrap();
    assert_eq!((g.perm(t).pow, g.perm(t).tgh), (2, 2), "2/2 tokens");
    assert!(sim_core::engine::values::colors_of(&g, t).has('B'), "black");
}

#[test]
fn two_emblems_each_count_the_tokens_of_the_other() {
    let mut g = board();
    g.player_mut(P0).emblems.push(lh::EMBLEM);
    g.player_mut(P0).emblems.push(lh::EMBLEM);
    turn::end_step(&mut g, P0).unwrap();
    // the first: X = 2 (no Zombies), the second: X = 2 + 2
    assert_eq!(zombies(&g, P0), 2 + 4);
}

#[test]
fn emblem_tokens_trigger_repentant_mills() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    g.player_mut(P0).emblems.push(lh::EMBLEM);
    zombie_tokens(&mut g, P0, 1);
    let lib = g.player(P0).library.len();
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(zombies(&g, P0), 4);
    assert_eq!(g.player(P0).library.len(), lib - 6, "three tokens: three triggers of two cards");
}

#[test]
fn entering_triggers_repentant_mill() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    let c = take(&mut g, P0, LH); // (the card leaves the library as it is cast)
    let lib = g.player(P0).library.len();
    zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    assert_eq!(g.player(P0).library.len(), lib - 2, "another planeswalker entering: mill two");
}

#[test]
fn repentant_exhaust_returns_her_at_three_loyalty() {
    let mut g = board();
    let r = perm(&mut g, P0, LILI);
    lands(&mut g, P0, "Swamp", 1, false);
    lands(&mut g, P0, "Island", 5, false);
    to_gy(&mut g, P0, &[LH]);
    let cd = g.perm(r).cd.unwrap();
    let f = g.registry.get(cd).unwrap().options.expect("an options hook");
    let o = f(&mut g, r, P0, Some(false)).unwrap();
    let ex = o.iter().find(|x| x.label.contains("exhaust")).expect("the AI exhausts for Last Hope");
    assert!(perform(&mut g, P0, ex.act.as_ref().unwrap()).unwrap());
    let l = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).on_bf && g.perm(m).name == LH).expect("returned");
    assert_eq!(g.perm(l).loyalty, Some(3), "a new object enters with its printed loyalty");
    assert!(offered(&mut g, l).contains(&0), "and can activate that turn");
}

// ================================================================== the framework
#[test]
fn one_activation_per_turn_and_no_dsl_option() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let cd = g.perm(l).cd.unwrap();
    assert!(g.db.get(cd).abilities.is_empty(), "dsl = []: no compiled loyalty ability beside the card code");
    ai_uses(&mut g, l, 0);
    assert!(offered(&mut g, l).is_empty(), "one loyalty ability a turn");
}

#[test]
fn legend_rule_keeps_both_lilianas() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    perm(&mut g, P0, LH);
    life::check_state(&mut g).unwrap();
    assert_eq!(bf_names(&g, P0, LILI), 1);
    assert_eq!(bf_names(&g, P0, LH), 1, "different names: no legend-rule conflict");
}

// ================================================================== a person
/// the person uses the ability of `m` whose label contains `word`; the reason it could not, if any
fn use_ability(g: &mut Game, m: PermId, word: &str) -> Option<String> {
    let list = abilities_of(g, P0, m).unwrap();
    let all: Vec<String> = list.iter().map(|x| x.0.clone()).collect();
    let found = list.into_iter().find(|(l, _)| l.contains(word));
    assert!(found.is_some(), "{} lists no ability with {word:?}: {all:?}", g.perm(m).name);
    let AbilityKind::Extra(act) = found.unwrap().1 else { panic!("not an extra ability") };
    act(g, P0, m).unwrap()
}

/// a person at P0 who passes priority and picks the first choice containing `word` (none: declines)
fn person_picking(g: &mut Game, word: &'static str) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    let asked = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let log = asked.clone();
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        log.lock().unwrap().push(format!("{}: {:?}", r.prompt, r.choices));
        match r.choices.iter().position(|c| c.contains(word)) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    g.humans.add(P0, h);
    asked
}

#[test]
fn person_plus_asks_target_with_no_target_option() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let hex = perm(&mut g, P1, "Sylvan Caryatid");
    let fine = perm(&mut g, P1, "Serra Angel");
    let mine = perm(&mut g, P0, "Grave Titan");
    let labels: Vec<String> = abilities_of(&mut g, P0, l).unwrap().into_iter().map(|x| x.0).collect();
    assert_eq!(labels.len(), 3, "{labels:?}");
    assert!(labels[0].starts_with("+1") && labels[1].starts_with("-2") && labels[2].starts_with("-7"), "{labels:?}");
    let asked = person_picking(&mut g, "Serra Angel");
    assert_eq!(use_ability(&mut g, l, "-2/-1"), None);
    let q = asked.lock().unwrap().clone();
    assert_eq!(q.len(), 1, "the target is asked once: {q:?}");
    assert!(q[0].contains("Serra Angel") && !q[0].contains("Caryatid"), "hexproof is not offered: {q:?}");
    assert!(q[0].contains("Grave Titan"), "any creature, the person's own too: {q:?}");
    assert!(q[0].contains("no target"), "up to one: {q:?}");
    assert_eq!((epow(&g, fine), etgh(&g, fine)), (2, 3));
    assert_eq!(g.perm(l).loyalty, Some(4));
    let _ = (hex, mine);

    // "no target": the loyalty is still added and nothing is shrunk
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let fine = perm(&mut g, P1, "Serra Angel");
    person_picking(&mut g, "no target");
    assert_eq!(use_ability(&mut g, l, "-2/-1"), None);
    assert_eq!(epow(&g, fine), 4);
    assert_eq!(g.perm(l).loyalty, Some(4));
}

#[test]
fn person_plus_pays_ward_or_is_countered() {
    for pay in [false, true] {
        let mut g = board();
        let l = perm(&mut g, P0, LH);
        let w = perm(&mut g, P1, "Frost Titan"); // ward {2}, 6/6
        if pay {
            g.player_mut(P0).pool.add('B', 2);
        }
        let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                return Answer::Action(json!({"do": "pass"}));
            }
            if r.prompt.contains("ward") {
                return Answer::Yes;
            }
            r.choices.iter().position(|c| c.contains("Frost Titan")).map_or(Answer::Decline, Answer::Pick)
        }));
        g.humans.add(P0, h);
        assert_eq!(use_ability(&mut g, l, "-2/-1"), None);
        assert_eq!(epow(&g, w) == 4, pay, "ward {{2}}: {}", if pay { "paid" } else { "not paid: countered" });
        assert_eq!(g.perm(l).loyalty, Some(4), "the loyalty is paid either way");
    }
}

#[test]
fn person_minus_two_offers_return_none() {
    // see minus_two_may_return_a_card_it_milled and minus_two_person_may_return_none; here the -7 is asked nothing
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    g.perm_mut(l).loyalty = Some(7);
    let asked = person_picking(&mut g, "x");
    assert_eq!(use_ability(&mut g, l, "emblem"), None);
    assert!(asked.lock().unwrap().is_empty(), "the emblem asks nothing");
    assert!(g.player(P0).emblems.contains(&lh::EMBLEM));
    assert!(!g.perm(l).on_bf);
}
