//! Practice mode (--- gycast, P2a): a person casts from the graveyard under Lurrus of the Dream-Den, Noctis, Prince of Lucis
//! and Rona, Sheoldred's Faithful, paying each way's extra cost, and is told why a cast is refused. Each is checked against the
//! Oracle text: the cost paid, the zone the card ends in, and what the page says.

mod play_common;
use play_common::*;
use sim_core::engine::zones;
use sim_core::human::legal;
use sim_core::ids::CardId;
use sim_core::state::Step;
use std::sync::{Arc, Mutex};

const LURRUS: &str = "Lurrus of the Dream-Den";
const NOCTIS: &str = "Noctis, Prince of Lucis";
const RONA: &str = "Rona, Sheoldred's Faithful";

fn game() -> Game {
    let mut g = table(&["kefka", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g
}

fn grave(g: &mut Game, name: &str) -> CardId {
    let c = take(g, P0, name);
    zones::put_in_gy(g, P0, c);
    c
}

/// the action that casts the graveyard card at index `i`
fn gy_cast(i: usize) -> F {
    act(json!({"do": "cast", "zone": "gy", "card": i}))
}

fn told(h: &Arc<ScriptHuman>) -> Vec<String> {
    h.told().into_iter().map(|t| t.1).collect()
}

// ------------------------------------------------------------------ Lurrus of the Dream-Den

#[test]
fn a_person_casts_a_cheap_permanent_with_lurrus_and_the_second_is_refused() {
    let mut g = game();
    perm(&mut g, P0, LURRUS);
    let sol = grave(&mut g, "Sol Ring");
    let sig = grave(&mut g, "Arcane Signet");
    pool(&mut g, P0, &[('C', 1)]);
    assert_eq!(legal::check_cast_gy(&g, P0, sol), None, "offered");
    let h = main(&mut g, P0, vec![gy_cast(0)]);
    assert!(has_perm(&g, P0, "Sol Ring"), "cast and resolved; told {:?}", told(&h));
    assert!(!g.player(P0).gy.contains(&sol), "left the graveyard");
    assert_eq!(pool_total(&g, P0), 0, "{{1}} paid");
    let why = legal::check_cast_gy(&g, P0, sig).expect("refused");
    assert!(why.contains("already been used"), "{why}");
}

#[test]
fn lurrus_is_refused_on_an_opponents_turn_with_the_reason() {
    let mut g = game();
    perm(&mut g, P0, LURRUS);
    let sol = grave(&mut g, "Sol Ring");
    g.active = Some(P1);
    let why = legal::check_cast_gy(&g, P0, sol).expect("refused");
    assert!(why.contains("only during your turn"), "{why}");
}

// ------------------------------------------------------------------ Noctis, Prince of Lucis

#[test]
fn a_person_casts_an_artifact_with_noctis_for_three_life_and_it_enters_with_finality() {
    let mut g = game();
    perm(&mut g, P0, NOCTIS);
    let sol = grave(&mut g, "Sol Ring");
    pool(&mut g, P0, &[('C', 1)]);
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![gy_cast(0)]);
    assert_eq!(g.player(P0).life, life - 3, "3 life; told {:?}", told(&h));
    let m = perms_named(&g, P0, "Sol Ring");
    assert_eq!(m.len(), 1, "cast; told {:?}", told(&h));
    assert!(zones::finality(&g, m[0]), "a finality counter");
    zones::die(&mut g, m[0], "destroy").unwrap();
    assert!(g.player(P0).exile.contains(&sol), "destroyed: exiled instead");
    assert!(!g.player(P0).gy.contains(&sol));
}

#[test]
fn noctis_is_refused_at_two_life() {
    let mut g = game();
    perm(&mut g, P0, NOCTIS);
    let sol = grave(&mut g, "Sol Ring");
    pool(&mut g, P0, &[('C', 1)]);
    g.player_mut(P0).life = 2;
    let why = legal::check_cast_gy(&g, P0, sol).expect("refused");
    assert!(why.contains("3 life"), "{why}");
}

// ------------------------------------------------------------------ Rona, Sheoldred's Faithful

#[test]
fn a_person_casts_rona_by_discarding_two_cards_they_choose() {
    let mut g = game();
    let rona = grave(&mut g, RONA);
    hand(&mut g, P0, &["Brainstorm", "Island", "Swamp"]);
    pool(&mut g, P0, &[('C', 1), ('U', 1), ('B', 2)]);
    assert_eq!(legal::check_cast_gy(&g, P0, rona), None, "offered at sorcery timing in the main phase");
    // the discards: Brainstorm first, then the Island (the first card left in the list)
    let h = main(&mut g, P0, vec![gy_cast(0), by_text("Brainstorm"), by_text("Island")]);
    assert!(has_perm(&g, P0, RONA), "cast and resolved; told {:?}", told(&h));
    assert_eq!(g.player(P0).hand.len(), 1, "two discarded");
    assert_eq!(&*g.db.get(g.player(P0).hand[0]).name, "Swamp", "the one not chosen");
    assert_eq!(g.player(P0).gy.len(), 2, "the two discarded cards (Rona left the graveyard)");
    assert_eq!(pool_total(&g, P0), 0, "{{1}}{{U}}{{B}}{{B}} paid");
}

#[test]
fn rona_is_refused_with_fewer_than_two_cards_and_at_instant_speed() {
    let mut g = game();
    let rona = grave(&mut g, RONA);
    hand(&mut g, P0, &["Island"]);
    pool(&mut g, P0, &[('C', 1), ('U', 1), ('B', 2)]);
    let why = legal::check_cast_gy(&g, P0, rona).expect("refused: one card");
    assert!(why.contains("two other cards"), "{why}");
    hand(&mut g, P0, &["Swamp"]);
    g.active = Some(P1);
    let why = legal::check_cast_gy(&g, P0, rona).expect("refused: sorcery timing, not your turn");
    assert!(why.contains("turn"), "{why}");
}

// ------------------------------------------------------------------ P2b: Emet-Selch's trigger, Bösium Strip (a person's prompts)

const EMET: &str = "Emet-Selch of the Third Seat";
const STRIP: &str = "Bösium Strip";

/// P0 is a person who answers Emet-Selch's question with `emet` and counts how often it is asked
fn emet_seat(g: &mut Game, emet: fn(&Request) -> Answer) -> Arc<std::sync::atomic::AtomicUsize> {
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let a = asked.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.prompt.contains("Emet-Selch of the Third Seat: cast") {
            a.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return emet(r);
        }
        if &*r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h);
    asked
}

