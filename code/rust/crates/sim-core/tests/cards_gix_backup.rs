//! The Gix discard engine, batch D: the backup cards. Bitterblossom, Bitterbloom Bearer, Drana (Approximate: limit L4),
//! Doom Whisperer (the AI's life floor), Hero's Downfall, Ravenous Chupacabra, Sword of Light and Shadow and Fell the
//! Profane // Fell Mire (the land face). Most are compiled from their Oracle text and are checked here against it; the
//! person paths added for the practice trigger probe (Falkenrath Noble's target, Sangromancer's "you may", Rankle's modes,
//! Liliana of the Veil's loyalty abilities) are at the end.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, combat, mana, turn, values, zones};
use sim_core::hooks::{Call, Event, Opt};
use sim_core::ids::CardId;
use sim_core::impls::gix_backup as gb;
use sim_core::state::{Ctx, DataKey, Step};
use sim_core::testkit::parts;
use std::sync::Arc;

const BLOSSOM: &str = "Bitterblossom";
const BEARER: &str = "Bitterbloom Bearer";
const DRANA: &str = "Drana, Liberator of Malakir";
const WHISPERER: &str = gb::DOOM_WHISPERER;
const DOWNFALL: &str = "Hero's Downfall";
const CHUPACABRA: &str = "Ravenous Chupacabra";
const SWORD: &str = "Sword of Light and Shadow";
const FELL: &str = gb::FELL;
const NECRO: &str = "Necropotence";
const MOONSTONE: &str = "Moonstone, Harsh Mistress";

fn gix_table() -> Game {
    let mut g = table_with(&["gix", "sheoldred"], 7, 40);
    for p in [P0, P1] {
        g.player_mut(p).hand.clear();
    }
    g.active = Some(P0);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    g
}

fn person(
    g: &mut Game,
    p: PlayerId,
    f: impl Fn(&str, &[String]) -> Option<usize> + Send + 'static,
) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match f(&r.prompt, &r.choices) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    h.set_autopass("all");
    g.humans.add(p, h.clone());
    h
}

fn questions(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().filter(|r| r.kind != "priority").map(|r| r.prompt.clone()).collect()
}

fn bf(g: &Game, p: PlayerId, name: &str) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).name == name).count()
}

fn tokens_with(g: &Game, p: PlayerId, ty: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).token && values::has_type(g, m, ty)).collect()
}

fn colors(g: &Game, m: PermId) -> sim_core::cards::Colors {
    values::colors_of(g, m)
}

/// a token has flying as a field; a card's own keyword is in its data
fn flies(g: &Game, m: PermId) -> bool {
    g.perm(m).fly || sim_core::dsl::has_kw(g, m, "flying")
}

fn cols(letters: &str) -> sim_core::cards::Colors {
    sim_core::cards::Colors::from_letters(letters)
}

/// the card's registered options hook, run for p (the AI's plays)
fn options(g: &mut Game, src: PermId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let c = g.perm(src).cd.unwrap();
    let f = g.registry.get(c).and_then(|i| i.options).expect("an options hook");
    f(g, src, p, post).unwrap()
}

fn hand_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(c).and_then(|i| i.hand_options).expect("a hand_options hook");
    f(g, c, p, post).unwrap()
}

fn perform(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

/// an opponent q casts `name` from the hand, paid automatically (a spell for a person to respond to)
fn opp_casts(g: &mut Game, q: PlayerId, name: &str) -> bool {
    let c = hand(g, q, &[name])[0];
    let (generic, pips) = parts::cost_of(g, q, c);
    parts::pay(g, q, generic, &pips, false).unwrap();
    cast::cast_card(g, q, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
}

fn on_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
}

// ======================================================== Bitterblossom
#[test]
fn bitterblossom_your_upkeep_faerie_rogue_lose_one() {
    let mut g = gix_table();
    perm(&mut g, P0, BLOSSOM);
    let life = g.player(P0).life;
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, life - 1, "you lose 1 life");
    let t = tokens_with(&g, P0, "faerie");
    assert_eq!(t.len(), 1, "one Faerie Rogue token: {:?}", g.log);
    let m = t[0];
    assert!(values::has_type(&g, m, "rogue"));
    assert_eq!((values::epow(&g, m), values::etgh(&g, m)), (1, 1));
    assert_eq!(colors(&g, m), cols("B"), "black");
    assert!(flies(&g, m));
    // an opponent's upkeep is not yours: nothing happens
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap();
    assert_eq!(g.player(P0).life, life - 1);
    assert_eq!(tokens_with(&g, P0, "faerie").len(), 1);
    assert!(tokens_with(&g, P1, "faerie").is_empty());
    // the next upkeep of yours: a second token
    g.active = Some(P0);
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!((g.player(P0).life, tokens_with(&g, P0, "faerie").len()), (life - 2, 2));
}

#[test]
fn bitterblossom_of_an_opponent_does_not_trigger_on_my_upkeep() {
    let mut g = gix_table();
    perm(&mut g, P1, BLOSSOM);
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!((g.player(P0).life, g.player(P1).life), (l0, l1));
    assert!(tokens_with(&g, P1, "faerie").is_empty(), "the Blossom's controller's upkeep only");
}

