//! Liliana the Repentant (impls/self_mill.rs; the `emet_selch` deck): her mill trigger and its paths, the exhaust, the AI's
//! sacrifice rule and cast rule, the Tombstone Stairwell guard and Marchesa's return order. Each expectation follows the
//! Oracle text (data/scryfall_cache.json) or the design (/tmp/handoff/lili-design.md as amended by
//! /tmp/handoff/opus-lili-design-review.md). Every AI number is PROVISIONAL; the tests pin the rules, not the numbers,
//! except the two floors, which are named consts.
mod play_common;
use play_common::*;
use sim_core::ai::act::perform;
use sim_core::engine::{stack, zones};
use sim_core::hooks::Opt;
use sim_core::human::human::{AbilityKind, abilities_of};
use sim_core::impls::self_mill::{LILI_CAST_FLOOR, LILI_LIBRARY_FLOOR, LILI_PRIO};
use sim_core::state::{DataKey, Step, Val};

const LILI: &str = "Liliana the Repentant";
const STAIR: &str = "Tombstone Stairwell";
const MIK: &str = "Mikaeus, the Unhallowed";

fn board() -> Game {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn gy_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).gy.len()
}

fn lib_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).library.len()
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).name == name).collect()
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

fn to_gy(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names {
        let c = take(g, p, n);
        g.player_mut(p).gy.push(c);
    }
}

/// what Liliana's code offers P0 now
fn opts(g: &mut Game, l: PermId, post: Option<bool>) -> Vec<Opt> {
    let cd = g.perm(l).cd.unwrap();
    let f = g.registry.get(cd).unwrap().options.expect("an options hook");
    f(g, l, P0, post).unwrap()
}

fn find<'a>(o: &'a [Opt], word: &str) -> Option<&'a Opt> {
    o.iter().find(|x| x.label.contains(word))
}

fn labels(o: &[Opt]) -> Vec<String> {
    o.iter().map(|x| x.label.clone()).collect()
}

fn run(g: &mut Game, o: &Opt) -> bool {
    perform(g, P0, o.act.as_ref().unwrap()).unwrap()
}

fn prio(g: &Game, p: PlayerId, name: &str) -> i32 {
    let c = card(g, name);
    g.registry.get(c).unwrap().prio.expect("a prio slot")(g, p, c)
}

/// six lands that pay {5}{B}
fn six_lands(g: &mut Game) {
    lands(g, P0, "Swamp", 1, false);
    lands(g, P0, "Island", 5, false);
}

fn log_on(g: &mut Game) {
    g.log = Some(vec![]);
}

fn log_has(g: &Game, word: &str) -> bool {
    g.log.as_ref().is_some_and(|l| l.iter().any(|x| x.contains(word)))
}

fn stat(g: &Game, name: &str) -> i64 {
    g.player(P0).stats.get(name).copied().unwrap_or(0)
}

/// a library of exactly n cards (the top of the deck's own order stays on top)
fn set_library(g: &mut Game, p: PlayerId, n: usize) {
    let lib = &mut g.player_mut(p).library;
    let keep = lib.len().saturating_sub(n);
    lib.drain(..keep);
    assert_eq!(lib.len(), n.min(lib.len()));
}

/// the person uses the Hook ability of `m` whose label contains `word`
fn person_uses(g: &mut Game, m: PermId, word: &str) -> bool {
    let list = abilities_of(g, P0, m).unwrap();
    let all: Vec<String> = list.iter().map(|x| x.0.clone()).collect();
    let found = list.into_iter().find(|(l, _)| l.contains(word));
    assert!(found.is_some(), "no ability with {word:?} in {all:?}");
    let AbilityKind::Hook(a) = found.unwrap().1 else { panic!("not a hook ability") };
    perform(g, P0, &a).unwrap()
}

// ================================================================== the trigger
#[test]
fn another_creature_entering_mills_two_and_she_herself_none() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    assert_eq!(gy_len(&g, P0), 0, "her own entering mills nothing");
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(gy_len(&g, P0), 2);
    assert_eq!(stat(&g, "mill_lili_cards"), 2);
    assert_eq!(stat(&g, "mill_lili_triggers"), 1);
    // an opponent's creature: nothing for P0
    perm(&mut g, P1, "Guttersnipe");
    assert_eq!(gy_len(&g, P0), 2);
    assert_eq!(gy_len(&g, P1), 0);
    // a creature that enters under the opponent's control after a steal is the opponent's
    assert!(g.perm(l).on_bf);
}

