//! The Thraximundar deck's four spells and the Phyrexian payment, engine and AI side (impls/thrax_spells.rs, engine/mana.rs,
//! engine/zones.rs `enter_together`, impls/t2.rs Birthing Pod). Every expectation follows the card's Oracle text, not what the
//! engine printed. The person's side is in `practice_thrax_spells.rs`.
//!
//! - Exhume {1}{B} sorcery: "Each player puts a creature card from their graveyard onto the battlefield."
//! - Cornered by Black Mages {1}{B}{B} sorcery: "Target opponent sacrifices a creature of their choice. Create a 0/1 black
//!   Wizard creature token with 'Whenever you cast a noncreature spell, this token deals 1 damage to each opponent.'"
//! - Impulse {1}{U} instant: "Look at the top four cards of your library. Put one of them into your hand and the rest on the
//!   bottom of your library in any order."
//! - Phyrexian Metamorph {3}{U/P}: "({U/P} can be paid with either {U} or 2 life.) You may have this creature enter as a copy
//!   of any artifact or creature on the battlefield, except it's an artifact in addition to its other types."
//! - Birthing Pod {3}{G/P}: "{1}{G/P}, {T}, Sacrifice a creature: Search your library for a creature card with mana value
//!   equal to 1 plus the sacrificed creature's mana value, put that card onto the battlefield, then shuffle. Activate only as
//!   a sorcery."
//! - CR 107.4f ({X/P}: X or 2 life), 119.4 (life paid needs that much), 119.8 (a life total that can't change pays only 0
//!   life), 603.6a (simultaneous entry), 101.4 and 603.3b (APNAP).

mod play_common;
use play_common::*;
use sim_core::cards::Types;
use sim_core::engine::mana::{self, can_pay_phyrexian, pay_phyrexian};
use sim_core::engine::pool::Kind;
use sim_core::engine::values::ptypes;
use sim_core::engine::zones::{self, Enter};
use sim_core::hooks::Opt;
use sim_core::ids::CardId;
use sim_core::state::{DataKey, Step};
use sim_core::testkit::parts;
use sim_core::testkit::parts::cost_of;

const META: &str = "Phyrexian Metamorph";
const TITAN: &str = "Grave Titan";
const ELVES: &str = "Llanowar Elves";
const ORACLE: &str = "Thassa's Oracle";

