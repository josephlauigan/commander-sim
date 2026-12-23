//! Fourth independent attack on the counterspell, redirect and priority-stop repairs. A test that fails for a defect
//! still open is ignored with the reason; every other test is an attack the code withstood.
mod play_common;

use play_common::*;
use sim_core::ai::{act as ai_act, brain};
use sim_core::engine::{altcost, cast, removal, stack, zones};
use sim_core::hooks::{Action, Opt, TrigAct, Trigger};
use sim_core::human::human;
use sim_core::ids::CardId;
use sim_core::impls::{t0_stella, t6_combos_extra};
use sim_core::state::{Ctx, StackKind, Step};
use sim_core::tag::Tag;
use std::sync::Arc;

const OWNED: [&str; 9] =
    ["arzakon", "captain_sisay", "jin_gitaxias", "lurrus", "mikaeus", "molecule_man", "noctis", "tymna_esior", "zirda"];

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

fn countered(g: &Game, id: u32) -> bool {
    g.stack.iter().find(|s| s.id == id).unwrap().countered
}

fn tapped_lands(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&l| g.perm(l).tapped).count()
}

/// the zones the real card c is in, one entry for each copy ("P1.gy")
fn zones_of(g: &Game, c: CardId) -> Vec<String> {
    let mut v = vec![];
    for p in &g.players {
        let n = |zone: &[CardId]| zone.iter().filter(|&&x| x == c).count();
        let is_c = |m: PermId| !g.perm(m).token && g.perm(m).phys.or(g.perm(m).cd) == Some(c);
        let bf = p.perms.iter().chain(&p.lands).filter(|&&m| is_c(m)).count();
        // (a bestowed card is kept on its host)
        let host = p.perms.iter().filter(|&&m| format!("{:?}", g.perm(m).data).contains("Bestow")).count();
        let exile = p.exile.iter().filter(|&&x| x == c).count();
        let all = [("hand", n(&p.hand)), ("gy", n(&p.gy)), ("lib", n(&p.library)), ("exile", exile), ("bf", bf)];
        for (zone, n) in all.into_iter().chain([("host", host)]) {
            v.extend((0..n).map(|_| format!("P{}.{zone}", p.id.0)));
        }
    }
    v
}

/// every nonbasic card of the nine owned decks and the cEDH decks
fn deck_cards() -> Vec<CardId> {
    let mut v: Vec<CardId> = vec![];
    for d in decks().iter().filter(|d| OWNED.contains(&&*d.key) || d.tier.as_deref() == Some("t6")) {
        v.extend(d.cards.iter().map(|n| &**n).chain([&*d.commander]).filter_map(|n| db().id(n)));
    }
    v.sort();
    v.dedup();
    v.retain(|&c| !db().get(c).basic);
    v
}

/// a person at p who does `act` at the first priority where the top of the stack is `on` (any, if empty), passes after
/// that, and answers every other question with the first choice that contains `word`, else the first
fn person(g: &mut Game, p: PlayerId, mode: &'static str, act: Option<Value>, on: &str, word: &str) -> Arc<ScriptHuman> {
    let (mut act, on, word, mut asked) = (act, on.to_string(), word.to_string(), 0);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        asked += 1;
        if asked > 400 {
            return Answer::Cancel;
        }
        if r.kind == "priority" {
            let there = |x: &Value| x["kind"] == "spell" && (on.is_empty() || x["name"] == on.as_str());
            // (their own main phase asks with no stack to show)
            let now = r.data["stack"].as_array().is_none_or(|s| s.iter().any(there));
            let act = if now { act.take() } else { None };
            return Answer::Action(act.unwrap_or(json!({"do": "pass"})));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(r.choices.iter().position(|x| !word.is_empty() && x.contains(&word)).unwrap_or(0))
    }));
    h.set_autopass(mode);
    g.humans.add(p, h.clone());
    h
}

fn cast_first() -> Option<Value> {
    Some(json!({"do": "cast", "card": 0}))
}

/// c, taken from p's library, may be cast from p's exile without paying its mana cost (Triple Triad, Urza's {5})
fn free_in_exile(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).exile.push(c);
    g.player_mut(p).free_play.push(c);
    c
}

/// the plays the card's own code offers from the hand or the graveyard
fn coded_plays(g: &mut Game, p: PlayerId, c: CardId, zone: &str) -> Vec<Opt> {
    let registry = g.registry.clone();
    let Some(imp) = registry.get(c) else { return vec![] };
    let Some(f) = (if zone == "gy" { imp.gy_options } else { imp.hand_options }) else { return vec![] };
    let mut v: Vec<Opt> = vec![];
    for post in [Some(false), Some(true), None] {
        for o in f(g, c, p, post).unwrap() {
            if matches!(o.act, Some(Action::Plan { .. })) && !v.iter().any(|x| x.label == o.label) {
                v.push(o);
            }
        }
    }
    v
}