#[test]
fn a_planeswalker_mills_two_other_permanents_and_lands_none() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    perm(&mut g, P0, "Nicol Bolas, Dragon-God");
    assert_eq!(gy_len(&g, P0), 2, "a planeswalker is another creature or planeswalker you control");
    perm(&mut g, P0, "Skullclamp");
    perm(&mut g, P0, "Sol Ring");
    assert_eq!(gy_len(&g, P0), 2, "an artifact is neither");
    let c = take(&mut g, P0, "Swamp");
    zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
    assert_eq!(gy_len(&g, P0), 2, "a land is neither");
}

#[test]
fn each_creature_token_is_its_own_trigger_and_other_tokens_none() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    zones::make_tokens(&mut g, P0, zones::Tokens::new(3, 1)).unwrap();
    assert_eq!(gy_len(&g, P0), 6, "three creature tokens: three triggers");
    let before = gy_len(&g, P0);
    zones::add_treasure(&mut g, P0, 2).unwrap();
    assert_eq!(gy_len(&g, P0), before, "a Treasure is not a creature");
}

#[test]
fn grave_titan_and_its_zombies_are_three_triggers() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    perm(&mut g, P0, "Grave Titan");
    assert_eq!(gy_len(&g, P0), 6, "the Titan and its two Zombies: three triggers of two cards");
}

#[test]
fn a_token_that_dies_on_entering_triggers_nothing() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    let spec = zones::Tokens { tgh: Some(0), ..zones::Tokens::new(2, 0) };
    zones::make_tokens(&mut g, P0, spec).unwrap();
    assert_eq!(gy_len(&g, P0), 0, "toughness 0: gone as a state-based action, never a trigger");
}

#[test]
fn a_token_copy_of_a_creature_card_is_one_trigger() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    let c = take(&mut g, P0, "Stinkweed Imp");
    let t = zones::enter_token_copy(&mut g, P0, c).unwrap();
    assert!(t.is_some_and(|t| g.perm(t).token));
    assert_eq!(gy_len(&g, P0), 2);
}

#[test]
fn undying_returns_and_marchesas_return_enter_again() {
    // Mikaeus's undying: a non-Human creature that dies returns with a counter, and that is an entering
    let mut g = board();
    perm(&mut g, P0, MIK);
    let imp = perm(&mut g, P0, "Stinkweed Imp");
    perm(&mut g, P0, LILI);
    let base = gy_len(&g, P0);
    zones::die(&mut g, imp, "destroy").unwrap();
    assert_eq!(on_bf(&g, P0, "Stinkweed Imp").len(), 1, "it came back");
    assert_eq!(gy_len(&g, P0), base + 2, "and its return milled two");
}

#[test]
fn marchesas_return_puts_liliana_first_so_she_sees_the_others() {
    let mut g = board();
    let imp = take(&mut g, P0, "Stinkweed Imp");
    let rat = take(&mut g, P0, "Guttersnipe");
    let lili = take(&mut g, P0, LILI);
    g.player_mut(P0).gy.extend([imp, rat, lili]);
    // Liliana is last in the due list: the order must put her first
    g.marchesa_due.push((P0, imp, P0));
    g.marchesa_due.push((P0, rat, P0));
    g.marchesa_due.push((P0, lili, P0));
    sim_core::impls::marchesa::marchesa_return(&mut g).unwrap();
    assert_eq!(on_bf(&g, P0, LILI).len(), 1);
    assert_eq!(on_bf(&g, P0, "Stinkweed Imp").len() + on_bf(&g, P0, "Guttersnipe").len(), 2);
    assert_eq!(
        gy_len(&g, P0),
        4,
        "Liliana entered first: the two creatures that followed milled two each; she milled none"
    );
}

#[test]
fn amass_making_an_army_is_one_trigger_and_adding_counters_none() {
    let mut g = board();
    perm(&mut g, P0, LILI);
    zones::amass(&mut g, P0, 2).unwrap();
    stack::flush_triggers(&mut g).unwrap(); // held until the next stack window, as the other held triggers
    assert_eq!(gy_len(&g, P0), 2, "a new Orc Army is a creature entering");
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).army && g.perm(m).plus == 2), "it has its counters");
    zones::amass(&mut g, P0, 1).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    assert_eq!(gy_len(&g, P0), 2, "counters on the existing Army are not an entering");
}