// ======================================================== Bitterbloom Bearer
#[test]
fn bitterbloom_bearer_flash_person_and_upkeep_token() {
    // the upkeep token: a 1/1 blue and black Faerie with flying, and 1 life lost
    let mut g = gix_table();
    perm(&mut g, P0, BEARER);
    let life = g.player(P0).life;
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, life - 1);
    let t = tokens_with(&g, P0, "faerie");
    assert_eq!(t.len(), 1, "{:?}", g.log);
    assert_eq!((values::epow(&g, t[0]), values::etgh(&g, t[0])), (1, 1));
    assert_eq!(colors(&g, t[0]), cols("UB"), "blue and black");
    assert!(flies(&g, t[0]));

    // a person casts it at instant speed: an opponent's spell is on the stack on the opponent's turn
    let mut g = gix_table();
    g.active = Some(P1);
    hand(&mut g, P0, &[BEARER]);
    pool(&mut g, P0, &[('B', 2)]);
    let mut answers = vec![act(json!({"do": "cast", "card": 0}))];
    answers.extend((0..8).map(|_| pass())); // every later priority window: pass
    let h = seat(&mut g, P0, answers);
    opp_casts(&mut g, P1, "Sol Ring");
    assert_eq!(bf(&g, P0, BEARER), 1, "flashed in on the opponent's turn: {:?} {:?}", g.log, h.asked().len());
}

#[test]
fn bitterbloom_bearer_the_ai_flashes_it_in_before_its_own_turn() {
    let mut g = gix_table();
    g.active = Some(P1);
    g.step = Step::End;
    hand(&mut g, P0, &[BEARER]);
    lands(&mut g, P0, "Swamp", 2, false);
    sim_core::ai::brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(bf(&g, P0, BEARER), 1, "{:?}", g.log);
}

// ======================================================== Drana, Liberator of Malakir
#[test]
fn drana_counters_arrive_before_the_regular_damage() {
    // CR 510.4: her first-strike damage is a step of its own, so her counters are on the other attacker before it deals
    // its damage (this was limit GIX-L4 while combat damage was one step)
    let mut g = gix_table();
    g.step = Step::Combat;
    let d = perm(&mut g, P0, DRANA);
    let other = token(&mut g, P0, 3);
    let life = g.player(P1).life;
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(life - g.player(P1).life, 2 + 4, "Drana 2 and the pumped token: {:?}", g.log);
    // ... and the trigger itself is right: a +1/+1 counter on each attacking creature of hers, Drana included
    assert_eq!(values::epow(&g, d), 3, "Drana got a counter");
    assert_eq!(values::epow(&g, other), 4, "the other attacker got one");
}

#[test]
fn drana_gives_no_counter_to_a_creature_that_stays_home() {
    let mut g = gix_table();
    g.step = Step::Combat;
    perm(&mut g, P0, DRANA);
    let home = token(&mut g, P0, 2);
    g.perm_mut(home).noatk = true;
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(values::epow(&g, home), 2, "only attacking creatures: {:?}", g.log);
}

// ======================================================== Doom Whisperer
fn whisperer_ability(g: &mut Game, p: PlayerId, m: PermId) -> sim_core::human::abilities::PermAbility {
    sim_core::human::cards::abilities(g, p, m)
        .expect("a person's abilities for Doom Whisperer")
        .into_iter()
        .find(|a| a.label.contains("surveil"))
        .expect("the surveil ability is listed")
}

#[test]
fn doom_whisperer_surveil_two_and_ai_life_floor() {
    // the rules, for a person: pay 2 life (the cost), surveil 2 (they choose); no summoning sickness, no tap
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    g.perm_mut(m).sick = true;
    let h = person(&mut g, P0, |_, _| None);
    let (life, lib, gy) = (g.player(P0).life, g.player(P0).library.len(), g.player(P0).gy.len());
    let a = whisperer_ability(&mut g, P0, m);
    assert!((a.act)(&mut g, P0, m).unwrap().is_none());
    assert_eq!(g.player(P0).life, life - 2);
    let q = questions(&h);
    assert!(q.iter().any(|s| s.to_lowercase().contains("surveil")), "the person chooses the cards: {q:?}");
    assert_eq!(g.player(P0).library.len() + g.player(P0).gy.len(), lib + gy, "no card is lost");
    // at one life it cannot be paid
    g.player_mut(P0).life = 1;
    assert!((a.act)(&mut g, P0, m).unwrap().is_some());
    assert_eq!(g.player(P0).life, 1);

    // the AI: at 20 life, at the end of the turn before its own: 2 life and a surveil of two cards
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    assert!(options(&mut g, m, P0, Some(false)).is_empty(), "never in its own first main phase");
    assert!(options(&mut g, m, P0, Some(true)).is_empty(), "nor its second");
    g.active = Some(P1);
    g.step = Step::End;
    g.player_mut(P0).life = 20;
    let (lib, gy) = (g.player(P0).library.len(), g.player(P0).gy.len());
    let o = options(&mut g, m, P0, None);
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).life, 18);
    assert_eq!(g.player(P0).library.len() + g.player(P0).gy.len(), lib + gy, "surveil moves cards, loses none");
    assert!(options(&mut g, m, P0, None).is_empty(), "once a turn");
}

#[test]
fn adv_doom_whisperer_ai_never_below_floor() {
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    g.active = Some(P1);
    g.step = Step::End;
    for life in [14, 10, 8, 3] {
        g.player_mut(P0).life = life;
        assert!(
            options(&mut g, m, P0, None).is_empty(),
            "life {life}: below the floor of {}",
            gb::WHISPERER_LIFE_FLOOR
        );
        // ... and the action itself refuses when it is called anyway
        assert!(!gb::whisperer_go(&mut g, m, P0, 0).unwrap());
        assert_eq!(g.player(P0).life, life);
    }
    // exactly at the floor it may, once, and then it is below it
    g.player_mut(P0).life = 15;
    let o = options(&mut g, m, P0, None);
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).life, 13);
    assert!(options(&mut g, m, P0, None).is_empty());
    // a later turn of the round: the floor still holds (13 < 15), and with 40 life it may again, once
    g.round += 1;
    assert!(options(&mut g, m, P0, None).is_empty(), "13 life: below the floor");
    g.player_mut(P0).life = 40;
    let o = options(&mut g, m, P0, None);
    assert_eq!(o.len(), 1, "a new turn, enough life");
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).life, 38);
    assert!(options(&mut g, m, P0, None).is_empty());
    // a long game: whatever the AI does at its end-of-turn windows, its life never goes below the floor minus the cost
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    g.active = Some(P1);
    g.step = Step::End;
    let mut low = i32::MAX;
    for _ in 0..30 {
        g.round += 1;
        while let Some(o) = options(&mut g, m, P0, None).first().cloned() {
            let before = g.player(P0).life;
            assert!(before >= gb::WHISPERER_LIFE_FLOOR, "paid at {before}");
            assert!(perform(&mut g, P0, &o));
            low = low.min(g.player(P0).life);
        }
    }
    assert!(low >= gb::WHISPERER_LIFE_FLOOR - gb::WHISPERER_COST, "lowest life {low}");
    assert!(g.player(P0).life < 40, "it did use the ability");
}