fn game3() -> Game {
    let mut g = table(&["kefka", "seph", "molecule_man"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g
}

#[test]
fn a_person_who_declines_emet_selch_is_asked_once_per_event_and_again_at_the_next_one() {
    use sim_core::engine::{gycast, life};
    let mut g = game3();
    let emet = perm(&mut g, P0, EMET);
    let ex = grave(&mut g, "Exsanguinate");
    lands(&mut g, P0, "Swamp", 4, false);
    let asked = emet_seat(&mut g, |_| Answer::Decline);
    for q in [P1, P2] {
        life::lose_life(&mut g, q, 1, Some(P0), "drain", None).unwrap(); // one effect, two opponents
    }
    assert_eq!(
        asked.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "one question for the opponents who lose life together"
    );
    assert!(g.player(P0).gy.contains(&ex), "declined: still in the graveyard");
    assert!(!gycast::used_this_turn(&g, emet), "declining keeps the once-each-turn permission unused");
    g.tick().unwrap(); // the engine moves on: a new event
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap();
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 2, "asked again");
}

#[test]
fn a_person_casts_a_sorcery_with_emet_selch_on_an_opponents_turn_for_its_cost_less_two_and_it_is_exiled() {
    use sim_core::engine::{gycast, life};
    let mut g = game3();
    let emet = perm(&mut g, P0, EMET);
    // Divination {2}{U}: {U} with Emet-Selch (Night's Whisper's "lose 2 life" is not in its engine record: tags `draw=2`, from the hand as well)
    let nw = grave(&mut g, "Divination");
    g.active = Some(P1);
    pool(&mut g, P0, &[('U', 1)]);
    let asked = emet_seat(&mut g, |_| Answer::Pick(0));
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap();
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(g.player(P0).exile.contains(&nw) && !g.player(P0).gy.contains(&nw), "exiled instead of the graveyard");
    assert_eq!(pool_total(&g, P0), 0, "{{U}} paid");
    assert_eq!(g.player(P0).hand.len(), 2, "drew two");
    assert_eq!(g.player(P0).life, 40, "no life lost: Divination only draws");
    assert!(gycast::used_this_turn(&g, emet));
}

#[test]
fn a_person_casts_the_top_of_the_graveyard_chain_under_bosium_strip_and_each_is_exiled() {
    let mut g = game();
    let nw = grave(&mut g, "Night's Whisper");
    let ritual = grave(&mut g, "Dark Ritual"); // the top
    g.player_mut(P0).strip_turn = Some(g.turn_stamp()); // {3}, {T} was activated: the permission outlives the Strip
    pool(&mut g, P0, &[('B', 1)]);
    assert_eq!(legal::check_cast_gy(&g, P0, ritual), None, "the top card");
    assert!(legal::check_cast_gy(&g, P0, nw).is_some(), "not the top card");
    // Dark Ritual makes {B}{B}{B}; Night's Whisper is then the top card
    let h = main(&mut g, P0, vec![gy_cast(1), gy_cast(0)]);
    for c in [ritual, nw] {
        assert!(g.player(P0).exile.contains(&c) && !g.player(P0).gy.contains(&c), "exiled; told {:?}", told(&h));
    }
    assert_eq!(g.player(P0).hand.len(), 2, "Night's Whisper drew two");
    assert_eq!(pool_total(&g, P0), 1, "B + BBB - {{1}}{{B}}");
}

#[test]
fn a_person_with_a_bosium_strip_chooses_which_milled_card_goes_on_top() {
    let mut g = game();
    perm(&mut g, P0, STRIP);
    let (island, nw, ritual) =
        (take(&mut g, P0, "Island"), take(&mut g, P0, "Night's Whisper"), take(&mut g, P0, "Dark Ritual"));
    g.player_mut(P0).library.extend([island, nw, ritual]);
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let a = asked.clone();
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(move |r: &Request| {
            if r.prompt.contains("Bösium Strip") {
                a.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                return Answer::Pick(r.choices.iter().position(|x| x.contains("Night's Whisper")).unwrap_or(0));
            }
            Answer::Pick(0)
        })),
    );
    zones::mill(&mut g, P0, 3).unwrap();
    assert_eq!(
        asked.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "the whole batch is arranged: three cards, two questions"
    );
    assert_eq!(g.player(P0).gy.last(), Some(&nw), "the chosen card is on top");
}

