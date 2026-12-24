//! Adversarial tests for the Gix discard engine, batch D (an independent reviewer's tests, not the author's): the eight
//! backup cards (Bitterblossom, Bitterbloom Bearer, Drana, Doom Whisperer, Hero's Downfall, Ravenous Chupacabra, Sword of
//! Light and Shadow, Fell the Profane // Fell Mire), the person paths added to clear the practice trigger probe (Falkenrath
//! Noble's target and the shared `lose_life` arm, Sangromancer, Rankle, Liliana of the Veil -2) and the shared-code lines
//! (the Blood Moon line in `cardcode::land_etb`, `may_window_ask`).
//!
//! Every test here runs: a test is named for what it protects. Probe hooks sit on Sol Ring (a card with no rules of its
//! own) and write to a thread-local log. A `CardId` is a card DEFINITION: two Swamps are the same id.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, combat, mana, turn, values, zones};
use sim_core::flow::Res;
use sim_core::hooks::{Opt, Src};
use sim_core::ids::CardId;
use sim_core::impls::gix_backup as gb;
use sim_core::state::{Ctx, DataKey, Step};
use std::cell::RefCell;
use std::sync::Arc;

const PROBE: &str = "Sol Ring";
const BLOSSOM: &str = "Bitterblossom";
const BEARER: &str = "Bitterbloom Bearer";
const DRANA: &str = "Drana, Liberator of Malakir";
const WHISPERER: &str = gb::DOOM_WHISPERER;
const DOWNFALL: &str = "Hero's Downfall";
const CHUPACABRA: &str = "Ravenous Chupacabra";
const SWORD: &str = "Sword of Light and Shadow";
const FELL: &str = gb::FELL;
const NECRO: &str = "Necropotence";
const MARVIN: &str = "Marvin, Murderous Mimic";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn probe_discard(g: &mut Game, _s: Src, q: PlayerId, c: CardId) -> Res {
    log(format!("discard {} p{}", g.db.get(c).name, q.0));
    Ok(())
}

fn probe_togy(g: &mut Game, _s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    let names: Vec<String> = cards.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    log(format!("togy {} p{}", names.join(","), q.0));
    Ok(())
}

fn probe_land_play(g: &mut Game, _s: Src, p: PlayerId, c: CardId) -> Res {
    log(format!("land_play {} p{}", g.db.get(c).name, p.0));
    Ok(())
}

fn table_probe(keys: &[&str], seed: u64) -> Game {
    LOG.with(|l| l.borrow_mut().clear());
    let mut g = table_with(keys, seed, 40);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let c = r.card(&g.db, PROBE).unwrap();
    c.discard = Some(probe_discard);
    c.cards_to_gy = Some(probe_togy);
    c.land_play = Some(probe_land_play);
    g.registry = Arc::new(r);
    for p in 0..keys.len() {
        g.player_mut(PlayerId(p as u8)).hand.clear();
    }
    g.active = Some(P0);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    g
}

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

fn tokens_with(g: &Game, p: PlayerId, ty: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).token && values::has_type(g, m, ty)).collect()
}

fn on_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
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

fn land_of(g: &Game, p: PlayerId, c: CardId) -> PermId {
    *g.player(p).lands.iter().rev().find(|&&l| g.perm(l).card() == c).expect("the card is on the battlefield as a land")
}

fn fell_hand(g: &mut Game) -> CardId {
    hand(g, P0, &[FELL])[0]
}

/// a person plays Fell Mire as a land through the hand alternatives (the way the browser offers it)
fn person_plays_fell_land(g: &mut Game, c: CardId) {
    let ways = sim_core::human::alt::hand_alts(g, P0, c).unwrap();
    let (_, o) = ways.into_iter().find(|(l, _)| l.contains("as a land")).expect("a person can play it as a land");
    sim_core::human::alt::run(g, P0, c, &o).unwrap();
}

/// the last choice that is not "cancel"
fn last_player(r: &Request) -> Answer {
    let n = r.choices.iter().filter(|c| *c != "cancel").count();
    Answer::Pick(n.saturating_sub(1))
}

/// a person (seat p) uses the ability of permanent m whose label contains `word` ("" = the first), answering every other
/// question with `answer`; returns the script (its questions are `h.asked()`)
fn use_ability(
    g: &mut Game,
    p: PlayerId,
    m: PermId,
    word: &'static str,
    answer: impl Fn(&Request) -> Answer + Send + 'static,
) -> Arc<ScriptHuman> {
    let i = g.player(p).perms.iter().position(|&x| x == m).unwrap();
    let labels: Vec<String> = sim_core::human::human::abilities_of(g, p, m).unwrap().into_iter().map(|a| a.0).collect();
    let k = labels.iter().position(|l| l.contains(word)).unwrap_or_else(|| panic!("no ability {word:?} in {labels:?}"));
    let used = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return if used.swap(true, std::sync::atomic::Ordering::SeqCst) {
                Answer::Action(json!({"do": "pass"}))
            } else {
                Answer::Action(json!({"do": "use", "perm": i}))
            };
        }
        if r.prompt.contains("which ability?") {
            return Answer::Pick(k);
        }
        answer(r)
    }));
    h.set_autopass("all");
    g.humans.add(p, h.clone());
    sim_core::human::human::human_main(g, p, false).unwrap();
    h
}

// ================================================================== 1. Fell the Profane // Fell Mire
#[test]
fn adv_fell_mire_under_blood_moon_taps_for_red_not_black() {
    // Blood Moon: nonbasic lands are Mountains: the land face taps for {R} and no longer for {B}
    let mut g = gix_table();
    perm(&mut g, P1, "Blood Moon");
    let _h = person(&mut g, P0, |_, _| Some(0));
    let c = fell_hand(&mut g);
    person_plays_fell_land(&mut g, c);
    let l = land_of(&g, P0, c);
    assert!(g.perm(l).data.truthy(DataKey::LandFace));
    g.perm_mut(l).tapped = false;
    // (a person's payment is from a pool, so read the land's mana unit itself)
    let u = mana::mana_units(&g, P0, false);
    assert_eq!(u.len(), 1);
    assert_eq!(u[0].cols, sim_core::cards::Colors::from_letters("R"), "a Mountain taps for R, not B: {:?}", g.log);
}

#[test]
fn adv_fell_mire_person_at_three_life_may_pay_and_loses_two_does_not_get_asked() {
    // CR 119.4: a player may pay life equal to or less than their life total, so at 3 life the question is asked and a
    // yes puts the player at 0 (they lose); at 2 life the payment is not possible: nothing is asked and it enters tapped
    let mut g = gix_table();
    g.player_mut(P0).life = 3;
    let h = person(&mut g, P0, |r, _| if r.contains("pay 3 life") { Some(0) } else { None });
    let c = fell_hand(&mut g);
    person_plays_fell_land(&mut g, c);
    assert!(questions(&h).iter().any(|s| s.contains("pay 3 life")), "asked at 3 life: {:?}", questions(&h));
    assert_eq!(g.player(P0).life, 0);
    assert!(!g.player(P0).alive, "0 life: the person lost");

    let mut g = gix_table();
    g.player_mut(P0).life = 2;
    let h = person(&mut g, P0, |_, _| Some(0));
    let c = fell_hand(&mut g);
    person_plays_fell_land(&mut g, c);
    assert!(!questions(&h).iter().any(|s| s.contains("pay 3 life")), "not asked at 2 life: {:?}", questions(&h));
    let l = land_of(&g, P0, c);
    assert!(g.perm(l).tapped && g.player(P0).life == 2 && g.player(P0).alive);
}

#[test]
fn adv_fell_mire_person_says_no_at_three_life_lives_tapped() {
    let mut g = gix_table();
    g.player_mut(P0).life = 3;
    let _h = person(&mut g, P0, |r, _| if r.contains("pay 3 life") { Some(1) } else { None });
    let c = fell_hand(&mut g);
    person_plays_fell_land(&mut g, c);
    let l = land_of(&g, P0, c);
    assert!(g.perm(l).tapped && g.player(P0).life == 3 && g.player(P0).alive);
}

