//! Third independent attack on the counterspell, redirect and priority-stop repairs. A test that fails for a defect still
//! open is ignored with the reason; every other test is an attack the code withstood.
mod play_common;

use play_common::*;
use sim_core::ai::search;
use sim_core::engine::{altcost, cast, removal, stack, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::human::{alt, human, modes, redirect};
use sim_core::ids::CardId;
use sim_core::impls::mine;
use sim_core::settings::AiMode;
use sim_core::state::{Ctx, Step};
use std::sync::Arc;

const COUNTER: Option<&str> = Some("Counterspell");
const TAKE: Option<&str> = Some("Commandeer");

/// P1's main phase; P0 is Tymna/Esior (white, blue, black), P1 and P2 are AIs
fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "zirda"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    g
}

fn push(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> (u32, CardId) {
    let c = take(g, p, name);
    let it = stack::spell_item(g, p, c, ctx, 10.0);
    let id = it.id;
    g.stack.push(it);
    (id, c)
}

fn passes(mut a: Vec<F>) -> Vec<F> {
    a.extend((0..60).map(|_| pass()));
    a
}

fn countered(g: &Game, id: u32) -> bool {
    g.stack.iter().find(|s| s.id == id).unwrap().countered
}

fn tapped_lands(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&l| g.perm(l).tapped).count()
}

/// the zones P1's card c is in, one entry for each copy ("P1.gy")
fn zones_of(g: &Game, c: CardId) -> Vec<String> {
    let mut v = vec![];
    for p in &g.players {
        let n = |zone: &[CardId]| zone.iter().filter(|&&x| x == c).count();
        let bf = p.perms.iter().filter(|&&m| !g.perm(m).token && g.perm(m).cd == Some(c)).count();
        let exile = p.exile.iter().filter(|&&x| x == c).count();
        for (zone, n) in [("hand", n(&p.hand)), ("gy", n(&p.gy)), ("exile", exile), ("bf", bf)] {
            v.extend((0..n).map(|_| format!("P{}.{zone}", p.id.0)));
        }
    }
    v
}

/// how many real cards p has in all zones
fn cards_of(g: &Game, p: PlayerId) -> usize {
    let q = g.player(p);
    let perms = q.perms.iter().filter(|&&m| !g.perm(m).token).count();
    q.hand.len() + q.gy.len() + q.library.len() + q.exile.iter().count() + q.lands.len() + perms
}

/// P0, a person asked at every priority, holds `answer` (paid from the pool), casts it at the first spell it sees and
/// takes the first choice of every question
fn answerer(g: &mut Game, answer: Option<&'static str>) -> Arc<ScriptHuman> {
    if let Some(a) = answer {
        let c = take(g, P0, a);
        g.player_mut(P0).hand.insert(0, c);
        pool(g, P0, &[('U', if a == "Commandeer" { 7 } else { 2 })]);
    }
    let mut ready = answer.is_some();
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let spell = r.data["stack"].as_array().is_some_and(|s| s.iter().any(|x| x["kind"] == "spell"));
            let go = ready && spell;
            ready &= !go;
            return Answer::Action(if go { json!({"do": "cast", "card": 0}) } else { json!({"do": "pass"}) });
        }
        Answer::Pick(0)
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    h
}

/// was P0 asked anything that names `what` among its choices
fn offered(h: &ScriptHuman, what: &str) -> bool {
    h.asked().iter().any(|r| r.kind != "priority" && r.choices.iter().any(|x| x.contains(what)))
}

/// the play the card's own code offers from the hand or the graveyard
fn coded_play(g: &mut Game, p: PlayerId, c: CardId, zone: &str) -> Option<Opt> {
    let registry = g.registry.clone();
    let imp = registry.get(c)?;
    let f = if zone == "gy" { imp.gy_options } else { imp.hand_options }?;
    [Some(false), Some(true), None]
        .into_iter()
        .find_map(|post| f(g, c, p, post).unwrap().into_iter().find(|o| matches!(o.act, Some(Action::Plan { .. }))))
}

