//! Adversarial tests for the Gix discard engine, batch C (an independent reviewer's tests, not the author's): the general
//! madness path (Kitchen Imp, Asylum Visitor, Dark Withering, Ichor Slick, Markov Baron), Asylum Visitor's upkeep, Dark
//! Withering, Hypnotic Specter, Aclazotz // Temple of the Dead, Tergrid and Tergrid's Lantern for a person, and Hymn to
//! Tourach's target.
//!
//! A test that passes stays and is named for what it protects. A test that exposes a defect carries
//! `#[ignore = "C defect: ..."]`; run them with `-- --ignored`. Probe hooks sit on Sol Ring (a card with no rules of its
//! own) and write to a thread-local log. A `CardId` is a card DEFINITION: two Swamps are the same id.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, combat, mana, turn, values, zones};
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src, TrigAct};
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
const LANTERN: &str = "Tergrid's Lantern";
const MISER: &str = "Bone Miser";
const FAITH: &str = "Faith of the Devoted";
const NECRO: &str = "Necropotence";
const SLICK: &str = "Ichor Slick";
const BARON: &str = "Markov Baron";
const HYMN: &str = "Hymn to Tourach";

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

/// logs each discard with where the card is when the Discard hook resolves
fn probe_discard(g: &mut Game, _s: Src, q: PlayerId, c: CardId) -> Res {
    let pl = g.player(q);
    log(format!(
        "discard {} p{} gy {} exile {} pending {}",
        g.db.get(c).name,
        q.0,
        pl.gy.contains(&c),
        pl.exile.contains(&c),
        pl.discard_pending.len()
    ));
    Ok(())
}

fn probe_batch(_g: &mut Game, _s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    log(format!("batch {} p{}", cards.len(), q.0));
    Ok(())
}

fn probe_togy(g: &mut Game, _s: Src, q: PlayerId, cards: &[CardId]) -> Res {
    let names: Vec<String> = cards.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    log(format!("togy {} p{}", names.join(","), q.0));
    Ok(())
}

fn probe_cast(g: &mut Game, _s: Src, p: PlayerId, c: CardId) -> Res {
    log(format!("cast {} p{}", g.db.get(c).name, p.0));
    Ok(())
}

fn table_with_probe(keys: &[&str], seed: u64) -> Game {
    LOG.with(|l| l.borrow_mut().clear());
    let mut g = table_with(keys, seed, 40);
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let c = r.card(&g.db, PROBE).unwrap();
    c.discard = Some(probe_discard);
    c.discard_batch = Some(probe_batch);
    c.cards_to_gy = Some(probe_togy);
    c.cast = Some(probe_cast);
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

fn gy_count(g: &Game, p: PlayerId, c: CardId) -> usize {
    g.player(p).gy.iter().filter(|&&x| x == c).count()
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

fn attack(g: &mut Game, p: PlayerId, atk: Vec<PermId>, d: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::Attack, Call::Attack { p, atk, d }).unwrap();
}

fn hit(g: &mut Game, p: PlayerId, a: PermId, d: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, Event::CombatDamage, Call::CombatDamage { p, a, d, dmg: 2 }).unwrap();
}

fn bats(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).token && values::has_type(g, m, "bat")).count()
}

/// the card in p's hand is an exiled card p may play (it is in the hand list but is not a card of the hand)
fn mark_exiled(g: &mut Game, p: PlayerId, c: CardId) {
    g.player_mut(p).impulse.push(c);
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

fn perform(g: &mut Game, p: PlayerId, o: &sim_core::hooks::Opt) -> bool {
    sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

// ======================================================== 1. madness rules
#[test]
fn madness_card_is_in_exile_at_the_discard_event_and_never_in_a_graveyard_first() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]); // no mana: declined, to the graveyard afterwards
    let l = logged();
    assert!(
        l.contains(&"discard Kitchen Imp p0 gy false exile true pending 0".to_string()),
        "at the Discard event: exile, not graveyard, no pending entry: {l:?}"
    );
    assert!(
        !l.iter().any(|s| s.starts_with("togy")
            && s.contains("Imp")
            && l.iter().position(|x| x == s) < l.iter().position(|x| x.starts_with("discard Kitchen Imp"))),
        "{l:?}"
    );
    // CardsToGy fires once, for the declined put (a new object), after the discard
    assert_eq!(l.iter().filter(|s| s.starts_with("togy Kitchen Imp")).count(), 1, "{l:?}");
    assert!(gy_has(&g, P0, imp) && g.player(P0).exile.is_empty() && waiting(&g, P0) == 0);
    assert!(g.player(P0).discarded_turn.is_some(), "discarded_turn is set for a madness discard");
}

#[test]
fn madness_cast_one_discard_event_one_batch() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Swamp", 3, false);
    let hs = hand(&mut g, P0, &[IMP, "Dark Ritual", "Swamp"]);
    discard(&mut g, P0, &hs);
    let l = logged();
    assert_eq!(l.iter().filter(|s| s.starts_with("batch")).count(), 1, "{l:?}");
    assert!(l.contains(&"batch 3 p0".to_string()), "{l:?}");
    assert_eq!(l.iter().filter(|s| s.starts_with("discard ")).count(), 3, "one Discard event per card: {l:?}");
    assert_eq!(bf(&g, P0, IMP), 1);
}

#[test]
fn madness_trigger_resolves_after_the_other_triggers_of_the_discard() {
    // the probe's Discard hook (a trigger of the same controller) resolves before the cast
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Swamp", 1, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]);
    let l = logged();
    let d = l.iter().position(|s| s.starts_with("discard Kitchen Imp")).unwrap();
    let c = l.iter().position(|s| s == "cast Kitchen Imp p0").unwrap();
    assert!(d < c, "{l:?}");
}

#[test]
fn madness_with_a_person_seated_bone_miser_first_pays_for_the_cast() {
    // a person at the table: triggers go on the stack and the person orders their own: Bone Miser's {B}{B} first
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    let h = person(&mut g, P0, |p, ch| {
        if p.contains("which resolves first") { ch.iter().position(|c| c.contains("add {B}{B}")) } else { Some(0) }
    });
    let hs = hand(&mut g, P0, &[IMP, "Swamp"]);
    discard(&mut g, P0, &hs);
    assert_eq!(bf(&g, P0, IMP), 1, "cast with Bone Miser's mana: {:?} {:?}", g.log, questions(&h));
}

#[test]
fn two_madness_cards_in_one_batch_pay_separately() {
    // {B} + {1}{B} = three mana
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 3, false);
    let hs = hand(&mut g, P0, &[IMP, VISITOR]);
    discard(&mut g, P0, &hs);
    assert_eq!((bf(&g, P0, IMP), bf(&g, P0, VISITOR)), (1, 1), "{:?}", g.log);
    assert_eq!(untapped_lands(&g, P0), 0);
    assert!(g.player(P0).exile.is_empty() && waiting(&g, P0) == 0);
    // two mana: the first is cast, the second declined (graveyard), never both and never neither
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let hs = hand(&mut g, P0, &[IMP, VISITOR]);
    discard(&mut g, P0, &hs);
    assert_eq!(bf(&g, P0, IMP) + bf(&g, P0, VISITOR), 1, "{:?}", g.log);
    assert_eq!(gy_has(&g, P0, hs[0]) as usize + gy_has(&g, P0, hs[1]) as usize, 1);
    assert!(g.player(P0).exile.is_empty() && waiting(&g, P0) == 0);
}

#[test]
fn an_opponents_discard_effect_lets_the_owner_decide_and_pay() {
    let mut g = gix_table();
    lands(&mut g, P1, "Swamp", 2, false); // P1's mana, not P0's
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P1, &[IMP])[0];
    discard(&mut g, P1, &[imp]);
    assert_eq!(bf(&g, P1, IMP), 1, "the owner casts it: {:?}", g.log);
    assert_eq!(untapped_lands(&g, P0), 2, "P0's lands are untouched");
    assert_eq!(untapped_lands(&g, P1), 1);
    assert_eq!(bf(&g, P0, IMP), 0);
}

#[test]
fn two_copies_of_one_madness_card_discarded_together() {
    // the exile zone's `take` takes the oldest object of an id: two copies must not swap, leak or duplicate
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 1, false);
    let imp = take(&mut g, P0, IMP);
    g.player_mut(P0).hand.extend([imp, imp]);
    discard(&mut g, P0, &[imp, imp]);
    assert_eq!(bf(&g, P0, IMP), 1, "one {{B}}: one cast {:?}", g.log);
    assert_eq!(gy_count(&g, P0, imp), 1, "and one declined");
    assert!(g.player(P0).exile.is_empty(), "nothing left in exile");
    assert_eq!(waiting(&g, P0), 0, "no madness_wait entry leaks");
}