fn tbl() -> Game {
    let mut g = table(&["noctis_retired", "captain_sisay"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    for p in &mut g.players {
        p.hand.clear();
    }
    g
}

fn ai_cast(g: &mut Game, c: CardId) -> bool {
    sim_core::ai::brain::do_cast(g, P0, c, None).unwrap()
}

fn to_gy(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

fn float(g: &mut Game, c: char, n: u32) {
    g.player_mut(P0).mana.add(Kind::of_letter(c), n);
}

// ================================================================== Phyrexian payment (CR 107.4f, 119.4, 119.8)
#[test]
fn ai_pays_two_life_for_metamorph_without_blue() {
    let mut g = tbl();
    lands(&mut g, P0, "Swamp", 4, false);
    let target = perm(&mut g, P1, ELVES);
    let c = hand(&mut g, P0, &[META])[0];
    g.player_mut(P0).life = 20;
    assert!(ai_cast(&mut g, c), "{{3}} and 2 life");
    assert_eq!(g.player(P0).life, 18, "2 life for {{U/P}}");
    assert!(g.perm(target).on_bf);
    assert!(has_perm(&g, P0, ELVES), "the Metamorph is on the battlefield as a copy");
}

#[test]
fn ai_keeps_blue_when_it_has_it() {
    let mut g = tbl();
    lands(&mut g, P0, "Swamp", 3, false);
    lands(&mut g, P0, "Island", 1, false);
    perm(&mut g, P1, ELVES);
    let c = hand(&mut g, P0, &[META])[0];
    g.player_mut(P0).life = 20;
    assert!(ai_cast(&mut g, c));
    assert_eq!(g.player(P0).life, 20, "it paid {{U}}");
}

#[test]
fn ai_will_not_pay_life_at_or_below_the_floor() {
    // the AI's rule (PROVISIONAL, `PHYREXIAN_LIFE_FLOOR`): life above 10 before the payment
    assert_eq!(mana::PHYREXIAN_LIFE_FLOOR, 10);
    let mut g = tbl();
    lands(&mut g, P0, "Swamp", 4, false);
    perm(&mut g, P1, ELVES);
    let c = hand(&mut g, P0, &[META])[0];
    g.player_mut(P0).life = 10;
    let (gn, pips) = cost_of(&g, P0, c);
    assert_eq!(pips, "U", "at 10 life the {{U/P}} stays a blue pip");
    assert!(!parts::can_pay_spell(&g, P0, c, gn, &pips, false));
    assert!(!ai_cast(&mut g, c));
    assert_eq!(g.player(P0).life, 10, "no life lost for a cast that did not happen");
    g.player_mut(P0).life = 11;
    assert!(ai_cast(&mut g, c));
    assert_eq!(g.player(P0).life, 9);
}

#[test]
fn life_locked_blocks_phyrexian_life() {
    // CR 119.8: with a life total that can't change, only 0 life can be paid (Teferi's Protection, Flare of Fortitude)
    let mut g = tbl();
    lands(&mut g, P0, "Swamp", 4, false);
    perm(&mut g, P1, ELVES);
    let c = hand(&mut g, P0, &[META])[0];
    g.player_mut(P0).life = 20;
    g.player_mut(P0).life_locked = true;
    let (_, pips) = cost_of(&g, P0, c);
    assert_eq!(pips, "U");
    assert!(!ai_cast(&mut g, c), "not castable without {{U}}");
    assert_eq!(g.player(P0).life, 20);
    assert!(g.player(P0).hand.contains(&c));
    // the life check the AI's payment and the legacy pricer share
    assert!(!mana::can_pay_life(&g, P0, 2) && mana::can_pay_life(&g, P0, 0));
}

#[test]
fn dismember_unchanged() {
    // {1}{B/P}{B/P}: the same pips and life as before the change on three fixtures
    let (mut g, c) = {
        let mut g = tbl();
        let c = hand(&mut g, P0, &["Dismember"])[0];
        (g, c)
    };
    g.player_mut(P0).life = 20;
    // 1. no mana: both pips are life (4), the {1} is generic mana it does not have: priced, not castable
    let (gn, pips) = cost_of(&g, P0, c);
    assert_eq!((gn, pips.as_str()), (1, ""));
    assert_eq!(mana::phyrexian_life(&g, P0, c, &pips), 4);
    // 2. one Swamp and one more land: {1}{B} and 2 life
    lands(&mut g, P0, "Swamp", 1, false);
    lands(&mut g, P0, "Island", 1, false);
    let (gn, pips) = cost_of(&g, P0, c);
    assert_eq!((gn, pips.as_str()), (1, "B"));
    assert_eq!(mana::phyrexian_life(&g, P0, c, &pips), 2);
    // 3. three Swamps: all mana, no life
    lands(&mut g, P0, "Swamp", 2, false);
    let (gn, pips) = cost_of(&g, P0, c);
    assert_eq!((gn, pips.as_str()), (1, "BB"));
    assert_eq!(mana::phyrexian_life(&g, P0, c, &pips), 0);
    // 4. the life is paid only above 10 total, counting the life already committed: at 12 life one pip is life, not two
    let mut h = tbl();
    lands(&mut h, P0, "Island", 1, false);
    let d = hand(&mut h, P0, &["Dismember"])[0];
    h.player_mut(P0).life = 12;
    let (gn, pips) = cost_of(&h, P0, d);
    assert_eq!((gn, pips.as_str()), (1, "B"), "three pips at 12 life went to 6 in Python: one pip only");
    assert_eq!(mana::phyrexian_life(&h, P0, d, &pips), 2);
}

#[test]
fn life_lock_also_stops_dismember_life() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 1, false);
    let c = hand(&mut g, P0, &["Dismember"])[0];
    g.player_mut(P0).life = 20;
    g.player_mut(P0).life_locked = true;
    let (_, pips) = cost_of(&g, P0, c);
    assert_eq!(pips, "BB", "no pip is paid with life while the total can't change");
}

// ================================================================== Birthing Pod
fn pod_position(fodder: &str) -> (Game, PermId) {
    let mut g = table(&["captain_sisay", "yshtola"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    for p in &mut g.players {
        p.hand.clear();
    }
    let pod = perm(&mut g, P0, "Birthing Pod");
    perm(&mut g, P0, fodder);
    let lib = vec![card(&g, ORACLE)];
    g.player_mut(P0).library = lib;
    (g, pod)
}

fn pod_options(g: &mut Game, pod: PermId) -> Vec<Opt> {
    let f = g.registry.get(g.perm(pod).card()).unwrap().options.unwrap();
    f(g, pod, P0, Some(true)).unwrap()
}

fn pod_activate(g: &mut Game, pod: PermId) {
    let opts = pod_options(g, pod);
    assert_eq!(opts.len(), 1, "expected a Pod activation");
    assert!(sim_core::ai::act::perform(g, P0, opts[0].act.as_ref().unwrap()).unwrap());
}

#[test]
fn pod_fodder_can_be_tapped_for_the_mana_it_is_sacrificed_after() {
    // {1}{G/P}: a Plains pays {1} and the Llanowar Elves tapped for {G} pays the symbol, then the Elves is sacrificed
    // (CR 602.2b: mana abilities first, the costs in any order): no life is paid.
    let (mut g, pod) = pod_position(ELVES);
    g.player_mut(P0).library = vec![card(&g, "Glory Seeker")];
    lands(&mut g, P0, "Plains", 1, false);
    let life = g.player(P0).life;
    pod_activate(&mut g, pod);
    assert!(!has_perm(&g, P0, ELVES), "the Elves was sacrificed");
    assert!(has_perm(&g, P0, "Glory Seeker"), "the mana value 2 creature came in");
    assert_eq!(g.player(P0).life, life, "the {{G}} came from the Elves, not from life");
}

#[test]
fn pod_prefers_green_when_present() {
    let (mut g, pod) = pod_position("Esper Sentinel");
    lands(&mut g, P0, "Forest", 2, false);
    let life = g.player(P0).life;
    pod_activate(&mut g, pod);
    assert_eq!(g.player(P0).life, life, "{{G}} was there: no life paid");
}

#[test]
fn pod_activates_the_turn_it_enters() {
    // the Pod is a noncreature artifact: summoning sickness (CR 302.6) restricts only creatures
    let (mut g, pod) = pod_position("Esper Sentinel");
    lands(&mut g, P0, "Forest", 2, false);
    g.perm_mut(pod).sick = true;
    assert_eq!(pod_options(&mut g, pod).len(), 1);
}

#[test]
fn pod_never_pays_life_under_lock() {
    let (mut g, pod) = pod_position("Esper Sentinel");
    for l in g.player(P0).lands.clone() {
        g.perm_mut(l).tapped = true;
    }
    float(&mut g, 'C', 1);
    g.player_mut(P0).life_locked = true;
    assert!(
        pod_options(&mut g, pod).is_empty(),
        "CR 119.8: {{G/P}} can't be paid with life while the total can't change"
    );
    g.player_mut(P0).life_locked = false;
    assert_eq!(pod_options(&mut g, pod).len(), 1, "without the lock the two life pays it");
}

#[test]
fn pod_life_only_after_mana_succeeds() {
    // one colourless short: nothing is paid, so no life is lost (the mana first, then the life)
    let mut g = tbl();
    g.player_mut(P0).life = 40;
    assert!(!can_pay_phyrexian(&g, P0, 1, "G", "G"));
    assert_eq!(pay_phyrexian(&mut g, P0, 1, "G", "G", "Birthing Pod").unwrap(), None);
    assert_eq!(g.player(P0).life, 40);
    float(&mut g, 'C', 1);
    assert!(can_pay_phyrexian(&g, P0, 1, "G", "G"));
    assert_eq!(pay_phyrexian(&mut g, P0, 1, "G", "G", "Birthing Pod").unwrap(), Some(2));
    assert_eq!(g.player(P0).life, 38);
}

// ================================================================== Phyrexian Metamorph
#[test]
fn metamorph_is_an_artifact_in_addition() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 4, false);
    perm(&mut g, P1, ELVES);
    let c = hand(&mut g, P0, &[META])[0];
    assert!(ai_cast(&mut g, c));
    let m = perms_named(&g, P0, ELVES)[0];
    assert!(g.is_creature(m) && ptypes(&g, m).has(Types::ARTIFACT), "a creature and an artifact");
    assert!(!sim_core::engine::values::ptypes(&g, perms_named(&g, P1, ELVES)[0]).has(Types::ARTIFACT));
}

#[test]
fn metamorph_ignores_phased_out() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 4, false);
    let titan = perm(&mut g, P1, TITAN);
    g.perm_mut(titan).phased = true;
    perm(&mut g, P1, ELVES);
    let c = hand(&mut g, P0, &[META])[0];
    assert!(ai_cast(&mut g, c));
    assert!(has_perm(&g, P0, ELVES), "a phased-out Grave Titan is not on the battlefield to copy");
    assert!(!has_perm(&g, P0, TITAN));
}