#[test]
fn elesh_norn_blanks_the_army_trigger_and_hushbringer_the_creature_ones() {
    // the same board without Elesh Norn mills (so the blank below is not vacuous)
    let mut g = board();
    perm(&mut g, P0, LILI);
    zones::amass(&mut g, P0, 1).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    assert_eq!(gy_len(&g, P0), 2);

    let mut g = board();
    perm(&mut g, P0, LILI);
    perm(&mut g, P1, "Elesh Norn, Mother of Machines");
    zones::amass(&mut g, P0, 1).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).army), "the Army is there");
    assert_eq!(gy_len(&g, P0), 0, "Elesh Norn blanks the Army's trigger");
    perm(&mut g, P0, "Stinkweed Imp");
    perm(&mut g, P0, "Nicol Bolas, Dragon-God");
    assert_eq!(gy_len(&g, P0), 0, "and every other enters trigger of hers");

    let mut g = board();
    perm(&mut g, P0, LILI);
    perm(&mut g, P1, "Hushbringer");
    zones::amass(&mut g, P0, 1).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(gy_len(&g, P0), 0, "Hushbringer: a creature entering triggers nothing, the Army included");
    perm(&mut g, P0, "Nicol Bolas, Dragon-God");
    assert_eq!(gy_len(&g, P0), 2, "but a planeswalker still does");
}

#[test]
fn panharmonicon_doubles_the_trigger() {
    let mut g = board();
    perm(&mut g, P0, "Panharmonicon");
    perm(&mut g, P0, LILI);
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(gy_len(&g, P0), 4, "a creature entering causes it an additional time");
}

#[test]
fn syr_konrad_pings_once_for_each_creature_card_milled_and_a_short_library_loses_nothing() {
    let mut g = board();
    perm(&mut g, P0, "Syr Konrad, the Grim");
    perm(&mut g, P0, LILI);
    // the two cards on top are creature cards
    for n in ["Guttersnipe", "Triskelion"] {
        let c = take(&mut g, P0, n);
        g.player_mut(P0).library.push(c);
    }
    let life = g.player(P1).life;
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(g.player(P1).life, life - 2, "one ping for each creature card milled");

    // a library of one card and a mill of two: one card, no loss
    let mut g = board();
    perm(&mut g, P0, LILI);
    let only = g.player(P0).library[0];
    g.player_mut(P0).library = vec![only];
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(lib_len(&g, P0), 0);
    assert_eq!(gy_len(&g, P0), 1);
    assert!(g.player(P0).alive && !g.player(P0).decked, "milling an empty library loses nothing");
    // drawing from it does
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P0).decked);
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(!g.player(P0).alive, "a draw from an empty library loses");
}

#[test]
fn the_mill_is_mandatory_a_person_is_not_asked() {
    let mut g = board();
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Decline }
    }));
    perm(&mut g, P0, LILI);
    g.humans.add(P0, h.clone());
    perm(&mut g, P0, "Stinkweed Imp");
    assert_eq!(gy_len(&g, P0), 2);
    assert!(
        !h.asked().iter().any(|r| r.prompt.to_lowercase().contains("mill") && r.kind != "priority"),
        "asked: {:?}",
        h.asked().iter().map(|r| r.prompt.clone()).collect::<Vec<_>>()
    );
}

#[test]
fn she_is_a_human_so_mikaeus_gives_her_no_undying() {
    let mut g = board();
    perm(&mut g, P0, MIK);
    let l = perm(&mut g, P0, LILI);
    let imp = perm(&mut g, P0, "Stinkweed Imp");
    zones::die(&mut g, imp, "destroy").unwrap();
    assert_eq!(on_bf(&g, P0, "Stinkweed Imp").len(), 1, "control: a non-Human gets undying");
    zones::die(&mut g, l, "destroy").unwrap();
    assert!(on_bf(&g, P0, LILI).is_empty(), "she stays dead");
    assert!(in_gy(&g, P0, LILI));
}

// ================================================================== the exhaust
#[test]
fn exhaust_returns_the_card_adds_a_counter_and_her_trigger_follows() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    let ex = find(&o, "exhaust").expect("the AI exhausts for Grave Titan");
    assert!(run(&mut g, ex));
    assert_eq!(on_bf(&g, P0, "Grave Titan").len(), 1);
    assert_eq!(on_bf(&g, P0, "Zombie").len(), 0, "(tokens are not named by their card)");
    assert_eq!(g.perm(l).plus, 1, "a +1/+1 counter on Liliana");
    assert_eq!(g.perm(l).data.get(DataKey::Exhausted), Some(&Val::Bool(true)));
    // the Titan and its two Zombies entered after her: three triggers, six cards (the Titan left the graveyard first)
    assert_eq!(gy_len(&g, P0), 6);
    assert_eq!(stat(&g, "lili_exhaust"), 1);
    assert_eq!(stat(&g, "lili_ex_Grave Titan"), 1);
}