#[test]
fn a_countered_madness_trigger_leaves_the_card_in_exile_and_ends_the_wait() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    g.resolving += 1; // the discard's triggers wait in the queue
    discard(&mut g, P0, &[imp]);
    assert!(g.player(P0).exile.contains(&imp) && waiting(&g, P0) == 1);
    g.resolving -= 1;
    g.trig_queue.clear();
    // the trigger is on the stack and countered
    let id = 9000;
    g.stack.push(sim_core::state::StackItem {
        id,
        controller: P0,
        card: Some(imp),
        ctx: Ctx::default(),
        zone: "trigger",
        imp: 3.0,
        aff: vec![],
        generic: false,
        kind: sim_core::state::StackKind::Trigger,
        name: "Kitchen Imp: madness".into(),
        passed: vec![],
        countered: true,
        countered_by: None,
    });
    g.trig_current = Some(id);
    madness::resolve(&mut g, P0, imp).unwrap();
    assert!(g.player(P0).exile.contains(&imp), "a countered trigger leaves the card in exile (CR 702.35a)");
    assert!(!gy_has(&g, P0, imp) && bf(&g, P0, IMP) == 0);
    assert_eq!(waiting(&g, P0), 0, "the wait ends");
    assert_eq!(untapped_lands(&g, P0), 2, "nothing paid");
}

#[test]
fn a_discard_inside_a_resolution_waits_for_the_resolution_to_finish() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    g.resolving += 1;
    discard(&mut g, P0, &[imp]);
    assert_eq!(bf(&g, P0, IMP), 0);
    assert!(g.player(P0).exile.contains(&imp));
    assert!(g.trig_queue.iter().any(|t| matches!(t.act, TrigAct::Madness { .. })));
    assert_eq!(untapped_lands(&g, P0), 2);
    g.resolving -= 1;
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert_eq!(bf(&g, P0, IMP), 1);
}

#[test]
fn a_commander_with_madness_goes_to_the_command_zone_not_exile() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = take(&mut g, P0, IMP);
    let pl = g.player_mut(P0);
    pl.cmd = imp;
    pl.set_cmd_zone(imp, false);
    pl.hand.push(imp);
    discard(&mut g, P0, &[imp]);
    assert!(g.player(P0).cmd_in_zone, "the commander went to the command zone");
    assert!(g.player(P0).exile.is_empty() && waiting(&g, P0) == 0 && !gy_has(&g, P0, imp));
}

#[test]
fn madness_is_not_paid_with_another_players_mana() {
    let mut g = gix_table();
    lands(&mut g, P1, "Swamp", 3, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]);
    assert_eq!(untapped_lands(&g, P1), 3);
    assert!(gy_has(&g, P0, imp));
}

#[test]
fn a_madness_card_cycled_pays_the_cycling_cost_and_then_the_madness_cost() {
    // Ichor Slick: cycling {2}, madness {3}{B}: six mana in all; five cast nothing
    for (n, cast) in [(5usize, false), (6, true)] {
        let mut g = gix_table();
        lands(&mut g, P0, "Swamp", n, false);
        let target = perm(&mut g, P1, "Mulldrifter");
        let slick = hand(&mut g, P0, &[SLICK])[0];
        let f = g.registry.get(slick).and_then(|i| i.hand_options).expect("hand options");
        let o = f(&mut g, slick, P0, None).unwrap();
        let cyc = o.iter().find(|x| x.label.to_lowercase().contains("cycl")).expect("cycling option");
        assert!(perform(&mut g, P0, cyc));
        assert_eq!(g.perm(target).on_bf, !cast, "{n} lands: {:?}", g.log);
        assert_eq!(untapped_lands(&g, P0), if cast { 0 } else { n - 2 });
        assert!(gy_has(&g, P0, slick) && g.player(P0).exile.is_empty() && waiting(&g, P0) == 0);
    }
}

#[test]
fn no_madness_card_is_left_in_exile_after_a_cleanup_discard() {
    let mut g = gix_table();
    g.active = Some(P0);
    g.step = Step::End;
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    hand(&mut g, P0, &["Dark Ritual"; 8]);
    turn::end_step(&mut g, P0).unwrap();
    assert!(g.player(P0).hand.len() <= 7, "{}", g.player(P0).hand.len());
    // wherever the Imp ended up (kept in hand, cast, or in the graveyard), nothing is left half way
    assert!(g.player(P0).exile.iter().all(|&c| c != imp) && waiting(&g, P0) == 0, "{:?}", g.log);
}

#[test]
fn jet_medallion_and_other_price_changes_apply_to_every_madness_cost_and_nothing_else() {
    let mut g = gix_table();
    let imp = hand(&mut g, P0, &[IMP])[0];
    let vis = hand(&mut g, P0, &[VISITOR])[0];
    let baron = hand(&mut g, P0, &[BARON])[0];
    let slick = hand(&mut g, P0, &[SLICK])[0];
    let plain = |g: &Game, c: CardId| parts::cost_of(g, P0, c);
    let before: Vec<_> = [imp, vis, baron, slick].iter().map(|&c| plain(&g, c)).collect();
    assert_eq!(parts::madness_priced(&g, P0, imp), Some((0, "B".into())));
    assert_eq!(parts::madness_priced(&g, P0, vis), Some((1, "B".into())));
    assert_eq!(parts::madness_priced(&g, P0, baron), Some((2, "B".into())));
    assert_eq!(parts::madness_priced(&g, P0, slick), Some((3, "B".into())));
    perm(&mut g, P0, "Jet Medallion");
    assert_eq!(parts::madness_priced(&g, P0, vis), Some((0, "B".into())), "{{1}}{{B}} less {{1}}");
    assert_eq!(parts::madness_priced(&g, P0, baron), Some((1, "B".into())));
    assert_eq!(parts::madness_priced(&g, P0, slick), Some((2, "B".into())));
    assert_eq!(parts::madness_priced(&g, P0, imp), Some((0, "B".into())), "the pips are never reduced");
    // the hard-cast costs read the card's own cost as before: only the Medallion's {1}
    let after: Vec<_> = [imp, vis, baron, slick].iter().map(|&c| plain(&g, c)).collect();
    for (b, a) in before.iter().zip(&after) {
        assert_eq!(a.0, b.0.saturating_sub(1), "{b:?} -> {a:?}");
        assert_eq!(a.1, b.1);
    }
}

#[test]
fn trinisphere_and_a_tax_apply_to_a_madness_cost() {
    let mut g = gix_table();
    let imp = hand(&mut g, P0, &[IMP])[0];
    perm(&mut g, P1, "Trinisphere");
    // {B} costs at least three mana in all
    let (gn, pips) = parts::madness_priced(&g, P0, imp).unwrap();
    assert_eq!(gn + pips.chars().count() as u32, 3, "Trinisphere: {gn} {pips}");
    // Trinisphere makes the Imp uncastable with two lands, castable with three
    let mut g = gix_table();
    perm(&mut g, P1, "Trinisphere");
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]);
    assert_eq!(bf(&g, P0, IMP), 0, "two lands cannot pay {{2}}{{B}}");
    assert!(gy_has(&g, P0, imp));
    assert_eq!(untapped_lands(&g, P0), 2, "nothing was paid");
}

#[test]
fn a_drannith_magistrate_stops_a_madness_cast_cast_from_exile() {
    let mut g = gix_table();
    perm(&mut g, P1, "Drannith Magistrate");
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]);
    assert_eq!(bf(&g, P0, IMP), 0, "madness casts from exile: the Magistrate stops it");
    assert!(gy_has(&g, P0, imp) && untapped_lands(&g, P0) == 2);
}

#[test]
fn a_person_with_a_drannith_magistrate_against_them_is_not_asked() {
    let mut g = gix_table();
    perm(&mut g, P1, "Drannith Magistrate");
    pool(&mut g, P0, &[('B', 2)]);
    let imp = hand(&mut g, P0, &[IMP])[0];
    let h = person(&mut g, P0, |_, _| Some(0));
    discard(&mut g, P0, &[imp]);
    assert!(questions(&h).iter().all(|q| !q.contains("madness")), "{:?}", questions(&h));
    assert!(gy_has(&g, P0, imp));
}

#[test]
fn madness_under_necropotence_and_tergrid_is_cast_not_exiled_or_stolen() {
    // Necropotence exiles a discarded card from the graveyard: the Baron is cast instead
    let mut g = gix_table();
    perm(&mut g, P0, NECRO);
    lands(&mut g, P0, "Swamp", 3, false);
    let baron = hand(&mut g, P0, &[BARON])[0];
    discard(&mut g, P0, &[baron]);
    assert_eq!(bf(&g, P0, BARON), 1, "{:?}", g.log);
    assert!(g.player(P0).exile.is_empty() && g.player(P0).impulse.is_empty() && g.player(P0).impulse_long.is_empty());
    // an opposing Tergrid sees nothing to take: the Imp is in exile at the discard, a graveyard card afterwards
    let mut g = gix_table();
    perm(&mut g, P1, TERGRID);
    let imp = hand(&mut g, P0, &[IMP])[0];
    discard(&mut g, P0, &[imp]);
    assert!(gy_has(&g, P0, imp), "a declined madness card is not taken: {:?}", g.log);
    assert_eq!(bf(&g, P1, IMP), 0);
}

#[test]
fn a_madness_cast_triggers_cast_payoffs_and_counts_as_a_spell() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    lands(&mut g, P0, "Swamp", 1, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    let n = g.player(P0).spells_this_turn;
    discard(&mut g, P0, &[imp]);
    assert_eq!(g.player(P0).spells_this_turn, n + 1);
    assert!(logged().contains(&"cast Kitchen Imp p0".to_string()), "{:?}", logged());
}

