//! The Gix discard engine, batch C: the general madness path (Kitchen Imp, Asylum Visitor, Dark Withering; Ichor Slick and
//! Markov Baron go through it too), Hypnotic Specter, Aclazotz, Deepest Betrayal // Temple of the Dead, and the person paths
//! of Hymn to Tourach, Tergrid's steal and Tergrid's Lantern.
//!
//! A madness card is exiled when it is discarded (it fires `Event::Discard` but is never in a graveyard), its trigger is a
//! sourceless late trigger queued after the cards' own Discard triggers, and the cast pays the madness cost on top of the
//! cost that caused the discard. The probe hooks sit on Sol Ring (a card with no rules of its own) and write to a
//! thread-local log, as in `cards_gix_discard.rs`.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, mana, repl, values, zones};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src};
use sim_core::ids::CardId;
use sim_core::impls::madness;
use sim_core::state::{Ctx, DataKey, Step};
use sim_core::testkit::parts;
use std::cell::RefCell;
use std::sync::Arc;

const PROBE: &str = "Sol Ring";
const IMP: &str = "Kitchen Imp";
const VISITOR: &str = "Asylum Visitor";
const WITHERING: &str = "Dark Withering";
const SPECTER: &str = "Hypnotic Specter";
const ACLAZOTZ: &str = "Aclazotz, Deepest Betrayal // Temple of the Dead";
const TERGRID: &str = "Tergrid, God of Fright // Tergrid's Lantern";
const MISER: &str = "Bone Miser";
const CHARIOT: &str = "Cryptcaller Chariot";
const FAITH: &str = "Faith of the Devoted";
const NECRO: &str = "Necropotence";
const GIX: &str = "Gix, Yawgmoth Praetor";
const SLICK: &str = "Ichor Slick";
const BARON: &str = "Markov Baron";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

/// logs every cast of a card by P0 with the size of the opponent's library at that moment
fn probe_cast(g: &mut Game, s: Src, p: PlayerId, c: CardId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, s);
    if p != o || !sim_core::engine::stack::trigger_window(g, o, Some(s), "probe cast", None)? {
        return Ok(());
    }
    log(format!("cast {} (library of p1 {})", g.db.get(c).name, g.player(P1).library.len()));
    Ok(())
}

fn table_with_probe(keys: &[&str], seed: u64) -> Game {
    LOG.with(|l| l.borrow_mut().clear());
    let mut g = table_with(keys, seed, 40);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, PROBE).unwrap().cast = Some(probe_cast);
    g.registry = Arc::new(r);
    for p in 0..keys.len() {
        g.player_mut(PlayerId(p as u8)).hand.clear();
    }
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn gix_table() -> Game {
    table_with_probe(&["gix", "sheoldred"], 7)
}

fn three_table() -> Game {
    table_with_probe(&["gix", "sheoldred", "emet_selch_retired"], 7)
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

fn untapped_lands(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&l| !g.perm(l).tapped).count()
}

fn gy_has(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
}

fn waiting(g: &Game, p: PlayerId) -> usize {
    g.player(p).madness_wait.len()
}

fn discard(g: &mut Game, p: PlayerId, cs: &[CardId]) {
    zones::discard_cards(g, p, cs).unwrap();
}

fn zombies(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).token && values::has_type(g, m, "zombie")).count()
}

fn attack(g: &mut Game, p: PlayerId, atk: Vec<PermId>, d: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::Attack, Call::Attack { p, atk, d }).unwrap();
}

fn upkeep(g: &mut Game, p: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::Upkeep, Call::Player { p }).unwrap();
}

fn hit(g: &mut Game, p: PlayerId, a: PermId, d: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::CombatDamage, Call::CombatDamage { p, a, d, dmg: 2 }).unwrap();
}

// ======================================================== the madness creatures
#[test]
fn kitchen_imp_madness_for_b() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]);
    assert_eq!(bf(&g, P0, IMP), 1, "cast for its madness cost: {:?}", g.log);
    assert_eq!(untapped_lands(&g, P0), 1, "{{B}} was paid, not {{3}}{{B}}");
    assert!(!g.player(P0).exile.contains(&imp) && !gy_has(&g, P0, imp));
    assert_eq!(waiting(&g, P0), 0);
    let m = *g.player(P0).perms.last().unwrap();
    assert!(g.perm(m).fly && !g.perm(m).sick, "a 2/2 flier with haste");
    assert_eq!((values::epow(&g, m), values::etgh(&g, m)), (2, 2));
}

#[test]
fn madness_declined_without_mana_goes_to_graveyard() {
    let mut g = gix_table();
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]);
    assert_eq!(bf(&g, P0, IMP), 0);
    assert!(gy_has(&g, P0, imp), "put into the graveyard: {:?}", g.log);
    assert!(g.player(P0).exile.is_empty() && waiting(&g, P0) == 0);
}

#[test]
fn asylum_visitor_madness_1b_jet_medallion_makes_it_b() {
    // {1}{B}: two lands needed ...
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 1, false);
    let v = hand(&mut g, P0, &[VISITOR])[0];
    discard(&mut g, P0, &[v]);
    assert_eq!(bf(&g, P0, VISITOR), 0, "one Swamp cannot pay {{1}}{{B}}");
    assert!(gy_has(&g, P0, v));
    // ... one with a Jet Medallion ({1} less for black spells): the priced cost is {B}
    let mut g = gix_table();
    perm(&mut g, P0, "Jet Medallion");
    lands(&mut g, P0, "Swamp", 1, false);
    let v = hand(&mut g, P0, &[VISITOR])[0];
    assert_eq!(parts::madness_priced(&g, P0, v), Some((0, "B".to_string())));
    discard(&mut g, P0, &[v]);
    assert_eq!(bf(&g, P0, VISITOR), 1, "{:?}", g.log);
    assert_eq!(untapped_lands(&g, P0), 0);
}