fn perform(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    ai_act::perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

// ================================================================== "no mana was spent to cast it"
/// P0, a person, taps `taps` lands and then casts the cards of `names` in that order with the mana, with `lock` under
/// P1's control: the ones countered as they were cast
fn countered_as_cast(lock: &str, taps: usize, names: &[&str]) -> Vec<String> {
    let mut g = game();
    g.active = Some(P0);
    perm(&mut g, P1, lock);
    hand(&mut g, P0, names);
    for land in ["Island", "Plains", "Swamp"] {
        lands(&mut g, P0, land, 3, false);
    }
    let mut acts = vec![json!({"do": "tap", "source": 0}); taps]; // (the first of the sources still untapped)
    acts.extend(names.iter().map(|_| json!({"do": "cast", "card": 0})));
    let mut acts = acts.into_iter();
    let h = Arc::new(ScriptHuman::from_fn(move |r| match r.kind == "priority" {
        true => Answer::Action(acts.next().unwrap_or(json!({"do": "pass"}))),
        false => Answer::Pick(0),
    }));
    g.humans.add(P0, h.clone());
    g.log = Some(vec![]);
    human::human_main(&mut g, P0, false).unwrap();
    let log = g.log.take().unwrap();
    assert_eq!(tapped_lands(&g, P0), taps, "{:?}", h.told());
    assert_eq!(g.player(P0).spells_this_turn as usize, names.len(), "all were cast: {log:?} {:?}", h.told());
    let line = " is countered as it is cast";
    log.iter().filter_map(|l| l.trim().strip_suffix(line)).map(String::from).collect()
}

const LOCKS: [&str; 3] = ["Vexing Bauble", "Void Mirror", "Boromir, Warden of the Tower"];

#[test]
fn a_persons_first_spell_after_tapping_is_a_paid_one() {
    for lock in LOCKS.into_iter().chain(["Lavinia, Azorius Renegade"]) {
        for name in ["Night's Whisper", "Sol Ring", "Serra Angel", "Phyrexian Arena"] {
            assert!(countered_as_cast(lock, 9, &[name]).is_empty(), "{name} under {lock}");
        }
    }
}

#[test]
#[ignore = "adv4: a person's second spell from the mana they tapped counts as free, and Lavinia counters it, open"]
fn lavinia_leaves_a_persons_second_paid_spell_alone() {
    let hit = countered_as_cast("Lavinia, Azorius Renegade", 9, &["Night's Whisper", "Phyrexian Arena"]);
    assert!(
        hit.is_empty(),
        "nine lands tapped, {{1}}{{B}} and {{1}}{{B}}{{B}} paid: {hit:?} countered as cast for free"
    );
}

#[test]
#[ignore = "adv4: the same under Vexing Bauble, Void Mirror and Boromir, open"]
fn bauble_mirror_and_boromir_leave_a_persons_second_paid_spell_alone() {
    let hit = LOCKS.map(|lock| (lock, countered_as_cast(lock, 9, &["Night's Whisper", "Phyrexian Arena"])));
    assert!(hit.iter().all(|x| x.1.is_empty()), "paid for with mana, and countered: {hit:?}");
}

#[test]
#[ignore = "adv4: a person's free spell counts as paid for once they have tapped a land, open"]
fn a_land_tapped_for_nothing_does_not_pay_for_a_free_spell() {
    let locks = ["Vexing Bauble", "Lavinia, Azorius Renegade"];
    let through: Vec<_> = locks.into_iter().filter(|l| countered_as_cast(l, 1, &["Mox Opal"]).is_empty()).collect();
    assert!(through.is_empty(), "Mox Opal costs {{0}}: no mana was spent on it, under {through:?}");
}

/// P1's Demonic Tutor (cast for mana) with `lock` under P1's control; P0 answers with Force of Will, exiling a blue
/// card. Did Force of Will counter it
fn pitched_force_counters(lock: &str, by_person: bool) -> bool {
    let mut g = game();
    perm(&mut g, P1, lock);
    lands(&mut g, P0, "Swamp", 5, true); // (Lavinia: mana value 5 is no more than the lands)
    let c = hand(&mut g, P0, &["Force of Will", "Brainstorm"])[0];
    let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
    if by_person {
        person(&mut g, P0, "respond", cast_first(), "", "exile");
        human::stack_priority(&mut g, P0).unwrap();
    } else if stack::pick_counter(&g, P0, card(&g, "Demonic Tutor")) == Some(c) {
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
    }
    countered(&g, id)
}

#[test]
#[ignore = "adv4: Lavinia no longer stops a free counterspell, a person's or an AI's, open"]
fn lavinia_stops_a_free_counterspell() {
    let hit: Vec<_> =
        [true, false].into_iter().filter(|&x| pitched_force_counters("Lavinia, Azorius Renegade", x)).collect();
    assert!(hit.is_empty(), "no mana was spent on Force of Will, and it countered a spell (by a person: {hit:?})");
}

#[test]
#[ignore = "adv4: Vexing Bauble and Void Mirror do not stop a free counterspell, open"]
fn bauble_and_mirror_stop_a_free_counterspell() {
    let mut hit = vec![];
    for lock in ["Vexing Bauble", "Void Mirror"] {
        hit.extend([true, false].into_iter().filter(|&x| pitched_force_counters(lock, x)).map(|x| (lock, x)));
    }
    assert!(hit.is_empty(), "no mana was spent on Force of Will, and it countered a spell: {hit:?}");
}

// ================================================================== what the AI may still do under a cast lock
#[test]
#[ignore = "adv4: the AI no longer cycles, foretells, plots or suspends once it can't cast, open"]
fn an_ai_that_cannot_cast_may_still_cycle_foretell_and_plot() {
    let labels = |lock: bool, name: &str| {
        let mut g = game();
        if lock {
            perm(&mut g, P0, "Rule of Law");
        }
        perm(&mut g, P0, "Grave Titan");
        for l in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
            lands(&mut g, P1, l, 3, false);
        }
        hand(&mut g, P1, &[name]);
        let (st, other) = (g.turn_stamp(), card(&g, "Sol Ring"));
        g.player_mut(P1).turn_casts = Some((st, vec![other]));
        let s = brain::Situation::new(&g, P1);
        let o = brain::hook_options(&mut g, P1, &s, Some(true)).unwrap();
        let short = name.split(',').next().unwrap();
        o.into_iter().map(|o| o.label).filter(|l| l.contains(short)).collect::<Vec<_>>()
    };
    // cycling is an ability; foretelling and plotting are special actions: none of them casts a spell
    let mut lost = vec![];
    for name in ["Shark Typhoon", "Cloud of Faeries", "Delayed Blast Fireball", "Lock and Load"] {
        let free = labels(false, name);
        assert_eq!(free.len(), 1, "{name}: {free:?}");
        if labels(true, name).is_empty() {
            lost.extend(free);
        }
    }
    assert!(lost.is_empty(), "Rule of Law after one spell: {lost:?} are no longer offered");
}