// ======================================================== 2. Asylum Visitor
#[test]
fn visitor_fires_on_a_real_upkeep_of_each_player() {
    let mut g = gix_table();
    perm(&mut g, P0, VISITOR);
    let (h0, l0) = (g.player(P0).hand.len(), g.player(P0).life);
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (h0 + 1, l0 - 1), "{:?}", g.log);
    // an opponent with a card in hand: nothing
    hand(&mut g, P1, &["Island"]);
    let (h1, l1) = (g.player(P0).hand.len(), g.player(P0).life);
    turn::upkeep(&mut g, P1).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (h1, l1));
}

#[test]
fn visitor_with_a_person_seated_the_stack_path_draws_and_loses_once() {
    // P1 is a person with an empty hand, the Visitor is the AI's: the trigger goes on the stack; the "if" is checked at
    // trigger time and again as it resolves, and the effect happens exactly once
    let mut g = gix_table();
    perm(&mut g, P0, VISITOR);
    let h = person(&mut g, P1, |_, _| Some(0));
    let (h0, l0) = (g.player(P0).hand.len(), g.player(P0).life);
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (h0 + 1, l0 - 1), "{:?} {:?}", g.log, questions(&h));
}

#[test]
fn visitor_with_a_person_seated_does_nothing_when_the_hand_is_not_empty() {
    let mut g = gix_table();
    perm(&mut g, P0, VISITOR);
    hand(&mut g, P1, &["Island"]);
    let _h = person(&mut g, P1, |_, _| Some(0));
    let (h0, l0) = (g.player(P0).hand.len(), g.player(P0).life);
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (h0, l0), "{:?}", g.log);
}

#[test]
fn visitor_controlled_by_a_person_on_the_stack_path_once() {
    let mut g = gix_table();
    perm(&mut g, P0, VISITOR);
    let _h = person(&mut g, P0, |_, _| Some(0));
    let (h0, l0) = (g.player(P0).hand.len(), g.player(P0).life);
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (h0 + 1, l0 - 1), "{:?}", g.log);
}

#[test]
fn two_visitors_of_one_controller_each_trigger() {
    let mut g = gix_table();
    perm(&mut g, P0, VISITOR);
    perm(&mut g, P0, VISITOR);
    let (h0, l0) = (g.player(P0).hand.len(), g.player(P0).life);
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (h0 + 2, l0 - 2), "{:?}", g.log);
}

/// the Visitors of an active player (P1) and a non-active one (P0): P1's hand is empty at its upkeep. By the rules the
/// active player's triggers go on the stack first and resolve last, so P0's Visitor resolves while P1's hand is still empty
fn visitors_p0_p1(person_seat: bool) -> (usize, usize) {
    let mut g = three_table();
    perm(&mut g, P0, VISITOR);
    perm(&mut g, P1, VISITOR);
    if person_seat {
        hand(&mut g, P2, &["Island"]);
        person(&mut g, P2, |_, _| Some(0));
    }
    let (h0, h1) = (g.player(P0).hand.len(), g.player(P1).hand.len());
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap();
    (g.player(P0).hand.len() - h0, g.player(P1).hand.len() - h1)
}

#[test]
fn visitor_active_and_nonactive_controllers_resolve_in_the_same_order_with_and_without_a_person() {
    let fast = visitors_p0_p1(false);
    let stack = visitors_p0_p1(true);
    assert_eq!(fast, stack, "the same position gives the same result: fast path {fast:?}, stack path {stack:?}");
}

#[test]
fn visitor_the_nonactive_players_trigger_resolves_before_the_active_players_on_the_stack_path() {
    // P1 (active, empty hand) has a Visitor whose trigger draws P1 a card. P0's Visitor, put on the stack after, resolves
    // first and finds the hand still empty: both controllers draw
    assert_eq!(visitors_p0_p1(true), (1, 1));
}

#[test]
fn visitor_at_one_life_kills_its_controller_and_the_game_goes_on_for_the_rest() {
    let mut g = three_table();
    perm(&mut g, P0, VISITOR);
    g.player_mut(P0).life = 1;
    g.active = Some(P1);
    turn::upkeep(&mut g, P1).unwrap();
    assert!(g.player(P0).life <= 0 && !g.player(P0).alive, "{:?}", g.log);
    assert!(g.player(P1).alive && g.player(P2).alive);
}

#[test]
fn visitor_does_not_count_an_exiled_card_held_in_the_hand_for_the_controller() {
    let mut g = gix_table();
    perm(&mut g, P0, VISITOR);
    let ex = hand(&mut g, P0, &["Island"])[0];
    mark_exiled(&mut g, P0, ex);
    let (h0, l0) = (g.player(P0).hand.len(), g.player(P0).life);
    g.active = Some(P0);
    turn::upkeep(&mut g, P0).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (h0 + 1, l0 - 1), "{:?}", g.log);
}

#[test]
fn a_dead_players_upkeep_does_not_trigger_the_visitor() {
    let mut g = three_table();
    perm(&mut g, P0, VISITOR);
    g.player_mut(P2).alive = false;
    let (h0, l0) = (g.player(P0).hand.len(), g.player(P0).life);
    sim_core::engine::hooks::fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P2 }).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).life), (h0, l0));
}

// ======================================================== 3. Dark Withering
#[test]
fn dark_withering_hard_cast_at_instant_speed_for_four_b_b() {
    let mut g = gix_table();
    g.active = Some(P1);
    g.step = Step::Combat;
    lands(&mut g, P0, "Swamp", 6, false);
    let w = hand(&mut g, P0, &[WITHERING])[0];
    assert!(cast::castable(&g, P0, w, "hand"), "an instant: castable on the opponent's turn");
    assert_eq!(parts::cost_of(&g, P0, w), (4, "BB".to_string()));
    let blue = perm(&mut g, P1, "Mulldrifter");
    let _ = cast::cast_card(&mut g, P0, w, "hand", Ctx { target: Some(blue), ..Ctx::default() }).unwrap();
    assert!(!g.perm(blue).on_bf);
}

#[test]
fn dark_withering_legal_targets_exclude_black_hexproof_indestructible_and_protected() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 6, false);
    let w = hand(&mut g, P0, &[WITHERING])[0];
    let black = perm(&mut g, P1, "Grave Titan");
    let ok = perm(&mut g, P1, "Mulldrifter");
    let hex = perm(&mut g, P1, "Llanowar Elves");
    g.perm_mut(hex).eot_kw.push("hexproof");
    let ind = perm(&mut g, P1, "Armored Warhorse");
    g.perm_mut(ind).eot_kw.push("indestructible");
    let pro = perm(&mut g, P1, "Fencing Ace");
    g.perm_mut(pro).eot_kw.push("pro_B");
    let tg = sim_core::engine::removal::legal_targets(&g, P0, "destroy", "c", false, Some(w));
    assert!(tg.contains(&ok), "{tg:?}");
    assert!(!tg.contains(&black), "black");
    assert!(!tg.contains(&hex), "hexproof");
    assert!(!tg.contains(&ind), "indestructible");
    assert!(!tg.contains(&pro), "protection from black");
}

#[test]
fn dark_withering_a_colourless_artifact_creature_is_a_legal_target() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 6, false);
    let art = perm(&mut g, P1, "Wurmcoil Engine");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    assert!(!values::colors_of(&g, art).has('B'));
    let _ = cast::cast_card(&mut g, P0, w, "hand", Ctx { target: Some(art), ..Ctx::default() }).unwrap();
    assert!(!g.perm(art).on_bf, "nonblack: a colourless artifact creature dies: {:?}", g.log);
}

#[test]
fn dark_withering_resolve_rechecks_that_the_target_is_still_a_nonblack_creature() {
    // the spell names a black creature (a card that made it black in response): nothing dies
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 6, false);
    let black = perm(&mut g, P1, "Grave Titan");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    let _ = cast::cast_card(&mut g, P0, w, "hand", Ctx { target: Some(black), ..Ctx::default() }).unwrap();
    assert!(g.perm(black).on_bf);
    assert!(gy_has(&g, P0, w), "the spell still goes to the graveyard");
}

#[test]
fn dark_withering_ai_madness_declines_a_token_below_the_threshold_and_keeps_its_mana() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let t = token(&mut g, P1, 1);
    let w = hand(&mut g, P0, &[WITHERING])[0];
    discard(&mut g, P0, &[w]);
    assert!(g.perm(t).on_bf && gy_has(&g, P0, w) && untapped_lands(&g, P0) == 2, "{:?}", g.log);
}

#[test]
fn dark_withering_ai_madness_skips_hexproof_indestructible_and_protected_creatures() {
    for kw in ["hexproof", "indestructible", "pro_B"] {
        let mut g = gix_table();
        lands(&mut g, P0, "Swamp", 2, false);
        let m = perm(&mut g, P1, "Mulldrifter");
        g.perm_mut(m).eot_kw.push(kw);
        let w = hand(&mut g, P0, &[WITHERING])[0];
        discard(&mut g, P0, &[w]);
        assert!(g.perm(m).on_bf, "{kw}");
        assert!(gy_has(&g, P0, w) && untapped_lands(&g, P0) == 2, "{kw}: nothing paid: {:?}", g.log);
    }
}