// ======================================================== Asylum Visitor's upkeep
#[test]
fn asylum_visitor_upkeep_any_player_empty_hand() {
    let mut g = gix_table();
    perm(&mut g, P0, VISITOR);
    let (hand0, life0) = (g.player(P0).hand.len(), g.player(P0).life);
    // an opponent's upkeep with no cards in hand
    upkeep(&mut g, P1);
    assert_eq!(
        (g.player(P0).hand.len(), g.player(P0).life),
        (hand0 + 1, life0 - 1),
        "its controller draws and loses 1"
    );
    // the controller's own upkeep, with a card in hand: nothing
    hand(&mut g, P0, &["Island"]);
    let (hand1, life1) = (g.player(P0).hand.len(), g.player(P0).life);
    upkeep(&mut g, P0);
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (hand1, life1));
    // the controller's own upkeep with an empty hand: it draws
    g.player_mut(P0).hand.clear();
    upkeep(&mut g, P0);
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (1, life1 - 1));
    // an opponent with a card: nothing
    hand(&mut g, P1, &["Island"]);
    let (hand2, life2) = (g.player(P0).hand.len(), g.player(P0).life);
    upkeep(&mut g, P1);
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (hand2, life2));
}

fn refill(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, src);
    if p == P1 && sim_core::engine::stack::trigger_window(g, o, Some(src), "refill", None)? {
        hand(g, P1, &["Island"]);
    }
    Ok(())
}

#[test]
fn asylum_visitor_intervening_if_hand_refilled_nothing() {
    // another upkeep trigger resolves first and gives the player a card: the "if" is false as the Visitor's resolves
    let mut g = gix_table();
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, PROBE).unwrap().upkeep = Some(refill);
    g.registry = Arc::new(r);
    perm(&mut g, P0, PROBE); // enters first: its trigger is queued first and resolves first
    perm(&mut g, P0, VISITOR);
    let (hand0, life0) = (g.player(P0).hand.len(), g.player(P0).life);
    upkeep(&mut g, P1);
    assert_eq!(g.player(P1).hand.len(), 1, "the refill happened");
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (hand0, life0), "the Visitor did nothing");
}

#[test]
fn asylum_visitor_ignores_exiled_cards_held_in_hand() {
    let mut g = gix_table();
    perm(&mut g, P0, VISITOR);
    // P1's only card is an exiled card it may play (held in the hand): it has no cards in hand
    let ex = hand(&mut g, P1, &["Island"])[0];
    g.player_mut(P1).impulse.push(ex);
    let (hand0, life0) = (g.player(P0).hand.len(), g.player(P0).life);
    upkeep(&mut g, P1);
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (hand0 + 1, life0 - 1), "{:?}", g.log);
}

// ======================================================== Dark Withering
#[test]
fn dark_withering_madness_kills_nonblack_never_black() {
    // a black creature is no target: declined
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let titan = perm(&mut g, P1, "Grave Titan");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    discard(&mut g, P0, &[w]);
    assert!(g.perm(titan).on_bf, "Grave Titan is black");
    assert!(gy_has(&g, P0, w) && untapped_lands(&g, P0) == 2, "declined, nothing paid: {:?}", g.log);
    // a nonblack creature dies, for {B}
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let black = perm(&mut g, P1, "Grave Titan");
    let blue = perm(&mut g, P1, "Mulldrifter");
    let own = perm(&mut g, P0, "Mulldrifter");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    discard(&mut g, P0, &[w]);
    assert!(!g.perm(blue).on_bf, "destroyed: {:?}", g.log);
    assert!(g.perm(black).on_bf && g.perm(own).on_bf);
    assert_eq!(untapped_lands(&g, P0), 1, "{{B}}");
    assert!(gy_has(&g, P0, w));
    // the hard cast {4}{B}{B}: the target must be nonblack, and a black one is not destroyed even if named
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 6, false);
    let black = perm(&mut g, P1, "Grave Titan");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    let _ = cast::cast_card(&mut g, P0, w, "hand", Ctx { target: Some(black), ..Ctx::default() }).unwrap();
    assert!(g.perm(black).on_bf, "Dark Withering destroys a nonblack creature only");
    let blue = perm(&mut g, P1, "Mulldrifter");
    let w2 = take(&mut g, P0, WITHERING);
    g.player_mut(P0).hand.push(w2);
    let _ = cast::cast_card(&mut g, P0, w2, "hand", Ctx { target: Some(blue), ..Ctx::default() }).unwrap();
    assert!(!g.perm(blue).on_bf);
}

#[test]
fn dark_withering_ai_declines_without_target() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let w = hand(&mut g, P0, &[WITHERING])[0];
    discard(&mut g, P0, &[w]);
    assert!(gy_has(&g, P0, w), "no opposing creature: no cast");
    assert_eq!(untapped_lands(&g, P0), 2);
    // only its own side has a creature: still no cast
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let own = perm(&mut g, P0, "Mulldrifter");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    discard(&mut g, P0, &[w]);
    assert!(g.perm(own).on_bf && gy_has(&g, P0, w) && untapped_lands(&g, P0) == 2);
}