#[test]
fn metamorph_with_nothing_to_copy_enters_as_a_zero_zero_and_dies() {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 4, false);
    let c = hand(&mut g, P0, &[META])[0];
    assert!(ai_cast(&mut g, c));
    assert!(g.player(P0).perms.iter().all(|&m| !g.perm(m).on_bf || &*g.perm(m).name != META));
    assert!(in_gy(&g, P0, META), "a 0/0 creature dies as it enters (CR 704.5f)");
}

// ================================================================== Exhume
fn cast_exhume(g: &mut Game) {
    lands(g, P0, "Swamp", 2, false);
    let c = hand(g, P0, &["Exhume"])[0];
    assert!(ai_cast(g, c), "Exhume is cast");
}

#[test]
fn each_player_returns_one_and_all_enter_together() {
    // Soul Warden (P1) enters with the Elves (P0): "whenever another creature enters, you gain 1 life" sees a creature that
    // enters at the same moment (CR 603.6a). A sequential entry (P0's Elves first, then the Warden) would miss it.
    let mut g = tbl();
    to_gy(&mut g, P0, ELVES);
    to_gy(&mut g, P1, "Soul Warden");
    let life = g.player(P1).life;
    cast_exhume(&mut g);
    assert!(has_perm(&g, P0, ELVES) && has_perm(&g, P1, "Soul Warden"), "each player put one onto the battlefield");
    assert!(!in_gy(&g, P0, ELVES) && !in_gy(&g, P1, "Soul Warden"));
    assert_eq!(g.player(P1).life, life + 1, "the Warden saw the Elves enter with it");
}