#[test]
fn doom_whisperer_ai_does_not_surveil_a_library_of_four() {
    // the surveil can bin both top cards, so the AI keeps a library of at least WHISPERER_MIN_LIBRARY (5) cards
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    g.active = Some(P1);
    g.step = Step::End;
    g.player_mut(P0).life = 30;
    g.player_mut(P0).library.truncate(gb::WHISPERER_MIN_LIBRARY);
    assert_eq!(options(&mut g, m, P0, None).len(), 1, "offered at {}", gb::WHISPERER_MIN_LIBRARY);
    g.player_mut(P0).library.pop();
    assert!(options(&mut g, m, P0, None).is_empty(), "not offered at {}", g.player(P0).library.len());
    // ... and the action itself refuses when it is called anyway
    assert!(!gb::whisperer_go(&mut g, m, P0, 0).unwrap());
    assert_eq!(g.player(P0).life, 30);
}

#[test]
fn doom_whisperer_ai_does_not_use_it_while_locked_or_dead_weight() {
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    g.active = Some(P1);
    g.step = Step::End;
    g.player_mut(P0).life = 30;
    g.player_mut(P0).library.clear();
    assert!(options(&mut g, m, P0, None).is_empty(), "no library to look at");
}

// ======================================================== Hero's Downfall and Fell the Profane's spell side
/// a person casts card 0 with 4 black in the pool and picks the target whose label has `word`
fn cast_at(g: &mut Game, word: &'static str) -> Arc<ScriptHuman> {
    pool(g, P0, &[('B', 4)]);
    let menu = g.player(P0).hand.iter().any(|&c| &*g.db.get(c).name == FELL); // "cast it normally" or "as a land"
    let mut answers = vec![act(json!({"do": "cast", "card": 0}))];
    if menu {
        answers.push(by_text("normally"));
    }
    answers.push(by_text(word));
    main(g, P0, answers)
}

#[test]
fn heros_downfall_creature_or_walker() {
    // a creature
    let mut g = gix_table();
    let c = perm(&mut g, P1, "Grave Titan");
    hand(&mut g, P0, &[DOWNFALL]);
    let h = cast_at(&mut g, "Grave Titan");
    assert!(!g.perm(c).on_bf, "{:?} {:?}", g.log, questions(&h));
    // a planeswalker
    let mut g = gix_table();
    let w = perm(&mut g, P1, "Jace, the Mind Sculptor");
    perm(&mut g, P1, "Sol Ring");
    perm(&mut g, P1, "Grave Titan");
    hand(&mut g, P0, &[DOWNFALL]);
    let h = cast_at(&mut g, "Jace");
    assert!(!g.perm(w).on_bf, "{:?} {:?}", g.log, questions(&h));
    let offered: Vec<String> = h.asked().iter().flat_map(|r| r.choices.clone()).collect();
    assert!(!offered.iter().any(|s| s.contains("Sol Ring")), "an artifact is no target: {offered:?}");
    assert!(offered.iter().any(|s| s.contains("Grave Titan")), "{offered:?}");
}