#[test]
fn adv_fell_mire_no_life_is_paid_when_an_opposing_thalia_taps_it_anyway() {
    // Thalia, Heretic Cathar: "Creatures and nonbasic lands your opponents control enter tapped." Paying 3 life then buys
    // nothing, and the engine's own pay-life lands (`play_land_card`) neither ask nor pay in that case.
    let mut g = gix_table();
    perm(&mut g, P1, "Thalia, Heretic Cathar");
    let c = fell_hand(&mut g);
    let life = g.player(P0).life;
    assert!(gb::fell_go(&mut g, P0, c.0 as i64).unwrap());
    let l = land_of(&g, P0, c);
    assert!(g.perm(l).tapped, "Thalia: it enters tapped");
    assert_eq!(g.player(P0).life, life, "the AI paid 3 life for nothing: {:?}", g.log);
}

#[test]
fn adv_fell_mire_person_is_not_asked_to_pay_under_an_opposing_thalia() {
    let mut g = gix_table();
    perm(&mut g, P1, "Thalia, Heretic Cathar");
    let h = person(&mut g, P0, |_, _| Some(0));
    let c = fell_hand(&mut g);
    person_plays_fell_land(&mut g, c);
    assert!(!questions(&h).iter().any(|s| s.contains("pay 3 life")), "asked: {:?}", questions(&h));
    assert_eq!(g.player(P0).life, 40);
}

#[test]
fn adv_fell_mire_one_land_drop_land_play_hook_once_and_the_ai_cannot_follow_with_a_swamp() {
    // the AI path: the land play hook fires once, lands_played is 1, and the AI's normal land play then adds no second land
    let mut g = table_probe(&["gix", "sheoldred"], 7);
    perm(&mut g, P1, PROBE); // the probe's hooks are live while a Sol Ring is on the battlefield
    g.player_mut(P0).life = 13; // too low to pay: no life question
    let c = fell_hand(&mut g);
    let o = hand_options(&mut g, c, P0, Some(false));
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, &o[0]));
    assert_eq!(g.player(P0).lands_played, 1);
    let plays: Vec<String> = logged().into_iter().filter(|s| s.starts_with("land_play")).collect();
    assert_eq!(plays.len(), 1, "one land play event: {plays:?}");
    hand(&mut g, P0, &["Swamp"]);
    let lands_before = g.player(P0).lands.len();
    turn::more_lands(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).lands.len(), lands_before, "no second land drop: {:?}", g.log);
    // a second call of the AI's own play for the same card is refused (the card is gone, the drop is used)
    assert!(!gb::fell_go(&mut g, P0, c.0 as i64).unwrap());
}

#[test]
fn adv_fell_mire_ai_does_not_offer_it_with_four_lands_or_a_land_in_hand_or_in_a_second_main_with_a_land_played() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 4, false);
    let c = fell_hand(&mut g);
    assert!(hand_options(&mut g, c, P0, Some(false)).is_empty(), "four lands: it is a spell");
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    hand(&mut g, P0, &["Swamp"]);
    let c = fell_hand(&mut g);
    assert!(hand_options(&mut g, c, P0, Some(false)).is_empty(), "a Swamp in hand: that is the land drop");
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let c = fell_hand(&mut g);
    assert_eq!(hand_options(&mut g, c, P0, Some(true)).len(), 1, "second main phase, no land yet: offered");
    assert!(hand_options(&mut g, c, P0, None).is_empty(), "never at instant speed");
    g.player_mut(P0).lands_played = 1;
    assert!(hand_options(&mut g, c, P0, Some(true)).is_empty(), "the land drop is used");
}

#[test]
fn adv_fell_mire_destroyed_as_a_land_goes_to_the_graveyard_as_the_card() {
    // played as a land and then destroyed (a land destruction effect): the card goes to the graveyard as the card
    let mut g = gix_table();
    g.player_mut(P0).life = 13;
    let c = fell_hand(&mut g);
    let o = hand_options(&mut g, c, P0, Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    let l = land_of(&g, P0, c);
    turn::remove_land(&mut g, P0, l, Some(zones::Zone::Gy));
    assert!(on_gy(&g, P0, c) && !g.player(P0).lands.contains(&l));
}

// ================================================================== 2. Doom Whisperer
fn whisperer_table() -> (Game, PermId) {
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    g.active = Some(P1);
    g.step = Step::End;
    g.player_mut(P0).life = 30;
    (g, m)
}

#[test]
fn adv_doom_whisperer_end_of_turn_window_surveils_once_then_not_again_until_the_next_turn() {
    // the real end-of-turn window (brain::end_of_turn_window): its loop runs up to six times, the rule says once a turn
    let mut g = gix_table();
    let _m = perm(&mut g, P0, WHISPERER);
    g.round = 2;
    g.active = Some(P1); // the previous seat's turn ended
    g.step = Step::End;
    g.player_mut(P0).life = 30;
    sim_core::ai::brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 28, "once: {:?}", g.log);
    sim_core::ai::brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 28, "a second window in the same turn does nothing");
    // its own turn: never in a main phase
    g.active = Some(P0);
    g.step = Step::Main1;
    g.round = 3;
    let s = sim_core::ai::brain::Situation::new(&g, P0);
    let o = sim_core::ai::brain::hook_options(&mut g, P0, &s, Some(false)).unwrap();
    assert!(
        !o.iter().any(|x| x.label.contains("Doom Whisperer")),
        "{:?}",
        o.iter().map(|x| &x.label).collect::<Vec<_>>()
    );
    // the next end-of-turn window (another round): once more
    g.round = 4;
    g.active = Some(P1);
    g.step = Step::End;
    sim_core::ai::brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 26, "a new turn stamp resets it: {:?}", g.log);
}

#[test]
fn adv_doom_whisperer_two_of_them_each_surveil_once_a_turn() {
    // "at most once a turn" is per Whisperer (the slot is keyed by the permanent): two Whisperers, two surveils
    let (mut g, a) = whisperer_table();
    let b = perm(&mut g, P0, WHISPERER);
    for m in [a, b] {
        let o = options(&mut g, m, P0, None);
        assert_eq!(o.len(), 1);
        assert!(perform(&mut g, P0, &o[0]));
    }
    assert_eq!(g.player(P0).life, 26);
    for m in [a, b] {
        assert!(options(&mut g, m, P0, None).is_empty());
    }
}

#[test]
fn adv_doom_whisperer_the_compiled_ability_is_gone_nothing_double_fires() {
    let (mut g, _m) = whisperer_table();
    let opts = sim_core::dsl::ability_options(&mut g, P0, false).unwrap();
    assert!(
        !opts.iter().any(|o| o.label.to_lowercase().contains("surveil") || o.label.contains("Doom")),
        "no compiled surveil option: {:?}",
        opts.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    sim_core::ai::brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 28, "paid exactly once: {:?}", g.log);
}

#[test]
fn adv_doom_whisperer_ai_surveil_is_not_a_discard_and_tergrid_necropotence_do_not_see_it() {
    let mut g = table_probe(&["gix", "sheoldred"], 7);
    perm(&mut g, P1, PROBE);
    let m = perm(&mut g, P0, WHISPERER);
    perm(&mut g, P0, NECRO);
    g.active = Some(P1);
    g.step = Step::End;
    g.player_mut(P0).life = 30;
    // a creature card the AI will send to the graveyard? Whatever it keeps or bins, nothing is discarded or exiled
    let exile = g.player(P0).exile.len();
    let o = options(&mut g, m, P0, None);
    assert!(perform(&mut g, P0, &o[0]));
    assert!(!logged().iter().any(|s| s.starts_with("discard")), "surveil is not a discard: {:?}", logged());
    assert_eq!(g.player(P0).exile.len(), exile, "Necropotence exiles discarded cards only");
}