fn perform(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

// ================================================================== one-shot values
#[test]
#[ignore = "adv3: a refused free Deprive leaves `free_counter` set, so the next counterspell is free, open"]
fn a_refused_free_deprive_leaves_nothing_prepaid() {
    let mut g = game();
    let c = take(&mut g, P0, "Deprive");
    g.player_mut(P0).exile.push(c);
    g.player_mut(P0).free_play.push(c); // may be cast from exile without paying its mana cost; no land to return
    push(&mut g, P1, "Sun Titan", Ctx::default());
    seat(&mut g, P0, passes(vec![]));
    let why = human::cast_counterspell_free(&mut g, P0, c).unwrap();
    assert_eq!(why.as_deref(), Some("Deprive couldn't be cast."), "no land to return");
    let (id, _) = push(&mut g, P0, "Demonic Tutor", Ctx::default());
    // P1's own counterspell afterwards
    let theirs = hand(&mut g, P1, &["Counterspell"])[0];
    lands(&mut g, P1, "Island", 2, false);
    assert!(stack::cast_counter_spell(&mut g, P1, theirs, id).unwrap());
    assert_eq!(tapped_lands(&g, P1), 2, "P1 pays {{U}}{{U}} for Counterspell");
}

#[test]
fn a_countered_creature_counterspell_leaves_no_aim_behind() {
    for answered in [false, true] {
        let mut g = game();
        let c = hand(&mut g, P0, &["Mystic Snake"])[0];
        lands(&mut g, P0, "Tropical Island", 4, false);
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        if answered {
            hand(&mut g, P1, &["Counterspell"]);
            lands(&mut g, P1, "Island", 2, false);
        }
        g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
        assert_eq!(countered(&g, id), !answered);
        assert!(g.aim_intent.is_none() && g.aim_x.is_none() && !g.free_counter);
        assert_eq!(zones_of(&g, c), [if answered { "P0.gy" } else { "P0.bf" }]);
    }
}

// ================================================================== an alternative cost and the taxes on it
/// P1's `n` Swamps for `name` cast for its alternative cost with `tax` in play: (offered, paid, lands tapped)
fn alt_paid(name: &str, tax: &str, n: usize) -> (bool, bool, usize) {
    let mut g = game();
    for _ in 0..13 {
        token(&mut g, P2, 1);
    }
    perm(&mut g, P2, tax);
    let c = hand(&mut g, P1, &[name])[0];
    lands(&mut g, P1, "Swamp", n, false);
    let open = altcost::available(&g, P1, c, None);
    let paid = altcost::pay_alt(&mut g, P1, c, None).unwrap();
    (open, paid, tapped_lands(&g, P1))
}

#[test]
fn an_alternative_cost_under_trinisphere_is_three_mana() {
    assert_eq!(alt_paid("Blasphemous Edict", "Trinisphere", 3), (true, true, 3));
    assert_eq!(alt_paid("Baleful Mastery", "Trinisphere", 3), (true, true, 3));
    assert_eq!(alt_paid("Blasphemous Edict", "Thalia, Guardian of Thraben", 2), (true, true, 2));
}

#[test]
#[ignore = "adv3: the alternative cost and its Trinisphere tax are checked apart: offered at 2 mana, taps, not cast, open"]
fn an_alternative_cost_short_of_the_trinisphere_minimum_is_not_offered() {
    assert_eq!(alt_paid("Blasphemous Edict", "Trinisphere", 2), (false, false, 0));
    assert_eq!(alt_paid("Baleful Mastery", "Trinisphere", 2), (false, false, 0));
}

#[test]
#[ignore = "adv3: the alternative cost and Thalia's tax are checked apart: offered, taps, not cast, open"]
fn an_alternative_cost_short_of_thalias_tax_is_not_offered() {
    assert_eq!(alt_paid("Blasphemous Edict", "Thalia, Guardian of Thraben", 1), (false, false, 0));
    assert_eq!(alt_paid("Baleful Mastery", "Thalia, Guardian of Thraben", 2), (false, false, 0));
}

#[test]
#[ignore = "adv3: the tax is paid first and takes the only Swamp, so the {B} can't be paid: mana gone, not cast, open"]
fn an_alternative_cost_and_its_tax_leave_the_coloured_mana_for_its_colour() {
    for (name, tax, others) in [
        ("Blasphemous Edict", "Trinisphere", 2),
        ("Blasphemous Edict", "Thalia, Guardian of Thraben", 1),
        ("Baleful Mastery", "Thalia, Guardian of Thraben", 2),
        ("Baleful Mastery", "Trinisphere", 2),
    ] {
        let mut g = game();
        for _ in 0..13 {
            token(&mut g, P2, 1);
        }
        perm(&mut g, P2, tax);
        let c = hand(&mut g, P1, &[name])[0];
        lands(&mut g, P1, "Swamp", 1, false);
        lands(&mut g, P1, "Plains", others, false);
        let paid = altcost::pay_alt(&mut g, P1, c, None).unwrap();
        assert!(paid, "{name}, {tax}: one Swamp and {others} Plains pay for it ({} tapped)", tapped_lands(&g, P1));
    }
}

// ================================================================== spells taken from an AI
/// P0 aims Swords to Plowshares at P1's Sun Titan; P1's AI saves it with `name`, which P0 answers
fn saved_with(name: &str, answer: Option<&'static str>) -> (Game, PermId, PermId, CardId, Arc<ScriptHuman>) {
    let mut g = game();
    let titan = perm(&mut g, P1, "Sun Titan");
    let host = perm(&mut g, P1, "Rancor"); // (Karametra's Blessing: an enchanted creature)
    g.perm_mut(host).attached = Some(titan);
    let own = perm(&mut g, P0, "Grave Titan");
    let c = hand(&mut g, P1, &[name])[0];
    lands(&mut g, P1, "Plateau", 3, false);
    let h = answerer(&mut g, answer);
    let swords = take(&mut g, P0, "Swords to Plowshares");
    removal::apply_removal(&mut g, Some(P0), titan, "exile", Some(swords)).unwrap();
    (g, titan, own, c, h)
}

#[test]
fn an_ais_protection_spell_works_and_can_be_countered() {
    for name in ["Blacksmith's Skill", "Karametra's Blessing", "Benevolent Blessing", "Deflecting Swat"] {
        let (g, titan, _, _, _) = saved_with(name, None);
        assert!(g.perm(titan).on_bf, "{name} saves it");
        let (g, titan, own, c, _) = saved_with(name, COUNTER);
        assert_eq!(pool_total(&g, P0), 0, "{name}: Counterspell was cast");
        assert!(!g.perm(titan).on_bf && g.perm(own).on_bf, "{name}: countered, so the Titan is exiled");
        assert_eq!(zones_of(&g, c), ["P1.gy"], "{name}");
    }
}

/// P0 takes P1's `name` with Commandeer: is it offered P0's own Grave Titan as a new target
fn taken_is_offered_a_target(name: &str) -> bool {
    let (g, _, _, _, h) = saved_with(name, TAKE);
    assert_eq!(pool_total(&g, P0), 0, "{name}: Commandeer was cast");
    offered(&h, "Grave Titan")
}

#[test]
#[ignore = "adv3: a taken Karametra's Blessing offers no new target (it did before this round), open"]
fn a_taken_karametras_blessing_may_be_given_a_new_target() {
    assert!(taken_is_offered_a_target("Karametra's Blessing"));
}

#[test]
#[ignore = "adv3: a taken Blacksmith's Skill or Benevolent Blessing offers no new target, open"]
fn a_taken_protection_spell_may_be_given_a_new_target() {
    let missing: Vec<_> =
        ["Blacksmith's Skill", "Benevolent Blessing"].into_iter().filter(|n| !taken_is_offered_a_target(n)).collect();
    assert!(missing.is_empty(), "\"you may choose new targets\": never asked for {missing:?}");
}

#[test]
#[ignore = "adv3: a Deflecting Swat taken with Commandeer still redirects for the AI that lost it, open"]
fn a_taken_deflecting_swat_works_for_its_new_controller() {
    let (g, _, own, _, h) = saved_with("Deflecting Swat", TAKE);
    assert_eq!(pool_total(&g, P0), 0, "Commandeer was cast");
    assert!(
        g.perm(own).on_bf,
        "P0 controls Deflecting Swat and did not aim Swords at their own Titan: {:?}",
        h.asked()
    );
}

#[test]
fn a_taken_spell_keeps_its_owner_and_its_card_in_one_zone() {
    // (the card, the ctx it is cast with, where its card ends, P0's new cards in play)
    let x = |x| Ctx { x, ..Ctx::default() };
    for (name, ctx, zone, more) in [
        ("Rhystic Study", x(0), "P0.bf", 1),
        ("Chalice of the Void", x(2), "P0.bf", 1),
        ("Night's Whisper", x(0), "P1.gy", 0),
        ("Deadly Dispute", x(0), "P1.gy", 0),
        ("Village Rites", x(0), "P1.gy", 0),
        ("Sign in Blood", Ctx { face: Some(P2), ..Ctx::default() }, "P1.gy", 0),
    ] {
        let mut g = game();
        for l in ["Plains", "Island", "Swamp"] {
            lands(&mut g, P1, l, 5, false);
        }
        perm(&mut g, P1, "Llanowar Elves"); // the additional cost of Dispute and Rites
        let c = hand(&mut g, P1, &[name])[0];
        answerer(&mut g, TAKE);
        let before = (cards_of(&g, P0), cards_of(&g, P1));
        assert!(cast::cast_card(&mut g, P1, c, "hand", ctx).unwrap(), "{name}");
        assert_eq!(pool_total(&g, P0), 0, "{name}: Commandeer was cast");
        assert_eq!(zones_of(&g, c), [zone], "{name}");
        assert_eq!((cards_of(&g, P0), cards_of(&g, P1)), (before.0 + more, before.1 - more), "{name}");
        if more == 1 {
            let m = *g.player(P0).perms.iter().find(|&&m| g.perm(m).cd == Some(c)).unwrap();
            assert_eq!(g.perm(m).orig, P1, "{name}: P1 still owns it");
        }
    }
}

#[test]
#[ignore = "adv3: Commandeer and Misdirection change only the first of a spell's several targets, open"]
fn every_target_of_a_taken_spell_may_be_changed() {
    let mut g = game();
    let mine_ = [perm(&mut g, P0, "Grave Titan"), perm(&mut g, P0, "Sun Titan")];
    perm(&mut g, P1, "Serra Angel");
    perm(&mut g, P1, "Llanowar Elves");
    let c = hand(&mut g, P0, &["Commandeer"])[0];
    pool(&mut g, P0, &[('U', 7)]);
    let ctx = Ctx { target: Some(mine_[0]), perms: mine_.to_vec(), ..Ctx::default() };
    let (id, _) = push(&mut g, P1, "Swords to Plowshares", ctx); // (stands for any spell with two targets)
    let mut n = 0;
    let h = ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        n += 1;
        let want = if n == 1 { "Serra" } else { "Llanowar" };
        Answer::Pick(r.choices.iter().position(|x| x.contains(want)).unwrap_or(0))
    });
    g.humans.add(P0, Arc::new(h));
    assert_eq!(redirect::commandeer(&mut g, P0, c).unwrap(), None);
    let now = &g.stack.iter().find(|s| s.id == id).unwrap().ctx.perms;
    assert!(now.iter().all(|m| !mine_.contains(m)), "both targets were to be changed: {now:?}");
}