/// review of P2b, finding 11: the owner arranges the whole milled batch, so a land can go under both spells of a chain
#[test]
fn a_person_can_order_a_whole_milled_strip_chain() {
    let mut g = game();
    perm(&mut g, P0, STRIP);
    let nw = take(&mut g, P0, "Night's Whisper");
    let island = take(&mut g, P0, "Island");
    let ritual = take(&mut g, P0, "Dark Ritual");
    g.player_mut(P0).library.extend([ritual, island, nw]); // milled in the order Night's Whisper, Island, Dark Ritual
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(|r: &Request| {
            if &*r.kind == "priority" {
                return Answer::Action(json!({"do": "pass"}));
            }
            let k = r
                .choices
                .iter()
                .position(|s| s.contains("Dark Ritual"))
                .or_else(|| r.choices.iter().position(|s| s.contains("Night's Whisper")))
                .unwrap_or(0);
            Answer::Pick(k)
        })),
    );
    zones::mill(&mut g, P0, 3).unwrap();
    assert_eq!(g.player(P0).gy.last(), Some(&ritual));
    g.player_mut(P0).gy.pop(); // the Ritual is cast: what is on top now
    assert_eq!(g.player(P0).gy.last(), Some(&nw), "the Island is below both spells");
}

/// review of P2b, finding 1: the mana for Emet-Selch's cast comes from the person's lands as it resolves
#[test]
fn emet_can_tap_a_land_for_the_spell_during_resolution() {
    use sim_core::engine::{gycast, life};
    let mut g = game3();
    let emet = perm(&mut g, P0, EMET);
    let nw = grave(&mut g, "Night's Whisper");
    lands(&mut g, P0, "Swamp", 1, false);
    g.active = Some(P1);
    assert_eq!(pool_total(&g, P0), 0);
    let asked = emet_seat(&mut g, |_| Answer::Pick(0));
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap();
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(g.player(P0).exile.contains(&nw));
    assert_eq!(g.player(P0).hand.len(), 2);
    assert!(gycast::used_this_turn(&g, emet));
}