// ================================================================== copies on the stack
#[test]
#[ignore = "adv4: a person must pass once for each copy of a granted storm, open"]
fn thirty_copies_do_not_ask_a_person_thirty_times() {
    let mut g = game();
    let c = card(&g, "Lightning Bolt");
    g.players.iter_mut().for_each(|p| p.life = 200);
    g.player_mut(P1).turn_casts = Some((g.turn_stamp(), vec![c; 31]));
    let h = person(&mut g, P0, "respond", None, "", ""); // no card in hand, no mana
    t0_stella::storm_copies(&mut g, P1, c).unwrap();
    assert_eq!(g.players.iter().map(|p| 200 - p.life).sum::<i32>(), 90, "thirty copies resolved");
    let n = h.asked_kind("priority").len();
    assert!(n < 10, "a person who can do nothing was asked {n} times, and no setting passes them all");
}

#[test]
#[ignore = "adv4: an AI answers a copy of a spell only when a person sits at the table, open"]
fn an_ai_answers_a_copy_whether_or_not_a_person_is_there() {
    let hand_left = |there: bool| {
        let mut g = game();
        for m in ["Grave Titan", "Sun Titan"] {
            perm(&mut g, P2, m);
        }
        hand(&mut g, P2, &["Counterspell", "Counterspell"]);
        lands(&mut g, P2, "Island", 4, false);
        if there {
            person(&mut g, P0, "respond", None, "", "");
        }
        let c = card(&g, "Toxic Deluge");
        cast::copy_spell(&mut g, P1, c, None, false).unwrap();
        g.player(P2).hand.len()
    };
    assert_eq!(hand_left(false), hand_left(true), "cards left in the AI's hand: no person, a person who passes");
}

#[test]
fn a_storm_card_asks_once_and_counts_one_cast() {
    for name in ["Brain Freeze", "Grapeshot"] {
        for mode in ["respond", "all"] {
            let mut g = game();
            g.players.iter_mut().for_each(|p| p.life = 200);
            let c = hand(&mut g, P1, &[name])[0];
            let (st, filler) = (g.turn_stamp(), card(&g, "Mox Opal"));
            g.player_mut(P1).spells_this_turn = 30;
            g.player_mut(P1).turn_casts = Some((st, vec![filler; 30]));
            let h = person(&mut g, P0, mode, None, "", "");
            assert!(cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap(), "{name}");
            assert_eq!(h.asked().len(), 1, "{name}, {mode}");
            assert_eq!(g.player(P1).spells_this_turn, 31, "{name}");
            assert_eq!(zones_of(&g, c), ["P1.gy"], "{name}");
        }
    }
}