#[test]
fn adv_doom_whisperer_surveil_to_graveyard_fires_cards_to_gy() {
    // the card goes to the graveyard (not a discard): the graveyard arrival is an event other cards see
    let mut g = table_probe(&["gix", "sheoldred"], 7);
    perm(&mut g, P1, PROBE);
    let m = perm(&mut g, P0, WHISPERER);
    // a person bins both cards
    let _h = person(&mut g, P0, |r, _| if r.starts_with("Surveil") { Some(1) } else { Some(0) });
    let a = sim_core::human::cards::abilities(&g, P0, m)
        .unwrap()
        .into_iter()
        .find(|a| a.label.contains("surveil"))
        .unwrap();
    let gy = g.player(P0).gy.len();
    assert!((a.act)(&mut g, P0, m).unwrap().is_none());
    assert_eq!(g.player(P0).gy.len(), gy + 2, "two cards binned");
    assert!(logged().iter().any(|s| s.starts_with("togy")), "CardsToGy heard: {:?}", logged());
}

#[test]
fn adv_doom_whisperer_a_person_surveil_prompts_each_card_and_binned_card_stays_in_the_graveyard_under_necropotence() {
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    perm(&mut g, P0, NECRO);
    let top2: Vec<CardId> = {
        let l = &g.player(P0).library;
        vec![l[l.len() - 1], l[l.len() - 2]]
    };
    let h = person(&mut g, P0, |r, _| if r.starts_with("Surveil") { Some(1) } else { Some(0) });
    let a = sim_core::human::cards::abilities(&g, P0, m)
        .unwrap()
        .into_iter()
        .find(|a| a.label.contains("surveil"))
        .unwrap();
    let life = g.player(P0).life;
    assert!((a.act)(&mut g, P0, m).unwrap().is_none());
    assert_eq!(g.player(P0).life, life - 2);
    let q = questions(&h);
    assert_eq!(q.iter().filter(|s| s.starts_with("Surveil")).count(), 2, "one question per card: {q:?}");
    for c in top2 {
        assert!(on_gy(&g, P0, c) || g.player(P0).hand.contains(&c) || g.player(P0).library.contains(&c));
        assert!(!g.player(P0).exile.contains(&c), "Necropotence exiles discards only, not a surveilled card");
    }
}

#[test]
fn adv_doom_whisperer_a_person_at_two_life_may_pay_and_loses_and_at_one_cannot() {
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    let _h = person(&mut g, P0, |_, _| Some(0));
    let a = sim_core::human::cards::abilities(&g, P0, m)
        .unwrap()
        .into_iter()
        .find(|a| a.label.contains("surveil"))
        .unwrap();
    g.player_mut(P0).life = 1;
    assert!((a.act)(&mut g, P0, m).unwrap().is_some(), "1 life: cannot pay 2");
    assert!(g.player(P0).alive && g.player(P0).life == 1);
    g.player_mut(P0).life = 2;
    assert!((a.act)(&mut g, P0, m).unwrap().is_none(), "2 life: payable (CR 119.4)");
    assert_eq!(g.player(P0).life, 0);
    assert!(!g.player(P0).alive, "paying to 0 loses at once");
}

#[test]
fn adv_doom_whisperer_a_person_with_an_empty_library_pays_and_nothing_breaks() {
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    g.player_mut(P0).library.clear();
    let _h = person(&mut g, P0, |_, _| Some(0));
    let a = sim_core::human::cards::abilities(&g, P0, m)
        .unwrap()
        .into_iter()
        .find(|a| a.label.contains("surveil"))
        .unwrap();
    assert!((a.act)(&mut g, P0, m).unwrap().is_none());
    assert_eq!(g.player(P0).life, 38);
}

#[test]
fn adv_doom_whisperer_marvin_borrows_it_for_the_ai_at_the_same_floor_and_once_a_turn_per_source() {
    let (mut g, w) = whisperer_table();
    let mv = perm(&mut g, P0, MARVIN);
    let o = options(&mut g, mv, P0, None);
    let borrowed: Vec<&Opt> = o.iter().filter(|x| x.label.contains("Doom Whisperer")).collect();
    assert_eq!(borrowed.len(), 1, "{:?}", o.iter().map(|x| &x.label).collect::<Vec<_>>());
    let b = borrowed[0].clone();
    assert!(perform(&mut g, P0, &b));
    assert_eq!(g.player(P0).life, 28);
    assert!(
        options(&mut g, mv, P0, None).iter().all(|x| !x.label.contains("Doom Whisperer")),
        "once a turn for Marvin"
    );
    // the Whisperer's own use is separate (its own permanent: a separate ability)
    assert_eq!(options(&mut g, w, P0, None).len(), 1);
    // below the floor Marvin never offers it
    g.player_mut(P0).life = 14;
    assert!(options(&mut g, mv, P0, Some(false)).iter().all(|x| !x.label.contains("Doom Whisperer")));
}

#[test]
fn adv_doom_whisperer_marvin_a_person_gets_the_ability_listed_with_marvin_as_the_source() {
    let mut g = gix_table();
    perm(&mut g, P0, WHISPERER);
    let mv = perm(&mut g, P0, MARVIN);
    let _h = person(&mut g, P0, |_, _| Some(0));
    let abs = sim_core::human::cards::abilities(&g, P0, mv).unwrap_or_default();
    let all = sim_core::human::abilities::permanent_abilities(&g, P0, mv);
    let labels: Vec<String> = abs.iter().chain(all.iter()).map(|a| a.label.clone()).collect();
    let marvin_ab = sim_core::human::model_gaps_a4::marvin_abilities(&g, P0, mv);
    assert!(
        marvin_ab.iter().any(|a| a.label.contains("Doom Whisperer") && a.label.contains("surveil")),
        "Marvin lists it for a person: {:?} {:?}",
        marvin_ab.iter().map(|a| &a.label).collect::<Vec<_>>(),
        labels
    );
}

// ================================================================== 3. Bitterblossom, Bitterbloom Bearer
#[test]
fn adv_bitterblossom_at_one_life_kills_its_controller_at_upkeep() {
    let mut g = gix_table();
    perm(&mut g, P0, BLOSSOM);
    g.player_mut(P0).life = 1;
    turn::upkeep(&mut g, P0).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!(g.player(P0).life, 0);
    assert!(!g.player(P0).alive, "lost: {:?}", g.log);
}

#[test]
fn adv_bitterblossom_and_bearer_in_a_four_player_game_only_the_controllers_upkeep() {
    let mut g = table_with(&["gix", "sheoldred", "emet_selch_retired", "gix"], 7, 40);
    perm(&mut g, P1, BLOSSOM);
    perm(&mut g, P1, BEARER);
    for p in [P0, P2, P3()] {
        g.active = Some(p);
        turn::upkeep(&mut g, p).unwrap();
    }
    assert_eq!(g.player(P1).life, 40, "not P1's upkeep: no life lost");
    assert!(tokens_with(&g, P1, "faerie").is_empty());
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap();
    assert_eq!(g.player(P1).life, 38, "one life each: {:?}", g.log);
    assert_eq!(tokens_with(&g, P1, "faerie").len(), 2);
}

#[allow(non_snake_case)]
fn P3() -> PlayerId {
    PlayerId(3)
}

#[test]
fn adv_bitterbloom_bearer_is_a_faerie_rogue_with_flash_and_flying() {
    let g = {
        let mut g = gix_table();
        perm(&mut g, P0, BEARER);
        g
    };
    let m = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).name == BEARER).unwrap();
    assert!(values::has_type(&g, m, "faerie") && values::has_type(&g, m, "rogue"));
    assert!(sim_core::dsl::has_kw(&g, m, "flying"));
    let c = card(&g, BEARER);
    assert!(g.db.get(c).tag(sim_core::tag::Tag::Flash), "flash");
}