// ------------------------------------------------------------------ a reanimation spell cast under Lurrus

/// P1 is a person holding Force of Will and a blue card to pitch: it counters the first spell on the stack
fn counterer(g: &mut Game) {
    hand(g, P1, &["Force of Will", "Brainstorm"]);
    let first = Mutex::new(Some(json!({"do": "cast", "card": 0})));
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(first.lock().unwrap().take().unwrap_or_else(|| json!({"do": "pass"})));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P1, h);
}

#[test]
fn a_reanimation_spell_cast_with_lurrus_spends_the_permission_and_stays_in_the_graveyard() {
    use sim_core::engine::gycast;
    let mut g = game();
    let l = perm(&mut g, P0, LURRUS);
    let anim = grave(&mut g, "Animate Dead");
    grave(&mut g, "Burnished Hart");
    let ring = grave(&mut g, "Sol Ring");
    pool(&mut g, P0, &[('C', 1), ('B', 1)]);
    let h = main(&mut g, P0, vec![gy_cast(0), by_text("Burnished Hart")]);
    assert!(has_perm(&g, P0, "Burnished Hart"), "reanimated; told {:?}", told(&h));
    assert!(gycast::used_this_turn(&g, l), "Lurrus's permission is spent by the cast");
    assert!(legal::check_cast_gy(&g, P0, ring).is_some_and(|why| why.contains("already been used")));
    assert!(g.player(P0).gy.contains(&anim), "an ordinary spell, not a flashback: it goes to the graveyard");
    assert!(!g.player(P0).exile.contains(&anim));
}

#[test]
fn a_countered_reanimation_spell_cast_with_lurrus_still_spends_the_permission() {
    use sim_core::engine::gycast;
    let mut g = game();
    let l = perm(&mut g, P0, LURRUS);
    let anim = grave(&mut g, "Animate Dead");
    grave(&mut g, "Burnished Hart");
    grave(&mut g, "Sol Ring");
    pool(&mut g, P0, &[('C', 1), ('B', 1)]);
    counterer(&mut g);
    // (the person has priority again with Force of Will on the stack: one more pass before the main phase's own)
    main(&mut g, P0, vec![gy_cast(0), by_text("Burnished Hart"), pass()]);
    assert!(!has_perm(&g, P0, "Burnished Hart"), "countered");
    assert!(gycast::used_this_turn(&g, l), "a countered spell still used the permission");
    assert!(g.player(P0).gy.contains(&anim) && !g.player(P0).exile.contains(&anim), "a countered spell: the graveyard");
}

// ------------------------------------------------------------------ X under Lurrus is priced as one total