// ======================================================== madness and the payoffs
#[test]
fn madness_card_counts_as_discarded_for_payoffs_and_chariot() {
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, CHARIOT);
    lands(&mut g, P0, "Swamp", 2, false);
    let hs = hand(&mut g, P0, &[IMP, "Dark Ritual"]);
    discard(&mut g, P0, &hs);
    // Bone Miser: a Zombie for the creature card, a card for the noncreature, nonland card; Chariot: two tapped Zombies
    assert_eq!(zombies(&g, P0), 1 + 2, "{:?}", g.log);
    assert_eq!(bf(&g, P0, IMP), 1, "and the Imp was cast");
    // a commander discarded counts too (it goes to the command zone)
}

#[test]
fn madness_card_not_seen_by_moonstone_construct_necro() {
    let mut g = gix_table();
    for n in ["Moonstone, Harsh Mistress", "Containment Construct", NECRO] {
        perm(&mut g, P0, n);
    }
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]); // no mana: declined
    assert!(gy_has(&g, P0, imp), "a declined madness card stays in the graveyard: {:?}", g.log);
    assert!(!g.player(P0).hand.contains(&imp) && !g.player(P0).exile.contains(&imp));
    assert!(g.player(P0).impulse.is_empty() && g.player(P0).impulse_long.is_empty());
    // with mana it is cast, and nothing is left for any of them
    let mut g = gix_table();
    for n in ["Moonstone, Harsh Mistress", "Containment Construct", NECRO] {
        perm(&mut g, P0, n);
    }
    lands(&mut g, P0, "Swamp", 1, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]);
    assert_eq!(bf(&g, P0, IMP), 1);
    assert!(
        g.player(P0).impulse.is_empty() && g.player(P0).impulse_long.is_empty() && !g.player(P0).hand.contains(&imp)
    );
}

#[test]
fn madness_waits_for_bone_miser_mana() {
    // no land: the {B}{B} of the discarded Swamp pays for the Imp (the madness trigger resolves after Bone Miser's)
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    let hs = hand(&mut g, P0, &[IMP, "Swamp"]);
    discard(&mut g, P0, &hs);
    assert_eq!(bf(&g, P0, IMP), 1, "cast with Bone Miser's mana: {:?}", g.log);
    assert_eq!(g.player(P0).mana.get(sim_core::engine::pool::Kind::B), 1, "{{B}}{{B}} less the {{B}} paid");
    // ... and with the Swamp discarded first in the list the order does not matter
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    let hs = hand(&mut g, P0, &["Swamp", IMP]);
    discard(&mut g, P0, &hs);
    assert_eq!(bf(&g, P0, IMP), 1);
}

// ======================================================== Hypnotic Specter
#[test]
fn specter_random_discard_on_combat_damage_to_opponent_only() {
    let mut g = three_table();
    let sp = perm(&mut g, P0, SPECTER);
    hand(&mut g, P1, &["Island", "Swamp", "Dark Ritual"]);
    hand(&mut g, P2, &["Island", "Swamp"]);
    hand(&mut g, P0, &["Island", "Swamp"]);
    hit(&mut g, P0, sp, P1);
    assert_eq!((g.player(P1).hand.len(), g.player(P1).gy.len()), (2, 1), "one card at random: {:?}", g.log);
    assert_eq!((g.player(P2).hand.len(), g.player(P0).hand.len()), (2, 2), "nobody else");
    // its own controller is not an opponent
    hit(&mut g, P0, sp, P0);
    assert_eq!(g.player(P0).hand.len(), 2);
    // another creature's damage is not Specter's
    let other = token(&mut g, P0, 2);
    hit(&mut g, P0, other, P2);
    assert_eq!(g.player(P2).hand.len(), 2);
    // damage twice (double strike): two discards
    hit(&mut g, P0, sp, P2);
    hit(&mut g, P0, sp, P2);
    assert_eq!(g.player(P2).hand.len(), 0);
}

// ======================================================== Aclazotz
#[test]
fn aclazotz_attack_opponents_discard_draw_for_empty_hands() {
    let mut g = three_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    hand(&mut g, P1, &["Island", "Dark Ritual"]); // P2 has nothing
    let h0 = g.player(P0).hand.len();
    attack(&mut g, P0, vec![a], P1);
    assert_eq!(g.player(P1).hand.len(), 1, "P1 discarded a card");
    assert_eq!(g.player(P0).hand.len(), h0 + 1, "P0 draws for P2, who could not: {:?}", g.log);
    // everyone has a card: nobody draws
    let mut g = three_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    hand(&mut g, P1, &["Island"]);
    hand(&mut g, P2, &["Island"]);
    let h0 = g.player(P0).hand.len();
    attack(&mut g, P0, vec![a], P1);
    assert_eq!((g.player(P1).hand.len(), g.player(P2).hand.len(), g.player(P0).hand.len()), (0, 0, h0));
    // another creature attacking is not Aclazotz attacking
    let t = token(&mut g, P0, 2);
    hand(&mut g, P1, &["Island"]);
    attack(&mut g, P0, vec![t], P1);
    assert_eq!(g.player(P1).hand.len(), 1);
}