#[test]
fn adv_mirkwood_bats_drains_each_opponent_for_a_bitterblossom_token_and_is_mandatory() {
    // Mirkwood Bats: "Whenever you create or sacrifice a token, each opponent loses 1 life." No "may", no target.
    let mut g = table_with(&["gix", "sheoldred", "emet_selch_retired"], 7, 40);
    perm(&mut g, P0, "Mirkwood Bats");
    perm(&mut g, P0, BLOSSOM);
    let _h = person(&mut g, P0, |_, _| Some(1)); // a "no" to anything it is asked
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!((g.player(P1).life, g.player(P2).life), (39, 39), "each opponent: {:?}", g.log);
    let asked = _h.asked().iter().filter(|r| r.kind != "priority").count();
    assert_eq!(asked, 0, "nothing to answer: {:?}", questions(&_h));
}

// ================================================================== 4. Drana
fn drana_combat(drana_first: bool) -> (i32, Game, PermId, PermId) {
    let mut g = gix_table();
    g.step = Step::Combat;
    let (d, other) = if drana_first {
        let d = perm(&mut g, P0, DRANA);
        let o = token(&mut g, P0, 3);
        (d, o)
    } else {
        let o = token(&mut g, P0, 3);
        let d = perm(&mut g, P0, DRANA);
        (d, o)
    };
    let life = g.player(P1).life;
    combat::combat(&mut g, P0).unwrap();
    (life - g.player(P1).life, g, d, other)
}

#[test]
fn adv_drana_damage_does_not_depend_on_the_order_the_attackers_entered_and_counters_land_once() {
    let (a, ga, da, oa) = drana_combat(true);
    let (b, gb_, db_, ob) = drana_combat(false);
    assert_eq!(a, b, "Drana first {a}, token first {b}: {:?} {:?}", ga.log, gb_.log);
    // (CR 510.4: Drana strikes first, her trigger resolves, then the other attacker deals its damage pumped)
    assert_eq!(a, 6, "2 + 4");
    for (g, d, o) in [(&ga, da, oa), (&gb_, db_, ob)] {
        assert_eq!(values::epow(g, d), 3, "one counter on Drana, not two");
        assert_eq!(values::epow(g, o), 4, "one counter on the other attacker");
    }
}

#[test]
fn adv_drana_blocked_gives_no_counters_to_anyone() {
    // a flying blocker: Drana is blocked and deals damage to a creature, not a player
    let mut g = gix_table();
    g.step = Step::Combat;
    let d = perm(&mut g, P0, DRANA);
    let blocker = perm(&mut g, P1, "Serra Angel");
    let _ = blocker;
    let life = g.player(P1).life;
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P1).life, life, "the Angel blocked Drana: {:?}", g.log);
    assert_eq!(values::epow(&g, d), 2, "no combat damage to a player: no counter: {:?}", g.log);
}