#[test]
fn misdirection_turns_a_card_coded_burn_spell_on_another_player() {
    let mut g = game();
    g.player_mut(P0).life = 4;
    let c = hand(&mut g, P1, &["Boros Charm"])[0];
    lands(&mut g, P1, "Plateau", 2, false);
    let m = hand(&mut g, P0, &["Misdirection"])[0];
    pool(&mut g, P0, &[('U', 5)]);
    seat(&mut g, P0, passes(vec![act(json!({"do": "cast", "card": 0})), by_text("Sephiroth")]));
    let o = coded_play(&mut g, P1, c, "hand").expect("lethal on P0");
    assert!(perform(&mut g, P1, &o));
    assert_eq!((g.player(P0).life, g.player(P1).life), (4, 36));
    assert_eq!((zones_of(&g, c), zones_of(&g, m)), (vec!["P1.gy".to_string()], vec!["P0.gy".to_string()]));
}

// ================================================================== card-coded casts: paid, triggered, one zone
/// the card, where it is cast from, where it ends when it resolves and when Counterspell answers it, P1's lands tapped
const CODED: &[(&str, &str, &str, &str, usize)] = &[
    ("Ray of Command", "hand", "P1.gy", "P1.gy", 4),
    ("Boros Charm", "hand", "P1.gy", "P1.gy", 2),
    ("Kaervek's Purge", "hand", "P1.gy", "P1.gy", 8),
    ("Woe Strider", "gy", "P1.bf", "P1.gy", 5),
    ("Gravecrawler", "gy", "P1.bf", "P1.gy", 1),
    ("Uro, Titan of Nature's Wrath", "gy", "P1.bf", "P1.gy", 4),
    ("Ragavan, Nimble Pilferer", "hand", "P1.bf", "P1.gy", 2),
    ("Jaxis, the Troublemaker", "hand", "P1.bf", "P1.gy", 2),
    ("Wan Shi Tong, Librarian", "hand", "P1.bf", "P1.gy", 10),
    ("Indebted Spirit", "hand", "", "P1.gy", 3),
    ("Eidolon of Countless Battles", "hand", "", "P1.gy", 4),
];