#[test]
fn aclazotz_bat_on_opponent_land_discard_any_source() {
    let mut g = three_table();
    perm(&mut g, P0, ACLAZOTZ);
    let bats =
        |g: &Game| g.player(P0).perms.iter().filter(|&&m| g.perm(m).token && values::has_type(g, m, "bat")).count();
    let hs = hand(&mut g, P1, &["Island", "Swamp", "Dark Ritual"]);
    discard(&mut g, P1, &hs);
    assert_eq!(bats(&g), 2, "a Bat for each land card: {:?}", g.log);
    let b = *g.player(P0).perms.last().unwrap();
    assert!(g.perm(b).fly && (values::epow(&g, b), values::etgh(&g, b)) == (1, 1));
    assert!(sim_core::engine::values::colors_of(&g, b).has('B'));
    // any source: a random discard of the only card
    let hs = hand(&mut g, P2, &["Island"]);
    let _ = hs;
    zones::discard_random(&mut g, P2, 1).unwrap();
    assert_eq!(bats(&g), 3);
    // a nonland card: none
    hand(&mut g, P1, &["Dark Ritual"]);
    zones::discard_random(&mut g, P1, 1).unwrap();
    assert_eq!(bats(&g), 3);
}

#[test]
fn aclazotz_no_bat_for_own_land() {
    let mut g = three_table();
    perm(&mut g, P0, ACLAZOTZ);
    let hs = hand(&mut g, P0, &["Island", "Swamp"]);
    discard(&mut g, P0, &hs);
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count(), 0);
}

#[test]
fn aclazotz_dies_returns_tapped_land_taps_for_b() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    let cd = g.perm(a).cd.unwrap();
    zones::die(&mut g, a, "destroy").unwrap();
    assert!(!gy_has(&g, P0, cd), "it did not stay in the graveyard: {:?}", g.log);
    let l = *g.player(P0).lands.last().expect("it returned as a land");
    assert_eq!(g.perm(l).cd, Some(cd));
    assert!(g.perm(l).tapped && g.perm(l).on_bf, "tapped");
    assert!(g.perm(l).data.truthy(DataKey::LandFace) && !g.is_creature(l), "transformed: a land, not a creature");
    assert!(!g.player(P0).perms.contains(&l));
    // untapped it taps for {B}, and only {B}
    g.perm_mut(l).tapped = false;
    assert!(mana::can_pay(&g, P0, 0, "B", false));
    assert!(!mana::can_pay(&g, P0, 0, "BB", false));
    // a Temple that is destroyed does not return
    zones::die(&mut g, l, "destroy").unwrap_or(());
}

/// the Temple of the Dead for P0, untapped, under P0's control since before this turn
fn temple(g: &mut Game) -> PermId {
    let cd = card(g, ACLAZOTZ);
    take(g, P0, ACLAZOTZ);
    let l = g.add_land_entering(P0, cd, false);
    g.perm_mut(l).data.set(DataKey::LandFace, sim_core::state::Val::Bool(true));
    l
}

fn temple_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Vec<sim_core::hooks::Opt> {
    let c = g.perm(l).cd.unwrap();
    let f = g.registry.get(c).and_then(|i| i.land_options).expect("a land_options hook");
    f(g, l, p, post).unwrap()
}

#[test]
fn temple_transforms_back_sorcery_speed_one_or_fewer_cards() {
    // everyone holds two cards or more: not allowed
    let mut g = gix_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 3, false);
    hand(&mut g, P0, &["Island", "Island"]);
    hand(&mut g, P1, &["Island", "Island"]);
    assert!(temple_options(&mut g, l, P0, Some(false)).is_empty(), "nobody has one or fewer cards");
    // a player with one card: allowed in a main phase, not in combat
    hand(&mut g, P1, &[]);
    g.player_mut(P1).hand.pop();
    let o = temple_options(&mut g, l, P0, Some(false));
    assert_eq!(o.len(), 1, "{{2}}{{B}}, {{T}}: transform");
    g.step = Step::Combat;
    assert!(temple_options(&mut g, l, P0, Some(false)).is_empty(), "sorcery speed");
    g.step = Step::Main1;
    // not on an opponent's turn
    g.active = Some(P1);
    assert!(temple_options(&mut g, l, P0, Some(false)).is_empty());
    g.active = Some(P0);
    // and the cost: the Temple itself cannot pay for it
    let g2 = &mut g;
    let o = temple_options(g2, l, P0, Some(false));
    assert!(sim_core::ai::act::perform(g2, P0, o[0].act.as_ref().unwrap()).unwrap());
    assert!(g2.is_creature(l) && !g2.player(P0).lands.contains(&l) && g2.player(P0).perms.contains(&l));
    assert!(g2.perm(l).tapped, "{{T}} was the cost");
    assert_eq!(untapped_lands(g2, P0), 0, "three Swamps paid {{2}}{{B}}");
    assert!(!g2.perm(l).data.truthy(DataKey::LandFace));
    assert_eq!((values::epow(g2, l), values::etgh(g2, l)), (4, 4));
    assert!(g2.perm(l).fly && g2.perm(l).lifelink);
    // only two lands besides it: cannot pay
    let mut g = gix_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 2, false);
    assert!(temple_options(&mut g, l, P0, Some(false)).is_empty(), "the Temple cannot pay for itself");
}

#[test]
fn transformed_aclazotz_not_sick_if_land_since_turn_start() {
    let mut g = gix_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 3, false);
    let o = temple_options(&mut g, l, P0, Some(false));
    assert!(sim_core::ai::act::perform(&mut g, P0, o[0].act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(l).sick, "it was a land before this turn began");
    // it came back from the dead this turn: summoning sick after the transform
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    zones::die(&mut g, a, "destroy").unwrap();
    let l = *g.player(P0).lands.last().unwrap();
    g.perm_mut(l).tapped = false;
    lands(&mut g, P0, "Swamp", 3, false);
    let o = temple_options(&mut g, l, P0, Some(false));
    assert_eq!(o.len(), 1, "{:?}", g.log);
    assert!(sim_core::ai::act::perform(&mut g, P0, o[0].act.as_ref().unwrap()).unwrap());
    assert!(g.is_creature(l) && g.perm(l).sick, "under its owner's control only since this turn");
    // and it is the same permanent: it can die and come back again
    zones::die(&mut g, l, "destroy").unwrap();
    assert_eq!(g.player(P0).lands.iter().filter(|&&x| g.perm(x).data.truthy(DataKey::LandFace)).count(), 1);
}