#[test]
fn heros_downfall_the_ai_aims_it_at_the_best_threat() {
    let mut g = gix_table();
    let small = perm(&mut g, P1, "Llanowar Elves");
    let big = perm(&mut g, P1, "Grave Titan");
    let c = hand(&mut g, P0, &[DOWNFALL])[0];
    lands(&mut g, P0, "Swamp", 3, false);
    assert!(
        cast::cast_card(&mut g, P0, c, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap(),
        "{:?}",
        g.log
    );
    assert!(!g.perm(big).on_bf && g.perm(small).on_bf, "{:?}", g.log);
    assert!(on_gy(&g, P0, c));
}

#[test]
fn fell_the_profane_spell_side() {
    // {2}{B}{B} instant: destroy target creature or planeswalker
    let mut g = gix_table();
    let c = hand(&mut g, P0, &[FELL])[0];
    assert_eq!(g.db.get(c).cmc, 4);
    assert!(g.db.get(c).instant, "an instant");
    let w = perm(&mut g, P1, "Liliana of the Veil");
    let t = perm(&mut g, P1, "Mother of Runes");
    perm(&mut g, P1, "Mind Stone");
    let h = cast_at(&mut g, "Mother");
    assert!(!g.perm(t).on_bf && g.perm(w).on_bf, "{:?} {:?}", g.log, questions(&h));
    let offered: Vec<String> = h.asked().iter().flat_map(|r| r.choices.clone()).collect();
    assert!(offered.iter().any(|s| s.contains("Liliana")) && !offered.iter().any(|s| s.contains("Mind Stone")));
    assert!(on_gy(&g, P0, c), "the spell goes to the graveyard, not onto the battlefield");
    assert!(g.player(P0).lands.is_empty());
    // the AI casts it at a walker when that is the threat
    let mut g = gix_table();
    let c = hand(&mut g, P0, &[FELL])[0];
    let w = perm(&mut g, P1, "Liliana of the Veil");
    lands(&mut g, P0, "Swamp", 4, false);
    assert!(
        cast::cast_card(&mut g, P0, c, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap(),
        "{:?}",
        g.log
    );
    assert!(!g.perm(w).on_bf, "{:?}", g.log);
}

// ======================================================== Ravenous Chupacabra
#[test]
fn chupacabra_destroys_opponents_creature_only() {
    let mut g = gix_table();
    let mine = perm(&mut g, P0, "Mother of Runes");
    let theirs = perm(&mut g, P1, "Grave Titan");
    let art = perm(&mut g, P1, "Mind Stone");
    perm(&mut g, P0, CHUPACABRA);
    assert!(!g.perm(theirs).on_bf, "the opponent's creature is destroyed: {:?}", g.log);
    assert!(g.perm(mine).on_bf, "not your own");
    assert!(g.perm(art).on_bf, "not an artifact");
    // no creature an opponent controls: nothing is destroyed, not even your own
    let mut g = gix_table();
    let mine = perm(&mut g, P0, "Mother of Runes");
    let c = perm(&mut g, P0, CHUPACABRA);
    assert!(g.perm(mine).on_bf && g.perm(c).on_bf, "{:?}", g.log);
    // a person picks among the opponent's creatures only
    let mut g = gix_table();
    perm(&mut g, P0, "Mother of Runes");
    let a = perm(&mut g, P1, "Grave Titan");
    let b = perm(&mut g, P1, "Llanowar Elves");
    let h = person(&mut g, P0, |_, ch| ch.iter().position(|s| s.contains("Llanowar")));
    perm(&mut g, P0, CHUPACABRA);
    let offered: Vec<String> = h.asked().iter().flat_map(|r| r.choices.clone()).collect();
    assert!(!offered.iter().any(|s| s.contains("Mother of Runes")), "{offered:?}");
    assert!(!g.perm(b).on_bf && g.perm(a).on_bf, "the person's pick: {offered:?} {:?}", g.log);
}

// ======================================================== Sword of Light and Shadow
fn equipped(g: &mut Game, p: PlayerId) -> (PermId, PermId) {
    let sword = perm(g, p, SWORD);
    let a = token(g, p, 2);
    g.perm_mut(sword).attached = Some(a);
    (sword, a)
}

fn hit_player(g: &mut Game, a: PermId, d: PlayerId) {
    let fired = sim_core::dsl::Fired { attacker: Some(a), defender: Some(d), dmg: Some(2), ..Default::default() };
    sim_core::dsl::fire(g, "combat_damage", fired).unwrap();
}

#[test]
fn sword_of_light_and_shadow_protection_gain_return() {
    let mut g = gix_table();
    let (_sword, a) = equipped(&mut g, P0);
    assert_eq!((values::epow(&g, a), values::etgh(&g, a)), (4, 4), "+2/+2");
    let (w, b) = (sim_core::cards::Colors::from_letters("W"), sim_core::cards::Colors::from_letters("B"));
    assert!(values::protected_from(&g, a, w) && values::protected_from(&g, a, b), "protection from white and black");
    assert!(!values::protected_from(&g, a, sim_core::cards::Colors::from_letters("R")));
    // not blockable by black creatures (or white ones), blockable by others
    let blocker_b = perm(&mut g, P1, "Grave Titan");
    let blocker_w = perm(&mut g, P1, "Serra Angel");
    let blocker_g = perm(&mut g, P1, "Llanowar Elves");
    assert!(!combat::can_block(&g, blocker_b, a), "a black creature cannot block it");
    assert!(!combat::can_block(&g, blocker_w, a), "nor a white one");
    assert!(combat::can_block(&g, blocker_g, a), "a green one can");
    // not targetable by a black spell: the AI's legal targets for Hero's Downfall leave it out
    let spell = card(&g, DOWNFALL);
    let targets = sim_core::engine::removal::legal_targets(&g, P1, "destroy", "cp", false, Some(spell));
    assert!(!targets.contains(&a), "a black spell cannot target it");
    // combat damage to a player: 3 life, then a creature card from the graveyard to the hand ("up to one")
    let dead = card(&g, "Mother of Runes");
    g.player_mut(P0).gy.push(dead);
    let life = g.player(P0).life;
    hit_player(&mut g, a, P1);
    assert_eq!(g.player(P0).life, life + 3);
    assert!(g.player(P0).hand.contains(&dead) && !on_gy(&g, P0, dead), "the creature card came back: {:?}", g.log);
    // with no creature card in the graveyard: only the life
    let life = g.player(P0).life;
    hit_player(&mut g, a, P1);
    assert_eq!(g.player(P0).life, life + 3);
}

#[test]
fn sword_of_light_and_shadow_a_person_may_return_none() {
    let mut g = gix_table();
    let (_s, a) = equipped(&mut g, P0);
    let dead = card(&g, "Mother of Runes");
    g.player_mut(P0).gy.push(dead);
    // says no to "return a card?": "up to one"
    let h = person(&mut g, P0, |r, _| if r.contains("return a card") { Some(1) } else { None });
    hit_player(&mut g, a, P1);
    assert!(on_gy(&g, P0, dead), "declined: it stays in the graveyard; asked {:?}", questions(&h));
    assert_eq!(g.player(P0).life, 43, "the 3 life is not a choice");
}

#[test]
fn sword_of_light_and_shadow_necropotence_exiles_a_discarded_creature_first() {
    // Necropotence's trigger takes a discarded card out of the graveyard before the Sword can return it
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    let (_s, a) = equipped(&mut g, P0);
    let titan = hand(&mut g, P0, &["Grave Titan"])[0];
    zones::discard_cards(&mut g, P0, &[titan]).unwrap();
    assert!(!on_gy(&g, P0, titan) && g.player(P0).exile.contains(&titan), "exiled, not in the graveyard");
    let life = g.player(P0).life;
    hit_player(&mut g, a, P1);
    assert_eq!(g.player(P0).life, life + 3);
    assert!(!g.player(P0).hand.contains(&titan), "the Sword found no creature card: {:?}", g.log);
}

// ======================================================== Fell the Profane // Fell Mire (the land face)
fn fell_hand(g: &mut Game) -> CardId {
    hand(g, P0, &[FELL])[0]
}

fn land_of(g: &Game, p: PlayerId, c: CardId) -> PermId {
    *g.player(p).lands.iter().rev().find(|&&l| g.perm(l).card() == c).expect("the card is on the battlefield as a land")
}

#[test]
fn fell_mire_land_pays_three_or_tapped_ai_and_person() {
    // the AI, short of lands, with its life too low to pay: a tapped land, no life paid
    let mut g = gix_table();
    g.player_mut(P0).life = 13;
    let c = fell_hand(&mut g);
    let o = hand_options(&mut g, c, P0, Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    let l = land_of(&g, P0, c);
    assert!(g.perm(l).tapped && g.player(P0).life == 13);
    assert!(g.perm(l).data.truthy(DataKey::LandFace) && !g.is_creature(l), "only a land");
    assert!(!g.player(P0).hand.contains(&c));
    assert!(hand_options(&mut g, c, P0, Some(false)).is_empty(), "the card is gone and the land drop used");
    // it taps for {B}
    g.perm_mut(l).tapped = false;
    assert!(mana::can_pay(&g, P0, 0, "B", false));
    assert!(!mana::can_pay(&g, P0, 0, "W", false));

    // the AI with life to spare on an early turn pays 3 and it enters untapped
    let mut g = gix_table();
    let c = fell_hand(&mut g);
    let o = hand_options(&mut g, c, P0, Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    let l = land_of(&g, P0, c);
    assert!(!g.perm(l).tapped, "{:?}", g.log);
    assert_eq!(g.player(P0).life, 37);

    // a person who says yes: untapped, 3 life; who says no: tapped, the life kept
    for (answer, tapped, life) in [(0usize, false, 37), (1, true, 40)] {
        let mut g = gix_table();
        let h = person(&mut g, P0, move |r, _| if r.contains("pay 3 life") { Some(answer) } else { None });
        let c = fell_hand(&mut g);
        let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
        let (_, o) = ways.into_iter().find(|(l, _)| l.contains("as a land")).expect("a person can play it as a land");
        assert!(sim_core::human::alt::run(&mut g, P0, c, &o).unwrap().is_none());
        let l = land_of(&g, P0, c);
        assert_eq!((g.perm(l).tapped, g.player(P0).life), (tapped, life), "{:?}", questions(&h));
        assert_eq!(g.player(P0).lands_played, 1);
    }
}

#[test]
fn fell_mire_a_person_with_other_lands_in_hand_and_four_lands_out() {
    // the AI's heuristics (fewer than 4 lands, no other land in hand) do not bind a person
    let mut g = gix_table();
    let _h = person(&mut g, P0, |_, _| Some(1));
    lands(&mut g, P0, "Swamp", 5, false);
    hand(&mut g, P0, &["Swamp"]);
    let c = fell_hand(&mut g);
    assert_eq!(hand_options(&mut g, c, P0, Some(false)).len(), 1);
    assert!(hand_options(&mut g, c, P0, None).is_empty(), "not at instant speed");
    g.active = Some(P1);
    assert!(hand_options(&mut g, c, P0, Some(false)).is_empty(), "not on an opponent's turn");
    // the AI would not (a land in hand, five lands out)
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 5, false);
    hand(&mut g, P0, &["Swamp"]);
    let c = fell_hand(&mut g);
    assert!(hand_options(&mut g, c, P0, Some(false)).is_empty());
}

#[test]
fn adv_fell_mire_counts_one_land_drop() {
    // playing Fell Mire uses the land drop: a Swamp cannot follow, and after a Swamp Fell Mire is not offered
    let mut g = gix_table();
    let _h = person(&mut g, P0, |r, _| if r.contains("pay 3 life") { Some(1) } else { None });
    let c = fell_hand(&mut g);
    let swamp = hand(&mut g, P0, &["Swamp"])[0];
    let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    let (_, o) = ways.into_iter().find(|(l, _)| l.contains("as a land")).unwrap();
    assert!(sim_core::human::alt::run(&mut g, P0, c, &o).unwrap().is_none());
    assert_eq!(g.player(P0).lands_played, 1);
    assert!(hand_options(&mut g, c, P0, Some(false)).is_empty(), "the card is gone");
    assert!(g.player(P0).hand.contains(&swamp), "the Swamp is still in the hand");
    // the other order: a Swamp first, then Fell Mire is not offered and cannot be forced
    let mut g = gix_table();
    let _h = person(&mut g, P0, |_, _| Some(1));
    let c = fell_hand(&mut g);
    g.player_mut(P0).lands_played = 1;
    assert!(hand_options(&mut g, c, P0, Some(false)).is_empty());
    let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    assert!(ways.iter().all(|(l, _)| !l.contains("as a land")), "{:?}", ways.iter().map(|w| &w.0).collect::<Vec<_>>());
    // an extra land drop (Exploration-like) allows both
    g.player_mut(P0).extra_land_now = 1;
    assert_eq!(hand_options(&mut g, c, P0, Some(false)).len(), 1);
    // and the AI path refuses to play it with no drop left even when called directly
    let mut g = gix_table();
    let c = fell_hand(&mut g);
    g.player_mut(P0).lands_played = 1;
    assert!(!gb::fell_go(&mut g, P0, c.0 as i64).unwrap(), "no land drop left: refused");
    assert!(g.player(P0).lands.is_empty() && g.player(P0).hand.contains(&c));
}

#[test]
fn adv_fell_mire_from_moonstone_exile() {
    // L3: Fell the Profane exiled by Moonstone, Harsh Mistress (held in the hand list with its play mark) is playable from
    // exile as the land face, and the mark goes with it
    let mut g = gix_table();
    perm(&mut g, P0, MOONSTONE);
    let h = person(&mut g, P0, |r, _| if r.contains("pay 3 life") { Some(1) } else { Some(0) });
    let c = fell_hand(&mut g);
    zones::discard_cards(&mut g, P0, &[c]).unwrap();
    assert!(!on_gy(&g, P0, c), "Moonstone exiled it: {:?} {:?}", g.log, questions(&h));
    assert!(g.player(P0).impulse_long.iter().any(|&(x, _)| x == c), "marked playable");
    assert!(g.player(P0).hand.contains(&c), "held in the hand list");
    assert!(!values::hand_proper(&g, P0).contains(&c), "but not a card of the hand");
    let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    let (_, o) = ways.into_iter().find(|(l, _)| l.contains("as a land")).expect("offered as a land from exile");
    assert!(sim_core::human::alt::run(&mut g, P0, c, &o).unwrap().is_none());
    let l = land_of(&g, P0, c);
    assert!(g.perm(l).data.truthy(DataKey::LandFace));
    assert!(!g.player(P0).hand.contains(&c), "left the hand list");
    assert!(
        g.player(P0).impulse_long.iter().all(|&(x, _)| x != c),
        "the play mark is gone: {:?}",
        g.player(P0).impulse_long
    );
    assert!(g.player(P0).exile.iter().all(|&x| x != c));
    // the AI: the same, through its land option (Moonstone's accept rule: the card can be played by its next turn)
    let mut g = gix_table();
    perm(&mut g, P0, MOONSTONE);
    lands(&mut g, P0, "Swamp", 3, false);
    let c = fell_hand(&mut g);
    zones::discard_cards(&mut g, P0, &[c]).unwrap();
    assert!(g.player(P0).impulse_long.iter().any(|&(x, _)| x == c), "the AI exiled it: {:?}", g.log);
    let o = hand_options(&mut g, c, P0, Some(false));
    assert_eq!(o.len(), 1, "{:?}", g.log);
    assert!(perform(&mut g, P0, &o[0]));
    let _ = land_of(&g, P0, c);
    assert!(g.player(P0).impulse_long.iter().all(|&(x, _)| x != c));
    assert!(!g.player(P0).hand.contains(&c));
}

#[test]
fn fell_mire_under_spelunking_enters_untapped_and_pays_nothing() {
    let mut g = gix_table();
    perm(&mut g, P0, "Spelunking");
    let _h = person(&mut g, P0, |r, _| {
        assert!(!r.contains("pay 3 life"), "nothing to ask: {r}");
        Some(0)
    });
    let c = fell_hand(&mut g);
    let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    let (_, o) = ways.into_iter().find(|(l, _)| l.contains("as a land")).unwrap();
    assert!(sim_core::human::alt::run(&mut g, P0, c, &o).unwrap().is_none());
    let l = land_of(&g, P0, c);
    assert!(!g.perm(l).tapped);
    assert_eq!(g.player(P0).life, 40);
}

#[test]
fn fell_mire_spelunking_and_thalia_together_enter_untapped_with_nothing_paid() {
    // Spelunking is checked first (the order `land_enters_tapped` uses): untapped, and nothing is asked or paid, for the AI
    // and for a person, although an opposing Thalia would tap a nonbasic land
    let mut g = gix_table();
    perm(&mut g, P0, "Spelunking");
    perm(&mut g, P1, "Thalia, Heretic Cathar");
    let c = fell_hand(&mut g);
    assert!(gb::fell_go(&mut g, P0, c.0 as i64).unwrap());
    let l = land_of(&g, P0, c);
    assert!(!g.perm(l).tapped && g.player(P0).life == 40, "AI: {:?}", g.log);

    let mut g = gix_table();
    perm(&mut g, P0, "Spelunking");
    perm(&mut g, P1, "Thalia, Heretic Cathar");
    let _h = person(&mut g, P0, |r, _| {
        assert!(!r.contains("pay 3 life"), "nothing to ask: {r}");
        Some(0)
    });
    let c = fell_hand(&mut g);
    let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    let (_, o) = ways.into_iter().find(|(l, _)| l.contains("as a land")).unwrap();
    assert!(sim_core::human::alt::run(&mut g, P0, c, &o).unwrap().is_none());
    let l = land_of(&g, P0, c);
    assert!(!g.perm(l).tapped && g.player(P0).life == 40);
}

#[test]
fn fell_mire_under_blood_moon_is_a_mountain_and_still_only_a_land() {
    let mut g = gix_table();
    perm(&mut g, P1, "Blood Moon");
    let _h = person(&mut g, P0, |r, _| {
        assert!(!r.contains("pay 3 life"), "Blood Moon takes the ability away: {r}");
        Some(0)
    });
    let c = fell_hand(&mut g);
    let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    let (_, o) = ways.into_iter().find(|(l, _)| l.contains("as a land")).unwrap();
    assert!(sim_core::human::alt::run(&mut g, P0, c, &o).unwrap().is_none());
    let l = land_of(&g, P0, c);
    assert!(g.perm(l).data.truthy(DataKey::LandFace), "the face is not an ability: it stays a land");
    assert!(!g.is_creature(l));
    assert_eq!(g.player(P0).life, 40);
}

// ======================================================== the person paths of the practice trigger probe
#[test]
fn falkenrath_noble_a_person_names_the_player_who_loses_one() {
    let mut g = table_with(&["gix", "sheoldred", "emet_selch_retired"], 7, 40);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    perm(&mut g, P0, "Falkenrath Noble");
    let victim = token(&mut g, P1, 1);
    // the candidates are the living players in seat order, you first: the third is P2
    let h = person(&mut g, P0, |r, ch| if r.contains("Falkenrath Noble") { Some(ch.len() - 1) } else { None });
    let before: Vec<i32> = [P0, P1, P2].iter().map(|&p| g.player(p).life).collect();
    zones::die(&mut g, victim, "destroy").unwrap();
    let after: Vec<i32> = [P0, P1, P2].iter().map(|&p| g.player(p).life).collect();
    let q = questions(&h);
    assert!(q.iter().any(|s| s.contains("Falkenrath Noble")), "the person is asked: {q:?}");
    assert_eq!(after, vec![before[0] + 1, before[1], before[2] - 1], "P2 lost 1 and you gained 1: {:?}", g.log);
}

#[test]
fn sangromancer_a_person_may_decline_the_life() {
    for (answer, gain) in [(0usize, 3), (1, 0)] {
        let mut g = gix_table();
        perm(&mut g, P0, "Sangromancer");
        let c = hand(&mut g, P1, &["Island"])[0];
        let h = person(&mut g, P0, move |r, _| if r.contains("Sangromancer") { Some(answer) } else { None });
        let life = g.player(P0).life;
        zones::discard_cards(&mut g, P1, &[c]).unwrap();
        assert_eq!(g.player(P0).life, life + gain, "answer {answer}: {:?}", questions(&h));
        assert!(questions(&h).iter().any(|s| s.contains("Sangromancer")));
    }
}

/// Rankle connects for a person who answers the three mode questions with `answers` (0 = yes); each player has two cards in
/// hand and the opponent a Llanowar Elves: (the person's life change, their hand, the opponent's hand, the opponent's
/// creatures, the person's creatures)
fn rankle(answers: [usize; 3]) -> (i32, usize, usize, usize, usize) {
    let mut g = gix_table();
    let r = perm(&mut g, P0, "Rankle, Master of Pranks");
    token(&mut g, P0, 1);
    perm(&mut g, P1, "Llanowar Elves");
    hand(&mut g, P0, &["Island", "Swamp"]);
    hand(&mut g, P1, &["Island", "Swamp"]);
    let _h = person(&mut g, P0, move |q, _| {
        if q.contains("discards a card?") {
            Some(answers[0])
        } else if q.contains("loses 1 life and draws") {
            Some(answers[1])
        } else if q.contains("sacrifices a creature of their choice?") {
            Some(answers[2])
        } else {
            Some(0)
        }
    });
    let life = g.player(P0).life;
    g.step = Step::Combat;
    sim_core::engine::hooks::fire_trigger(
        &mut g,
        Event::CombatDamage,
        Call::CombatDamage { p: P0, a: r, d: P1, dmg: 3 },
    )
    .unwrap();
    let creatures =
        |g: &Game, p: PlayerId| g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count();
    (
        g.player(P0).life - life,
        values::hand_proper(&g, P0).len(),
        values::hand_proper(&g, P1).len(),
        creatures(&g, P1),
        creatures(&g, P0),
    )
}

#[test]
fn rankle_a_person_chooses_any_number_of_modes_none_included() {
    assert_eq!(rankle([1, 1, 1]), (0, 2, 2, 1, 2), "none chosen: nothing happens");
    assert_eq!(rankle([0, 1, 1]), (0, 1, 1, 1, 2), "discard only");
    assert_eq!(rankle([1, 0, 1]), (-1, 3, 3, 1, 2), "lose 1 and draw only");
    assert_eq!(rankle([1, 1, 0]), (0, 2, 2, 0, 1), "sacrifice only: each player loses a creature");
    assert_eq!(rankle([0, 0, 0]), (-1, 2, 2, 0, 1), "all three");
}

#[test]
fn liliana_of_the_veil_a_person_picks_the_player_who_sacrifices_and_may_cancel() {
    let mut g = table_with(&["gix", "sheoldred", "emet_selch_retired"], 7, 40);
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(li).loyalty = Some(3);
    let a = perm(&mut g, P1, "Grave Titan");
    let b = perm(&mut g, P2, "Llanowar Elves");
    // a cancelled choice costs nothing
    let h = person(&mut g, P0, |_, _| None);
    let ab = sim_core::human::cards::abilities(&g, P0, li)
        .unwrap()
        .into_iter()
        .find(|x| x.label.contains("-2"))
        .expect("the -2 is listed");
    (ab.act)(&mut g, P0, li).unwrap();
    assert_eq!(g.perm(li).loyalty, Some(3), "cancelled: no loyalty paid {:?}", questions(&h));
    assert!(g.perm(a).on_bf && g.perm(b).on_bf);
    // the person names the third player: that player's only creature is sacrificed
    // the candidates are the living players, you first: the third is P2
    let h = person(&mut g, P0, |r, _| if r.contains("which player sacrifices") { Some(2) } else { Some(0) });
    (ab.act)(&mut g, P0, li).unwrap();
    assert_eq!(g.perm(li).loyalty, Some(1), "-2 paid");
    let q = questions(&h);
    assert!(q.iter().any(|s| s.contains("which player sacrifices")), "{q:?}");
    assert!(g.perm(a).on_bf && !g.perm(b).on_bf, "P2's only creature was sacrificed: {:?}", g.log);
}

// ======================================================== Liliana of the Veil -6 for a person
/// Liliana of the Veil for P0 at 7 loyalty, P1 with Grave Titan and Llanowar Elves; returns (Liliana, Titan, Elves)
fn lotv_table() -> (Game, PermId, PermId, PermId) {
    let mut g = gix_table();
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(li).loyalty = Some(7);
    let titan = perm(&mut g, P1, "Grave Titan");
    let elves = perm(&mut g, P1, "Llanowar Elves");
    (g, li, titan, elves)
}

fn lotv_minus6(g: &Game, li: PermId) -> sim_core::human::abilities::PermAbility {
    sim_core::human::cards::abilities(g, P0, li)
        .unwrap()
        .into_iter()
        .find(|x| x.label.contains("-6"))
        .expect("the -6 is listed")
}

#[test]
fn liliana_of_the_veil_minus_six_a_person_names_the_target_and_splits_the_piles() {
    let (mut g, li, titan, elves) = lotv_table();
    // target the second player (the list is you first), split the piles themselves: Titan alone in pile 1
    let h = person(&mut g, P0, |r, _| {
        if r.contains("which player separates") {
            Some(1)
        } else if r.contains("Separate the piles") {
            Some(0)
        } else if r.contains("goes in which pile") {
            Some(if r.contains("Grave Titan") { 0 } else { 1 })
        } else {
            Some(0)
        }
    });
    let ab = lotv_minus6(&g, li);
    let things = sim_core::impls::rules::stuff_of(&g, P1).len();
    assert!((ab.act)(&mut g, P0, li).unwrap().is_none());
    let q = questions(&h);
    assert!(q.iter().any(|s| s.contains("which player separates")), "{q:?}");
    assert!(q.iter().any(|s| s.contains("Separate the piles yourself")), "{q:?}");
    assert!(things >= 2);
    assert_eq!(
        q.iter().filter(|s| s.contains("goes in which pile")).count(),
        things,
        "one answer per permanent: {q:?}"
    );
    assert_eq!(g.perm(li).loyalty, Some(1), "-6 paid");
    // the AI chooser gives up the pile worth less to it: the Elves; the Titan stays
    assert!(g.perm(titan).on_bf && !g.perm(elves).on_bf, "{:?}", g.log);

    // the same piles the other way round: the person's split decides what is lost
    let (mut g, li, titan, elves) = lotv_table();
    let _h = person(&mut g, P0, |r, _| {
        // everything goes in pile 1 (answer 0): the AI sacrifices the empty pile
        if r.contains("which player separates") { Some(1) } else { Some(0) }
    });
    let ab = lotv_minus6(&g, li);
    assert!((ab.act)(&mut g, P0, li).unwrap().is_none());
    assert!(g.perm(titan).on_bf && g.perm(elves).on_bf, "nothing sacrificed from an empty pile: {:?}", g.log);

    // declining to split leaves it to the value-balanced split
    let (mut g, li, titan, elves) = lotv_table();
    let h = person(&mut g, P0, |r, _| {
        // the target, then "no" to separating the piles
        if r.contains("which player separates") || r.contains("Separate the piles") { Some(1) } else { Some(0) }
    });
    let ab = lotv_minus6(&g, li);
    assert!((ab.act)(&mut g, P0, li).unwrap().is_none());
    assert!(!questions(&h).iter().any(|s| s.contains("goes in which pile")), "{:?}", questions(&h));
    assert!(g.perm(titan).on_bf && !g.perm(elves).on_bf, "balanced: the weaker pile is lost: {:?}", g.log);
}

#[test]
fn liliana_of_the_veil_minus_six_a_cancelled_target_costs_no_loyalty() {
    let (mut g, li, titan, elves) = lotv_table();
    let h = person(&mut g, P0, |_, _| None);
    let ab = lotv_minus6(&g, li);
    assert!((ab.act)(&mut g, P0, li).unwrap().is_none());
    assert_eq!(g.perm(li).loyalty, Some(7), "cancelled: no loyalty paid {:?}", questions(&h));
    assert!(g.perm(titan).on_bf && g.perm(elves).on_bf);
    assert!(!questions(&h).iter().any(|s| s.contains("Separate the piles")), "{:?}", questions(&h));
}

#[test]
fn liliana_of_the_veil_minus_six_the_ai_ultimate_is_unchanged() {
    use sim_core::impls::rules::{LOTV_ULT, Stuff, stuff_of, stuff_value};
    // the AI's -6, run on cloned states: it equals the algorithm as it was before the split into target, piles and
    // resolution (greedy value-balanced piles, the chooser sacrifices the pile worth less), and draws no random number
    let mut g = table_with(&["gix", "sheoldred", "emet_selch_retired"], 7, 40);
    let li = perm(&mut g, P0, "Liliana of the Veil");
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, "Sol Ring");
    perm(&mut g, P2, "Llanowar Elves");
    lands(&mut g, P1, "Swamp", 3, false);
    g.player_mut(P1).treasures = 2;
    g.log = Some(vec![]);
    let mut a = g.clone();
    let mut b = g.clone();
    (LOTV_ULT.eff)(&mut a, P0, li).unwrap();
    (LOTV_ULT.eff)(&mut b, P0, li).unwrap();
    assert_eq!(a.log, b.log, "deterministic");
    // the reference: the opponent with the most on the table (P1), piles and chooser as before
    let q = P1;
    let mut items: Vec<(Stuff, f64)> = stuff_of(&g, q).into_iter().map(|s| (s, stuff_value(&g, q, s))).collect();
    items.sort_by(|x, y| y.1.total_cmp(&x.1));
    let (mut pa, mut pb) = (vec![], vec![]);
    let (mut sa, mut sb) = (0.0, 0.0);
    for (s, v) in items {
        if sa <= sb {
            pa.push(s);
            sa += v;
        } else {
            pb.push(s);
            sb += v;
        }
    }
    let lost = if sa < sb { pa } else { pb };
    let lost_perms: Vec<PermId> =
        lost.iter().filter_map(|s| if let Stuff::Perm(m) = s { Some(*m) } else { None }).collect();
    let lost_tokens = lost.iter().filter(|s| matches!(s, Stuff::Token("Treasure"))).count() as u32;
    for m in g.player(q).perms.iter().chain(g.player(q).lands.iter()) {
        assert_eq!(a.perm(*m).on_bf, !lost_perms.contains(m), "{:?}: {:?}", g.perm(*m).name, a.log);
    }
    assert_eq!(a.player(q).treasures, 2 - lost_tokens);
    assert!(a.log.as_ref().unwrap().iter().any(|l| l.contains("sacrifices pile")), "{:?}", a.log);
    assert_eq!(a.player(P2).perms.len(), g.player(P2).perms.len(), "the other opponent is untouched");
    assert_eq!(a.rng.random(), g.clone().rng.random(), "no random number drawn");
}