#[test]
fn exhaust_is_once_per_object_and_a_new_object_can_exhaust_again() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    lands(&mut g, P0, "Swamp", 6, false);
    to_gy(&mut g, P0, &["Grave Titan", MIK]);
    let o = opts(&mut g, l, Some(false));
    assert!(run(&mut g, find(&o, "exhaust").unwrap()));
    // the same object: refused, and not offered
    assert!(find(&opts(&mut g, l, Some(false)), "exhaust").is_none());
    assert!(!run(&mut g, &o[0]), "the old option is refused too");
    assert_eq!(stat(&g, "lili_exhaust"), 1);
    // a blink: a new object
    zones::exile_perm(&mut g, l).unwrap();
    let c = take(&mut g, P0, LILI);
    g.player_mut(P0).gy.retain(|&x| x != c);
    let l2 = zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    assert_ne!(l2, l);
    assert!(find(&opts(&mut g, l2, Some(false)), "exhaust").is_some(), "the new object is not exhausted");
}

#[test]
fn exhaust_is_sorcery_speed_and_needs_five_and_black() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    lands(&mut g, P0, "Island", 5, false);
    to_gy(&mut g, P0, &["Grave Titan"]);
    assert!(find(&opts(&mut g, l, Some(false)), "exhaust").is_none(), "five Islands: no black");
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(find(&opts(&mut g, l, Some(false)), "exhaust").is_some());
    // not at the end-of-turn window, not on an opponent's turn, not in combat
    assert!(find(&opts(&mut g, l, None), "exhaust").is_none());
    g.step = Step::Combat;
    assert!(opts(&mut g, l, Some(false)).iter().all(|o| !o.label.contains("exhaust")));
    g.step = Step::Main1;
    g.active = Some(P1);
    assert!(opts(&mut g, l, Some(false)).iter().all(|o| !o.label.contains("exhaust")));
    // and the activation itself refuses
    let o = {
        g.active = Some(P0);
        opts(&mut g, l, Some(false))
    };
    g.active = Some(P1);
    assert!(!run(&mut g, find(&o, "exhaust").unwrap()), "on an opponent's turn");
    assert!(on_bf(&g, P0, "Grave Titan").is_empty());
    assert!(!matches!(g.perm(l).data.get(DataKey::Exhausted), Some(Val::Bool(true))));
}

#[test]
fn the_ai_picks_by_the_scores_never_an_opponents_graveyard() {
    // Triskelion with Mikaeus out would complete a catalogued loop, but the deck no longer plays Triskelion (a loop piece
    // the deck does not play is never a need): Grave Titan wins
    let mut g = board();
    perm(&mut g, P0, MIK);
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan", "Triskelion"]);
    let o = opts(&mut g, l, Some(false));
    assert!(find(&o, "Grave Titan").is_some() && find(&o, "Triskelion").is_none(), "{:?}", labels(&o));
    // without Mikaeus out: Grave Titan
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan", "Triskelion"]);
    let o = opts(&mut g, l, Some(false));
    assert!(find(&o, "Grave Titan").is_some(), "{:?}", labels(&o));
    // only an opponent's graveyard has a card: nothing to do, and the activation says so and pays nothing
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    let ex = find(&o, "exhaust").expect("offered with a card in the graveyard").clone();
    g.player_mut(P0).gy.clear();
    to_gy(&mut g, P1, &["Grave Titan"]);
    assert!(find(&opts(&mut g, l, Some(false)), "exhaust").is_none(), "an opponent's graveyard is never a source");
    log_on(&mut g);
    assert!(!run(&mut g, &ex));
    assert!(log_has(&g, "no creature or planeswalker card in your graveyard"));
    assert!(!matches!(g.perm(l).data.get(DataKey::Exhausted), Some(Val::Bool(true))), "nothing was paid");
    assert!(in_gy(&g, P1, "Grave Titan"));
}