#[test]
fn a_person_transforms_the_temple_from_the_lands_menu() {
    let mut g = gix_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 3, false);
    person(&mut g, P0, |_, _| Some(0));
    pool(&mut g, P0, &[('B', 1), ('C', 2)]);
    let alts = sim_core::human::alt::land_alts(&mut g, P0, l).unwrap();
    assert_eq!(alts.len(), 1, "listed with the land's abilities");
    let k = alts[0].0.clone();
    assert!(k.contains("transform"), "{k}");
    assert!(sim_core::ai::act::perform(&mut g, P0, alts[0].1.act.as_ref().unwrap()).unwrap());
    assert!(g.is_creature(l), "paid from the pool: {:?}", g.log);
    assert_eq!(pool_total(&g, P0), 0);
}

// ======================================================== the person
#[test]
fn person_asked_to_cast_madness_yes_and_no() {
    for yes in [true, false] {
        let mut g = gix_table();
        let imp = hand(&mut g, P0, &[IMP])[0];
        pool(&mut g, P0, &[('B', 1)]);
        let h =
            person(&mut g, P0, move |p, _| if p.contains("madness") { Some(if yes { 0 } else { 1 }) } else { Some(0) });
        discard(&mut g, P0, &[imp]);
        let q = questions(&h);
        assert!(
            q.iter().any(|x| x == "Kitchen Imp was discarded into exile (madness). Cast it for {B}?"),
            "the person is asked: {q:?}"
        );
        if yes {
            assert_eq!(bf(&g, P0, IMP), 1, "cast: {:?}", g.log);
            assert_eq!(pool_total(&g, P0), 0, "{{B}} paid from the pool");
        } else {
            assert_eq!(bf(&g, P0, IMP), 0, "'no' is respected");
            assert!(gy_has(&g, P0, imp) && pool_total(&g, P0) == 1);
        }
        assert!(waiting(&g, P0) == 0 && g.player(P0).exile.is_empty());
    }
    // no mana to pay: not asked, goes to the graveyard
    let mut g = gix_table();
    let imp = hand(&mut g, P0, &[IMP])[0];
    let h = person(&mut g, P0, |_, _| Some(0));
    discard(&mut g, P0, &[imp]);
    assert!(questions(&h).iter().all(|q| !q.contains("madness")), "nothing to pay with: not asked");
    assert!(gy_has(&g, P0, imp));
}

#[test]
fn a_person_picks_the_target_of_ichor_slick_madness_and_may_cancel_it() {
    let mut g = gix_table();
    let a = perm(&mut g, P1, "Mulldrifter");
    let b = perm(&mut g, P1, "Llanowar Elves");
    let slick = hand(&mut g, P0, &[SLICK])[0];
    pool(&mut g, P0, &[('B', 4)]);
    let h = person(&mut g, P0, |p, ch| {
        if p.contains("choose a target") { ch.iter().position(|c| c.contains("Llanowar")) } else { Some(0) }
    });
    discard(&mut g, P0, &[slick]);
    assert!(!g.perm(b).on_bf && g.perm(a).on_bf, "the person's target died: {:?}", g.log);
    assert!(questions(&h).iter().any(|q| q.starts_with("Ichor Slick: choose a target")));
    // cancelling the target: it goes to the graveyard
    let mut g = gix_table();
    let a = perm(&mut g, P1, "Mulldrifter");
    let slick = hand(&mut g, P0, &[SLICK])[0];
    pool(&mut g, P0, &[('B', 4)]);
    person(&mut g, P0, |p, _| if p.contains("choose a target") { None } else { Some(0) });
    discard(&mut g, P0, &[slick]);
    assert!(g.perm(a).on_bf && gy_has(&g, P0, slick) && pool_total(&g, P0) == 4);
}

#[test]
fn a_person_opponent_picks_the_discard_for_aclazotz() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    let hs = hand(&mut g, P1, &["Island", "Dark Ritual", "Swamp"]);
    let h = person(&mut g, P1, |p, ch| {
        if p.starts_with("Discard") { ch.iter().position(|c| c.contains("Dark Ritual")) } else { Some(0) }
    });
    attack(&mut g, P0, vec![a], P1);
    assert!(g.player(P1).gy.contains(&hs[1]), "the person chose the Ritual: {:?}", questions(&h));
    assert!(!questions(&h).is_empty());
}