fn coded_table(name: &str, zone: &str) -> (Game, CardId) {
    let mut g = game();
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        lands(&mut g, P1, l, 2, false);
    }
    perm(&mut g, P1, "Sun Titan");
    perm(&mut g, P1, "Carrion Feeder"); // (a Zombie, for Gravecrawler)
    perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P2, "Grave Titan");
    g.player_mut(P2).life = 4;
    for _ in 0..6 {
        let x = take(&mut g, P1, "Island");
        g.player_mut(P1).gy.push(x); // (escape)
    }
    let c = take(&mut g, P1, name);
    let p = g.player_mut(P1);
    if zone == "gy" {
        p.gy.push(c)
    } else {
        p.hand.push(c)
    }
    (g, c)
}

#[test]
fn a_card_coded_cast_pays_once_triggers_once_and_ends_in_one_zone() {
    for &(name, zone, resolved, stopped, cost) in CODED {
        for answer in [None, COUNTER] {
            let (mut g, c) = coded_table(name, zone);
            answerer(&mut g, answer);
            let o = coded_play(&mut g, P1, c, zone).unwrap_or_else(|| panic!("{name}: no play"));
            let casts = |g: &Game| g.player(P1).turn_casts.as_ref().map_or(0, |x| x.1.len());
            let before = casts(&g);
            assert!(perform(&mut g, P1, &o), "{name}");
            assert_eq!(casts(&g), before + 1, "{name}: one cast");
            assert_eq!(tapped_lands(&g, P1), cost, "{name}: paid once");
            assert!(g.stack.is_empty() && g.cur_cast.is_none() && g.trig_queue.is_empty(), "{name}");
            let mut now = zones_of(&g, c);
            now.retain(|z| !z.starts_with("P2")); // (P2's own copy of the card)
            let want = if answer.is_some() { stopped } else { resolved };
            assert!(now.len() <= 1 && (want.is_empty() || now == [want]), "{name}, {answer:?}: {now:?}, not {want}");
        }
    }
}