#[test]
fn adv_drana_a_person_attacking_a_planeswalker_gives_no_counters() {
    // damage to a planeswalker is not "combat damage to a player"
    let mut g = gix_table();
    g.step = Step::Combat;
    let d = perm(&mut g, P0, DRANA);
    let other = token(&mut g, P0, 3);
    let w = perm(&mut g, P1, "Jace, the Mind Sculptor");
    let h = Arc::new(ScriptHuman::from_fn(move |r| match &*r.kind {
        "attack" => Answer::Picks((0..r.choices.len()).collect()),
        "priority" => Answer::Action(json!({"do": "pass"})),
        _ => match r.choices.iter().position(|c| c.contains("Jace")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Pick(0),
        },
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    let life = g.player(P1).life;
    combat::combat(&mut g, P0).unwrap();
    let kinds: Vec<(String, Vec<String>)> = h.asked().iter().map(|r| (r.kind.to_string(), r.choices.clone())).collect();
    assert_eq!(g.player(P1).life, life, "nothing hit the player: {:?} {:?}", g.log, kinds);
    assert!(g.perm(w).loyalty.unwrap_or(0) < 3, "the walker took damage: {:?} {:?}", g.log, kinds);
    assert_eq!(values::epow(&g, d), 2, "a planeswalker is not a player: {:?} {:?}", g.log, kinds);
    assert_eq!(values::epow(&g, other), 3);
}

// ================================================================== 5. removal and the Sword
#[test]
fn adv_heros_downfall_the_ai_never_casts_it_at_a_hexproof_or_pro_black_creature() {
    for name in ["Sylvan Caryatid", "Nightwind Glider"] {
        let mut g = gix_table();
        let t = perm(&mut g, P1, name);
        let c = hand(&mut g, P0, &[DOWNFALL])[0];
        lands(&mut g, P0, "Swamp", 3, false);
        let cast = cast::cast_card(&mut g, P0, c, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap();
        assert!(g.perm(t).on_bf, "{name} is hexproof or pro-black and survives: {:?}", g.log);
        assert!(!cast || !on_gy(&g, P0, c) || g.perm(t).on_bf);
    }
}

#[test]
fn adv_heros_downfall_an_indestructible_creature_survives_it() {
    let mut g = gix_table();
    let t = perm(&mut g, P1, "Blightsteel Colossus");
    let c = hand(&mut g, P0, &[DOWNFALL])[0];
    lands(&mut g, P0, "Swamp", 3, false);
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(g.perm(t).on_bf, "indestructible: {:?}", g.log);
}

#[test]
fn adv_chupacabra_cannot_target_a_sword_equipped_pro_black_creature_and_does_nothing_else() {
    let mut g = gix_table();
    let sword = perm(&mut g, P1, SWORD);
    let a = token(&mut g, P1, 2);
    g.perm_mut(sword).attached = Some(a);
    let mine = perm(&mut g, P0, "Mother of Runes");
    perm(&mut g, P0, CHUPACABRA);
    assert!(g.perm(a).on_bf, "protection from black: {:?}", g.log);
    assert!(g.perm(mine).on_bf, "never its own controller's creature");
}

#[test]
fn adv_chupacabra_with_panharmonicon_each_instance_destroys_a_creature() {
    let mut g = gix_table();
    perm(&mut g, P0, "Panharmonicon");
    let a = perm(&mut g, P1, "Grave Titan");
    let b = perm(&mut g, P1, "Llanowar Elves");
    let c = perm(&mut g, P1, "Serra Angel");
    perm(&mut g, P0, CHUPACABRA);
    let alive = [a, b, c].iter().filter(|&&m| g.perm(m).on_bf).count();
    assert_eq!(alive, 1, "two instances, two creatures destroyed: {:?}", g.log);
}

#[test]
fn adv_chupacabra_the_ai_picks_the_best_creature_of_several_opponents() {
    let mut g = table_with(&["gix", "sheoldred", "emet_selch_retired"], 7, 40);
    let small = perm(&mut g, P1, "Llanowar Elves");
    let big = perm(&mut g, P2, "Grave Titan");
    perm(&mut g, P0, CHUPACABRA);
    assert!(!g.perm(big).on_bf && g.perm(small).on_bf, "{:?}", g.log);
}

#[test]
fn adv_sword_equipment_stays_but_unattaches_when_the_creature_leaves() {
    let mut g = gix_table();
    let sword = perm(&mut g, P0, SWORD);
    let a = token(&mut g, P0, 2);
    g.perm_mut(sword).attached = Some(a);
    zones::die(&mut g, a, "destroy").unwrap();
    assert!(g.perm(sword).on_bf);
    let att = g.perm(sword).attached;
    assert!(att.is_none() || !g.perm(att.unwrap()).on_bf, "attached to a dead creature: {att:?}");
    // a new creature does not inherit the bonus
    let b = token(&mut g, P0, 2);
    assert_eq!(values::epow(&g, b), 2);
}

#[test]
fn adv_sword_a_person_equips_for_two_and_cannot_with_one() {
    let mut g = gix_table();
    let sword = perm(&mut g, P0, SWORD);
    let a = token(&mut g, P0, 2);
    pool(&mut g, P0, &[('B', 1)]);
    let _h = use_ability(&mut g, P0, sword, "Equip", |_| Answer::Pick(0));
    assert!(g.perm(sword).attached != Some(a), "one mana is not enough: {:?}", g.log);
    pool(&mut g, P0, &[('B', 1)]); // now two in the pool
    let _h = use_ability(&mut g, P0, sword, "Equip", |_| Answer::Pick(0));
    assert!(g.perm(sword).attached == Some(a), "two mana: equipped: {:?}", g.log);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn adv_sword_trigger_returns_at_most_one_and_the_ai_picks_the_better_card() {
    let mut g = gix_table();
    let sword = perm(&mut g, P0, SWORD);
    let a = token(&mut g, P0, 2);
    g.perm_mut(sword).attached = Some(a);
    let titan = card(&g, "Grave Titan");
    let elves = card(&g, "Llanowar Elves");
    g.player_mut(P0).gy.push(elves);
    g.player_mut(P0).gy.push(titan);
    let fired = sim_core::dsl::Fired { attacker: Some(a), defender: Some(P1), dmg: Some(2), ..Default::default() };
    sim_core::dsl::fire(&mut g, "combat_damage", fired).unwrap();
    assert!(g.player(P0).hand.contains(&titan) && !g.player(P0).hand.contains(&elves), "the best one: {:?}", g.log);
    assert!(on_gy(&g, P0, elves));
}

#[test]
fn adv_sword_real_combat_unblocked_gains_three_once_returns_one_and_pumps_the_damage() {
    let mut g = gix_table();
    g.step = Step::Combat;
    let sword = perm(&mut g, P0, SWORD);
    let a = perm(&mut g, P0, "Grave Titan"); // 6/6 + 2
    g.perm_mut(sword).attached = Some(a);
    let titan = card(&g, "Grave Titan");
    let elves = card(&g, "Llanowar Elves");
    g.player_mut(P0).gy.push(elves);
    let life = g.player(P0).life;
    let l1 = g.player(P1).life;
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(l1 - g.player(P1).life, 8, "6 + 2: {:?}", g.log);
    assert_eq!(g.player(P0).life, life + 3, "3 life once: {:?}", g.log);
    assert!(g.player(P0).hand.contains(&elves) && !on_gy(&g, P0, elves));
    let _ = titan;
}

// ================================================================== 6. the person paths of the probe
#[test]
fn adv_falkenrath_the_ai_drains_an_opponent_never_itself_and_a_person_at_another_seat_is_not_asked() {
    let mut g = table_with(&["gix", "sheoldred", "emet_selch_retired"], 7, 40);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    perm(&mut g, P0, "Falkenrath Noble");
    let victim = token(&mut g, P1, 1);
    let h = person(&mut g, P2, |_, _| Some(0));
    let before: Vec<i32> = [P0, P1, P2].iter().map(|&p| g.player(p).life).collect();
    zones::die(&mut g, victim, "destroy").unwrap();
    let after: Vec<i32> = [P0, P1, P2].iter().map(|&p| g.player(p).life).collect();
    assert_eq!(after[0], before[0] + 1, "AI controller gains 1: {:?}", g.log);
    assert_eq!(after[1] + after[2], before[1] + before[2] - 1, "one opponent lost 1");
    assert!(questions(&h).is_empty(), "the person at another seat is not asked: {:?}", questions(&h));
}

#[test]
fn adv_falkenrath_a_person_may_name_themselves_and_loses_one_gains_one() {
    let mut g = gix_table();
    perm(&mut g, P0, "Falkenrath Noble");
    let victim = token(&mut g, P1, 1);
    let h = person(&mut g, P0, |r, _| if r.contains("Falkenrath Noble") { Some(0) } else { None });
    zones::die(&mut g, victim, "destroy").unwrap();
    assert_eq!(
        g.player(P0).life,
        40,
        "you: lose 1 and gain 1 (candidates are you first): {:?} {:?}",
        g.log,
        questions(&h)
    );
}

#[test]
fn adv_falkenrath_the_person_is_asked_for_each_creature_death() {
    let mut g = gix_table();
    perm(&mut g, P0, "Falkenrath Noble");
    let a = token(&mut g, P1, 1);
    let b = token(&mut g, P0, 1);
    let h = person(&mut g, P0, |r, ch| if r.contains("Falkenrath Noble") { Some(ch.len() - 1) } else { None });
    zones::die(&mut g, a, "destroy").unwrap();
    zones::die(&mut g, b, "destroy").unwrap();
    let qs = questions(&h).iter().filter(|s| s.contains("Falkenrath Noble")).count();
    assert_eq!(qs, 2, "an opposing token and your own token: two questions: {:?}", questions(&h));
    assert_eq!((g.player(P0).life, g.player(P1).life), (42, 38));
}

#[test]
fn adv_ob_nixilis_a_person_who_declines_loses_nothing_and_one_who_accepts_picks_the_player() {
    for (answer_may, expect_life, expect_counters) in [(1usize, 40, false), (0, 37, true)] {
        let mut g = gix_table();
        let ob = perm(&mut g, P0, "Ob Nixilis, the Fallen");
        let h = person(&mut g, P0, move |r, ch| {
            if r.contains("target player") {
                Some(ch.len() - 1)
            } else if r.contains("Ob Nixilis") {
                Some(answer_may)
            } else {
                Some(0)
            }
        });
        let c = hand(&mut g, P0, &["Swamp"])[0];
        sim_core::engine::turn::play_land_card(&mut g, P0, c, "plays").unwrap();
        assert_eq!(g.player(P1).life, expect_life, "may={answer_may}: {:?} {:?}", g.log, questions(&h));
        assert_eq!(values::epow(&g, ob) > 3, expect_counters);
    }
}

#[test]
fn adv_death_cultist_a_person_names_the_player_once() {
    let mut g = gix_table();
    let dc = perm(&mut g, P0, "Death Cultist");
    let (l0, l1) = (g.player(P0).life, g.player(P1).life);
    let h = use_ability(&mut g, P0, dc, "", last_player);
    assert!(!g.perm(dc).on_bf, "sacrificed: {:?} {:?}", g.log, questions(&h));
    assert_eq!((g.player(P0).life, g.player(P1).life), (l0 + 1, l1 - 1), "{:?} {:?}", g.log, questions(&h));
    let asks = questions(&h).iter().filter(|s| s.contains("target player")).count();
    assert!(asks <= 1, "the player is asked at most once: {:?}", questions(&h));
}

#[test]
fn adv_sangromancer_a_person_is_asked_once_per_discarded_card_and_for_each_dying_creature() {
    let mut g = gix_table();
    perm(&mut g, P0, "Sangromancer");
    let cs = hand(&mut g, P1, &["Island", "Swamp"]);
    let h = person(&mut g, P0, |r, _| if r.contains("Sangromancer") { Some(0) } else { None });
    let life = g.player(P0).life;
    zones::discard_cards(&mut g, P1, &cs).unwrap();
    let asked = questions(&h).iter().filter(|s| s.contains("Sangromancer")).count();
    assert_eq!(asked, 2, "two cards: two questions: {:?} {:?}", questions(&h), g.log);
    assert_eq!(g.player(P0).life, life + 6);
    // an opposing creature dying is the other half: a person is asked there too
    let t = token(&mut g, P1, 1);
    let before = questions(&h).iter().filter(|s| s.contains("Sangromancer")).count();
    zones::die(&mut g, t, "destroy").unwrap();
    let after = questions(&h).iter().filter(|s| s.contains("Sangromancer")).count();
    assert_eq!(after, before + 1, "a person may decline the dies half too: {:?}", questions(&h));
    assert_eq!(g.player(P0).life, life + 9);
}

#[test]
fn adv_sangromancer_the_ai_gains_without_asking_a_person_opponent_and_own_discards_do_not_count() {
    let mut g = gix_table();
    perm(&mut g, P0, "Sangromancer");
    let h = person(&mut g, P1, |_, _| Some(1));
    let cs = hand(&mut g, P1, &["Island"]);
    let life = g.player(P0).life;
    zones::discard_cards(&mut g, P1, &cs).unwrap();
    assert_eq!(g.player(P0).life, life + 3, "the AI says yes: {:?}", g.log);
    assert!(questions(&h).iter().all(|s| !s.contains("Sangromancer")), "{:?}", questions(&h));
    // its own discard: nothing
    let own = hand(&mut g, P0, &["Swamp"]);
    zones::discard_cards(&mut g, P0, &own).unwrap();
    assert_eq!(g.player(P0).life, life + 3);
}

fn rankle_run(answers: [usize; 3], p0_hand: usize, opp_creatures: usize) -> (i32, usize, usize, usize) {
    let mut g = gix_table();
    let r = perm(&mut g, P0, "Rankle, Master of Pranks");
    for _ in 0..opp_creatures {
        perm(&mut g, P1, "Llanowar Elves");
    }
    for _ in 0..p0_hand {
        hand(&mut g, P0, &["Island"]);
    }
    hand(&mut g, P1, &["Island", "Swamp"]);
    let _h = person(&mut g, P0, move |q, _| {
        if q.contains("discards a card?") {
            Some(answers[0])
        } else if q.contains("loses 1 life and draws") {
            Some(answers[1])
        } else if q.contains("sacrifices a creature") {
            Some(answers[2])
        } else {
            Some(0)
        }
    });
    let life = g.player(P0).life;
    g.step = Step::Combat;
    sim_core::engine::hooks::fire_trigger(
        &mut g,
        sim_core::hooks::Event::CombatDamage,
        sim_core::hooks::Call::CombatDamage { p: P0, a: r, d: P1, dmg: 3 },
    )
    .unwrap();
    let creatures =
        |g: &Game, p: PlayerId| g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count();
    (g.player(P0).life - life, values::hand_proper(&g, P0).len(), values::hand_proper(&g, P1).len(), creatures(&g, P1))
}

#[test]
fn adv_rankle_modes_resolve_in_order_discard_then_draw_then_sacrifice_and_an_empty_hand_is_fine() {
    // discard and draw: the discard comes first, so a player with one card discards it and draws one: the hand stays 1
    // (if the draw came first the hand would be 2 - 1 = 1 as well, so use an empty hand: discard nothing, draw one)
    let (life, h0, h1, _) = rankle_run([0, 0, 1], 0, 0);
    assert_eq!((life, h0), (-1, 1), "an empty hand discards nothing and draws");
    assert_eq!(h1, 2, "two cards: discard one, draw one");
    // sacrifice with no creature: the opposing player has none, the person has Rankle alone: Rankle is the one sacrificed
    let mut g = gix_table();
    let r = perm(&mut g, P0, "Rankle, Master of Pranks");
    let _h = person(&mut g, P0, |q, _| if q.contains("sacrifices a creature") { Some(0) } else { Some(1) });
    g.step = Step::Combat;
    sim_core::engine::hooks::fire_trigger(
        &mut g,
        sim_core::hooks::Event::CombatDamage,
        sim_core::hooks::Call::CombatDamage { p: P0, a: r, d: P1, dmg: 3 },
    )
    .unwrap();
    assert!(!g.perm(r).on_bf, "each player sacrifices a creature: Rankle is the only one the person has");
}

#[test]
fn adv_rankle_the_ai_path_is_not_asked_and_a_person_defender_is_not_asked_about_modes() {
    let mut g = gix_table();
    let r = perm(&mut g, P0, "Rankle, Master of Pranks");
    let h = person(&mut g, P1, |_, _| Some(1));
    hand(&mut g, P1, &["Island"]);
    g.step = Step::Combat;
    sim_core::engine::hooks::fire_trigger(
        &mut g,
        sim_core::hooks::Event::CombatDamage,
        sim_core::hooks::Call::CombatDamage { p: P0, a: r, d: P1, dmg: 3 },
    )
    .unwrap();
    assert!(
        questions(&h).iter().all(|s| !s.contains("Rankle")),
        "the defender is not asked what Rankle's controller chooses: {:?}",
        questions(&h)
    );
}

#[test]
fn adv_liliana_of_the_veil_minus_two_a_person_names_themselves_and_sacrifices_their_own_creature() {
    let mut g = gix_table();
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(li).loyalty = Some(3);
    let mine = token(&mut g, P0, 1);
    let theirs = token(&mut g, P1, 1);
    let _h = person(&mut g, P0, |r, _| if r.contains("which player sacrifices") { Some(0) } else { Some(0) });
    let ab =
        sim_core::human::cards::abilities(&g, P0, li).unwrap().into_iter().find(|x| x.label.contains("-2")).unwrap();
    (ab.act)(&mut g, P0, li).unwrap();
    assert!(!g.perm(mine).on_bf && g.perm(theirs).on_bf, "you named yourself: {:?}", g.log);
    assert_eq!(g.perm(li).loyalty, Some(1));
}

#[test]
fn adv_liliana_of_the_veil_minus_two_at_a_player_with_no_creature_still_costs_loyalty() {
    let mut g = gix_table();
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(li).loyalty = Some(3);
    let _h = person(&mut g, P0, |_, _| Some(1));
    let ab =
        sim_core::human::cards::abilities(&g, P0, li).unwrap().into_iter().find(|x| x.label.contains("-2")).unwrap();
    (ab.act)(&mut g, P0, li).unwrap();
    assert_eq!(g.perm(li).loyalty, Some(1), "the cost is paid, the edict finds nothing");
}

#[test]
fn adv_liliana_of_the_veil_minus_two_cannot_be_used_at_loyalty_one() {
    let mut g = gix_table();
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(li).loyalty = Some(1);
    let _h = person(&mut g, P0, |_, _| Some(1));
    let ab =
        sim_core::human::cards::abilities(&g, P0, li).unwrap().into_iter().find(|x| x.label.contains("-2")).unwrap();
    let r = (ab.act)(&mut g, P0, li).unwrap();
    assert_eq!(g.perm(li).loyalty, Some(1), "no loyalty paid below the cost: {r:?}");
}

#[test]
fn adv_liliana_of_the_veil_plus_one_for_a_person_discards_and_gains_a_loyalty() {
    let mut g = gix_table();
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(li).loyalty = Some(3);
    hand(&mut g, P0, &["Island", "Swamp"]);
    hand(&mut g, P1, &["Island", "Swamp"]);
    let h = person(&mut g, P0, |_, _| Some(0));
    let ab =
        sim_core::human::cards::abilities(&g, P0, li).unwrap().into_iter().find(|x| x.label.contains("+1")).unwrap();
    (ab.act)(&mut g, P0, li).unwrap();
    assert!(
        questions(&h).iter().any(|s| s.to_lowercase().contains("discard")),
        "the person picks the discard: {:?}",
        questions(&h)
    );
    assert_eq!(g.perm(li).loyalty, Some(4));
    assert_eq!(values::hand_proper(&g, P0).len(), 1, "{:?}", g.log);
    assert_eq!(values::hand_proper(&g, P1).len(), 1);
}

// ================================================================== 7. shared code
#[test]
fn adv_aclazotz_returns_as_the_temple_under_blood_moon_and_stays_a_land_only() {
    let mut g = gix_table();
    perm(&mut g, P1, "Blood Moon");
    let a = perm(&mut g, P0, "Aclazotz, Deepest Betrayal // Temple of the Dead");
    let c = g.perm(a).card();
    zones::die(&mut g, a, "destroy").unwrap();
    let temple = g.player(P0).lands.iter().copied().find(|&l| g.perm(l).card() == c);
    let temple = temple.expect("it returned as the Temple of the Dead: a land");
    assert!(g.perm(temple).data.truthy(DataKey::LandFace), "the back face is a characteristic, not an ability");
    assert!(!g.is_creature(temple), "a Mountain land only: {:?}", g.log);
}

#[test]
fn aclazotz_temple_returned_under_blood_moon_transforms_back_after_blood_moon_leaves() {
    // the Temple came back under Blood Moon as a land face; once the Moon is gone its {2}{B}, {T} ability is offered and
    // turns it into Aclazotz again (it needs the land face to transform)
    let mut g = gix_table();
    let moon = perm(&mut g, P1, "Blood Moon");
    let a = perm(&mut g, P0, "Aclazotz, Deepest Betrayal // Temple of the Dead");
    let c = g.perm(a).card();
    zones::die(&mut g, a, "destroy").unwrap();
    let l = land_of(&g, P0, c);
    zones::die(&mut g, moon, "destroy").unwrap();
    assert!(!g.perm(moon).on_bf);
    lands(&mut g, P0, "Swamp", 3, false);
    g.perm_mut(l).tapped = false;
    g.perm_mut(l).sick = false;
    assert!(g.player(P1).hand.len() <= 1);
    let f = g.registry.get(c).and_then(|i| i.land_options).expect("a land_options hook");
    let o = f(&mut g, l, P0, Some(false)).unwrap();
    assert_eq!(o.len(), 1, "the transform is offered: {:?}", g.log);
    assert!(perform(&mut g, P0, &o[0]));
    assert!(g.is_creature(l) && !g.player(P0).lands.contains(&l), "Aclazotz again: {:?}", g.log);
}

#[test]
fn adv_aclazotz_returns_as_the_temple_without_blood_moon_is_a_land_only() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, "Aclazotz, Deepest Betrayal // Temple of the Dead");
    let c = g.perm(a).card();
    zones::die(&mut g, a, "destroy").unwrap();
    let temple = g.player(P0).lands.iter().copied().find(|&l| g.perm(l).card() == c).expect("a land");
    assert!(g.perm(temple).data.truthy(DataKey::LandFace) && !g.is_creature(temple));
}

#[test]
fn adv_witch_blessed_meadow_under_blood_moon_stays_a_land_after_the_new_line() {
    // the new line in land_etb must not disturb the neighbouring face-keeping rule
    let mut g = gix_table();
    perm(&mut g, P1, "Blood Moon");
    let c = hand(&mut g, P0, &["Witch Enchanter // Witch-Blessed Meadow"])[0];
    let _h = person(&mut g, P0, |_, _| Some(0));
    let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    let (_, o) = ways.into_iter().find(|(l, _)| l.contains("as a land")).expect("a land play");
    sim_core::human::alt::run(&mut g, P0, c, &o).unwrap();
    let l = land_of(&g, P0, c);
    assert!(g.perm(l).data.truthy(DataKey::LandFace) && !g.is_creature(l));
}

#[test]
fn adv_may_window_ask_the_ai_path_is_exactly_trigger_window_on_the_same_state_and_seed() {
    // the same game state, cloned: one copy asks through `may_window_ask`, the other through `trigger_window`; for an AI
    // controller the answer, the random stream, the stack and the log must be identical
    let mut g = gix_table();
    let s = perm(&mut g, P0, "Sangromancer");
    let mut a = g.clone();
    let mut b = g.clone();
    let ra =
        sim_core::engine::stack::may_window_ask(&mut a, P0, Some(s), "gain 3 life", None, "Sangromancer: gain 3 life?")
            .unwrap();
    let rb = sim_core::engine::stack::trigger_window(&mut b, P0, Some(s), "gain 3 life", None).unwrap();
    assert_eq!(ra, rb);
    assert_eq!(a.log, b.log);
    assert_eq!(a.stack.len(), b.stack.len());
    assert_eq!(a.rng.random(), b.rng.random(), "no extra random draw");
    assert_eq!((a.player(P0).life, a.player(P1).life), (b.player(P0).life, b.player(P1).life));
}

#[test]
fn adv_sangromancer_the_ai_still_gains_three_for_a_discard() {
    let mut g = gix_table();
    perm(&mut g, P0, "Sangromancer");
    let cs = hand(&mut g, P1, &["Island"]);
    zones::discard_cards(&mut g, P1, &cs).unwrap();
    assert_eq!(g.player(P0).life, 43);
}

#[test]
fn adv_blightspeaker_a_person_names_the_player() {
    let mut g = table_with(&["gix", "sheoldred", "emet_selch_retired"], 7, 40);
    let b = perm(&mut g, P0, "Blightspeaker");
    let h = use_ability(&mut g, P0, b, "", last_player);
    assert_eq!(g.player(P2).life, 39, "the person named the last player: {:?} {:?}", g.log, questions(&h));
    assert_eq!(g.player(P1).life, 40);
    assert!(g.perm(b).tapped);
}

// ================================================================== 8. statuses against what is built
#[test]
fn adv_the_eight_audit_notes_say_what_is_built() {
    let text = std::fs::read_to_string(sim_core::testkit::data_dir().join("audit.toml")).unwrap();
    let note = |name: &str| -> String {
        text.lines()
            .find(|l| l.starts_with(&format!("\"{name}\" = ")))
            .unwrap_or_else(|| panic!("no row {name}"))
            .to_string()
    };
    assert!(
        note("Drana, Liberator of Malakir").contains("Approximate")
            && note("Drana, Liberator of Malakir").contains("L4")
    );
    for n in [BLOSSOM, BEARER, WHISPERER, DOWNFALL, CHUPACABRA, SWORD, FELL] {
        assert!(note(n).contains("status = \"Full\""), "{n}");
    }
    // the Sword row says "may return a creature card": Oracle is "up to one target creature card": the same
    assert!(note(SWORD).contains("may return a creature card"));
}

#[test]
fn adv_falkenrath_its_own_death_drains_for_the_ai() {
    // "Whenever Falkenrath Noble or another creature dies": the AI's Noble dying alone still drains
    let mut g = gix_table();
    let f = perm(&mut g, P0, "Falkenrath Noble");
    zones::die(&mut g, f, "destroy").unwrap();
    assert_eq!((g.player(P0).life, g.player(P1).life), (41, 39), "{:?}", g.log);
}

// ================================================================== the Noxious Gearhulk census row
#[test]
fn adv_noxious_gearhulk_with_panharmonicon_each_instance_gains_its_own_creatures_toughness() {
    // the allow-list row says only the controller's life is non-linear because the second instance destroys a creature of
    // lower toughness: Oracle gives each instance life equal to ITS creature's toughness
    let mut g = gix_table();
    perm(&mut g, P0, "Panharmonicon");
    let big = perm(&mut g, P1, "Serra Angel"); // toughness 4
    let small = perm(&mut g, P1, "Vampire Nighthawk"); // toughness 3
    let life = g.player(P0).life;
    perm(&mut g, P0, "Noxious Gearhulk");
    assert!(!g.perm(big).on_bf && !g.perm(small).on_bf, "both die: {:?}", g.log);
    assert_eq!(g.player(P0).life, life + 7, "4 + 3: {:?}", g.log);
}

#[test]
fn adv_noxious_gearhulk_alone_gains_the_toughness_of_the_creature_it_destroys() {
    let mut g = gix_table();
    let big = perm(&mut g, P1, "Serra Angel");
    let life = g.player(P0).life;
    perm(&mut g, P0, "Noxious Gearhulk");
    assert!(!g.perm(big).on_bf);
    assert_eq!(g.player(P0).life, life + 4, "{:?}", g.log);
}

// ================================================================== a person's Fell Mire at the wrong time
#[test]
fn adv_fell_mire_a_person_cannot_play_it_as_a_land_in_combat_or_with_the_stack_busy() {
    let mut g = gix_table();
    g.step = Step::Combat;
    let _h = person(&mut g, P0, |_, _| Some(0));
    let c = fell_hand(&mut g);
    let ways = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    if let Some((_, o)) = ways.into_iter().find(|(l, _)| l.contains("as a land")) {
        let r = sim_core::human::alt::run(&mut g, P0, c, &o).unwrap();
        assert!(r.is_some(), "refused with a reason");
    }
    assert!(g.player(P0).hand.contains(&c) && g.player(P0).lands.is_empty() && g.player(P0).lands_played == 0);
}

#[test]
fn adv_doom_whisperer_a_person_orders_the_cards_kept_on_top() {
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    let h = person(&mut g, P0, |r, _| if r.starts_with("Surveil") { Some(0) } else { Some(0) });
    let a = sim_core::human::cards::abilities(&g, P0, m)
        .unwrap()
        .into_iter()
        .find(|a| a.label.contains("surveil"))
        .unwrap();
    assert!((a.act)(&mut g, P0, m).unwrap().is_none());
    let others: Vec<String> = questions(&h).into_iter().filter(|s| !s.starts_with("Surveil")).collect();
    assert!(!others.is_empty(), "two cards kept on top: an ordering question is expected: {:?}", questions(&h));
}

/// a person's top two cards of the library (top first) after `go` runs a scry or surveil of two for seat P0
fn top_two(g: &Game) -> Vec<CardId> {
    let l = &g.player(P0).library;
    vec![l[l.len() - 1], l[l.len() - 2]]
}

#[test]
fn person_surveil_two_kept_cards_can_be_swapped() {
    // two cards kept on top: the person is asked which goes on top now; picking the second puts it on top
    let mut g = gix_table();
    let m = perm(&mut g, P0, WHISPERER);
    let [a, b] = top_two(&g)[..] else { unreachable!() };
    let h = person(&mut g, P0, |r, _| if r.starts_with("Order the cards") { Some(1) } else { Some(0) });
    let ab = sim_core::human::cards::abilities(&g, P0, m)
        .unwrap()
        .into_iter()
        .find(|x| x.label.contains("surveil"))
        .unwrap();
    assert!((ab.act)(&mut g, P0, m).unwrap().is_none());
    assert_eq!(top_two(&g), vec![b, a], "the second card is now on top: {:?}", questions(&h));
    let asks = questions(&h).iter().filter(|s| s.starts_with("Order the cards")).count();
    assert_eq!(asks, 1, "one ordering question for two cards: {:?}", questions(&h));
}

#[test]
fn person_scry_answering_zero_keeps_the_old_order() {
    let mut g = gix_table();
    let before = top_two(&g);
    let h = person(&mut g, P0, |_, _| Some(0));
    sim_core::human::choices::scry(&mut g, P0, 2, false).unwrap();
    assert_eq!(top_two(&g), before, "{:?}", questions(&h));
    assert_eq!(questions(&h).iter().filter(|s| s.starts_with("Order the cards")).count(), 1);
    // one kept card and one to the bottom: nothing to order, and the bottom card is not asked about
    let mut g = gix_table();
    let top = top_two(&g);
    let len = g.player(P0).library.len();
    let n = std::sync::atomic::AtomicUsize::new(0);
    let h = person(&mut g, P0, move |r, _| {
        if r.starts_with("Scry") { Some(n.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) } else { Some(0) }
    });
    sim_core::human::choices::scry(&mut g, P0, 2, false).unwrap();
    let l = &g.player(P0).library;
    assert_eq!((l.len(), l[l.len() - 1], l[0]), (len, top[0], top[1]), "first kept on top, second on the bottom");
    assert!(!questions(&h).iter().any(|s| s.starts_with("Order the cards")), "{:?}", questions(&h));
}

#[test]
fn adv_the_engine_document_names_the_below_full_cards_and_the_two_full_auto_cards() {
    // Engine statuses live in documents/engine-support.md, not in the deck guide (JD, 2026-12-03).
    // Drana left the list on 2026-12-06; the section names the six cards below Full (Volrath's Stronghold joined 2026-12-07; Syr Konrad left and Recurring Nightmare joined 2026-12-09) and the two Full-auto cards.
    let code = sim_core::layout::code_root_of_data(&sim_core::testkit::data_dir());
    let doc = std::fs::read_to_string(sim_core::layout::documents(&code).join("engine-support.md")).unwrap();
    let text = doc.split("\n## Gix\n").nth(1).unwrap().split("\n## ").next().unwrap();
    assert!(text.contains("Varragoth, Bloodsky Sire (Partial)"), "the status line");
    assert!(text.contains("Volrath's Stronghold (Partial"), "the Stronghold line");
    assert!(
        text.contains("Eldrazi Monument, Jadar, Ghoulcaller of Nephalia and Tombstone Stairwell (Approximate)"),
        "the Approximate cards"
    );
    assert!(text.contains("Recurring Nightmare (Unmodeled"), "the Unmodeled card");
    assert!(!text.contains("Syr Konrad"), "Syr Konrad left the list on 2026-12-09");
    assert!(!text.contains("Drana"), "Drana is not in the list any more");
    assert!(text.contains("Grave Pact and Fleshbag Marauder"), "the two Full-auto cards are named");
    let guide =
        std::fs::read_to_string(sim_core::layout::decklists(&code).join("pool/retired/gix_discard.md")).unwrap();
    assert!(!guide.contains("Approximate") && !guide.contains("Full-auto"), "the deck guide carries no engine status");
}

#[test]
fn adv_liliana_of_the_veil_minus_two_a_person_target_chooses_their_own_creature_to_sacrifice() {
    let mut g = gix_table();
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(li).loyalty = Some(3);
    let keep = perm(&mut g, P1, "Grave Titan");
    let lose = perm(&mut g, P1, "Llanowar Elves");
    let _h0 = person(&mut g, P0, |r, _| if r.contains("which player sacrifices") { Some(1) } else { Some(0) });
    let h1 = person(&mut g, P1, |_, ch| ch.iter().position(|c| c.contains("Llanowar")));
    let ab =
        sim_core::human::cards::abilities(&g, P0, li).unwrap().into_iter().find(|x| x.label.contains("-2")).unwrap();
    (ab.act)(&mut g, P0, li).unwrap();
    assert!(g.perm(keep).on_bf && !g.perm(lose).on_bf, "the target chose: {:?} {:?}", g.log, questions(&h1));
}

#[test]
fn adv_liliana_of_the_veil_only_one_loyalty_ability_a_turn_and_none_on_an_opponents_turn() {
    let mut g = gix_table();
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(li).loyalty = Some(5);
    token(&mut g, P1, 1);
    let _h = person(&mut g, P0, |_, _| Some(1));
    let ab_plus =
        sim_core::human::cards::abilities(&g, P0, li).unwrap().into_iter().find(|x| x.label.contains("+1")).unwrap();
    let ab_minus =
        sim_core::human::cards::abilities(&g, P0, li).unwrap().into_iter().find(|x| x.label.contains("-2")).unwrap();
    assert!((ab_plus.act)(&mut g, P0, li).unwrap().is_none());
    assert_eq!(g.perm(li).loyalty, Some(6));
    let again = (ab_minus.act)(&mut g, P0, li).unwrap();
    assert!(again.is_some(), "a second loyalty ability this turn is refused");
    assert_eq!(g.perm(li).loyalty, Some(6));
    // not on the opponent's turn
    let mut g = gix_table();
    let li = perm(&mut g, P0, "Liliana of the Veil");
    g.perm_mut(li).loyalty = Some(5);
    g.active = Some(P1);
    let _h = person(&mut g, P0, |_, _| Some(1));
    let ab_minus =
        sim_core::human::cards::abilities(&g, P0, li).unwrap().into_iter().find(|x| x.label.contains("-2")).unwrap();
    assert!((ab_minus.act)(&mut g, P0, li).unwrap().is_some(), "sorcery speed");
    assert_eq!(g.perm(li).loyalty, Some(5));
}

#[test]
fn adv_doom_whisperer_a_person_sees_the_ability_once_and_marvin_lists_it_once() {
    let mut g = gix_table();
    let w = perm(&mut g, P0, WHISPERER);
    let mv = perm(&mut g, P0, MARVIN);
    let _h = person(&mut g, P0, |_, _| Some(0));
    let own: Vec<String> =
        sim_core::human::human::abilities_of(&mut g, P0, w).unwrap().into_iter().map(|a| a.0).collect();
    assert_eq!(own.iter().filter(|l| l.to_lowercase().contains("surveil")).count(), 1, "{own:?}");
    let marvin: Vec<String> =
        sim_core::human::human::abilities_of(&mut g, P0, mv).unwrap().into_iter().map(|a| a.0).collect();
    assert_eq!(marvin.iter().filter(|l| l.contains("Doom Whisperer")).count(), 1, "{marvin:?}");
}