#[test]
fn the_ai_skips_a_legendary_card_it_controls_and_a_person_may_take_it() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    // a copy of Marchesa is on the table (a token named for her): the legend rule would put one of the two away
    let t = token(&mut g, P0, 3);
    g.perm_mut(t).name = "Marchesa, the Black Rose";
    to_gy(&mut g, P0, &["Marchesa, the Black Rose", "Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    assert!(find(&o, "Marchesa").is_none() && find(&o, "Grave Titan").is_some(), "{:?}", labels(&o));
    // a person is offered it
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains("Marchesa")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    g.humans.add(P0, h.clone());
    g.player_mut(P0).pool.add('B', 1);
    g.player_mut(P0).pool.add('C', 5);
    assert!(person_uses(&mut g, l, "Exhaust"));
    assert!(!in_gy(&g, P0, "Marchesa, the Black Rose"), "the card left the graveyard: it was a legal choice");
    assert!(h.asked().iter().any(|r| r.choices.iter().any(|c| c.contains("Marchesa"))));
}

#[test]
fn the_target_is_chosen_at_activation_and_a_person_is_asked_before_paying() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    to_gy(&mut g, P0, &["Triskelion"]);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Decline }
    }));
    g.humans.add(P0, h.clone());
    g.player_mut(P0).pool.add('B', 1);
    g.player_mut(P0).pool.add('C', 5);
    // they cancel at the target prompt: nothing is paid, nothing is exhausted
    assert!(person_uses(&mut g, l, "Exhaust"));
    assert!(h.asked().iter().any(|r| r.prompt.contains("return which")), "asked for the card");
    assert_eq!(g.player(P0).pool.total(), 6, "nothing was paid");
    assert!(!matches!(g.perm(l).data.get(DataKey::Exhausted), Some(Val::Bool(true))));
    assert!(in_gy(&g, P0, "Triskelion"));
}

#[test]
fn a_person_is_told_why_when_it_cannot_be_done_and_pays_nothing() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    g.humans.add(P0, std::sync::Arc::new(ScriptHuman::new(vec![])));
    log_on(&mut g);
    // the exhaust is listed with an empty graveyard (the probe lists it), and the activation refuses
    assert!(!person_uses(&mut g, l, "Exhaust"));
    assert!(log_has(&g, "no creature or planeswalker card in your graveyard"));
    to_gy(&mut g, P0, &["Triskelion"]);
    assert!(!person_uses(&mut g, l, "Exhaust"));
    assert!(log_has(&g, "needs {5}{B}"));
    assert!(!matches!(g.perm(l).data.get(DataKey::Exhausted), Some(Val::Bool(true))));
    // a person is never shown the sacrifice
    set_library(&mut g, P0, 10);
    perm(&mut g, P0, "Viscera Seer");
    let list = abilities_of(&mut g, P0, l).unwrap();
    assert!(
        list.iter().all(|(label, _)| !label.contains("sacrifice")),
        "{:?}",
        list.iter().map(|x| &x.0).collect::<Vec<_>>()
    );
}

#[test]
fn the_counter_goes_through_doubling_season_and_a_card_gone_by_resolution_gives_nothing() {
    let mut g = board();
    perm(&mut g, P0, "Doubling Season");
    let l = perm(&mut g, P0, LILI);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    assert!(run(&mut g, find(&o, "exhaust").unwrap()));
    assert_eq!(g.perm(l).plus, 2, "Doubling Season doubles the counter");

    // a person with Rings of Brighthearth: the copy chooses the same single card first, so the original finds it gone
    // and does nothing (no second return, no second counter)
    let mut g = board();
    perm(&mut g, P0, "Rings of Brighthearth");
    let l = perm(&mut g, P0, LILI);
    to_gy(&mut g, P0, &["Triskelion"]);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.prompt.starts_with("Rings of Brighthearth: pay") {
            return Answer::Pick(0);
        }
        if r.prompt.contains("Liliana") || r.prompt.contains("copy of") {
            return Answer::Pick(0);
        }
        Answer::Decline
    }));
    g.humans.add(P0, h.clone());
    g.player_mut(P0).pool.add('B', 1);
    g.player_mut(P0).pool.add('C', 7);
    assert!(person_uses(&mut g, l, "Exhaust"));
    assert!(h.asked().iter().any(|r| r.prompt.starts_with("Rings of Brighthearth: pay")));
    assert_eq!(on_bf(&g, P0, "Triskelion").len(), 1, "returned once, by the copy");
    assert_eq!(g.perm(l).plus, 1, "one counter: the original fizzled");
    assert_eq!(stat(&g, "lili_exhaust"), 1, "the flag is set once");
}