#[test]
#[ignore = "adv3: a countered Teferi's Protection stays in exile, not in the graveyard, open"]
fn a_countered_teferis_protection_goes_to_the_graveyard() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Teferi's Protection"])[0];
    lands(&mut g, P1, "Plains", 3, false);
    answerer(&mut g, COUNTER);
    assert!(!zones::cast_teferis_protection(&mut g, P1, 9.0).unwrap());
    assert_eq!(zones_of(&g, c), ["P1.gy"], "it exiles itself only as it resolves");
}

#[test]
#[ignore = "adv3: a countered flashback Momentary Blink goes to the graveyard, not to exile, open"]
fn a_countered_flashback_blink_is_exiled() {
    let mut g = game();
    let titan = perm(&mut g, P1, "Sun Titan");
    let c = take(&mut g, P1, "Momentary Blink");
    g.player_mut(P1).gy.push(c);
    lands(&mut g, P1, "Island", 4, false);
    answerer(&mut g, COUNTER);
    assert!(!mine::momentary_blink_cast(&mut g, P1, titan, "value").unwrap());
    assert_eq!(zones_of(&g, c), ["P1.exile"], "flashback exiles it as it leaves the stack (CR 702.34a)");
}

#[test]
#[ignore = "adv3: a countered escaping Sentinel's Eyes is exiled, not put into the graveyard, open"]
fn a_countered_escaping_aura_goes_to_the_graveyard() {
    let (mut g, c) = coded_table("Sentinel's Eyes", "gy");
    answerer(&mut g, COUNTER);
    let o = coded_play(&mut g, P1, c, "gy").unwrap();
    assert!(perform(&mut g, P1, &o));
    assert_eq!(zones_of(&g, c), ["P1.gy"], "escape does not exile the card (CR 702.138)");
}

// ================================================================== a spell under its cast triggers
/// each priority P0 got: the stack from the top, as (name, kind)
fn seen(h: &ScriptHuman) -> Vec<Vec<(String, String)>> {
    let text = |x: &Value| x.as_str().unwrap_or_default().to_string();
    h.asked()
        .iter()
        .filter_map(|r| r.data["stack"].as_array().cloned())
        .map(|s| s.iter().map(|x| (text(&x["name"]), text(&x["kind"]))).collect())
        .collect()
}

#[test]
fn a_spell_countered_while_its_cast_trigger_waits_does_not_resolve() {
    for name in ["Demonic Tutor", "Sol Ring", "Sun Titan"] {
        let mut g = game();
        perm(&mut g, P2, "Rhystic Study");
        lands(&mut g, P1, "Swamp", 4, false);
        lands(&mut g, P1, "Plains", 4, false);
        let c = hand(&mut g, P1, &[name])[0];
        let h = answerer(&mut g, COUNTER);
        let before = cards_of(&g, P1);
        assert!(!cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap(), "{name}");
        let s = seen(&h);
        assert_eq!((s[0][0].1.as_str(), s[0][1].0.as_str()), ("trigger", name), "the spell waits under the trigger");
        assert!(g.player(P1).gy.contains(&c) && g.player(P1).hand.is_empty(), "{name}");
        assert_eq!(cards_of(&g, P1), before, "{name}");
        assert!(g.stack.is_empty() && g.cur_cast.is_none() && g.trig_queue.is_empty());
    }
}

#[test]
#[ignore = "adv3: a person's modal spell is not on the stack while its cast triggers resolve, open"]
fn a_persons_modal_spell_is_below_its_cast_trigger() {
    // (P1, asked at every priority: `a_cast_trigger_of_a_persons_modal_spell_waits_above_it` leaves the trigger's out)
    let mut g = game();
    g.active = Some(P0);
    perm(&mut g, P0, "Young Pyromancer");
    perm(&mut g, P1, "Sun Titan");
    let c = hand(&mut g, P0, &["Spite // Malice"])[0];
    pool(&mut g, P0, &[('B', 4)]);
    let h = seat(&mut g, P1, passes(vec![]));
    h.set_autopass("all");
    seat(&mut g, P0, passes(vec![by_text("Sun Titan")]));
    assert_eq!(modes::play(&mut g, P0, c).unwrap(), None);
    let trigger = seen(&h).into_iter().find(|s| s[0].1 == "trigger").expect("P1 gets priority on the trigger");
    assert!(trigger.iter().any(|x| x.0.contains("Malice")), "CR 601.2a, 601.2i: {trigger:?}");
}