#[test]
fn dark_withering_person_madness_never_offers_black_or_hexproof_creatures() {
    let mut g = gix_table();
    let black = perm(&mut g, P1, "Grave Titan");
    let hex = perm(&mut g, P1, "Llanowar Elves");
    g.perm_mut(hex).eot_kw.push("hexproof");
    let ok = perm(&mut g, P1, "Mulldrifter");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    pool(&mut g, P0, &[('B', 1)]);
    let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let s2 = seen.clone();
    person(&mut g, P0, move |p, ch| {
        if p.starts_with("Dark Withering: choose a target") {
            *s2.lock().unwrap() = ch.to_vec();
        }
        Some(0)
    });
    discard(&mut g, P0, &[w]);
    let offered = seen.lock().unwrap().clone();
    assert!(!offered.is_empty(), "the target prompt was asked: {:?}", g.log);
    assert!(offered.iter().all(|c| !c.contains("Grave Titan") && !c.contains("Llanowar")), "{offered:?}");
    assert!(!g.perm(ok).on_bf || offered.iter().any(|c| c.contains("Mulldrifter")));
    let _ = (black, hex);
}

#[test]
fn dark_withering_person_madness_never_offers_a_creature_with_protection_from_black() {
    let mut g = gix_table();
    let pro = perm(&mut g, P1, "Mulldrifter");
    g.perm_mut(pro).eot_kw.push("pro_B");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    pool(&mut g, P0, &[('B', 1)]);
    person(&mut g, P0, |_, _| Some(0));
    discard(&mut g, P0, &[w]);
    assert!(
        g.perm(pro).on_bf,
        "protection from black: Dark Withering (black) cannot target or destroy it: {:?}",
        g.log
    );
}

#[test]
fn dark_withering_resolves_to_nothing_against_a_target_that_gained_protection_from_black() {
    // the AI cast it at a nonblack creature; the creature has protection from black as the spell resolves
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 6, false);
    let m = perm(&mut g, P1, "Mulldrifter");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    g.perm_mut(m).eot_kw.push("pro_B");
    let _ = cast::cast_card(&mut g, P0, w, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
    assert!(g.perm(m).on_bf, "protection from black: the spell does nothing: {:?}", g.log);
    assert!(gy_has(&g, P0, w), "the spell still goes to the graveyard");
}

#[test]
fn dark_withering_person_with_no_legal_madness_target_is_not_asked() {
    let mut g = gix_table();
    perm(&mut g, P1, "Grave Titan");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    pool(&mut g, P0, &[('B', 1)]);
    let h = person(&mut g, P0, |_, _| Some(0));
    discard(&mut g, P0, &[w]);
    assert!(questions(&h).iter().all(|q| !q.contains("madness")), "{:?}", questions(&h));
    assert!(gy_has(&g, P0, w) && g.player(P0).exile.is_empty() && waiting(&g, P0) == 0, "{:?}", g.log);
}

#[test]
fn dark_withering_person_hard_cast_target_list_has_no_black_creature() {
    // the reference behaviour the madness path should match
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 6, false);
    perm(&mut g, P1, "Grave Titan");
    let pro = perm(&mut g, P1, "Mulldrifter");
    g.perm_mut(pro).eot_kw.push("pro_B");
    let ok = perm(&mut g, P1, "Llanowar Elves");
    hand(&mut g, P0, &[WITHERING]);
    pool(&mut g, P0, &[('B', 6)]);
    let h = main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), pick(0)]);
    let asked: Vec<String> =
        h.asked().iter().filter(|r| r.kind != "priority").map(|r| format!("{:?}", r.choices)).collect();
    let _ = ok;
    assert!(asked.iter().all(|a| !a.contains("Grave Titan")), "{asked:?}");
}

// ======================================================== 4. Hypnotic Specter
#[test]
fn specter_real_combat_one_random_discard() {
    let mut g = gix_table();
    g.step = Step::Combat;
    perm(&mut g, P0, PROBE);
    let sp = perm(&mut g, P0, SPECTER);
    let _ = sp;
    hand(&mut g, P1, &["Island", "Swamp", "Dark Ritual"]);
    let life = g.player(P1).life;
    combat::combat(&mut g, P0).unwrap();
    assert!(g.player(P1).life < life, "the Specter connected: {:?}", g.log);
    assert_eq!(g.player(P1).hand.len(), 2, "one card at random");
    assert_eq!(logged().iter().filter(|s| s.starts_with("batch")).count(), 1, "one discard event: {:?}", logged());
}

#[test]
fn specter_double_strike_discards_twice_in_real_combat() {
    let mut g = gix_table();
    g.step = Step::Combat;
    let sp = perm(&mut g, P0, SPECTER);
    g.perm_mut(sp).eot_kw.push("double strike");
    hand(&mut g, P1, &["Island", "Swamp", "Dark Ritual"]);
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P1).hand.len(), 1, "two hits, two discards: {:?}", g.log);
}

#[test]
fn specter_never_picks_an_exiled_and_playable_card() {
    for seed in 0..12u64 {
        let mut g = table_with_probe(&["gix", "sheoldred"], seed);
        let sp = perm(&mut g, P0, SPECTER);
        let hs = hand(&mut g, P1, &["Island", "Swamp"]);
        mark_exiled(&mut g, P1, hs[1]);
        hit(&mut g, P0, sp, P1);
        assert!(gy_has(&g, P1, hs[0]) && g.player(P1).hand.contains(&hs[1]), "seed {seed}: {:?}", g.log);
        assert!(!gy_has(&g, P1, hs[1]));
    }
}

#[test]
fn specter_with_an_empty_or_all_exiled_hand_does_nothing() {
    let mut g = gix_table();
    let sp = perm(&mut g, P0, SPECTER);
    hit(&mut g, P0, sp, P1);
    let ex = hand(&mut g, P1, &["Island"])[0];
    mark_exiled(&mut g, P1, ex);
    hit(&mut g, P0, sp, P1);
    assert!(g.player(P1).hand.contains(&ex) && g.player(P1).gy.is_empty());
}

#[test]
fn specter_hit_is_one_event_for_the_payoffs_and_a_madness_card_is_cast() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let sp = perm(&mut g, P0, SPECTER);
    lands(&mut g, P1, "Swamp", 1, false);
    hand(&mut g, P1, &[IMP]);
    hit(&mut g, P0, sp, P1);
    assert_eq!(bf(&g, P1, IMP), 1, "P1's only card was the Imp: discarded at random, cast by its owner: {:?}", g.log);
    assert_eq!(logged().iter().filter(|s| s.starts_with("batch 1 p1")).count(), 1);
}

#[test]
fn specter_hit_by_a_dead_specter_or_on_a_dead_player_does_nothing() {
    let mut g = three_table();
    let sp = perm(&mut g, P0, SPECTER);
    hand(&mut g, P2, &["Island"]);
    g.player_mut(P2).alive = false;
    hit(&mut g, P0, sp, P2);
    assert_eq!(g.player(P2).hand.len(), 1);
    g.player_mut(P2).alive = true;
    zones::die(&mut g, sp, "destroy").unwrap();
    hit(&mut g, P0, sp, P2);
    assert_eq!(g.player(P2).hand.len(), 1);
}

// ======================================================== 5. Aclazotz
#[test]
fn aclazotz_attack_empty_hands_draw_for_each_and_dead_opponents_do_not_count() {
    let mut g = three_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    let h0 = g.player(P0).hand.len();
    attack(&mut g, P0, vec![a], P1);
    assert_eq!(g.player(P0).hand.len(), h0 + 2, "two opponents with no cards: two draws: {:?}", g.log);
    // a dead opponent is no opponent: no discard and no draw for it
    let mut g = three_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    g.player_mut(P2).alive = false;
    hand(&mut g, P1, &["Island"]);
    let h0 = g.player(P0).hand.len();
    attack(&mut g, P0, vec![a], P1);
    assert_eq!((g.player(P1).hand.len(), g.player(P0).hand.len()), (0, h0), "{:?}", g.log);
}

#[test]
fn aclazotz_attack_an_opponent_with_only_an_exiled_card_cannot_discard_and_you_draw() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    let ex = hand(&mut g, P1, &["Island"])[0];
    mark_exiled(&mut g, P1, ex);
    let h0 = g.player(P0).hand.len();
    attack(&mut g, P0, vec![a], P1);
    assert_eq!(g.player(P0).hand.len(), h0 + 1, "{:?}", g.log);
    assert!(g.player(P1).hand.contains(&ex) && g.player(P1).gy.is_empty());
}

#[test]
fn aclazotz_attack_discard_of_a_land_makes_a_bat_and_a_madness_card_is_cast() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    hand(&mut g, P1, &["Island"]);
    attack(&mut g, P0, vec![a], P1);
    assert_eq!(bats(&g, P0), 1, "its own attack trigger's discard of a land makes a Bat: {:?}", g.log);
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    lands(&mut g, P1, "Swamp", 1, false);
    hand(&mut g, P1, &[IMP]);
    attack(&mut g, P0, vec![a], P1);
    assert_eq!(bf(&g, P1, IMP), 1, "P1 discarded its only card, the Imp, and cast it: {:?}", g.log);
    assert_eq!(bats(&g, P0), 0);
}