#[test]
fn lurrus_reduced_x_spell_can_choose_x_one_without_any_mana() {
    let mut g = game();
    perm(&mut g, P0, LURRUS);
    perm(&mut g, P0, "Emet-Selch of the Third Seat"); // spells from your graveyard cost {2} less
    grave(&mut g, "Hangarback Walker"); // {X}{X}: X = 1 is {2}, none after the reduction
    assert_eq!(pool_total(&g, P0), 0);
    let h = main(&mut g, P0, vec![gy_cast(0), by_text("X = 1")]);
    let ms = perms_named(&g, P0, "Hangarback Walker");
    assert_eq!(ms.len(), 1, "cast with X = 1; told {:?}", told(&h));
    assert_eq!(g.perm(ms[0]).plus, 1, "one +1/+1 counter");
    assert_eq!(pool_total(&g, P0), 0);
}

// ------------------------------------------------------------------ P2c: counterspells cast from the graveyard (a person's prompts)

/// a spell of p's on the stack, as a cast would leave it (out of the hand), for a person to answer or a trigger to find
fn put_on_stack(g: &mut Game, p: sim_core::ids::PlayerId, name: &str) -> (u32, CardId) {
    use sim_core::state::{Ctx, StackItem, StackKind};
    let c = hand(g, p, &[name])[0];
    let i = g.player(p).hand.iter().position(|&x| x == c).unwrap();
    g.player_mut(p).hand.remove(i);
    let id = g.stack_pushes + 1;
    g.stack_pushes = id;
    g.stack.push(StackItem {
        id,
        controller: p,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: name.to_string(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    (id, c)
}

/// P0 is a person who answers the first priority request with `action` and passes after it; every other prompt takes the first choice
fn answers_with(g: &mut Game, action: serde_json::Value) -> Arc<ScriptHuman> {
    let first = Mutex::new(Some(action));
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(first.lock().unwrap().take().unwrap_or_else(|| json!({"do": "pass"})));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    h
}

/// P1 casts the spell `name` (the AI's own cast, through the stack window): the person answers it
fn p1_casts(g: &mut Game, name: &str) -> CardId {
    g.player_mut(P1).hand.clear();
    let c = hand(g, P1, &[name])[0];
    g.active = Some(P1);
    sim_core::engine::cast::cast_card(g, P1, c, "hand", sim_core::state::Ctx::default()).unwrap();
    c
}

#[test]
fn a_person_casts_a_marked_counterspell_at_an_opponents_spell_and_it_is_exiled() {
    let mut g = game();
    g.active = Some(P1); // the answer is cast on P1's turn: the permission is recorded for that turn
    let c = grave(&mut g, "Counterspell");
    let st = g.turn_stamp();
    g.player_mut(P0).fb_grant = Some((st, vec![c])); // Snapcaster Mage's mark
    pool(&mut g, P0, &[('U', 2)]);
    let h = answers_with(&mut g, json!({"do": "cast", "zone": "gy", "card": 0}));
    let ring = p1_casts(&mut g, "Sol Ring");
    assert!(!has_perm(&g, P1, "Sol Ring"), "countered; told {:?}", told(&h));
    assert!(g.player(P1).gy.contains(&ring), "a countered spell goes to its owner's graveyard");
    assert!(g.player(P0).exile.contains(&c) && !g.player(P0).gy.contains(&c), "flashback: exiled");
    assert_eq!(pool_total(&g, P0), 0, "{{U}}{{U}} paid");
}

#[test]
fn a_person_casts_memory_lapse_under_vohars_grant_and_the_spell_goes_on_top_of_its_owners_library() {
    let mut g = game();
    g.active = Some(P1); // the answer is cast on P1's turn: the permission is recorded for that turn
    let lapse = grave(&mut g, "Memory Lapse");
    let st = g.turn_stamp();
    g.player_mut(P0).gy_grant = Some((st, vec![lapse]));
    pool(&mut g, P0, &[('U', 1), ('C', 1)]);
    let h = answers_with(&mut g, json!({"do": "cast", "zone": "gy", "card": 0}));
    let ring = p1_casts(&mut g, "Sol Ring");
    assert!(!has_perm(&g, P1, "Sol Ring"), "countered; told {:?}", told(&h));
    assert_eq!(g.player(P1).library.last(), Some(&ring), "on top of its owner's library, not the graveyard");
    assert!(!g.player(P1).gy.contains(&ring));
    assert!(g.player(P0).exile.contains(&lapse), "Vohar's grant exiles the spell");
}

#[test]
fn a_person_pays_force_of_wills_pitch_for_a_counterspell_the_strip_lets_them_cast_but_not_a_mark() {
    let mut g = game();
    g.active = Some(P1); // the answer is cast on P1's turn: the permission is recorded for that turn
    let fow = grave(&mut g, "Force of Will");
    let brain = hand(&mut g, P0, &["Brainstorm"])[0];
    // a flashback mark pays {3}{U}{U} only: refused with no mana (the stack is checked below)
    let st = g.turn_stamp();
    g.player_mut(P0).fb_grant = Some((st, vec![fow]));
    put_on_stack(&mut g, P1, "Sol Ring");
    let why = legal::check_cast_gy(&g, P0, fow).expect("no pitch under flashback");
    assert!(why.contains("Can't cast"), "{why}");
    // the Strip's top card is cast, not flashed back: the pitch is open
    g.player_mut(P0).fb_grant = None;
    g.player_mut(P0).strip_turn = Some(st);
    assert_eq!(legal::check_cast_gy(&g, P0, fow), None);
    g.stack.clear();
    let life = g.player(P0).life;
    let h = answers_with(&mut g, json!({"do": "cast", "zone": "gy", "card": 0}));
    let ring = p1_casts(&mut g, "Sol Ring");
    assert!(g.player(P1).gy.contains(&ring), "countered; told {:?}", told(&h));
    assert_eq!(g.player(P0).life, life - 1, "1 life");
    assert!(g.player(P0).exile.contains(&brain) && g.player(P0).exile.contains(&fow));
}

#[test]
fn a_person_is_told_why_a_graveyard_counterspell_is_refused() {
    let mut g = game();
    let negate = grave(&mut g, "Negate"); // noncreature spells only
    let st = g.turn_stamp();
    g.player_mut(P0).strip_turn = Some(st);
    pool(&mut g, P0, &[('U', 1), ('C', 1)]);
    let why = legal::check_cast_gy(&g, P0, negate).expect("nothing to counter");
    assert!(why.contains("counters a spell") && why.contains("no spell on the stack"), "{why}");
    put_on_stack(&mut g, P1, "Mulldrifter");
    let why = legal::check_cast_gy(&g, P0, negate).expect("a creature spell");
    assert!(why.contains("no spell on the stack it can counter"), "Negate can't counter a creature spell: {why}");
    put_on_stack(&mut g, P1, "Lightning Bolt");
    assert_eq!(legal::check_cast_gy(&g, P0, negate), None, "offered at the Bolt");
}

#[test]
fn a_person_counters_the_spell_a_life_loss_came_with_through_emet_selchs_trigger() {
    use sim_core::engine::{gycast, life};
    let mut g = game3();
    let emet = perm(&mut g, P0, EMET);
    let ctr = grave(&mut g, "Counterspell");
    lands(&mut g, P0, "Island", 2, false);
    let (id, _) = put_on_stack(&mut g, P1, "Sol Ring");
    let asked = emet_seat(&mut g, |_| Answer::Pick(0));
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap();
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1, "asked which card to cast");
    assert!(g.stack.iter().find(|x| x.id == id).unwrap().countered, "the Sol Ring is countered");
    assert!(g.player(P0).exile.contains(&ctr) && !g.player(P0).gy.contains(&ctr), "exiled instead of the graveyard");
    assert!(gycast::used_this_turn(&g, emet));
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "{{U}}{{U}} tapped");
}

#[test]
fn noctis_is_refused_before_anything_is_paid_when_the_phyrexian_life_leaves_too_little() {
    // at 4 life, paying 2 for {U/P} leaves 2: Noctis's 3 can't be paid, and nothing may have been spent by then
    let mut g = game();
    perm(&mut g, P0, NOCTIS);
    let meta = grave(&mut g, "Phyrexian Metamorph");
    pool(&mut g, P0, &[('C', 3), ('U', 1)]);
    g.player_mut(P0).life = 4;
    main(&mut g, P0, vec![gy_cast(0), by_text("2 life")]);
    assert_eq!(g.player(P0).life, 4, "no life paid");
    assert_eq!(pool_total(&g, P0), 4, "no mana paid");
    assert!(g.player(P0).gy.contains(&meta), "still in the graveyard");
    assert!(perms_named(&g, P0, "Phyrexian Metamorph").is_empty());
}

#[test]
fn a_marked_counterspell_cannot_target_vohars_ability() {
    let mut g = game();
    let vohar = perm(&mut g, P1, "Vohar, Vodalian Desecrator");
    let cs = grave(&mut g, "Counterspell");
    let st = g.turn_stamp();
    g.player_mut(P0).fb_grant = Some((st, vec![cs]));
    pool(&mut g, P0, &[('U', 2)]);
    sim_core::engine::stack::hold_ability(&mut g, P1, vohar, "draw, then discard", 6.0);
    assert!(sim_core::human::human::counter_cands(&g, P0, cs).is_empty(), "an ability is no spell");
    let why = legal::check_cast_gy(&g, P0, cs).expect("nothing to counter");
    assert!(why.contains("no spell on the stack it can counter"), "{why}");
}

#[test]
fn emet_selch_does_not_offer_mystic_confluence_from_the_graveyard_and_taps_nothing() {
    use sim_core::engine::{gycast, life};
    let mut g = game3();
    let emet = perm(&mut g, P0, EMET);
    let c = grave(&mut g, "Mystic Confluence");
    let ls = lands(&mut g, P0, "Island", 3, false);
    put_on_stack(&mut g, P1, "Sol Ring");
    let asked = emet_seat(&mut g, |_| Answer::Pick(0));
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap();
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0, "no card it can cast: not asked");
    assert!(ls.iter().all(|&l| !g.perm(l).tapped), "no mana tapped");
    assert!(g.player(P0).gy.contains(&c));
    assert!(!gycast::used_this_turn(&g, emet));
}