// ================================================================== where the card goes
/// P0 (a person) answers P1's coded play of c from `zone` with `answer`
fn coded_board(c: CardId, zone: &str, turn: PlayerId) -> Game {
    let mut g = game();
    g.active = Some(turn);
    g.player_mut(P1).turns = 9;
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        lands(&mut g, P1, l, 4, false);
    }
    let boards: [(PlayerId, &[&str]); 3] = [
        (P1, &["Sun Titan", "Carrion Feeder", "Llanowar Elves", "Sol Ring", "Rancor"]),
        (P0, &["Grave Titan", "Rhystic Study"]),
        (P2, &["Grave Titan", "Swiftfoot Boots"]),
    ];
    for (p, names) in boards {
        for n in names.iter().filter(|n| db().id(n) != Some(c)) {
            perm(&mut g, p, n);
        }
    }
    g.player_mut(P2).life = 4;
    let gy = ["Island", "Island", "Island", "Island", "Serra Angel", "Demonic Tutor", "Lightning Bolt"];
    let ids = |names: &[&str]| names.iter().filter_map(|n| db().id(n)).filter(|&x| x != c).collect::<Vec<_>>();
    g.player_mut(P1).gy.extend(ids(&gy));
    g.player_mut(P1).hand.extend(ids(&["Brainstorm", "Serra Angel"]));
    for p in &mut g.players {
        p.library.retain(|&x| x != c);
    }
    let p = g.player_mut(P1);
    if zone == "gy" {
        p.gy.push(c)
    } else {
        p.hand.push(c)
    }
    g
}