#[test]
fn a_camera_copy_chooses_again_and_the_ai_leaves_the_original_its_card() {
    // (the AI copies an ability through Peter Parker's Camera; Rings of Brighthearth is a person's copier)
    let mut g = board();
    let cam = perm(&mut g, P0, "Peter Parker's Camera");
    g.perm_mut(cam).data.set(DataKey::Counters, Val::Int(1));
    let l = perm(&mut g, P0, LILI);
    lands(&mut g, P0, "Swamp", 8, false);
    to_gy(&mut g, P0, &["Grave Titan", MIK]);
    let o = opts(&mut g, l, Some(false));
    assert!(run(&mut g, find(&o, "exhaust").unwrap()));
    assert_eq!(on_bf(&g, P0, "Grave Titan").len(), 1, "the original's card");
    assert_eq!(on_bf(&g, P0, MIK).len(), 1, "the copy's: another card");
    assert_eq!(g.perm(l).plus, 2, "a counter for each resolution");
    assert_eq!(stat(&g, "lili_exhaust"), 1, "the flag is set once");
}

// ================================================================== the AI's rules
/// P0 with Liliana, a free outlet, Blood Artist and Thraximundar, a library of n cards
fn rule_board(n: usize) -> (Game, PermId) {
    let mut g = board();
    perm(&mut g, P0, "Thraximundar");
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P0, "Viscera Seer");
    let l = perm(&mut g, P0, LILI);
    set_library(&mut g, P0, n);
    (g, l)
}

#[test]
fn at_26_cards_she_stays_at_25_the_ai_sacrifices_her_through_the_outlet() {
    let (mut g, l) = rule_board(LILI_LIBRARY_FLOOR + 1);
    assert!(find(&opts(&mut g, l, None), "sacrifice").is_none());
    assert!(find(&opts(&mut g, l, Some(false)), "sacrifice").is_none());
    let (mut g, l) = rule_board(LILI_LIBRARY_FLOOR);
    log_on(&mut g);
    let thrax = on_bf(&g, P0, "Thraximundar")[0];
    let life = g.player(P1).life;
    // the end-of-turn window offers it too
    assert!(find(&opts(&mut g, l, None), "sacrifice").is_some());
    // the AI's real decision step takes it
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    assert!(!g.perm(l).on_bf, "sacrificed");
    assert!(in_gy(&g, P0, LILI));
    assert!(log_has(&g, "sacrifices Liliana the Repentant to Viscera Seer"), "the outlet is named in the log");
    assert!(g.player(P1).life < life, "Blood Artist saw it");
    assert!(g.perm(thrax).plus >= 1, "Thraximundar's counter trigger saw it");
    assert_eq!(stat(&g, "lili_left_rule_floor"), 1);
    assert_eq!(stat(&g, "lili_rule_n"), 1);
    assert_eq!(stat(&g, "lili_rule_lib"), LILI_LIBRARY_FLOOR as i64);
}

#[test]
fn with_no_outlet_the_ai_keeps_her_and_does_nothing_absurd() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    perm(&mut g, P0, "Blood Artist");
    set_library(&mut g, P0, 10);
    assert!(opts(&mut g, l, Some(false)).is_empty());
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    assert!(g.perm(l).on_bf);
}

#[test]
fn a_stairwell_live_or_castable_makes_the_ai_sacrifice_her_first() {
    // live
    let (mut g, l) = rule_board(60);
    assert!(find(&opts(&mut g, l, Some(false)), "sacrifice").is_none());
    perm(&mut g, P0, STAIR);
    assert!(find(&opts(&mut g, l, Some(false)), "sacrifice").is_some());
    // castable: four creature cards in the graveyard, an outlet and a payoff, the mana: the cast rule says 60
    let (mut g, l) = rule_board(60);
    to_gy(&mut g, P0, &["Guttersnipe", "Burglar Rat", "Stinkweed Imp", "Triskelion"]);
    lands(&mut g, P0, "Swamp", 6, false);
    hand(&mut g, P0, &[STAIR]);
    assert!(prio(&g, P0, STAIR) > 0, "an outlet is out, so the guard lets it be cast");
    assert!(find(&opts(&mut g, l, Some(false)), "sacrifice").is_some(), "before the first wave");
    assert_eq!(prio(&g, P0, LILI), 0, "and she is not cast with it castable");
}

#[test]
fn the_stairwell_guard_holds_it_while_she_is_out_with_no_outlet() {
    let mut g = board();
    perm(&mut g, P0, "Blood Artist");
    to_gy(&mut g, P0, &["Guttersnipe", "Burglar Rat", "Stinkweed Imp", "Triskelion"]);
    lands(&mut g, P0, "Swamp", 6, false);
    hand(&mut g, P0, &[STAIR]);
    perm(&mut g, P0, "Viscera Seer");
    assert!(prio(&g, P0, STAIR) > 0, "control: an outlet and no Liliana");
    let seer = on_bf(&g, P0, "Viscera Seer")[0];
    zones::leave(&mut g, seer).unwrap();
    perm(&mut g, P0, "Blood Artist");
    // no outlet now; her presence is the guard
    perm(&mut g, P0, LILI);
    assert_eq!(prio(&g, P0, STAIR), 0, "Liliana out and no outlet to remove her");
    perm(&mut g, P0, "Carrion Feeder"); // a free outlet
    assert!(prio(&g, P0, STAIR) > 0, "with an outlet it is cast (she is sacrificed first)");
}