#[test]
fn cascade_casts_wait_on_the_spell_that_caused_them_and_keep_every_card() {
    let mut g = game();
    perm(&mut g, P1, "Young Pyromancer");
    perm(&mut g, P2, "Rhystic Study");
    for l in ["Island", "Mountain", "Forest"] {
        lands(&mut g, P1, l, 3, false);
    }
    let (a, b) = (take(&mut g, P1, "Demonic Tutor"), take(&mut g, P1, "Grave Titan"));
    g.player_mut(P1).library.extend([a, b]);
    let c = hand(&mut g, P1, &["Maelstrom Wanderer"])[0];
    let h = answerer(&mut g, COUNTER);
    let before = cards_of(&g, P1);
    // the Wanderer is countered while its first trigger waits; both cascades still happen
    assert!(!cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap());
    assert!(has_perm(&g, P1, "Grave Titan") && g.player(P1).gy.contains(&a), "both cascades cast their card");
    for s in seen(&h).iter().filter(|s| s.iter().any(|x| x.0 == "Grave Titan" && x.1 == "spell")) {
        assert_eq!(s.last().unwrap().0, "Maelstrom Wanderer", "{s:?}");
    }
    assert_eq!(cards_of(&g, P1), before);
    assert!(g.stack.is_empty() && g.cur_cast.is_none() && g.trig_queue.is_empty() && g.resolving == 0);
}

#[test]
fn a_cast_inside_a_resolution_leaves_the_older_triggers_waiting() {
    for coded in [false, true] {
        let mut g = game();
        perm(&mut g, P1, "Young Pyromancer");
        let elf = perm(&mut g, P1, "Llanowar Elves");
        lands(&mut g, P1, "Plateau", 1, false);
        lands(&mut g, P1, "Swamp", 4, false);
        let titan = take(&mut g, P1, "Grave Titan");
        g.resolving = 1; // something is resolving: it put Grave Titan onto the battlefield, then casts a spell
        zones::enter(&mut g, P1, titan, zones::Enter::default()).unwrap();
        assert_eq!(g.trig_queue.len(), 1);
        let tokens = |g: &Game| g.player(P1).perms.iter().filter(|&&m| g.perm(m).token).count();
        let before = tokens(&g);
        let c = hand(&mut g, P1, &[if coded { "Ephemerate" } else { "Demonic Tutor" }])[0];
        if coded {
            mine::ephemerate_cast(&mut g, P1, elf, "value").unwrap();
        } else {
            cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
        }
        assert_eq!(tokens(&g), before + 1, "coded {coded}: Pyromancer's trigger resolved, the Titan's waits");
        assert_eq!((g.trig_queue.len(), g.resolving), (1, 1), "coded {coded}");
        g.resolving = 0;
        stack::flush_triggers(&mut g).unwrap();
        assert_eq!(tokens(&g), before + 3, "coded {coded}");
    }
}

#[test]
fn a_caster_who_dies_to_a_cast_trigger_leaves_nothing_on_the_stack() {
    for name in ["Demonic Tutor", "Ephemerate", "Boros Charm"] {
        let mut g = game();
        g.player_mut(P1).life = 2;
        g.player_mut(P2).life = 4;
        perm(&mut g, P0, "Kambal, Consul of Allocation");
        lands(&mut g, P1, "Swamp", 4, false);
        lands(&mut g, P1, "Plateau", 4, false);
        let titan = perm(&mut g, P1, "Grave Titan");
        let c = hand(&mut g, P1, &[name])[0];
        match name {
            "Ephemerate" => drop(mine::ephemerate_cast(&mut g, P1, titan, "value").unwrap()),
            "Boros Charm" => {
                let o = coded_play(&mut g, P1, c, "hand").expect("lethal on P2");
                perform(&mut g, P1, &o);
            }
            _ => drop(cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap()),
        }
        assert!(!g.player(P1).alive && !g.over, "{name}");
        assert_eq!(g.player(P2).life, 4, "{name}: a dead player's spell does nothing");
        assert!(g.stack.is_empty() && g.cur_cast.is_none() && g.trig_queue.is_empty() && g.resolving == 0, "{name}");
    }
}

#[test]
fn a_cast_copy_moves_no_card_however_it_is_answered() {
    for name in ["Demonic Tutor", "Night's Whisper"] {
        for answer in [None, COUNTER, Some("Memory Lapse"), TAKE] {
            let mut g = game();
            let c = take(&mut g, P1, name);
            g.player_mut(P1).exile.push(c); // (under Isochron Scepter or Panoptic Mirror)
            answerer(&mut g, answer);
            let before = (cards_of(&g, P0), cards_of(&g, P1));
            let ok = cast::cast_spell_copy(&mut g, P1, c, None).unwrap();
            assert_eq!(ok, answer.is_none() || answer == TAKE, "{name}, {answer:?}");
            assert_eq!(pool_total(&g, P0), 0, "{name}, {answer:?}: the answer was cast");
            // Memory Lapse and the rest go to their owner's graveyard; the copy goes nowhere
            assert_eq!((cards_of(&g, P0), cards_of(&g, P1)), before, "{name}, {answer:?}");
            assert!(g.stack.is_empty() && g.cur_cast.is_none());
        }
    }
}