/// (card, zones it ended in) for every play of a card's own code, answered with each kind of counter and taken
fn coded_ends(only: impl Fn(&str) -> bool) -> (usize, Vec<String>) {
    let (mut n, mut bad) = (0, vec![]);
    for i in 0..db().len() {
        let c = CardId(i as u16);
        let name = db().get(c).name.to_string();
        if !only(&name) {
            continue;
        }
        for (zone, turn) in [("hand", P1), ("hand", P2), ("gy", P1), ("gy", P2)] {
            let imp = registry();
            let has = imp.get(c).is_some_and(|x| if zone == "gy" { x.gy_options } else { x.hand_options }.is_some());
            if !has {
                continue;
            }
            let plays = coded_plays(&mut coded_board(c, zone, turn), P1, c, zone).len();
            for k in 0..plays {
                for answer in ["", "Counterspell", "Memory Lapse", "Dissipate", "Commandeer"] {
                    let mut g = coded_board(c, zone, turn);
                    if !answer.is_empty() {
                        let a = take(&mut g, P0, answer);
                        g.player_mut(P0).hand.insert(0, a);
                        pool(&mut g, P0, &[('U', 7), ('B', 2)]);
                    }
                    person(&mut g, P0, "all", cast_first().filter(|_| !answer.is_empty()), "", "");
                    let Some(o) = coded_plays(&mut g, P1, c, zone).into_iter().nth(k) else { continue };
                    perform(&mut g, P1, &o);
                    n += 1;
                    let z = zones_of(&g, c);
                    if z.len() != 1 || !g.stack.is_empty() || g.cur_cast.is_some() || !g.trig_queue.is_empty() {
                        bad.push(format!("{} ({answer:?}): {z:?}", o.label));
                    }
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    (n, bad)
}

/// their own code moves the card a second time, or takes it from the hand before the cast looks for it there
const LOSES_COUNT: [&str; 3] = ["Planar Genesis", "Golgari Charm", "Hunter's Insight"];

#[test]
fn every_card_coded_play_ends_in_one_zone() {
    let (n, bad) = coded_ends(|name| !LOSES_COUNT.contains(&name));
    assert!(n > 500, "{n} plays");
    assert!(bad.is_empty(), "{} of {n}: {bad:#?}", bad.len());
}

#[test]
#[ignore = "adv4: Planar Genesis vanishes uncast, Golgari Charm and Hunter's Insight are duplicated when countered, open"]
fn planar_genesis_golgari_charm_and_hunters_insight_end_in_one_zone() {
    let (_, bad) = coded_ends(|name| LOSES_COUNT.contains(&name));
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn every_deck_card_a_person_casts_ends_in_one_zone() {
    // P0 casts it from the hand or free from exile; P1, a second person, answers with each kind of counter
    let (mut n, mut answered, mut bad) = (0, 0, vec![]);
    let owner = game();
    for c in deck_cards() {
        let d = db().get(c).clone();
        if d.land || d.tag(Tag::Ctr) || owner.player(P0).is_commander(c) {
            continue;
        }
        for zone in ["hand", "ex"] {
            for answer in ["Counterspell", "Memory Lapse", "Dissipate", "Commandeer"] {
                if answer == "Commandeer" && d.creature || &*d.name == answer {
                    continue;
                }
                let mut g = game();
                g.active = Some(P0);
                g.players.iter_mut().for_each(|p| p.library.retain(|&x| x != c));
                for p in [P0, P1] {
                    for x in ["Grave Titan", "Sol Ring", "Llanowar Elves"] {
                        if db().id(x) != Some(c) {
                            perm(&mut g, p, x);
                        }
                    }
                }
                lands(&mut g, P0, "Island", 3, true);
                pool(&mut g, P0, &[('W', 6), ('U', 6), ('B', 6), ('R', 6), ('G', 6), ('C', 6)]);
                let act = if zone == "hand" {
                    g.player_mut(P0).hand.insert(0, c);
                    json!({"do": "cast", "card": 0})
                } else {
                    g.player_mut(P0).exile.push(c);
                    g.player_mut(P0).free_play.push(c);
                    json!({"do": "cast", "zone": "ex", "card": c.0})
                };
                for x in ["Brainstorm", "Plains"].iter().filter_map(|x| db().id(x)).filter(|&x| x != c) {
                    g.player_mut(P0).hand.push(x);
                }
                let a = take(&mut g, P1, answer);
                g.player_mut(P1).hand.insert(0, a);
                pool(&mut g, P1, &[('U', 9), ('B', 2)]);
                person(&mut g, P1, "all", cast_first(), "", "");
                person(&mut g, P0, "respond", Some(act), "", "");
                human::human_main(&mut g, P0, false).unwrap();
                n += 1;
                answered += usize::from(!g.player(P1).hand.contains(&a));
                let z = zones_of(&g, c);
                if z.len() != 1 && g.players.iter().all(|p| p.alive) {
                    bad.push(format!("{} from {zone}, {answer}: {z:?}", d.name));
                }
            }
        }
    }
    assert!(n > 4000 && answered > 3000, "{n} casts, {answered} answered");
    assert!(bad.is_empty(), "{} of {n}: {bad:#?}", bad.len());
}

// ================================================================== alternative costs
#[test]
fn an_alternative_cost_is_offered_exactly_when_it_can_be_paid() {
    let (mut n, mut bad) = (0, vec![]);
    let slots: Vec<CardId> =
        (0..db().len()).map(|i| CardId(i as u16)).filter(|&c| altcost::slot(&game(), c).is_some()).collect();
    assert!(slots.len() >= 11);
    let taxes = ["", "Thalia, Guardian of Thraben", "Trinisphere", "Damping Sphere", "Defense Grid"];
    for (c, tax) in slots.iter().flat_map(|&c| taxes.map(|t| (c, t))) {
        for (land, k) in ["Swamp", "Island", "Plains", "Mountain"].iter().flat_map(|&l| (0..6).map(move |k| (l, k))) {
            let mut g = game();
            for _ in 0..13 {
                token(&mut g, P2, 1);
            }
            if !tax.is_empty() {
                perm(&mut g, P2, tax);
            }
            g.player_mut(P1).turn_casts = Some((g.turn_stamp(), vec![c; 2])); // Damping Sphere: the third spell
            g.player_mut(P1).hand.push(c);
            for x in ["Brainstorm", "Ponder", "Serra Angel", "Swords to Plowshares", "Lightning Bolt", "Village Rites"]
            {
                let x = card(&g, x);
                g.player_mut(P1).hand.push(x);
            }
            lands(&mut g, P1, land, k, false);
            let (_, s) = push(&mut g, P2, "Demonic Tutor", Ctx::default());
            for spell in [None, Some(s)] {
                let mut g = g.clone();
                let state = |g: &Game| {
                    let p = g.player(P1);
                    (p.hand.len(), p.life, p.exile.iter().count(), p.lands.len(), tapped_lands(g, P1))
                };
                let (open, before) = (altcost::available(&g, P1, c, spell), state(&g));
                let (generic, pips) = altcost::price(&g, P1, c);
                let paid = altcost::pay_alt(&mut g, P1, c, spell).unwrap();
                n += 1;
                // (Daze returns an Island, which may be one it tapped)
                let returned = before.3 - g.player(P1).lands.len();
                let short = tapped_lands(&g, P1) + returned < generic as usize + pips.len();
                if open != paid || (!paid && state(&g) != before) || (paid && short) {
                    bad.push(format!("{} {tax} {k} {land}: offered {open}, paid {paid}", db().get(c).name));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {n}: {bad:#?}", bad.len());
}

#[test]
#[ignore = "adv4: a free counterspell that can't be cast has already spent its tax, open"]
fn a_refused_free_deprive_costs_no_mana() {
    let mut g = game();
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    let c = free_in_exile(&mut g, P0, "Deprive"); // no land to return
    pool(&mut g, P0, &[('C', 3)]);
    push(&mut g, P1, "Sun Titan", Ctx::default());
    person(&mut g, P0, "respond", None, "", "");
    let why = human::cast_counterspell_free(&mut g, P0, c).unwrap();
    assert!(why.is_some(), "it was refused");
    assert_eq!(pool_total(&g, P0), 3, "nothing is paid for a spell that is not cast");
}

// ================================================================== a stop against what the menu does
#[derive(Clone, Copy, Debug, PartialEq)]
enum Top {
    Tutor,
    Creature,
    Swords,
    Ability,
}

/// P0 has the card c in `zone`, `per` lands of each colour (tapped with their mana in the pool if `tapped`), and P1 has
/// something on the stack
fn stop_board(c: CardId, zone: &str, top: Top, per: usize, tax: &str, tapped: bool) -> Game {
    let mut g = game();
    g.players[0].library.retain(|&x| x != c);
    let titan = perm(&mut g, P0, "Grave Titan");
    perm(&mut g, P1, "Sun Titan");
    perm(&mut g, P1, "Rhystic Study");
    if !tax.is_empty() {
        perm(&mut g, P1, tax);
    }
    for (l, k) in [("Plains", 'W'), ("Island", 'U'), ("Swamp", 'B'), ("Mountain", 'R'), ("Forest", 'G')] {
        lands(&mut g, P0, l, per, tapped);
        if tapped {
            pool(&mut g, P0, &[(k, per as u32)]);
        }
    }
    let (plains, elves) = (card(&g, "Plains"), card(&g, "Llanowar Elves"));
    g.player_mut(P0).gy.extend([plains, plains, plains, elves]);
    match zone {
        "hand" => g.player_mut(P0).hand.push(c),
        "gy" => g.player_mut(P0).gy.insert(0, c),
        _ => {
            g.player_mut(P0).exile.push(c);
            g.player_mut(P0).free_play.push(c);
        }
    }
    g.player_mut(P0).hand.push(plains);
    match top {
        Top::Tutor => push(&mut g, P1, "Demonic Tutor", Ctx::default()),
        Top::Creature => push(&mut g, P1, "Serra Angel", Ctx::default()),
        Top::Swords => push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(titan), ..Ctx::default() }),
        Top::Ability => {
            let x = push(&mut g, P1, "Sol Ring", Ctx::default());
            let it = g.stack.last_mut().unwrap();
            (it.kind, it.zone, it.generic) = (StackKind::Ability, "ability", false);
            x
        }
    };
    g
}

/// does the menu let P0 do anything with it (some way of answering its questions)
fn menu_does(c: CardId, zone: &str, top: Top, per: usize, tax: &str) -> bool {
    (0..4).any(|policy: usize| {
        let mut g = stop_board(c, zone, top, per, tax, true);
        let mut act = Some(match zone {
            "hand" => json!({"do": "cast", "card": 0}),
            "gy" => json!({"do": "cast", "zone": "gy", "card": 0}),
            _ => json!({"do": "cast", "zone": "ex", "card": c.0}),
        });
        let mut asked = 0;
        let h = Arc::new(ScriptHuman::from_fn(move |r| {
            asked += 1;
            if asked > 60 {
                return Answer::Cancel;
            }
            if r.kind == "priority" {
                return Answer::Action(act.take().unwrap_or(json!({"do": "pass"})));
            }
            let n = r.choices.len();
            if n == 0 {
                return if policy % 2 == 0 { Answer::Yes } else { Answer::Pick(1) };
            }
            let k = if policy == 3 { n - 1 } else { policy.min(n - 1) };
            Answer::Pick(if r.choices[k] == "cancel" { 0 } else { k })
        }));
        h.set_autopass("all");
        g.humans.add(P0, h.clone());
        let state =
            |g: &Game| (g.stack_pushes, pool_total(g, P0), g.player(P0).hand.len(), g.player(P0).spells_this_turn);
        let before = state(&g);
        human::stack_priority(&mut g, P0).is_ok() && before != state(&g) && h.told_kind("invalid").is_empty()
    })
}

/// (positions, stops with nothing to do, missed stops) over the deck cards `only` keeps
fn stops(only: impl Fn(&str, &str) -> bool) -> (usize, Vec<String>, Vec<String>) {
    let (mut n, mut idle, mut missed) = (0, vec![], vec![]);
    for c in deck_cards() {
        let name = db().get(c).name.to_string();
        for zone in ["hand", "gy", "ex"].into_iter().filter(|z| only(&name, z)) {
            for top in [Top::Tutor, Top::Creature, Top::Swords, Top::Ability] {
                for (per, tax) in [(0, ""), (1, ""), (3, ""), (1, "Trinisphere")] {
                    n += 1;
                    let stop = human::can_respond(&stop_board(c, zone, top, per, tax, false), P0);
                    let does = menu_does(c, zone, top, per, tax);
                    let line = || format!("{name} ({zone}), {top:?}, {per} of each colour {tax}");
                    if stop && !does {
                        idle.push(line());
                    } else if does && !stop {
                        missed.push(line());
                    }
                }
            }
        }
    }
    (n, idle, missed)
}

/// the four causes the sweep found, each with a test of its own
fn known(name: &str, zone: &str) -> bool {
    matches!(
        (name, zone),
        ("Deflecting Swat" | "Ertai Resurrected", "ex") | ("Dismember" | "Emrakul, the Exigent Doom", "hand")
    )
}

#[test]
fn a_stop_is_given_exactly_when_the_menu_has_something_to_do() {
    let (n, idle, missed) = stops(|name, zone| !known(name, zone));
    assert!(n > 30_000, "{n} positions");
    assert!(idle.is_empty() && missed.is_empty(), "of {n}: stops for nothing {idle:#?}, missed {missed:#?}");
}

#[test]
#[ignore = "adv4: no stop for Emrakul, the Exigent Doom's {3}, exile this card from hand, open"]
fn a_stop_for_the_exigent_dooms_hand_ability() {
    let (_, _, missed) = stops(|name, zone| name == "Emrakul, the Exigent Doom" && zone == "hand");
    assert!(missed.is_empty(), "the menu runs it and there was no stop: {missed:#?}");
}

#[test]
#[ignore = "adv4: a person can't pay life for Dismember's Phyrexian mana, open"]
fn dismember_can_be_paid_with_life() {
    for mana in [vec![('U', 1)], vec![('B', 1), ('U', 1)]] {
        let mut g = game();
        let angel = perm(&mut g, P1, "Serra Angel");
        hand(&mut g, P0, &["Dismember"]);
        pool(&mut g, P0, &mana);
        push(&mut g, P1, "Demonic Tutor", Ctx::default());
        let h = person(&mut g, P0, "respond", cast_first(), "", "Serra Angel");
        human::stack_priority(&mut g, P0).unwrap();
        assert!(!g.perm(angel).on_bf, "{{1}}{{B/P}}{{B/P}} with {mana:?} and 40 life: {:?}", h.told());
    }
}

#[test]
#[ignore = "adv4: Ertai Resurrected can't be cast free from exile without a spell to counter, open"]
fn ertai_may_be_cast_free_with_nothing_to_counter() {
    let c = card(&game(), "Ertai Resurrected");
    // a creature with flash: its enters ability chooses "up to one"
    assert!(menu_does(c, "ex", Top::Ability, 0, ""));
}

// ================================================================== redirects from exile, and a spell that returns spells
#[test]
#[ignore = "adv4: a redirect cast free from exile does nothing, open"]
fn a_redirect_cast_free_from_exile_works() {
    let mut idle = vec![];
    for name in ["Deflecting Swat", "Misdirection", "Commandeer"] {
        let mut g = game();
        let mine = perm(&mut g, P0, "Grave Titan");
        let theirs = perm(&mut g, P1, "Sun Titan");
        let c = free_in_exile(&mut g, P0, name);
        let swords = hand(&mut g, P1, &["Swords to Plowshares"])[0];
        let act = json!({"do": "cast", "zone": "ex", "card": c.0});
        person(&mut g, P0, "respond", Some(act), "", "Sun Titan");
        let aimed = Ctx { target: Some(mine), ..Ctx::default() };
        cast::cast_card(&mut g, P1, swords, "hand", aimed).unwrap();
        assert!(!g.player(P0).exile.contains(&c), "{name} was cast");
        if !g.perm(mine).on_bf || g.perm(theirs).on_bf {
            idle.push(name);
        }
    }
    assert!(idle.is_empty(), "cast and spent, and Swords to Plowshares kept its target: {idle:?}");
}

#[test]
#[ignore = "adv4: Reprieve returns a permanent, not a spell, open"]
fn reprieve_returns_a_spell() {
    let mut g = game();
    let titan = perm(&mut g, P1, "Sun Titan");
    let c = hand(&mut g, P1, &["Demonic Tutor"])[0];
    hand(&mut g, P0, &["Reprieve"]);
    pool(&mut g, P0, &[('W', 3)]);
    person(&mut g, P0, "respond", cast_first(), "", "Demonic Tutor");
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    assert!(g.perm(titan).on_bf, "\"Return target spell to its owner's hand\"");
    assert_eq!(zones_of(&g, c), ["P1.hand"]);
}

// ================================================================== channel
#[test]
fn a_channel_ability_is_an_ability_on_the_stack() {
    for (name, target) in [("Otawara, Soaring City", "Sun Titan"), ("Boseiju, Who Endures", "Rhystic Study")] {
        let mut g = game();
        g.active = Some(P0);
        let m = perm(&mut g, P2, target);
        let c = hand(&mut g, P0, &[name])[0];
        hand(&mut g, P1, &["Counterspell"]);
        pool(&mut g, P1, &[('U', 2)]);
        pool(&mut g, P0, &[('G', 2), ('U', 4)]);
        push(&mut g, P2, "Demonic Tutor", Ctx::default());
        let h = person(&mut g, P1, "all", None, "", "");
        person(&mut g, P0, "respond", cast_first(), "", target);
        human::stack_priority(&mut g, P0).unwrap();
        let tops: Vec<Value> = h.asked().iter().filter_map(|r| r.data["stack"].as_array()?.first().cloned()).collect();
        assert!(tops.iter().any(|x| x["kind"] == "ability"), "{name}: P1 has priority on the ability: {tops:?}");
        assert!(!g.perm(m).on_bf, "{name} resolved");
        assert_eq!(zones_of(&g, c).iter().filter(|z| *z == "P0.gy").count(), 1, "{name} was discarded");
        assert_eq!(g.player(P0).spells_this_turn, 0, "{name}: not a cast");
    }
}

#[test]
#[ignore = "adv4: a person's Boseiju can't target an artifact token, open"]
fn boseiju_can_destroy_an_artifact_token() {
    let mut g = game();
    let types = vec!["construct", "artifact"];
    let token = zones::make_tokens(&mut g, P1, zones::Tokens { types, ..zones::Tokens::new(1, 3) }).unwrap()[0];
    let rock = perm(&mut g, P1, "Sol Ring");
    hand(&mut g, P0, &["Boseiju, Who Endures"]);
    pool(&mut g, P0, &[('G', 2)]);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    person(&mut g, P0, "respond", cast_first(), "", "Construct");
    human::stack_priority(&mut g, P0).unwrap();
    assert!(!g.perm(token).on_bf && g.perm(rock).on_bf, "the Construct was not among the targets");
}

// ================================================================== the triggers a cast is put above
/// a trigger that waits for the effect resolving now
fn waiting(p: PlayerId, name: &'static str) -> Trigger {
    let act = TrigAct::EtbOnce { p, m: PermId(0) };
    Trigger { known: true, name: Some(name), ..Trigger::new(p, None, act) }
}

/// the triggers waiting, by name
fn queue(g: &Game) -> Vec<&str> {
    g.trig_queue.iter().filter_map(|t| t.name).collect()
}

#[test]
fn the_triggers_of_an_outer_effect_wait_in_order_through_a_cast() {
    // (how P0 answers Rhystic Study's trigger or the spell: pass, a counterspell, closing the session)
    for (answer, name) in [("pass", "Demonic Tutor"), ("counter", "Demonic Tutor"), ("cancel", "Sol Ring")] {
        let mut g = game();
        perm(&mut g, P2, "Rhystic Study");
        lands(&mut g, P1, "Swamp", 4, false);
        let c = hand(&mut g, P1, &[name])[0];
        g.resolving = 1;
        g.trig_queue = vec![waiting(P1, "first"), waiting(P2, "second")];
        match answer {
            "cancel" => {
                let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Cancel));
                h.set_autopass("all");
                g.humans.add(P0, h);
            }
            _ => {
                hand(&mut g, P0, &["Counterspell"]);
                pool(&mut g, P0, &[('U', 2)]);
                person(&mut g, P0, "all", cast_first().filter(|_| answer == "counter"), name, "");
            }
        }
        let r = cast::cast_card(&mut g, P1, c, "hand", Ctx::default());
        assert_eq!(r.is_err(), answer == "cancel", "{answer}");
        assert_eq!(queue(&g), ["first", "second"], "{answer}");
        assert!(g.held_triggers.is_empty() && g.resolving == 1 && g.cur_cast.is_none(), "{answer}");
    }
}

#[test]
fn the_triggers_wait_when_the_caster_dies_in_the_middle() {
    let mut g = game();
    perm(&mut g, P2, "Rhystic Study");
    perm(&mut g, P2, "Orcish Bowmasters");
    g.player_mut(P1).life = 1;
    let c = hand(&mut g, P1, &["Sol Ring"])[0];
    g.resolving = 1;
    g.trig_queue = vec![waiting(P2, "first"), waiting(P0, "second")];
    let bolt = take(&mut g, P0, "Lightning Bolt");
    g.player_mut(P0).hand.insert(0, bolt);
    pool(&mut g, P0, &[('R', 1)]);
    person(&mut g, P0, "all", cast_first(), "", "Sephiroth (player");
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    assert!(!g.player(P1).alive, "Lightning Bolt in response");
    assert_eq!(queue(&g), ["first", "second"]);
    assert!(g.held_triggers.is_empty() && g.stack.is_empty());
}

// ================================================================== a spell taken by another player
#[test]
#[ignore = "adv4: a Demonic Consultation taken with Commandeer still exiles its caster's library, open"]
fn a_taken_consultation_leaves_its_casters_library_alone() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Demonic Consultation"])[0];
    lands(&mut g, P1, "Swamp", 1, false);
    hand(&mut g, P0, &["Commandeer"]);
    pool(&mut g, P0, &[('U', 7)]);
    person(&mut g, P0, "respond", cast_first(), "", "");
    let (theirs, mine) = (g.player(P1).library.len(), g.player(P0).library.len());
    // the Thassa's Oracle line's second step: the exile spell with Oracle's trigger on the stack
    (t6_combos_extra::ORACLE_STEPS[1].run)(&mut g, P1).unwrap();
    assert!(g.player(P1).gy.contains(&c) && g.player(P0).hand.is_empty(), "cast, and taken");
    assert!(g.player(P0).library.len() < mine, "it resolved for P0");
    assert_eq!(g.player(P1).library.len(), theirs, "it is P0's spell: P1's library stays");
}

#[test]
fn an_owners_wipe_still_reaches_their_hexproof_creature() {
    // (`apply_removal` for its own controller: hexproof does not stop it, shroud does)
    for (gear, dies) in [("Swiftfoot Boots", true), ("Lightning Greaves", false)] {
        let mut g = game();
        let m = perm(&mut g, P1, "Serra Angel");
        let e = perm(&mut g, P1, gear);
        g.perm_mut(e).attached = Some(m);
        removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
        assert_eq!(!g.perm(m).on_bf, dies, "{gear}");
    }
}