/// the Stairwell is in hand with its cast rule satisfied (four creature cards, Blood Artist, mana); Liliana is out
fn stairwell_board(outlet: bool) -> (Game, PermId) {
    let mut g = board();
    perm(&mut g, P0, "Blood Artist");
    if outlet {
        perm(&mut g, P0, "Viscera Seer");
    }
    let l = perm(&mut g, P0, LILI);
    to_gy(&mut g, P0, &["Guttersnipe", "Burglar Rat", "Stinkweed Imp", "Triskelion"]);
    lands(&mut g, P0, "Swamp", 6, false);
    hand(&mut g, P0, &[STAIR]);
    set_library(&mut g, P0, 60);
    (g, l)
}

#[test]
fn brain_with_a_stairwell_in_hand_sacrifices_her_before_it_and_without_an_outlet_holds_it() {
    // with a free outlet: through the real decision step she is gone (and the Stairwell is cast) before the next upkeep
    let (mut g, l) = stairwell_board(true);
    log_on(&mut g);
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    assert!(!g.perm(l).on_bf, "sacrificed in the main phase");
    assert!(log_has(&g, "sacrifices Liliana the Repentant to Viscera Seer"));
    assert_eq!(on_bf(&g, P0, STAIR).len(), 1, "and then the Stairwell was cast");
    assert_eq!(stat(&g, "lili_left_rule_stairwell"), 1);
    assert_eq!(stat(&g, "lili_stair_cast"), 0, "never cast while she was out");

    // without one: she cannot be removed, so the Stairwell is held
    let (mut g, l) = stairwell_board(false);
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    assert!(g.perm(l).on_bf);
    assert!(on_bf(&g, P0, STAIR).is_empty(), "the Stairwell is not cast under a Liliana nothing can sacrifice");
    assert!(g.player(P0).hand.iter().any(|&c| &*g.db.get(c).name == STAIR));
}

#[test]
fn the_forfeit_counter_counts_a_rule_sacrifice_that_loses_a_usable_exhaust() {
    // library 9: under the wait (10), so the sacrifice is offered in her main phase with the exhaust usable: it is forfeited
    let (mut g, l) = rule_board(9);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    assert!(run(&mut g, find(&o, "sacrifice").unwrap()));
    assert_eq!(stat(&g, "lili_rule_forfeit"), 1);
    assert_eq!(stat(&g, "lili_left_rule_floor"), 1);
    assert!(!g.player(P0).stats.contains_key("lili_rule_pending"), "no helper flag in the stats");
    // no mana for the exhaust: nothing was forfeited
    let (mut g, l) = rule_board(9);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    assert!(run(&mut g, find(&o, "sacrifice").unwrap()));
    assert_eq!(stat(&g, "lili_rule_forfeit"), 0);
}

#[test]
fn thraximundar_scores_8_in_main_1_and_6_in_main_2_and_a_third_of_that_when_he_waits_on_marchesa() {
    for (step, due) in [(Step::Main1, false), (Step::Main2, false), (Step::Main2, true)] {
        let mut g = board();
        let l = perm(&mut g, P0, LILI);
        six_lands(&mut g);
        let thrax = take(&mut g, P0, "Thraximundar");
        g.player_mut(P0).gy.push(thrax);
        if due {
            g.marchesa_due.push((P0, thrax, P0));
        }
        g.step = step;
        let o = opts(&mut g, l, Some(step == Step::Main2));
        // utility = min(0.8 * score, 8.8): 6.4 in main 1, 4.8 in main 2; waiting on Marchesa the score is 1.8: not offered
        match (step, due) {
            (Step::Main1, _) => assert!((find(&o, "exhaust").unwrap().utility - 6.4).abs() < 1e-9),
            (_, false) => assert!((find(&o, "exhaust").unwrap().utility - 4.8).abs() < 1e-9),
            _ => assert!(find(&o, "exhaust").is_none(), "{:?}", labels(&o)),
        }
    }
}