#[test]
fn aclazotz_bats_for_every_opponent_land_discard_source() {
    // channel, a cleanup discard, a Mox Diamond, a Hymn: each land card is one Bat; none for P0's own cards
    let mut g = three_table();
    perm(&mut g, P0, ACLAZOTZ);
    let c = hand(&mut g, P1, &["Island"])[0];
    assert!(zones::channel_discard(&mut g, P1, c).unwrap());
    assert_eq!(bats(&g, P0), 1, "channel/cycling: {:?}", g.log);
    // Hymn to Tourach on an all-land hand: two Bats (and the discard is one event)
    hand(&mut g, P2, &["Island", "Swamp"]);
    zones::discard_random(&mut g, P2, 2).unwrap();
    assert_eq!(bats(&g, P0), 3);
    // own discard, none
    hand(&mut g, P0, &["Island"]);
    zones::discard_random(&mut g, P0, 1).unwrap();
    assert_eq!(bats(&g, P0), 3);
}

#[test]
fn aclazotz_bat_for_an_opponents_mox_diamond_land_discard() {
    let mut g = gix_table();
    perm(&mut g, P0, ACLAZOTZ);
    let mox = hand(&mut g, P1, &["Mox Diamond", "Island"])[0];
    let _ = cast::cast_card(&mut g, P1, mox, "hand", Ctx::default()).unwrap();
    assert!(g.player(P1).perms.iter().any(|&m| g.perm(m).cd == Some(mox)), "{:?}", g.log);
    assert_eq!(bats(&g, P0), 1, "the land discarded for the Mox: {:?}", g.log);
}

#[test]
fn aclazotz_bat_for_a_cleanup_discard_of_lands() {
    let mut g = gix_table();
    g.active = Some(P1);
    g.step = Step::End;
    perm(&mut g, P0, ACLAZOTZ);
    hand(&mut g, P1, &["Island", "Island", "Island", "Island", "Island", "Island", "Island", "Island", "Island"]);
    let n = g.player(P1).hand.len();
    turn::end_step(&mut g, P1).unwrap();
    let gone = n - g.player(P1).hand.len();
    assert!(gone >= 2, "{gone}");
    assert_eq!(bats(&g, P0), gone, "a Bat for each land card discarded: {:?}", g.log);
}

#[test]
fn bats_are_one_by_one_black_fliers_and_a_nonland_card_makes_none() {
    let mut g = gix_table();
    perm(&mut g, P0, ACLAZOTZ);
    hand(&mut g, P1, &["Dark Ritual"]);
    zones::discard_random(&mut g, P1, 1).unwrap();
    assert_eq!(bats(&g, P0), 0);
    hand(&mut g, P1, &["Swamp"]);
    zones::discard_random(&mut g, P1, 1).unwrap();
    assert_eq!(bats(&g, P0), 1);
    let b = *g.player(P0).perms.last().unwrap();
    assert!(g.perm(b).fly && g.perm(b).token);
    assert_eq!((values::epow(&g, b), values::etgh(&g, b)), (1, 1));
    assert!(values::colors_of(&g, b).has('B'));
    assert!(g.is_creature(b));
}

#[test]
fn an_opponents_modal_land_card_discard_counts_by_its_front_face_not_a_bat() {
    // a modal double-faced card whose front is a spell and whose back is a land is not a land card in a hand
    let mut g = gix_table();
    perm(&mut g, P0, ACLAZOTZ);
    let c = hand(&mut g, P1, &["Agadeem's Awakening // Agadeem, the Undercrypt"])[0];
    assert!(!g.db.get(c).land, "the card's front face is a sorcery");
    zones::discard_cards(&mut g, P1, &[c]).unwrap();
    assert_eq!(bats(&g, P0), 0);
}

#[test]
fn aclazotz_dies_by_destroy_sacrifice_and_combat_returns_as_a_tapped_land() {
    for how in ["destroy", "sac", "sba"] {
        let mut g = gix_table();
        let a = perm(&mut g, P0, ACLAZOTZ);
        let cd = g.perm(a).cd.unwrap();
        zones::die(&mut g, a, how).unwrap();
        assert!(!gy_has(&g, P0, cd), "{how}: {:?}", g.log);
        let l = *g.player(P0).lands.last().unwrap_or_else(|| panic!("{how}: no land"));
        assert!(g.perm(l).tapped && g.perm(l).on_bf, "{how}");
        assert!(!g.is_creature(l), "{how}: the Temple is not a creature");
        assert!(g.perm(l).data.truthy(DataKey::LandFace));
        assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).cd == Some(cd)).count(), 0);
    }
}

#[test]
fn aclazotz_exiled_or_bounced_does_not_return() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    let cd = g.perm(a).cd.unwrap();
    zones::exile_perm(&mut g, a).unwrap();
    assert!(g.player(P0).lands.is_empty() && g.player(P0).exile.contains(&cd), "{:?}", g.log);
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    let cd = g.perm(a).cd.unwrap();
    zones::bounce(&mut g, a).unwrap();
    assert!(g.player(P0).lands.is_empty() && g.player(P0).hand.contains(&cd), "{:?}", g.log);
}

#[test]
fn the_temple_is_not_a_creature_hears_nothing_and_taps_for_one_black() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    zones::die(&mut g, a, "destroy").unwrap();
    let l = *g.player(P0).lands.last().unwrap();
    g.perm_mut(l).tapped = false;
    // an opponent's land discard: no Bat from a land
    hand(&mut g, P1, &["Island"]);
    zones::discard_random(&mut g, P1, 1).unwrap();
    assert_eq!(bats(&g, P0), 0, "the Temple makes no Bats");
    // an attack with the land: nothing, nobody discards
    hand(&mut g, P1, &["Island"]);
    attack(&mut g, P0, vec![l], P1);
    assert_eq!(g.player(P1).hand.len(), 1, "a land does not attack");
    assert!(mana::can_pay(&g, P0, 0, "B", false) && !mana::can_pay(&g, P0, 0, "BB", false));
}

#[test]
fn a_transformed_aclazotz_has_its_triggers_again_attack_bat_and_death() {
    let mut g = gix_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 3, false);
    let o = temple_options(&mut g, l, P0, Some(false));
    assert_eq!(o.len(), 1, "{:?}", g.log);
    assert!(perform(&mut g, P0, &o[0]));
    assert!(g.is_creature(l));
    // it attacks: each opponent discards
    hand(&mut g, P1, &["Island", "Dark Ritual"]);
    attack(&mut g, P0, vec![l], P1);
    assert_eq!(g.player(P1).hand.len(), 1, "the attack trigger works after the transform: {:?}", g.log);
    // and hears an opponent's land discard
    let b = bats(&g, P0);
    hand(&mut g, P1, &["Swamp"]);
    let swamp = card(&g, "Swamp");
    zones::discard_cards(&mut g, P1, &[swamp]).unwrap();
    assert_eq!(bats(&g, P0), b + 1, "{:?}", g.log);
    // and returns when it dies again
    zones::die(&mut g, l, "destroy").unwrap();
    assert_eq!(g.player(P0).lands.iter().filter(|&&x| g.perm(x).data.truthy(DataKey::LandFace)).count(), 1);
}

#[test]
fn temple_transform_conditions_a_player_with_one_or_fewer_cards_and_sorcery_speed() {
    let mut g = gix_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 3, false);
    hand(&mut g, P0, &["Island", "Island"]);
    hand(&mut g, P1, &["Island", "Island"]);
    assert!(temple_options(&mut g, l, P0, Some(false)).is_empty());
    // the controller itself with one card is enough ("a player")
    g.player_mut(P0).hand.pop();
    assert_eq!(temple_options(&mut g, l, P0, Some(false)).len(), 1, "any player: P0 holds one card");
    // a dead player does not count
    let mut g = three_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 3, false);
    hand(&mut g, P0, &["Island", "Island"]);
    hand(&mut g, P1, &["Island", "Island"]);
    g.player_mut(P2).alive = false;
    assert!(temple_options(&mut g, l, P0, Some(false)).is_empty(), "the dead player's empty hand is not a player");
    // a tapped Temple cannot pay its own cost
    let mut g = gix_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 3, false);
    g.perm_mut(l).tapped = true;
    assert!(temple_options(&mut g, l, P0, Some(false)).is_empty());
}

#[test]
fn the_temple_does_not_transform_with_something_on_the_stack_or_in_response() {
    let mut g = gix_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 3, false);
    g.responding += 1;
    assert!(temple_options(&mut g, l, P0, Some(false)).is_empty(), "not in response");
    g.responding -= 1;
    assert_eq!(temple_options(&mut g, l, P0, Some(false)).len(), 1);
}