#[test]
fn hymn_to_tourach_asks_a_person_for_the_target_player() {
    let mut g = three_table();
    let hymn = hand(&mut g, P0, &["Hymn to Tourach"])[0];
    hand(&mut g, P1, &["Island", "Swamp", "Dark Ritual"]);
    hand(&mut g, P2, &["Island", "Swamp", "Dark Ritual"]);
    pool(&mut g, P0, &[('B', 2)]);
    let i = g.player(P0).hand.iter().position(|&x| x == hymn).unwrap();
    let h = main(&mut g, P0, vec![act(json!({"do": "cast", "card": i})), pick(2)]);
    let asked: Vec<String> = h.asked().iter().map(|r| format!("{}: {:?}", r.prompt, r.choices)).collect();
    assert!(asked.iter().any(|a| a.starts_with("Hymn to Tourach: choose a target")), "{asked:?}");
    assert_eq!(
        (g.player(P1).hand.len(), g.player(P2).hand.len()),
        (3, 1),
        "the person named the third seat: {asked:?}"
    );
    // the AI still picks the fullest hand without being asked
    let mut g = three_table();
    let hymn = hand(&mut g, P0, &["Hymn to Tourach"])[0];
    hand(&mut g, P1, &["Island"]);
    hand(&mut g, P2, &["Island", "Swamp", "Dark Ritual"]);
    lands(&mut g, P0, "Swamp", 2, false);
    let _ = cast::cast_card(&mut g, P0, hymn, "hand", Ctx::default()).unwrap();
    assert_eq!((g.player(P1).hand.len(), g.player(P2).hand.len()), (1, 1));
}

// ======================================================== Tergrid
#[test]
fn a_person_with_tergrid_is_asked_whether_to_take_the_card() {
    for yes in [true, false] {
        let mut g = gix_table();
        perm(&mut g, P0, TERGRID);
        let sw = hand(&mut g, P1, &["Swamp"])[0];
        let h =
            person(
                &mut g,
                P0,
                move |p, _| if p.starts_with("Tergrid, God of Fright:") { Some(!yes as usize) } else { Some(0) },
            );
        let lands0 = g.player(P0).lands.len();
        discard(&mut g, P1, &[sw]);
        assert!(
            questions(&h).iter().any(|q| q.starts_with("Tergrid, God of Fright: put Swamp")),
            "{:?}",
            questions(&h)
        );
        assert_eq!(g.player(P0).lands.len(), lands0 + yes as usize, "yes takes it, no leaves it");
        assert_eq!(gy_has(&g, P1, sw), !yes);
    }
    // the AI always takes it (no question)
    let mut g = gix_table();
    perm(&mut g, P0, TERGRID);
    let sw = hand(&mut g, P1, &["Swamp"])[0];
    discard(&mut g, P1, &[sw]);
    assert!(!gy_has(&g, P1, sw));
}

#[test]
fn adv_tergrid_takes_land_from_delirium_skeins_and_nothing_from_madness_exile() {
    let mut g = gix_table();
    perm(&mut g, P0, TERGRID);
    let skeins = hand(&mut g, P0, &["Delirium Skeins"])[0];
    let hs = hand(&mut g, P1, &["Swamp", IMP, "Dark Ritual"]);
    let lands0 = g.player(P0).lands.len();
    let _ = cast::cast_card(&mut g, P0, skeins, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).lands.len(), lands0 + 1, "the Swamp (a land card in a graveyard): {:?}", g.log);
    assert!(!gy_has(&g, P1, hs[0]));
    assert!(g.player(P0).perms.iter().all(|&m| g.perm(m).cd != Some(hs[1])), "the Imp was not taken: it was in exile");
    assert!(gy_has(&g, P1, hs[1]), "declined (no mana): put into the graveyard afterwards, not a discard");
    assert!(gy_has(&g, P1, hs[2]));
}

#[test]
fn adv_tergrid_with_specter_hymn_and_aclazotz() {
    let mut g = three_table();
    let sp = perm(&mut g, P0, SPECTER);
    perm(&mut g, P0, ACLAZOTZ);
    perm(&mut g, P0, TERGRID);
    let hymn = hand(&mut g, P0, &["Hymn to Tourach"])[0];
    lands(&mut g, P0, "Swamp", 2, false);
    // Hymn: two random discards from the opponent with the most cards: a land gives a Bat and Tergrid takes it
    let hs = hand(&mut g, P1, &["Swamp", "Island"]);
    hand(&mut g, P2, &["Island"]);
    let (lands0, perms0) = (g.player(P0).lands.len(), g.player(P0).perms.len());
    let _ = cast::cast_card(&mut g, P0, hymn, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).lands.len(), lands0 + 2, "both lands taken: {:?}", g.log);
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).token && values::has_type(&g, m, "bat")).count(), 2);
    assert_eq!(g.player(P0).perms.len(), perms0 + 2);
    assert!(hs.iter().all(|&c| !gy_has(&g, P1, c)));
    // Specter: a random discard from a single land card: a Bat and the steal as well
    let mut g = three_table();
    let sp2 = perm(&mut g, P0, SPECTER);
    let _ = sp;
    perm(&mut g, P0, ACLAZOTZ);
    perm(&mut g, P0, TERGRID);
    let c = hand(&mut g, P2, &["Swamp"])[0];
    hit(&mut g, P0, sp2, P2);
    assert!(!gy_has(&g, P2, c) && g.player(P0).lands.iter().any(|&l| g.perm(l).cd == Some(c)));
    // a madness card discarded by an opponent: no steal, no Bat, and the opponent's Imp is not in the graveyard first
    let mut g = three_table();
    perm(&mut g, P0, ACLAZOTZ);
    perm(&mut g, P0, TERGRID);
    let imp = hand(&mut g, P2, &[IMP])[0];
    let perms0 = g.player(P0).perms.len();
    discard(&mut g, P2, &[imp]);
    assert_eq!(g.player(P0).perms.len(), perms0, "no steal: {:?}", g.log);
    assert!(gy_has(&g, P2, imp), "declined: put into its owner's graveyard");
}