#[test]
#[ignore = "adv3: a person gets no priority on a cast copy the AI rates at nothing (Ancestral Recall), open"]
fn a_person_may_answer_a_cast_copy_of_any_spell() {
    let mut g = game();
    let c = take(&mut g, P1, "Ancestral Recall");
    g.player_mut(P1).exile.push(c);
    let h = answerer(&mut g, COUNTER);
    cast::cast_spell_copy(&mut g, P1, c, None).unwrap();
    assert!(seen(&h).iter().any(|s| s[0].0 == "Ancestral Recall"), "P0 never got priority on the copy");
}

#[test]
fn a_creature_that_counters_as_it_enters_does_so_during_a_resolution() {
    for name in ["Mystic Snake", "Spellstutter Sprite", "Ertai Resurrected", "Venser, Shaper Savant"] {
        let mut g = game();
        let c = hand(&mut g, P0, &[name])[0];
        lands(&mut g, P0, "Tropical Island", 5, false);
        lands(&mut g, P0, "Swamp", 2, false);
        perm(&mut g, P0, "Faerie Mastermind");
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
        g.resolving = 1;
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap(), "{name}");
        assert!(countered(&g, id), "{name}: its trigger resolves before the spell it is above");
        assert_eq!(g.resolving, 1);
    }
}

// ================================================================== a person's stops
/// is P0, with `cards` in hand and `n` untapped copies of `land`, given priority over P1's Demonic Tutor
fn stop(cards: &[&str], land: &str, n: usize, with: impl FnOnce(&mut Game)) -> bool {
    let mut g = game();
    hand(&mut g, P0, cards);
    lands(&mut g, P0, land, n, false);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    with(&mut g);
    human::can_respond(&g, P0)
}

fn titan(g: &mut Game) {
    perm(g, P1, "Sun Titan");
}

#[test]
fn a_stop_is_given_where_the_card_can_be_cast() {
    assert!(stop(&["Swords to Plowshares"], "Plains", 1, titan));
    assert!(stop(&["Mental Misstep"], "Island", 0, |g| {
        push(g, P1, "Sol Ring", Ctx::default());
    }));
    assert!(stop(&["Slaughter Pact"], "Island", 0, titan));
    assert!(stop(&["Dismember"], "Swamp", 1, titan)); // {1} and 4 life
    assert!(stop(&["Baleful Mastery"], "Swamp", 2, titan));
    assert!(stop(&["Commandeer", "Counterspell", "Brainstorm"], "Plains", 0, titan)); // two blue cards
    assert!(stop(&["Dig Through Time"], "Island", 2, |g| {
        for _ in 0..6 {
            let x = take(g, P0, "Plains");
            g.player_mut(P0).gy.push(x);
        }
    }));
    // off-colour, or short of the price
    assert!(!stop(&["Veil of Summer"], "Island", 8, titan));
    assert!(!stop(&["Counterspell"], "Unclaimed Territory", 2, titan));
    assert!(!stop(&["Commandeer", "Counterspell"], "Plains", 0, titan));
    assert!(!stop(&["Baleful Mastery"], "Swamp", 1, titan));
}

#[test]
#[ignore = "adv3: a delve instant stops with no mana and an empty graveyard, open"]
fn no_stop_for_a_delve_spell_that_nothing_can_pay_for() {
    assert!(!stop(&["Dig Through Time"], "Island", 0, |_| {}), "no mana and nothing to exile");
}

#[test]
#[ignore = "adv3: with a restricted mana source any price counts as payable: Counterspell stops on colourless mana, open"]
fn no_stop_for_a_counterspell_with_only_colourless_mana() {
    assert!(!stop(&["Counterspell"], "Eldrazi Temple", 2, |_| {}), "{{C}}{{C}} does not pay {{U}}{{U}}");
}

#[test]
#[ignore = "adv3: an instant with no legal target stops, open"]
fn no_stop_for_a_removal_spell_with_no_target() {
    let mut g = game();
    for p in 0..3 {
        g.players[p].perms.clear();
    }
    hand(&mut g, P0, &["Swords to Plowshares"]);
    lands(&mut g, P0, "Plains", 1, false);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(!human::can_respond(&g, P0), "there is no creature");
}

#[test]
#[ignore = "adv3: Baleful Mastery's {1}{B} and Thalia's {1} are checked apart: it stops at 2 mana, open"]
fn no_stop_for_an_alternative_cost_short_of_its_tax() {
    let thalia = |g: &mut Game| {
        perm(g, P1, "Thalia, Guardian of Thraben");
    };
    assert!(stop(&["Baleful Mastery"], "Swamp", 3, thalia));
    assert!(!stop(&["Baleful Mastery"], "Swamp", 2, thalia), "it costs {{2}}{{B}}");
}