#[test]
fn each_player_chooses_their_best_and_only_one() {
    let mut g = tbl();
    to_gy(&mut g, P0, ELVES);
    to_gy(&mut g, P0, TITAN);
    to_gy(&mut g, P1, ELVES);
    to_gy(&mut g, P1, TITAN);
    cast_exhume(&mut g);
    for p in [P0, P1] {
        assert!(has_perm(&g, p, TITAN), "the AI takes the better card");
        assert!(!has_perm(&g, p, ELVES));
        assert!(in_gy(&g, p, ELVES), "only one card per player");
    }
}

#[test]
fn empty_graveyard_player_skipped() {
    let mut g = tbl();
    to_gy(&mut g, P0, ELVES);
    to_gy(&mut g, P1, "Dark Ritual"); // no creature card
    cast_exhume(&mut g);
    assert!(has_perm(&g, P0, ELVES));
    assert!(in_gy(&g, P1, "Dark Ritual"));
}

#[test]
fn enters_triggers_in_apnap_order() {
    // CR 603.3b: the active player's triggers go on the stack first. Entered in the order P1, P0; queued P0's then P1's.
    let mut g = tbl();
    let (a, b) = (take(&mut g, P0, TITAN), take(&mut g, P1, TITAN));
    g.resolving = 1;
    zones::enter_together(&mut g, &[(P1, b, Enter::default()), (P0, a, Enter::default())]).unwrap();
    let who: Vec<PlayerId> = g.trig_queue.iter().map(|t| t.controller).collect();
    assert_eq!(who, vec![P0, P1], "APNAP: the active player's first");
    // and a sequential entry in the same order queues them the other way round
    let mut h = tbl();
    let (a, b) = (take(&mut h, P0, TITAN), take(&mut h, P1, TITAN));
    h.resolving = 1;
    zones::enter(&mut h, P1, b, Enter::default()).unwrap();
    zones::enter(&mut h, P0, a, Enter::default()).unwrap();
    let who: Vec<PlayerId> = h.trig_queue.iter().map(|t| t.controller).collect();
    assert_eq!(who, vec![P1, P0]);
}