#[test]
fn the_ai_offers_the_temple_transform_only_in_its_first_main_phase() {
    let mut g = gix_table();
    let l = temple(&mut g);
    lands(&mut g, P0, "Swamp", 3, false);
    assert_eq!(temple_options(&mut g, l, P0, Some(false)).len(), 1, "the first main phase");
    assert!(temple_options(&mut g, l, P0, Some(true)).is_empty(), "the second main phase");
    assert!(temple_options(&mut g, l, P0, None).is_empty(), "the end-of-turn window");
}

#[test]
fn the_temple_returned_this_turn_is_summoning_sick_after_the_transform_and_not_before() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    zones::die(&mut g, a, "destroy").unwrap();
    let l = *g.player(P0).lands.last().unwrap();
    g.perm_mut(l).tapped = false;
    lands(&mut g, P0, "Swamp", 3, false);
    let o = temple_options(&mut g, l, P0, Some(false));
    assert!(perform(&mut g, P0, &o[0]));
    assert!(g.perm(l).sick, "a land that came under your control this turn is sick as a creature");
    // a new turn: the sickness ends (`entered` holds only the current turn)
    let st = g.turn_stamp();
    assert!(!g.entered.iter().any(|e| e.0 != st));
}

// ======================================================== 6. Tergrid and the Lantern
#[test]
fn a_person_discarding_to_an_ai_tergrid_is_not_asked_and_the_land_is_taken() {
    let mut g = gix_table();
    perm(&mut g, P1, TERGRID);
    let sw = hand(&mut g, P0, &["Swamp"])[0];
    let h = person(&mut g, P0, |_, _| Some(0));
    discard(&mut g, P0, &[sw]);
    assert!(questions(&h).iter().all(|q| !q.contains("Tergrid")), "{:?}", questions(&h));
    assert!(!gy_has(&g, P0, sw) && g.player(P1).lands.len() == 1, "{:?}", g.log);
}

#[test]
fn a_person_with_tergrid_who_says_no_leaves_the_land_in_the_graveyard() {
    let mut g = gix_table();
    perm(&mut g, P0, TERGRID);
    let dr = hand(&mut g, P1, &["Swamp"])[0];
    let _h = person(&mut g, P0, |p, _| if p.starts_with("Tergrid") { Some(1) } else { Some(0) });
    discard(&mut g, P1, &[dr]);
    assert!(gy_has(&g, P1, dr), "declined: the land stays in the graveyard: {:?}", g.log);
    assert_eq!(g.player(P0).lands.len(), 0);
}

#[test]
fn two_tergrids_one_declines_the_other_takes() {
    let mut g = three_table();
    perm(&mut g, P0, TERGRID);
    perm(&mut g, P2, TERGRID);
    let sw = hand(&mut g, P1, &["Swamp"])[0];
    let _h = person(&mut g, P0, |p, _| if p.starts_with("Tergrid") { Some(1) } else { Some(0) });
    discard(&mut g, P1, &[sw]);
    assert!(!gy_has(&g, P1, sw), "the second Tergrid's controller took it: {:?}", g.log);
    assert_eq!((g.player(P0).lands.len(), g.player(P2).lands.len()), (0, 1));
}

#[test]
fn tergrid_asks_for_a_sacrificed_permanent_too() {
    // Tergrid: "whenever an opponent sacrifices a nontoken permanent": a person is asked there as well
    let mut g = gix_table();
    perm(&mut g, P0, TERGRID);
    let m = perm(&mut g, P1, "Mulldrifter");
    let cd = g.perm(m).cd.unwrap();
    let h = person(&mut g, P0, |p, _| if p.starts_with("Tergrid") { Some(1) } else { Some(0) });
    zones::die(&mut g, m, "sac").unwrap();
    assert!(
        questions(&h).iter().any(|q| q.starts_with("Tergrid, God of Fright: put Mulldrifter")),
        "{:?}",
        questions(&h)
    );
    assert!(gy_has(&g, P1, cd), "declined");
}

fn lantern_on_ai(g: &mut Game) {
    perm(g, P0, LANTERN);
}

#[test]
fn lantern_ai_target_life_boundary_and_choices() {
    let _ = lantern_on_ai;
    // life 13: pays 3 life
    let mut g = gix_table();
    g.player_mut(P1).life = 13;
    hand(&mut g, P1, &["Swamp"]);
    sim_core::impls::opp_discard::lantern_effect(&mut g, P0, P1).unwrap();
    assert_eq!(g.player(P1).life, 10);
    // life 12: not over 12: gives up a card worth less than 30 (a land) instead
    let mut g = gix_table();
    g.player_mut(P1).life = 12;
    let sw = hand(&mut g, P1, &["Swamp"])[0];
    sim_core::impls::opp_discard::lantern_effect(&mut g, P0, P1).unwrap();
    assert_eq!(g.player(P1).life, 12);
    assert!(gy_has(&g, P1, sw), "{:?}", g.log);
    // a card worth 30 or more is kept: it sacrifices a cheap permanent first
    let mut g = gix_table();
    g.player_mut(P1).life = 12;
    let t = token(&mut g, P1, 1);
    let keep = hand(&mut g, P1, &["Grave Titan"])[0];
    sim_core::impls::opp_discard::lantern_effect(&mut g, P0, P1).unwrap();
    assert!(g.player(P1).hand.contains(&keep), "{:?}", g.log);
    assert!(!g.perm(t).on_bf || g.player(P1).life == 9, "a token went or life was paid: {:?}", g.log);
}

#[test]
fn lantern_never_makes_a_target_sacrifice_a_land() {
    // no cards in hand, only lands and the low-life AI: it loses 3 life, never a land
    let mut g = gix_table();
    g.player_mut(P1).life = 5;
    lands(&mut g, P1, "Swamp", 3, false);
    sim_core::impls::opp_discard::lantern_effect(&mut g, P0, P1).unwrap();
    assert_eq!((g.player(P1).life, g.player(P1).lands.len()), (2, 3), "{:?}", g.log);
}

#[test]
fn lantern_a_hand_of_only_exiled_cards_is_no_hand_to_discard_from() {
    let mut g = gix_table();
    g.player_mut(P1).life = 5;
    let ex = hand(&mut g, P1, &["Swamp"])[0];
    mark_exiled(&mut g, P1, ex);
    sim_core::impls::opp_discard::lantern_effect(&mut g, P0, P1).unwrap();
    assert_eq!(g.player(P1).life, 2, "{:?}", g.log);
    assert!(g.player(P1).hand.contains(&ex));
}

#[test]
fn lantern_a_person_target_with_a_hand_is_offered_discard_and_sacrifice_only_when_possible() {
    let mut g = gix_table();
    hand(&mut g, P1, &["Swamp"]);
    let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let s2 = seen.clone();
    person(&mut g, P1, move |p, ch| {
        if p.starts_with("Tergrid's Lantern: you lose") {
            *s2.lock().unwrap() = ch.to_vec();
        }
        Some(0)
    });
    sim_core::impls::opp_discard::lantern_effect(&mut g, P0, P1).unwrap();
    let c = seen.lock().unwrap().clone();
    assert!(c.iter().any(|x| x.contains("discard")) && !c.iter().any(|x| x.contains("sacrifice")), "{c:?}");
    assert_eq!(g.player(P1).life, 37, "the first choice: lose 3 life");
}

#[test]
fn tergrids_lantern_leaving_returns_the_tergrid_card_not_a_phantom_card() {
    for how in ["bounce", "exile", "destroy"] {
        let mut g = gix_table();
        let tg = hand(&mut g, P0, &[TERGRID])[0];
        pool(&mut g, P0, &[('B', 4)]);
        main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("Lantern")]);
        let m = perms_named(&g, P0, LANTERN);
        assert_eq!(m.len(), 1, "{how}: {:?}", g.log);
        match how {
            "bounce" => zones::bounce(&mut g, m[0]).unwrap(),
            "exile" => zones::exile_perm(&mut g, m[0]).unwrap(),
            _ => zones::die(&mut g, m[0], "destroy").unwrap(),
        }
        let lcard = g.db.id(LANTERN).unwrap();
        let pl = g.player(P0);
        let places = [pl.hand.contains(&tg), pl.exile.contains(&tg), pl.gy.contains(&tg)];
        assert_eq!(
            places.iter().filter(|&&b| b).count(),
            1,
            "{how}: Tergrid's card is in exactly one zone: {places:?}"
        );
        assert!(
            !pl.hand.contains(&lcard) && !pl.exile.contains(&lcard) && !pl.gy.contains(&lcard),
            "{how}: no phantom Lantern card"
        );
    }
}

#[test]
fn a_sacrificed_lantern_is_tergrid_in_the_graveyard_for_an_opposing_tergrid() {
    let mut g = gix_table();
    perm(&mut g, P1, TERGRID);
    let tg = hand(&mut g, P0, &[TERGRID])[0];
    pool(&mut g, P0, &[('B', 4)]);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("Lantern")]);
    let m = perms_named(&g, P0, LANTERN);
    assert_eq!(m.len(), 1);
    zones::die(&mut g, m[0], "sac").unwrap();
    // Tergrid (P1) takes the card: it enters as the creature Tergrid under P1's control
    assert!(g.player(P1).perms.iter().any(|&x| g.perm(x).cd == Some(tg)), "{:?}", g.log);
}