#[test]
fn under_rest_in_peace_the_ai_sacrifices_her_and_does_not_cast_her() {
    let (mut g, l) = rule_board(60);
    assert!(find(&opts(&mut g, l, Some(false)), "sacrifice").is_none());
    perm(&mut g, P1, "Rest in Peace");
    assert!(find(&opts(&mut g, l, Some(false)), "sacrifice").is_some());
    assert_eq!(prio(&g, P0, LILI), 0);
}

#[test]
fn the_cast_rule_is_58_above_30_cards_and_0_at_or_under() {
    let mut g = board();
    set_library(&mut g, P0, LILI_CAST_FLOOR + 1);
    assert_eq!(prio(&g, P0, LILI), LILI_PRIO);
    set_library(&mut g, P0, LILI_CAST_FLOOR);
    assert_eq!(prio(&g, P0, LILI), 0);
}

#[test]
fn the_exhaust_goes_before_the_sacrifice_in_her_own_main_phase() {
    let (mut g, l) = rule_board(24);
    six_lands(&mut g);
    to_gy(&mut g, P0, &["Grave Titan"]);
    let o = opts(&mut g, l, Some(false));
    assert!(find(&o, "exhaust").is_some(), "{:?}", labels(&o));
    assert!(find(&o, "sacrifice").is_none(), "the sacrifice waits for the exhaust");
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    assert_eq!(on_bf(&g, P0, "Grave Titan").len(), 1, "the exhaust ran first");
    assert!(!g.perm(l).on_bf, "and then she was sacrificed, the same turn");
}

#[test]
fn marchesa_returns_a_sacrificed_liliana_with_a_counter_and_the_rule_fires_again() {
    let (mut g, l) = rule_board(20);
    perm(&mut g, P0, "Marchesa, the Black Rose");
    set_library(&mut g, P0, 20);
    g.perm_mut(l).plus = 1;
    let o = opts(&mut g, l, None);
    assert!(run(&mut g, find(&o, "sacrifice").unwrap()));
    assert!(!g.perm(l).on_bf);
    g.step = Step::End;
    sim_core::impls::marchesa::marchesa_return(&mut g).unwrap();
    let back = on_bf(&g, P0, LILI);
    assert_eq!(back.len(), 1, "Marchesa brought her back");
    assert_ne!(back[0], l);
    assert!(find(&opts(&mut g, back[0], None), "sacrifice").is_some(), "the new object is sacrificed again");
}

#[test]
fn the_aristocrat_ai_does_not_feed_her_to_an_outlet_ahead_of_tokens_and_fillers() {
    // a library of 60: the rule does not want her gone. The opponent is within reach of the drains, so the aristocrat
    // AI sacrifices someone: it must not be her while a token or the Supplier is there
    let (mut g, l) = rule_board(60);
    let supplier = perm(&mut g, P0, "Stitcher's Supplier");
    let t1 = token(&mut g, P0, 1);
    let t2 = token(&mut g, P0, 1);
    set_library(&mut g, P0, 60);
    g.player_mut(P1).life = 4;
    let w = |g: &Game, m: PermId| zones::sac_worth(g, m);
    assert!(w(&g, l) > w(&g, t1) && w(&g, l) > w(&g, t2), "she is worth more than a token");
    assert!(w(&g, l) > w(&g, supplier), "and more than the Supplier");
    let o = sim_core::impls::common::aristocrat_options(&mut g, P0, Some(false)).unwrap();
    assert!(!o.is_empty(), "the aristocrat AI sacrifices for a lethal drain here (so the check below is not vacuous)");
    for x in &o {
        assert!(!x.label.contains(LILI), "the aristocrat AI offered her: {}", x.label);
    }
}

#[test]
fn a_catalogued_loop_still_resolves_as_a_result_with_her_out() {
    let mut g = board();
    let l = perm(&mut g, P0, LILI);
    perm(&mut g, P0, MIK);
    perm(&mut g, P0, "Triskelion");
    let (i, keys, kills) = sim_core::impls::mine::loops_now(&g, P0)
        .into_iter()
        .find(|x| x.0 == 0)
        .expect("Mikaeus + Triskelion is a catalogued loop");
    assert!(kills);
    let lib = lib_len(&g, P0);
    assert!(sim_core::impls::mine::run_loop(&mut g, P0, i, &keys, kills).unwrap());
    assert!(g.over && g.winner == Some(P0), "the loop is a result: the game is won");
    assert_eq!(lib_len(&g, P0), lib, "no iteration milled anything");
    assert!(g.perm(l).on_bf);
}