#[test]
fn metamorph_exhumed_cannot_copy_a_simultaneous_entrant() {
    // CR 614.12: a replacement effect on a permanent entering chooses among what is on the battlefield, not among what enters
    // with it. P0's Titan is not on the battlefield when P1's Metamorph chooses, so the Metamorph copies nothing and dies.
    let mut g = tbl();
    to_gy(&mut g, P0, TITAN);
    to_gy(&mut g, P1, META);
    cast_exhume(&mut g);
    assert!(has_perm(&g, P0, TITAN));
    assert!(!has_perm(&g, P1, TITAN), "no copy of the simultaneous Titan");
    assert!(in_gy(&g, P1, META), "a 0/0 Metamorph died");
}

#[test]
fn ai_casts_exhume_only_with_edge() {
    let mut g = tbl();
    let c = hand(&mut g, P0, &["Exhume"])[0];
    let prio = g.registry.get(c).unwrap().prio.unwrap();
    assert_eq!(prio(&g, P0, c), 0, "no creature card of its own: never");
    to_gy(&mut g, P0, TITAN);
    assert!(prio(&g, P0, c) > 0, "a Grave Titan and nothing for the opponent");
    to_gy(&mut g, P1, TITAN);
    assert_eq!(prio(&g, P0, c), 0, "the opponent gets as much: no edge");
}

#[test]
fn zero_toughness_entrant_dies_after_events() {
    // a Hangarback Walker entering with no counters (0/0) dies in the last pass, after the others' enters events ran: a Soul
    // Warden already out sees the 0/0 enter as well as the Elves (it did enter, CR 603.6a; it dies at the next check, CR 704.5f)
    let mut g = tbl();
    perm(&mut g, P0, "Soul Warden");
    let life = g.player(P0).life;
    let (a, b) = (take(&mut g, P0, ELVES), take(&mut g, P1, "Hangarback Walker"));
    g.resolving = 1;
    let made = zones::enter_together(&mut g, &[(P0, a, Enter::default()), (P1, b, Enter::default())]).unwrap();
    assert!(!g.perm(made[1]).on_bf, "the 0/0 is gone");
    assert!(g.perm(made[0]).on_bf);
    g.resolving = 0;
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(P0).life, life + 2, "the Warden saw the Elves and the 0/0 enter");
    assert!(in_gy(&g, P1, "Hangarback Walker"));
}

#[test]
fn enter_together_entrants_see_each_other() {
    // Reaper King and Dread Tiller entering together: the King sees the Tiller (CR 603.6a), as Living Death's returns do
    let mut g = table(&["karn_gilded", "yshtola"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    let target = perm(&mut g, P1, "Sol Ring");
    let (k, t) = (take(&mut g, P0, "Reaper King"), take(&mut g, P0, "Dread Tiller"));
    g.resolving = 1;
    zones::enter_together(&mut g, &[(P0, k, Enter::default()), (P0, t, Enter::default())]).unwrap();
    g.resolving = 0;
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert!(!g.perm(target).on_bf, "the King's trigger fired for the Tiller that entered with it");
}

// ================================================================== Cornered by Black Mages
fn cast_cornered(g: &mut Game) {
    lands(g, P0, "Swamp", 3, false);
    let c = hand(g, P0, &["Cornered by Black Mages"])[0];
    assert!(ai_cast(g, c), "Cornered is cast");
}

fn wizards(g: &Game) -> Vec<PermId> {
    g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).data.truthy(DataKey::KujaWiz)).collect()
}