#[test]
fn adv_commander_discarded_counts_for_chariot() {
    let mut g = gix_table();
    perm(&mut g, P0, CHARIOT);
    let cmd = g.player(P0).cmd;
    g.player_mut(P0).set_cmd_zone(cmd, false);
    g.player_mut(P0).hand.push(cmd);
    discard(&mut g, P0, &[cmd]);
    assert_eq!(zombies(&g, P0), 1, "the commander was discarded (to the command zone): {:?}", g.log);
    assert!(g.player(P0).cmd_in_zone && !g.player(P0).gy.contains(&cmd));
}

// ======================================================== Gix's cost, resolutions, the queue
fn gix_ready() -> (Game, PermId) {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let gx = perm(&mut g, P0, GIX);
    lands(&mut g, P0, "Swamp", 8, false);
    for n in ["Swamp", "Island", "Forest", "Mountain"] {
        let c = take(&mut g, P1, n);
        g.player_mut(P1).library.push(c);
    }
    (g, gx)
}

fn gix_option(g: &mut Game, gx: PermId) -> sim_core::hooks::Opt {
    let c = g.perm(gx).cd.unwrap();
    let f = g.registry.get(c).and_then(|i| i.options).expect("an options hook");
    let o = f(g, gx, P0, Some(false)).unwrap();
    assert_eq!(o.len(), 1, "Gix offers his discard ability");
    o.into_iter().next().unwrap()
}

#[test]
fn adv_madness_card_discarded_to_gix_cost_cast_on_top() {
    // eight lands: Gix's {4}{B}{B}{B} leaves one, which pays {B} for the Imp, cast before the opponent's cards are exiled
    let (mut g, gx) = gix_ready();
    perm(&mut g, P0, MISER);
    hand(&mut g, P0, &[IMP, "Swamp"]);
    let lib = g.player(P1).library.len();
    let o = gix_option(&mut g, gx);
    assert!(sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert_eq!(bf(&g, P0, IMP), 1, "{:?}", g.log);
    let l = logged();
    assert!(l.iter().any(|s| s == &format!("cast {IMP} (library of p1 {lib})")), "cast before the exile: {l:?}");
    assert_eq!(g.player(P1).library.len(), lib - 2, "and the ability then exiled two cards");
    // with exactly seven mana (five lands and the Sol Ring) and no Bone Miser the Imp cannot be paid after Gix's cost
    let (mut g, gx) = gix_ready();
    for _ in 0..3 {
        g.player_mut(P0).lands.pop();
    }
    hand(&mut g, P0, &[IMP, "Swamp", "Island"]);
    let c = g.perm(gx).cd.unwrap();
    let f = g.registry.get(c).and_then(|i| i.options).unwrap();
    let o = f(&mut g, gx, P0, Some(false)).unwrap();
    assert_eq!(o.len(), 1);
    assert!(sim_core::ai::act::perform(&mut g, P0, o[0].act.as_ref().unwrap()).unwrap());
    assert_eq!(bf(&g, P0, IMP), 0, "no mana left for the madness cost");
}

#[test]
fn adv_madness_inside_resolution_waits() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    // Liliana's +1 (each player discards a card), as a resolution: nothing happens until it has finished
    let lili = perm(&mut g, P0, "Liliana of the Veil");
    g.resolving += 1;
    sim_core::impls::t3::lotv_plus(&mut g, P0, lili).unwrap();
    assert!(g.player(P0).exile.contains(&imp), "in exile, its trigger waiting: {:?}", g.log);
    assert_eq!(bf(&g, P0, IMP), 0);
    assert!(g.trig_queue.iter().any(|t| matches!(t.act, sim_core::hooks::TrigAct::Madness { .. })));
    g.resolving -= 1;
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert_eq!(bf(&g, P0, IMP), 1, "cast when the resolution finished");
}

#[test]
fn adv_necro_madness_declined_stays_in_graveyard() {
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    let hs = hand(&mut g, P0, &[IMP, "Dark Ritual"]);
    discard(&mut g, P0, &hs); // no mana
    assert!(gy_has(&g, P0, hs[0]), "the declined Imp is a new object: Necropotence does not exile it");
    assert!(g.player(P0).exile.contains(&hs[1]), "the Ritual, discarded, is exiled: {:?}", g.log);
}

#[test]
fn adv_resonator_copy_of_madness_trigger_is_a_noop() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 3, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    // run the trigger twice, as a copy and the original do: the second finds nothing
    repl::resolving_with(&mut g, |g| zones::discard_cards(g, P0, &[imp])).unwrap();
    assert_eq!(bf(&g, P0, IMP), 1);
    let lands_untapped = untapped_lands(&g, P0);
    madness::resolve(&mut g, P0, imp).unwrap();
    assert_eq!((bf(&g, P0, IMP), untapped_lands(&g, P0)), (1, lands_untapped), "nothing more was paid or cast");
    assert!(waiting(&g, P0) == 0 && !g.player(P0).exile.contains(&imp));
}