#[test]
fn emet_selch_does_not_offer_or_tap_for_a_counterspell_a_restriction_forbids() {
    use sim_core::engine::life;
    let mut g = game3();
    perm(&mut g, P0, EMET);
    perm(&mut g, P1, "Drannith Magistrate"); // opponents can't cast spells from anywhere but their hands
    grave(&mut g, "Counterspell");
    let ls = lands(&mut g, P0, "Island", 2, false);
    put_on_stack(&mut g, P1, "Sol Ring");
    let asked = emet_seat(&mut g, |_| Answer::Pick(0));
    life::lose_life(&mut g, P1, 1, Some(P0), "drain", None).unwrap();
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(ls.iter().all(|&l| !g.perm(l).tapped));
}

#[test]
fn a_person_pays_a_phyrexian_symbol_with_life_for_a_strip_cast_misstep_they_pay_for_in_mana() {
    // the {U/P} is dropped from the price when the pool has no blue; the mana route then owes the 2 life
    let mut g = game();
    g.active = Some(P1);
    let m = grave(&mut g, "Mental Misstep");
    let st = g.turn_stamp();
    g.player_mut(P0).strip_turn = Some(st);
    g.player_mut(P0).life = 40;
    let h = answers_with(&mut g, json!({"do": "cast", "zone": "gy", "card": 0}));
    let ring = p1_casts(&mut g, "Sol Ring");
    assert!(g.player(P1).gy.contains(&ring), "countered; told {:?}", told(&h));
    assert_eq!(g.player(P0).life, 38, "2 life for the {{U/P}}");
    assert!(g.player(P0).exile.contains(&m));
}