#[test]
fn the_lantern_cannot_be_cast_without_the_mana_and_the_creature_still_can() {
    let mut g = gix_table();
    hand(&mut g, P0, &[TERGRID]);
    pool(&mut g, P0, &[('B', 3)]);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0}))]);
    assert!(perms_named(&g, P0, LANTERN).is_empty(), "three mana: no Lantern");
    let mut g = gix_table();
    let tg = hand(&mut g, P0, &[TERGRID])[0];
    pool(&mut g, P0, &[('B', 5)]);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("Tergrid, God")]);
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).cd == Some(tg) && g.perm(m).name != LANTERN), "{:?}", g.log);
}

// ======================================================== 7. Hymn to Tourach
#[test]
fn hymn_a_person_target_is_discarded_at_random_as_one_event() {
    let mut g = three_table();
    perm(&mut g, P0, PROBE);
    let hymn = hand(&mut g, P0, &[HYMN])[0];
    hand(&mut g, P1, &["Island", "Swamp", "Dark Ritual"]);
    hand(&mut g, P2, &["Island", "Swamp", "Dark Ritual"]);
    pool(&mut g, P0, &[('B', 2)]);
    let i = g.player(P0).hand.iter().position(|&x| x == hymn).unwrap();
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": i})), pick(1)]);
    assert_eq!(g.player(P1).hand.len(), 1, "the person named P1 (the second choice): {:?}", g.log);
    assert_eq!(g.player(P2).hand.len(), 3);
    assert_eq!(logged().iter().filter(|s| s.starts_with("batch 2 p1")).count(), 1, "one event: {:?}", logged());
}

#[test]
fn hymn_a_person_may_target_themselves_and_the_ai_choice_is_unchanged() {
    let mut g = three_table();
    let hymn = hand(&mut g, P0, &[HYMN])[0];
    hand(&mut g, P0, &["Island", "Swamp", "Dark Ritual"]);
    hand(&mut g, P1, &["Island"]);
    pool(&mut g, P0, &[('B', 2)]);
    let i = g.player(P0).hand.iter().position(|&x| x == hymn).unwrap();
    let h = main(&mut g, P0, vec![act(json!({"do": "cast", "card": i})), pick(0)]);
    let asked: Vec<String> =
        h.asked().iter().filter(|r| r.kind != "priority").map(|r| format!("{}: {:?}", r.prompt, r.choices)).collect();
    // the first choice is the person's own seat: Hymn names it, and it discards two of its own cards
    assert!(asked.iter().any(|a| a.starts_with("Hymn to Tourach: choose a target")), "{asked:?}");
    assert_eq!(g.player(P0).hand.len(), 1, "two of the three cards discarded: {asked:?} {:?}", g.log);
    // an AI cast with a person elsewhere at the table still picks the fullest hand without asking
    let mut g = three_table();
    let hymn = hand(&mut g, P1, &[HYMN])[0];
    hand(&mut g, P0, &["Island", "Swamp", "Dark Ritual"]);
    hand(&mut g, P2, &["Island"]);
    lands(&mut g, P1, "Swamp", 2, false);
    let h = person(&mut g, P0, |_, _| Some(0));
    let _ = cast::cast_card(&mut g, P1, hymn, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).hand.len(), 1, "{:?}", g.log);
    assert!(questions(&h).iter().all(|q| !q.starts_with("Hymn")));
}

#[test]
fn hymn_a_madness_card_among_the_two_is_cast_by_its_owner() {
    let mut g = gix_table();
    lands(&mut g, P1, "Swamp", 1, false);
    let hymn = hand(&mut g, P0, &[HYMN])[0];
    lands(&mut g, P0, "Swamp", 2, false);
    hand(&mut g, P1, &[IMP, "Island"]);
    let _ = cast::cast_card(&mut g, P0, hymn, "hand", Ctx::default()).unwrap();
    assert_eq!(bf(&g, P1, IMP), 1, "P1 lost both cards at random and cast the Imp: {:?}", g.log);
}

// ======================================================== 8. shared changes
#[test]
fn ichor_slick_ai_madness_skips_a_four_toughness_creature() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 4, false);
    let big = perm(&mut g, P1, "Grave Titan");
    let slick = hand(&mut g, P0, &[SLICK])[0];
    discard(&mut g, P0, &[slick]);
    assert!(g.perm(big).on_bf && gy_has(&g, P0, slick) && untapped_lands(&g, P0) == 4, "{:?}", g.log);
}

#[test]
fn faith_does_not_tap_the_swamp_the_imp_needs_when_a_colourless_source_pays() {
    // Swamp and Sol Ring: Faith's {1} comes from the Ring, the Imp's {B} from the Swamp
    let mut g = gix_table();
    perm(&mut g, P0, FAITH);
    lands(&mut g, P0, "Swamp", 1, false);
    perm(&mut g, P0, PROBE);
    let imp = hand(&mut g, P0, &[IMP])[0];
    let opp = g.player(P1).life;
    discard(&mut g, P0, &[imp]);
    assert_eq!(g.player(P1).life, opp - 2, "Faith drained: {:?}", g.log);
    assert_eq!(bf(&g, P0, IMP), 1, "and the Imp was cast: {:?}", g.log);
}

#[test]
fn madness_resolves_before_faith_with_and_without_a_person_seated() {
    // Faith, one Swamp and a Sol Ring: the Imp's {B} comes from the Swamp, Faith's {1} from the Ring
    for seated in [false, true] {
        let mut g = three_table();
        perm(&mut g, P0, FAITH);
        lands(&mut g, P0, "Swamp", 1, false);
        perm(&mut g, P0, PROBE);
        let imp = hand(&mut g, P0, &[IMP])[0];
        if seated {
            let _h = person(&mut g, P2, |_, _| Some(0));
        }
        let opp = g.player(P1).life;
        discard(&mut g, P0, &[imp]);
        assert_eq!(bf(&g, P0, IMP), 1, "seated {seated}: the Imp was cast: {:?}", g.log);
        assert_eq!(g.player(P1).life, opp - 2, "seated {seated}: Faith drained: {:?}", g.log);
    }
}

/// `probe_discard` with a trigger window, so that the stack path keeps the trigger (a hook with no window is dropped there)
fn windowed_discard(g: &mut Game, s: Src, q: PlayerId, c: CardId) -> Res {
    let o = g.perm(s).owner;
    if sim_core::engine::stack::trigger_window(g, o, Some(s), "fixture: discard", None)? {
        probe_discard(g, s, q, c)?;
    }
    Ok(())
}

#[test]
fn madness_and_faith_keep_their_order_in_a_non_active_group_that_resolves_first() {
    // P1 (active) controls the probe fixture; P0 controls Bone Miser and Faith of the Devoted and discards Kitchen Imp and a
    // land (the Miser's {B}{B} is all its mana: Faith pays {1} once, the Imp {B}). P0's group resolves before the active player's (CR 603.3b): the Miser's mana appears, the Imp is cast
    // for {B} and Faith drains, and P1's fixture then sees the Imp no longer in exile
    for seated in [false, true] {
        let mut g = three_table();
        let mut r = sim_core::impls::registry(&g.db).unwrap();
        r.card(&g.db, PROBE).unwrap().discard = Some(windowed_discard);
        g.registry = Arc::new(r);
        g.active = Some(P1);
        perm(&mut g, P1, PROBE);
        perm(&mut g, P0, MISER);
        perm(&mut g, P0, FAITH);
        if seated {
            let _h = person(&mut g, P2, |_, _| Some(0));
        }
        let opp = g.player(P1).life;
        let hs = hand(&mut g, P0, &[IMP, "Swamp"]);
        discard(&mut g, P0, &hs);
        assert_eq!(bf(&g, P0, IMP), 1, "seated {seated}: the Imp was cast: {:?}", g.log);
        assert_eq!(g.player(P1).life, opp - 2, "seated {seated}: Faith drained: {:?}", g.log);
        let l = logged();
        let imp_line = l.iter().find(|x| x.starts_with("discard Kitchen Imp p0")).unwrap_or_else(|| panic!("{l:?}"));
        assert!(imp_line.contains("exile false"), "seated {seated}: P0's group resolved first: {imp_line}");
    }
}

#[test]
fn a_declined_madness_card_leaves_its_mana_to_faith() {
    // Dark Withering has no target worth 1.5 (a token): it goes to the graveyard and the Swamp pays Faith
    let mut g = gix_table();
    perm(&mut g, P0, FAITH);
    lands(&mut g, P0, "Swamp", 1, false);
    let t = token(&mut g, P1, 1);
    let w = hand(&mut g, P0, &[WITHERING])[0];
    let opp = g.player(P1).life;
    discard(&mut g, P0, &[w]);
    assert!(g.perm(t).on_bf && gy_has(&g, P0, w), "{:?}", g.log);
    assert_eq!(g.player(P1).life, opp - 2, "Faith drained: {:?}", g.log);
}