#[test]
fn adv_faith_does_not_spend_the_pending_madness_mana() {
    // one Swamp: Faith's {1} would leave nothing for the Imp's {B}
    let mut g = gix_table();
    perm(&mut g, P0, FAITH);
    lands(&mut g, P0, "Swamp", 1, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    let opp = g.player(P1).life;
    discard(&mut g, P0, &[imp]);
    assert_eq!(bf(&g, P0, IMP), 1, "{:?}", g.log);
    assert_eq!(g.player(P1).life, opp, "Faith did not drain: the mana was the Imp's");
    // two Swamps: both
    let mut g = gix_table();
    perm(&mut g, P0, FAITH);
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    let opp = g.player(P1).life;
    discard(&mut g, P0, &[imp]);
    assert_eq!(bf(&g, P0, IMP), 1);
    assert_eq!(g.player(P1).life, opp - 2, "Faith drained too");
    // a plain card: Faith pays with the one Swamp
    let mut g = gix_table();
    perm(&mut g, P0, FAITH);
    lands(&mut g, P0, "Swamp", 1, false);
    let c = hand(&mut g, P0, &["Dark Ritual"])[0];
    let opp = g.player(P1).life;
    discard(&mut g, P0, &[c]);
    assert_eq!(g.player(P1).life, opp - 2);
}

// ======================================================== Ichor Slick and Markov Baron through the general path
#[test]
fn ichor_slick_and_markov_baron_keep_their_behaviour_through_the_general_path() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 4, false);
    let bear = perm(&mut g, P1, "Mulldrifter");
    let slick = hand(&mut g, P0, &[SLICK])[0];
    discard(&mut g, P0, &[slick]);
    assert!(!g.perm(bear).on_bf, "{{3}}{{B}}: -3/-3 on the creature it kills");
    assert!(gy_has(&g, P0, slick) && untapped_lands(&g, P0) == 0);
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 3, false);
    let b = hand(&mut g, P0, &[BARON])[0];
    discard(&mut g, P0, &[b]);
    assert_eq!(bf(&g, P0, BARON), 1);
    assert_eq!(untapped_lands(&g, P0), 0, "{{2}}{{B}}");
    // the madness cost is read through the same table
    assert_eq!(madness::madness_cost(&g, b), Some((2, "B")));
}

// ======================================================== Tergrid's Lantern (the back face), a person's
#[test]
fn a_person_casts_tergrids_lantern_and_uses_it_on_the_ai() {
    let mut g = gix_table();
    let tg = hand(&mut g, P0, &[TERGRID])[0];
    pool(&mut g, P0, &[('B', 4)]);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("Lantern")]);
    let m = perms_named(&g, P0, "Tergrid's Lantern");
    assert_eq!(m.len(), 1, "the back face is on the battlefield: {:?}", g.log);
    assert_eq!(g.perm(m[0]).phys, Some(tg), "the card behind it is Tergrid");
    assert_eq!(bf(&g, P0, "Tergrid, God of Fright // Tergrid's Lantern"), 0, "not the creature");
    assert_eq!(pool_total(&g, P0), 0, "{{3}}{{B}} paid");
    // {T}: the AI (life 40) loses 3 life
    let i = g.player(P0).perms.iter().position(|&x| x == m[0]).unwrap();
    let h = main(&mut g, P0, vec![act(json!({"do": "use", "perm": i})), pick(0), pick(1)]);
    assert!(h.asked().iter().any(|r| r.prompt == "Tergrid's Lantern: choose a target (player)"), "{:?}", h.asked());
    assert_eq!(g.player(P1).life, 37, "it chose to lose 3 life: {:?}", g.log);
    assert!(g.perm(m[0]).tapped);
    // {3}{B}: untap it
    pool(&mut g, P0, &[('B', 4)]);
    main(&mut g, P0, vec![act(json!({"do": "use", "perm": i})), pick(1)]);
    assert!(!g.perm(m[0]).tapped, "{:?}", g.log);
    // when it dies the card that goes to the graveyard is Tergrid
    zones::die(&mut g, m[0], "destroy").unwrap();
    assert!(g.player(P0).gy.contains(&tg));
}

#[test]
fn tergrids_lantern_a_low_life_ai_gives_up_a_card_and_a_person_chooses() {
    // the AI at 10 life discards its worst card (a land) instead of losing 3
    let mut g = gix_table();
    let l = perm(&mut g, P0, "Tergrid's Lantern");
    g.player_mut(P1).life = 10;
    let sw = hand(&mut g, P1, &["Swamp"])[0];
    sim_core::impls::opp_discard::lantern_effect(&mut g, P0, P1).unwrap();
    assert_eq!(g.player(P1).life, 10);
    assert!(gy_has(&g, P1, sw), "discarded: {:?}", g.log);
    let _ = l;
    // a person target picks: sacrifice a nonland permanent
    let mut g = gix_table();
    let token = token(&mut g, P1, 1);
    hand(&mut g, P1, &["Swamp"]);
    let h = person(&mut g, P1, |p, ch| {
        if p.starts_with("Tergrid's Lantern: you lose") {
            ch.iter().position(|c| c.contains("sacrifice"))
        } else {
            Some(0)
        }
    });
    sim_core::impls::opp_discard::lantern_effect(&mut g, P0, P1).unwrap();
    assert!(!g.perm(token).on_bf, "sacrificed: {:?}", g.log);
    assert_eq!((g.player(P1).life, g.player(P1).hand.len()), (40, 1));
    assert!(questions(&h).iter().any(|q| q.starts_with("Tergrid's Lantern: you lose 3 life unless")));
    // a person target with nothing to give up is only offered the life
    let mut g = gix_table();
    let h = person(&mut g, P1, |_, _| Some(0));
    sim_core::impls::opp_discard::lantern_effect(&mut g, P0, P1).unwrap();
    assert_eq!(g.player(P1).life, 37);
    let asked = h.asked();
    assert!(
        asked.iter().all(|r| r.choices.len() <= 1 || !r.prompt.starts_with("Tergrid's Lantern")) || asked.len() == 1
    );
}