#[test]
#[ignore = "adv3: no stop for a channel ability in the hand other than Eiganjo's, open"]
fn a_channel_card_in_hand_gets_a_stop() {
    let mut missing = vec![];
    for (name, land) in [("Otawara, Soaring City", "Island"), ("Touch the Spirit Realm", "Plains")] {
        let mut g = game();
        titan(&mut g);
        let c = hand(&mut g, P0, &[name])[0];
        lands(&mut g, P0, land, 5, false);
        push(&mut g, P1, "Demonic Tutor", Ctx::default());
        let can: Vec<String> = alt::hand_alts(&mut g, P0, c).unwrap().into_iter().map(|x| x.0).collect();
        if !can.is_empty() && !human::can_respond(&g, P0) {
            missing.push((name, can));
        }
    }
    assert!(missing.is_empty(), "usable now, but passed over: {missing:?}");
}

#[test]
#[ignore = "adv3: no stop for a counterspell that may be cast free from exile, open"]
fn a_free_counterspell_in_exile_gets_a_stop() {
    let mut g = game();
    let c = take(&mut g, P0, "Counterspell");
    g.player_mut(P0).exile.push(c);
    g.player_mut(P0).free_play.push(c);
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    let stopped = human::can_respond(&g, P0);
    seat(&mut g, P0, passes(vec![]));
    assert_eq!(human::cast_counterspell_free(&mut g, P0, c).unwrap(), None, "and it can be cast");
    assert!(countered(&g, id));
    assert!(stopped, "P0 could have countered it");
}

#[test]
#[ignore = "adv3: no stop for an instant with flashback in the graveyard, open"]
fn a_flashback_instant_gets_a_stop() {
    let mut g = game();
    perm(&mut g, P0, "Sun Titan");
    let c = take(&mut g, P0, "Momentary Blink");
    g.player_mut(P0).gy.push(c);
    pool(&mut g, P0, &[('U', 4)]);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.responding = 1;
    assert_eq!(sim_core::human::legal::check_cast_gy(&g, P0, c), None, "it can be cast now");
    g.responding = 0;
    assert!(human::can_respond(&g, P0));
}

// ================================================================== hexproof, shroud, protection
/// is P1's creature wearing `gear` bounced by `by`'s Snapback
fn bounced(gear: &str, by: PlayerId, phased: bool) -> bool {
    let mut g = game();
    let m = perm(&mut g, P1, "Sun Titan");
    let e = perm(&mut g, P1, gear);
    g.perm_mut(e).attached = Some(m);
    g.perm_mut(m).phased = phased;
    let c = take(&mut g, by, "Snapback");
    removal::apply_removal(&mut g, Some(by), m, "bounce", Some(c)).unwrap();
    !g.perm(m).on_bf
}

#[test]
fn hexproof_stops_opponents_and_shroud_stops_everyone() {
    assert!(bounced("Swiftfoot Boots", P1, false), "hexproof does not stop its controller");
    assert!(!bounced("Swiftfoot Boots", P2, false));
    assert!(!bounced("Lightning Greaves", P1, false) && !bounced("Lightning Greaves", P2, false));
    assert!(!bounced("Whispersilk Cloak", P1, false) && !bounced("Whispersilk Cloak", P2, false));
    assert!(!bounced("Swiftfoot Boots", P1, true) && !bounced("Rancor", P1, true), "phased out");
}

#[test]
#[ignore = "adv3: apply_removal asks about protection only of a hexproof permanent, open"]
fn protection_stops_its_controllers_own_spell() {
    assert!(!bounced("Sword of Fire and Ice", P1, false), "protection from blue (CR 702.16b)");
}

// ================================================================== the look-ahead
#[test]
fn a_counter_look_ahead_leaves_the_game_and_the_person_alone() {
    let mut g = game();
    set_ai(&mut g, AiMode::Lookahead);
    perm(&mut g, P1, "Rhystic Study");
    hand(&mut g, P1, &["Counterspell", "Mystic Snake"]);
    lands(&mut g, P1, "Island", 4, false);
    hand(&mut g, P0, &["Commandeer", "Dig Through Time", "Counterspell"]);
    lands(&mut g, P0, "Island", 6, false);
    let h = seat(&mut g, P0, passes(vec![]));
    h.set_autopass("all");
    g.active = Some(P0);
    let (_, c) = push(&mut g, P0, "Demonic Tutor", Ctx::default());
    g.stack.last_mut().unwrap().aff = vec![(P1, 12.0)];
    let state = |g: &Game| {
        let zones: Vec<_> = g
            .players
            .iter()
            .map(|p| (p.life, p.hand.clone(), p.gy.clone(), p.library.clone(), p.perms.clone()))
            .collect();
        let flags = (g.free_counter, g.aim_x, g.aim_intent, g.stack.len(), g.trig_queue.len(), g.resolving);
        (zones, flags, g.rng.clone().random().to_bits())
    };
    let before = state(&g);
    let first = search::choose_counter(&mut g, P1, P0, c);
    assert!(state(&g) == before, "the real game changed");
    assert!(h.asked().is_empty(), "{:?}", h.asked());
    let mut again = g.clone();
    let _ = (first, search::choose_counter(&mut again, P1, P0, c));
    assert!(h.asked().is_empty());
}