#[test]
fn edict_then_token() {
    let mut g = tbl();
    perm(&mut g, P1, ELVES);
    perm(&mut g, P1, "Birds of Paradise");
    cast_cornered(&mut g);
    assert_eq!(g.player(P1).perms.iter().filter(|&&m| g.perm(m).on_bf).count(), 1, "the opponent sacrificed one");
    let w = wizards(&g);
    assert_eq!(w.len(), 1);
    assert_eq!((g.perm(w[0]).pow, g.perm(w[0]).tgh), (0, 1), "a 0/1");
    assert!(g.is_creature(w[0]) && g.perm(w[0]).token);
    assert_eq!(sim_core::engine::chars::colors(&g, w[0]), sim_core::cards::Colors::from_letters("B"));
}

#[test]
fn token_pings_each_opponent_on_noncreature_cast() {
    let mut g = tbl();
    perm(&mut g, P1, ELVES);
    cast_cornered(&mut g);
    let life = g.player(P1).life;
    float(&mut g, 'C', 1);
    let ring = hand(&mut g, P0, &["Sol Ring"])[0];
    assert!(ai_cast(&mut g, ring), "an artifact is a noncreature spell");
    assert_eq!(g.player(P1).life, life - 1, "the Wizard deals 1 damage to each opponent");
    let life = g.player(P1).life;
    float(&mut g, 'G', 1);
    let dork = hand(&mut g, P0, &[ELVES])[0];
    assert!(ai_cast(&mut g, dork));
    assert_eq!(g.player(P1).life, life, "a creature spell does not trigger it");
}

#[test]
fn token_survives_without_kuja() {
    let mut g = tbl();
    perm(&mut g, P1, ELVES);
    cast_cornered(&mut g);
    assert!(!has_perm(&g, P0, "Kuja, Genius Sorcerer"));
    assert_eq!(wizards(&g).len(), 1);
}

// ================================================================== Impulse
fn impulse_position(lib: &[&str]) -> (Game, CardId) {
    let mut g = tbl();
    lands(&mut g, P0, "Island", 2, false);
    let cards: Vec<CardId> = lib.iter().map(|n| card(&g, n)).collect();
    g.player_mut(P0).library = cards;
    let c = hand(&mut g, P0, &["Impulse"])[0];
    (g, c)
}

#[test]
fn takes_best_of_four_rest_bottom() {
    // the top is the last card: Titan, Swamp, Island, Island are the top four, the two Forests the rest of the library
    let (mut g, c) = impulse_position(&["Forest", "Forest", "Island", "Island", "Swamp", TITAN]);
    let before = g.player(P0).hand.len() - 1; // the Impulse leaves the hand
    assert!(ai_cast(&mut g, c));
    assert_eq!(g.player(P0).hand.len(), before + 1, "exactly one card");
    assert!(g.player(P0).hand.contains(&card(&g, TITAN)));
    let lib: Vec<&str> = g.player(P0).library.iter().map(|&x| &*g.db.get(x).name).collect();
    assert_eq!(lib, vec!["Island", "Island", "Swamp", "Forest", "Forest"], "the other three on the bottom, in order");
}

#[test]
fn fewer_than_four() {
    let (mut g, c) = impulse_position(&["Island", TITAN]);
    let before = g.player(P0).hand.len() - 1;
    assert!(ai_cast(&mut g, c));
    assert_eq!(g.player(P0).hand.len(), before + 1);
    assert_eq!(g.player(P0).library.len(), 1, "one card left, on the bottom");
    let (mut g, c) = impulse_position(&[]);
    let before = g.player(P0).hand.len() - 1;
    assert!(ai_cast(&mut g, c));
    assert_eq!(g.player(P0).hand.len(), before, "an empty library: nothing to take");
}