#[test]
fn gix_ai_counts_a_madness_card_only_when_the_mana_after_his_cost_pays_for_it() {
    // Gix's ability costs seven: with seven sources nothing is left for the Imp's {B}; with eight it is
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 7, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    assert!(madness::would_cast(&g, P0, imp, 0), "payable now");
    assert!(!madness::would_cast(&g, P0, imp, sim_core::impls::gix_outlets::GIX_COST), "seven sources: none left");
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(madness::would_cast(&g, P0, imp, sim_core::impls::gix_outlets::GIX_COST), "eight sources: one left");
}

#[test]
fn cost_of_alt_leaves_every_ordinary_cost_alone() {
    let mut g = gix_table();
    perm(&mut g, P0, "Jet Medallion");
    perm(&mut g, P1, "Trinisphere");
    for n in [IMP, VISITOR, WITHERING, SLICK, BARON, HYMN, "Dark Ritual", "Grave Titan"] {
        let c = hand(&mut g, P0, &[n])[0];
        let a = parts::cost_of(&g, P0, c);
        let _ = parts::cost_of_alt(&g, P0, c, 0, "B");
        assert_eq!(parts::cost_of(&g, P0, c), a, "{n}");
    }
}

#[test]
fn a_game_with_no_madness_card_discards_exactly_as_before() {
    let mut g = gix_table();
    perm(&mut g, P0, PROBE);
    let hs = hand(&mut g, P0, &["Dark Ritual", "Island"]);
    discard(&mut g, P0, &hs);
    assert_eq!(g.player(P0).gy, hs);
    assert!(g.player(P0).exile.is_empty() && waiting(&g, P0) == 0 && g.trig_queue.is_empty());
    assert_eq!(logged().iter().filter(|s| s.starts_with("togy")).count(), 1);
}

#[test]
fn a_returned_temple_is_not_a_land_drop() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    let drops = g.player(P0).lands_played;
    zones::die(&mut g, a, "destroy").unwrap();
    assert_eq!(g.player(P0).lands.len(), 1);
    assert_eq!(g.player(P0).lands_played, drops, "the Temple came back by an effect");
}

#[test]
fn aclazotz_in_a_real_combat_makes_the_opponent_discard_and_the_ai_keeps_going() {
    let mut g = gix_table();
    g.step = Step::Combat;
    perm(&mut g, P0, ACLAZOTZ);
    hand(&mut g, P1, &["Island", "Dark Ritual"]);
    let life = g.player(P0).life;
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P1).hand.len(), 1, "one discard from the attack trigger: {:?}", g.log);
    assert!(g.player(P0).life > life, "lifelink: it connected");
}

#[test]
fn madness_cards_do_not_count_as_castable_under_a_drannith_magistrate_for_the_ai_discard_choice() {
    let mut g = gix_table();
    lands(&mut g, P0, "Swamp", 2, false);
    let imp = hand(&mut g, P0, &[IMP])[0];
    assert!(madness::would_cast(&g, P0, imp, 0));
    perm(&mut g, P1, "Drannith Magistrate");
    assert!(!madness::would_cast(&g, P0, imp, 0), "the Magistrate stops the cast: the Imp is no spare card");
}

#[test]
fn miser_mana_then_two_faith_triggers_and_the_imp_share_the_pool_in_order() {
    // Bone Miser's {B}{B} (land discarded): the first Faith pays {1} (one left for the Imp), the second does not
    let mut g = gix_table();
    perm(&mut g, P0, MISER);
    perm(&mut g, P0, FAITH);
    let opp = g.player(P1).life;
    let hs = hand(&mut g, P0, &[IMP, "Swamp"]);
    discard(&mut g, P0, &hs);
    assert_eq!(bf(&g, P0, IMP), 1, "{:?}", g.log);
    assert_eq!(g.player(P1).life, opp - 2, "exactly one Faith payment: {:?}", g.log);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn a_person_pays_one_madness_cost_from_the_pool_then_is_not_asked_for_the_second() {
    let mut g = gix_table();
    pool(&mut g, P0, &[('B', 2)]);
    let hs = hand(&mut g, P0, &[IMP, VISITOR]);
    let h = person(&mut g, P0, |_, _| Some(0));
    discard(&mut g, P0, &hs);
    let madness_q = questions(&h).iter().filter(|q| q.contains("madness")).count();
    // {B} for the first leaves one B: the Visitor's {1}{B} is not payable, so it is not asked
    assert_eq!(madness_q, 1, "{:?}", questions(&h));
    assert_eq!(bf(&g, P0, IMP) + bf(&g, P0, VISITOR), 1);
    assert_eq!(gy_has(&g, P0, hs[0]) as usize + gy_has(&g, P0, hs[1]) as usize, 1);
}

#[test]
fn a_person_madness_prompt_names_the_priced_cost_with_jet_medallion() {
    let mut g = gix_table();
    perm(&mut g, P0, "Jet Medallion");
    pool(&mut g, P0, &[('B', 1)]);
    let v = hand(&mut g, P0, &[VISITOR])[0];
    let h = person(&mut g, P0, |_, _| Some(0));
    discard(&mut g, P0, &[v]);
    assert!(
        questions(&h).iter().any(|q| q == "Asylum Visitor was discarded into exile (madness). Cast it for {B}?"),
        "{:?}",
        questions(&h)
    );
    assert_eq!(bf(&g, P0, VISITOR), 1);
}

// ======================================================== the stack path (a person seated) for the opponent-discard cards
#[test]
fn specter_with_a_person_victim_discards_exactly_one_card() {
    let mut g = gix_table();
    let sp = perm(&mut g, P0, SPECTER);
    hand(&mut g, P1, &["Island", "Swamp"]);
    let _h = person(&mut g, P1, |_, _| Some(0));
    hit(&mut g, P0, sp, P1);
    assert_eq!(g.player(P1).hand.len(), 1, "{:?}", g.log);
    assert_eq!(g.player(P1).gy.len(), 1);
}

#[test]
fn specter_controlled_by_a_person_discards_exactly_one_card_from_an_ai() {
    let mut g = gix_table();
    let sp = perm(&mut g, P0, SPECTER);
    hand(&mut g, P1, &["Island", "Swamp"]);
    let _h = person(&mut g, P0, |_, _| Some(0));
    hit(&mut g, P0, sp, P1);
    assert_eq!(g.player(P1).hand.len(), 1, "{:?}", g.log);
}

#[test]
fn aclazotz_with_a_person_opponent_makes_one_discard_and_one_bat_per_land() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    let hs = hand(&mut g, P1, &["Island", "Dark Ritual"]);
    let h0 = g.player(P0).hand.len();
    let _h = person(&mut g, P1, |p, ch| {
        if p.starts_with("Discard") { ch.iter().position(|c| c.contains("Island")) } else { Some(0) }
    });
    attack(&mut g, P0, vec![a], P1);
    assert!(gy_has(&g, P1, hs[0]) && g.player(P1).hand.contains(&hs[1]), "{:?}", g.log);
    assert_eq!(bats(&g, P0), 1, "the person chose a land: one Bat, not two: {:?}", g.log);
    assert_eq!(g.player(P0).hand.len(), h0, "the opponent could discard: no draw");
}

#[test]
fn aclazotz_with_a_person_controller_and_an_ai_opponent_with_an_empty_hand_draws_once() {
    let mut g = gix_table();
    let a = perm(&mut g, P0, ACLAZOTZ);
    let _h = person(&mut g, P0, |_, _| Some(0));
    let h0 = g.player(P0).hand.len();
    attack(&mut g, P0, vec![a], P1);
    assert_eq!(g.player(P0).hand.len(), h0 + 1, "{:?}", g.log);
}

#[test]
fn an_ais_madness_cast_works_with_a_person_seated_elsewhere() {
    let mut g = three_table();
    lands(&mut g, P0, "Swamp", 3, false);
    let victim = perm(&mut g, P1, "Mulldrifter");
    let w = hand(&mut g, P0, &[WITHERING])[0];
    let imp = hand(&mut g, P0, &[IMP])[0];
    let _h = person(&mut g, P2, |_, _| Some(0));
    discard(&mut g, P0, &[w, imp]);
    assert!(!g.perm(victim).on_bf, "Dark Withering: {:?}", g.log);
    assert_eq!(bf(&g, P0, IMP), 1, "{:?}", g.log);
    assert!(g.player(P0).exile.is_empty() && waiting(&g, P0) == 0);
}

#[test]
fn a_transformed_temple_returned_on_the_opponents_turn_is_not_sick_on_ones_own_turn() {
    let mut g = gix_table();
    g.active = Some(P1);
    let a = perm(&mut g, P0, ACLAZOTZ);
    zones::die(&mut g, a, "destroy").unwrap();
    let l = *g.player(P0).lands.last().unwrap();
    // P0's own turn begins: the permanent untaps and has been under P0's control since before it began
    g.active = Some(P0);
    g.step = Step::Main1;
    g.perm_mut(l).tapped = false;
    lands(&mut g, P0, "Swamp", 3, false);
    let o = temple_options(&mut g, l, P0, Some(false));
    assert_eq!(o.len(), 1, "{:?}", g.log);
    assert!(perform(&mut g, P0, &o[0]));
    assert!(g.is_creature(l) && !g.perm(l).sick, "it came back on the opponent's turn: it may attack now");
}
