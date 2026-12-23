//! Independent fifth review of fix-choices (the merge 1ddee71b5 and the round 1ddee71b5..5e56172f6). Oracle source:
//! code/data/scryfall_cache.json. Open defects are ignored only after observing the assertion fail.

use sim_core::ai::brain;
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, life, stack};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";
const SISAY: &str = "sisay-legends-toolbox";

#[allow(dead_code)]
#[path = "fix_shared5_table.rs"]
mod table;

/// P's main phase, empty hands, no profile limits
fn game_of(keys: &[&str], seed: u64) -> Game {
    let mut g = table_with(keys, seed, 40);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

fn ready_perm(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    g.perm_mut(m).sick = false;
    m
}

/// take every copy of these cards out of the libraries (a card is known by its name here), for `zone_of`
fn no_copies(g: &mut Game, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    for p in &mut g.players {
        p.library.retain(|x| !cs.contains(x));
    }
}

/// every zone card c is in, as "<player><zone>"
fn zone_of(g: &Game, c: CardId) -> Vec<String> {
    let mut v = vec![];
    for pl in &g.players {
        let mut add = |n: usize, z: &str| (0..n).for_each(|_| v.push(format!("{}{z}", pl.id.0)));
        add(pl.hand.iter().filter(|&&x| x == c).count(), "hand");
        add(pl.gy.iter().filter(|&&x| x == c).count(), "gy");
        add(pl.exile.iter().filter(|&&x| x == c).count(), "exile");
        add(pl.library.iter().filter(|&&x| x == c).count(), "library");
        add(pl.perms.iter().chain(&pl.lands).filter(|&&m| g.perm(m).cd == Some(c)).count(), "field");
    }
    v
}

// ------------------------------------------------------------------ 4. one card, one zone
/// what stops the spell: a permanent that counters it, a counterspell, a player lock, a split-second spell on the stack
const STOPS: [&str; 5] = ["nothing", "Jin-Gitaxias, Progress Tyrant", "Counterspell", "lock", "split second"];

fn stop(g: &mut Game, how: &str) {
    match how {
        "nothing" => {}
        "Counterspell" => {
            lands(g, R, "Island", 2, false);
            hand(g, R, &["Counterspell"]);
        }
        "lock" => {
            let st = g.turn_stamp();
            g.locks_used = true;
            g.player_mut(P).cast_locks.push(sim_core::state::CastLock {
                kind: sim_core::state::LockKind::AllSpells,
                end: sim_core::state::LockEnd::Turn(st),
            });
        }
        "split second" => {
            let c = card(g, "Angel's Grace");
            let it = stack::spell_item(g, R, c, Ctx::default(), 0.0);
            g.stack.push(it);
            g.locks_used = true;
        }
        name => {
            g.player_mut(P).spells_this_turn = 1; // (Rule of Law: the turn's one spell is spent)
            perm(g, R, name);
        }
    }
}

/// a permanent card of Q's that P plays free off Dauthi Voidwalker, Fallen Shinobi, Silent-Blade Oni or Triple Triad
fn free_play(who: &str, name: &str, how: &str, seed: u64) -> Vec<String> {
    let mut g = game_of(&[SISAY, KRAUM, "jin_gitaxias", "krenko-mono-red-goblins"], seed);
    no_copies(&mut g, &[name]);
    let c = card(&g, name);
    let src = ready_perm(&mut g, P, who);
    match who {
        "Dauthi Voidwalker" => {
            g.player_mut(Q).exile.push(c);
            g.perm_mut(src).data.set(DataKey::Void, Val::List(vec![Val::List(vec![Val::Card(c), Val::Player(Q)])]));
        }
        "Silent-Blade Oni" => g.player_mut(Q).hand.push(c),
        _ => g.player_mut(Q).library.push(c),
    }
    if who == "Triple Triad" {
        // P's own card is a land of no matter; Q's must cost less, so P's is an Eldrazi that stays in exile
        let big = card(&g, "Emrakul, the Promised End");
        g.player_mut(P).library.push(big);
    }
    if who == "Fallen Shinobi" {
        let n = g.player(Q).library.len();
        let land = card(&g, "Island");
        g.player_mut(Q).library.insert(n - 1, land);
    }
    stop(&mut g, how);
    match who {
        "Dauthi Voidwalker" => {
            let opts = brain::main_options(&mut g, P, false).unwrap();
            let Some(o) = opts.iter().find(|o| o.label.contains("Dauthi")) else { return vec!["not offered".into()] };
            sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        }
        "Triple Triad" => sim_core::impls::mine::triad_upkeep(&mut g, src, P).unwrap(),
        _ => {
            let f = g.registry.get(card(&g, who)).unwrap().combat_damage.unwrap();
            f(&mut g, src, P, src, Q, 3).unwrap();
        }
    }
    zone_of(&g, c)
}

#[test]
#[ignore = "adv6: a countered free play leaves a second copy of the card, open"]
fn a_free_played_permanent_is_in_one_zone_whatever_stops_it() {
    let mut bad = vec![];
    for who in ["Dauthi Voidwalker", "Fallen Shinobi", "Silent-Blade Oni", "Triple Triad"] {
        for name in ["Wurmcoil Engine", "Craterhoof Behemoth", "Fact or Fiction", "Power Artifact"] {
            for how in STOPS {
                for seed in 1..4 {
                    let z = free_play(who, name, how, seed);
                    if z.len() != 1 {
                        bad.push(format!("{who}, {name}, {how}, seed {seed}: {z:?}"));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of them:\n{}", bad.len(), bad.join("\n"));
}

// ------------------------------------------------------------------ 6. a cost is taxed once, and paid
/// Defense Grid out and Q answers the line on P's turn with Swords to Plowshares: {3}{W}
fn answer_under_grid(plains: usize, seed: u64) -> (usize, usize) {
    let r = &table::rows()[0];
    let i = combos::combo_index(r.line).unwrap();
    let mut g = table::build(r);
    for q in 1..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    for _ in 0..seed {
        g.rng.random();
    }
    perm(&mut g, R, "Defense Grid");
    hand(&mut g, Q, &["Swords to Plowshares"]);
    lands(&mut g, Q, "Plains", plains, false);
    let c = card(&g, "Swords to Plowshares");
    assert!(combos::ready_to_go(&g, P, i));
    combos::attempt(&mut g, P, i as i64).unwrap();
    let left = g.player(Q).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
    (g.player(Q).hand.iter().filter(|&&x| x == c).count(), left)
}

#[test]
#[ignore = "adv6: the taxed cost is taxed again, and an unpaid answer is cast, open"]
fn an_answer_to_a_combo_line_pays_its_taxed_cost_once() {
    let mut bad = vec![];
    for plains in [3, 4, 6, 7, 8] {
        for seed in 0..4 {
            let (held, left) = answer_under_grid(plains, seed);
            println!("grid, {plains} Plains, seed {seed}: in hand {held}, untapped {left}");
            let right = if held == 1 { left == plains } else { plains >= 4 && left == plains - 4 };
            if !right {
                bad.push(format!("{plains} Plains, seed {seed}: in hand {held}, untapped {left}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Wear // Tear under Defense Grid: {4}{R} for Wear
#[test]
#[ignore = "adv6: the taxed cost is taxed again, open"]
fn wear_tear_answers_a_combo_piece_at_its_taxed_cost() {
    let mut bad = vec![];
    for n in [4, 5, 7, 8, 9] {
        let mut g = game_of(&[SISAY, "aurelia-boros-extra-combats", KRAUM], 1);
        perm(&mut g, R, "Defense Grid");
        let key = perm(&mut g, P, "Basalt Monolith");
        hand(&mut g, Q, &["Wear // Tear"]);
        lands(&mut g, Q, "Mountain", n, false);
        let c = card(&g, "Wear // Tear");
        sim_core::ai::combo_interrupted(&mut g, P, "test", &[key]).unwrap();
        let held = g.player(Q).hand.contains(&c);
        let left = g.player(Q).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
        println!("wear, {n} Mountains: in hand {held}, untapped {left}");
        let right = if n < 5 { held && left == n } else { !held && left == n - 5 };
        if !right {
            bad.push(format!("{n} Mountains: in hand {held}, untapped {left}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Momentary Blink's flashback under Emet-Selch ("spells you cast from your graveyard cost {2} less"): {1}{U}
#[test]
#[ignore = "adv6: paid after the card left its zone, at another price, open"]
fn a_flashback_is_paid_at_the_price_it_was_checked_at() {
    let mut bad = vec![];
    for n in [1, 2, 3, 4, 5] {
        let mut g = game_of(&["noctis", KRAUM], 1);
        ready_perm(&mut g, P, "Emet-Selch of the Third Seat");
        let m = ready_perm(&mut g, P, "Mulldrifter");
        let c = card(&g, "Momentary Blink");
        g.player_mut(P).gy.push(c);
        lands(&mut g, P, "Island", n, false);
        sim_core::impls::mine::momentary_blink_cast(&mut g, P, m, "value").unwrap();
        let cast = !g.player(P).gy.contains(&c);
        let left = g.player(P).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
        println!("blink, {n} Islands: cast {cast}, untapped {left}");
        if (cast, left) != (n >= 2, if n >= 2 { n - 2 } else { n }) {
            bad.push(format!("{n} Islands: cast {cast}, untapped {left}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// ------------------------------------------------------------------ 2, 3. the rating of a line
const HOSERS: [&str; 14] = [
    "Platinum Angel",
    "Herald of Eternal Dawn",
    "Angel's Grace",
    "Hushbringer",
    "Elesh Norn, Mother of Machines",
    "Cursed Totem",
    "Collector Ouphe",
    "Karn, the Great Creator",
    "Solemnity",
    "Pithing Needle",
    "Phyrexian Revoker",
    "Rest in Peace",
    "Narset, Parter of Veils",
    "Opposition Agent",
];

/// permanents of the decks that are played which stop a line too and are not in the list the rating reads (those that
/// only make it dearer are left out: the caster's mana for it is not the question)
const OTHERS: [&str; 8] = [
    "Drannith Magistrate",
    "Rule of Law",
    "Deafening Silence",
    "Lavinia, Azorius Renegade",
    "Void Mirror",
    "Aven Mindcensor",
    "Phyrexian Unlife",
    "Dauthi Voidwalker",
];

fn hosed(r: &table::Row, h: Option<&str>, named: Option<&str>) -> Game {
    let mut g = table::build(r);
    for q in 1..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    let Some(h) = h else { return g };
    if h == "Angel's Grace" {
        let st = g.turn_stamp();
        g.player_mut(Q).flag_turn.insert(sim_core::sym::intern("stax_grace"), st);
        return g;
    }
    let m = perm(&mut g, Q, h);
    if let Some(n) = named {
        let c = card(&g, n);
        g.perm_mut(m).data.set(DataKey::Imprint, Val::Card(c));
    }
    g
}

fn pieces(i: usize) -> Vec<&'static str> {
    combos::all()[i].groups.iter().flat_map(|g| g.iter().copied()).collect()
}

/// p's card `name` among the pieces it holds: out, in hand or a commander
fn piece_card(g: &Game, name: &str) -> Option<(CardId, bool)> {
    let pl = g.player(P);
    let is = |c: &CardId| &*g.db.get(*c).name == name;
    let out = pl.perms.iter().chain(&pl.lands).filter_map(|&m| g.perm(m).cd).find(is);
    out.map(|c| (c, false)).or_else(|| pl.hand.iter().copied().find(is).map(|c| (c, true)))
}

fn says(g: &Game, c: CardId, i: usize) -> bool {
    let x = if g.db.get(c).xcount > 0 { Some(20) } else { Some(0) };
    combos::line_threat(g, P, c, x, i).is_some()
}

/// what nobody else knows of P is swapped: its hand but for the spell being rated goes under its library, the same
/// number of other cards comes up, and the library is turned over
fn swap_hidden(g: &mut Game, keep: Option<CardId>) {
    let pl = g.player_mut(P);
    let hand = std::mem::take(&mut pl.hand);
    let mut kept = vec![];
    let mut gone = vec![];
    for c in hand {
        if Some(c) == keep && kept.is_empty() { kept.push(c) } else { gone.push(c) }
    }
    pl.library.reverse();
    for _ in 0..gone.len() {
        let c = pl.library.pop().unwrap();
        kept.push(c);
    }
    pl.library.splice(0..0, gone);
    pl.hand.extend(kept);
}

#[test]
#[ignore = "adv6: the rating reads the caster's hand, open"]
fn a_rating_does_not_read_hidden_cards() {
    let mut bad = vec![];
    for (n, r) in table::rows().iter().enumerate() {
        let i = combos::combo_index(r.line).unwrap();
        if combos::quiet(combos::all()[i]) {
            continue;
        }
        for h in std::iter::once(None).chain(HOSERS.into_iter().map(Some)) {
            let g = hosed(r, h, None);
            for name in pieces(i) {
                let Some((c, held)) = piece_card(&g, name) else { continue };
                let mut other = g.clone();
                swap_hidden(&mut other, held.then_some(c));
                let (a, b) = (says(&g, c, i), says(&other, c, i));
                if a != b {
                    bad.push(format!("row {n} | {} | {} | {name} | {a} -> {b}", r.line, h.unwrap_or("nothing")));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of them:\n{}", bad.len(), bad.join("\n"));
}

fn engine_wins(mut g: Game, i: usize) -> bool {
    if !combos::ready_to_go(&g, P, i) {
        return false;
    }
    combos::attempt(&mut g, P, i as i64).unwrap();
    let _ = life::check_state(&mut g);
    g.winner == Some(P) || g.lattice_lock == Some(P) || (1..4).any(|q| !g.player(PlayerId(q)).alive)
}

#[test]
#[ignore = "adv6: stoppers missing from LINE_STOPPERS, open"]
fn stoppers_outside_the_list_are_rated_as_the_engine_plays_them() {
    let mut bad = vec![];
    for (n, r) in table::rows().iter().enumerate() {
        let i = combos::combo_index(r.line).unwrap();
        if combos::quiet(combos::all()[i]) {
            continue;
        }
        let base = hosed(r, None, None);
        let kills = engine_wins(base.clone(), i);
        let read: Vec<(&str, CardId)> = pieces(i)
            .into_iter()
            .filter_map(|p| piece_card(&base, p).map(|x| (p, x.0)))
            .filter(|x| says(&base, x.1, i))
            .collect();
        for h in OTHERS {
            if base.db.id(h).is_none() {
                continue;
            }
            let g = hosed(r, Some(h), None);
            let engine = if kills { engine_wins(g.clone(), i) } else { combos::ready_to_go(&g, P, i) };
            let off: Vec<&str> = read.iter().filter(|x| says(&g, x.1, i) != engine).map(|x| x.0).collect();
            if !off.is_empty() {
                bad.push(format!("row {n} | {} | {h} | engine {engine} | {}", r.line, off.join(", ")));
            }
        }
    }
    assert!(bad.is_empty(), "{} of them:\n{}", bad.len(), bad.join("\n"));
}

// ------------------------------------------------------------------ 8. Angel's Grace
/// every line run against Q with Angel's Grace in hand and {W} open: Q is still there at the end of it
#[test]
#[ignore = "adv6: no Grace before a line that wins outright, open"]
fn angels_grace_outlasts_every_line() {
    let mut bad = vec![];
    for (n, r) in table::rows().iter().enumerate() {
        let i = combos::combo_index(r.line).unwrap();
        let mut g = hosed(r, None, None);
        if !combos::ready_to_go(&g, P, i) {
            continue;
        }
        let before = engine_wins(g.clone(), i);
        hand(&mut g, Q, &["Angel's Grace"]);
        lands(&mut g, Q, "Plains", 1, false);
        combos::attempt(&mut g, P, i as i64).unwrap();
        life::check_state(&mut g).unwrap();
        let held = g.player(Q).hand.iter().any(|&c| &*g.db.get(c).name == "Angel's Grace");
        // an emptied library loses at the owner's next draw: a Grace now does not stop that
        if matches!(n, 36 | 68) {
            continue;
        }
        println!(
            "grace row {n} {} | wins without {before} | Q alive {} | winner {:?} | held {held}",
            r.line,
            g.player(Q).alive,
            g.winner
        );
        if before && (!g.player(Q).alive || g.winner == Some(P)) {
            bad.push(format!("row {n} {}: held {held}", r.line));
        }
    }
    assert!(bad.is_empty(), "{} of them:\n{}", bad.len(), bad.join("\n"));
}

/// a person holding Angel's Grace is asked before the Oracle wins, and wins time with it
#[test]
fn a_person_with_angels_grace_is_asked_before_an_outright_win() {
    let mut g = game_of(&[KRAUM, "dack-fayden-white-stax"], 1);
    lands(&mut g, Q, "Plains", 1, false);
    hand(&mut g, Q, &["Angel's Grace"]);
    let asked = Arc::new(std::sync::Mutex::new(vec![]));
    let log = asked.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        log.lock().unwrap().push(format!("{} {}", r.kind, r.prompt));
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(Q, h);
    g.player_mut(P).library.clear();
    let c = hand(&mut g, P, &["Thassa's Oracle"])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    let v = asked.lock().unwrap().clone();
    println!("{v:?} {:?}", g.winner);
    assert!(v.iter().any(|x| x.contains("combo loop")), "{v:?}");
    assert_eq!(g.winner, Some(P), "the person passed");
}

/// a Grace is spent on a lethal hit and not on one that is not lethal
#[test]
fn angels_grace_is_cast_at_a_lethal_hit_only() {
    grace_at_hits(&[(5, 4, None, false), (5, 5, None, true)]);
}

/// a seat that can't lose anyway keeps its Grace
#[test]
#[ignore = "adv6: a Grace is wasted beside Platinum Angel, open"]
fn angels_grace_is_kept_by_a_seat_that_cannot_lose() {
    grace_at_hits(&[(5, 9, Some("Platinum Angel"), false)]);
}

/// (life, hit, another permanent of Q's, is the Grace spent)
fn grace_at_hits(cases: &[(i32, i32, Option<&str>, bool)]) {
    for &(life_total, hit, other, spent) in cases {
        for damage in [true, false] {
            let mut g = game_of(&[KRAUM, "dack-fayden-white-stax"], 1);
            lands(&mut g, Q, "Plains", 2, false);
            hand(&mut g, Q, &["Angel's Grace"]);
            if let Some(o) = other {
                perm(&mut g, Q, o);
            }
            g.player_mut(Q).life = life_total;
            life::lose_life(&mut g, Q, hit, Some(P), if damage { "burn" } else { "drain" }, Some(damage)).unwrap();
            life::check_state(&mut g).unwrap();
            println!(
                "grace life {life_total} hit {hit} {other:?} damage {damage}: hand {} life {} alive {}",
                g.player(Q).hand.len(),
                g.player(Q).life,
                g.player(Q).alive
            );
            assert!(g.player(Q).alive);
            assert_eq!(g.player(Q).hand.is_empty(), spent, "life {life_total}, hit {hit}, {other:?}, damage {damage}");
            if spent {
                assert_eq!(g.player(Q).life, if damage { 1 } else { life_total - hit });
            }
        }
    }
}

// ------------------------------------------------------------------ 5. the record of the mana spent
/// Manaform Hellkite's Dragon is as big as the mana that left the lands, for every noncreature spell of every deck
#[test]
fn the_record_is_the_mana_that_left_the_lands() {
    let (mut bad, mut seen, mut done) = (vec![], std::collections::HashSet::new(), 0);
    for d in decks() {
        let base = game_of(&[&d.key, KRAUM, SISAY], 1);
        for name in &d.cards {
            let c = card(&base, name);
            let def = base.db.get(c);
            if def.land || def.creature || !seen.insert(c) {
                continue;
            }
            let mut g = game_of(&[&d.key, KRAUM, SISAY], 1);
            ready_perm(&mut g, P, "Manaform Hellkite");
            lands(&mut g, P, "Command Tower", 14, false);
            ready_perm(&mut g, Q, "Craterhoof Behemoth");
            perm(&mut g, Q, "Sphere of Resistance");
            hand(&mut g, P, &[name]);
            let open = |g: &Game| g.player(P).lands.iter().filter(|&&l| !g.perm(l).tapped).count() as i32;
            let had = open(&g);
            let opts = brain::main_options(&mut g, P, false).unwrap();
            let Some(o) = opts.into_iter().find(|o| o.label.contains(&**name) && o.act.is_some()) else { continue };
            let from: Vec<PermId> = g.player(P).perms.clone();
            sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
            let dragon: Vec<i32> = g
                .player(P)
                .perms
                .iter()
                .filter(|m| !from.contains(m))
                .filter(|&&m| g.perm(m).token && g.perm(m).data.truthy(DataKey::EndExile))
                .map(|&m| g.perm(m).tgh)
                .collect();
            let spent = had - open(&g);
            done += 1;
            // (the Dragon can die to the spell itself: a wipe, a sacrifice; and some spells untap or fetch lands)
            // Winds of Abandon's overload and Gitaxian Probe's {U} are paid as they resolve (the Probe has its own test)
            const PAID_LATE: [&str; 2] = ["Gitaxian Probe", "Winds of Abandon"];
            const LANDS_BACK: [&str; 9] = [
                "Snap",
                "Frantic Search",
                "Treachery",
                "Finale of Revelation",
                "Harrow",
                "Nature's Lore",
                "Skyshroud Claim",
                "Three Visits",
                "Spelunking",
            ];
            let other = LANDS_BACK.contains(&&**name)
                || PAID_LATE.contains(&&**name)
                || o.label.starts_with("combo")
                || **name == *"Crop Rotation";
            if !dragon.is_empty() && !other && dragon.iter().sum::<i32>() != spent {
                bad.push(format!("{name} | {} | lands {spent} | dragons {dragon:?} | {}", d.key, o.label));
            }
        }
    }
    println!("{done} spells cast");
    assert!(done > 500, "{done}");
    assert!(bad.is_empty(), "{} of them:\n{}", bad.len(), bad.join("\n"));
}

/// a permanent card played free off another player's cards is cast: what forbids the cast (Drannith Magistrate: only from
/// one's own hand; Rule of Law after a spell) keeps it where it was
#[test]
#[ignore = "adv6: free plays ignore Drannith Magistrate and Rule of Law, open"]
fn a_free_play_asks_what_forbids_the_cast() {
    let mut bad = vec![];
    for who in ["Dauthi Voidwalker", "Fallen Shinobi", "Silent-Blade Oni", "Triple Triad"] {
        for how in ["Drannith Magistrate", "Rule of Law"] {
            let z = free_play(who, "Wurmcoil Engine", how, 1);
            if z.iter().any(|x| x == "0field") {
                bad.push(format!("{who} under {how}: {z:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// an instant or sorcery that a lock keeps from being cast stays the other player's card
#[test]
#[ignore = "adv6: a spell that could not be cast stays in the wrong hand, open"]
fn a_spell_that_could_not_be_cast_free_is_not_kept() {
    let mut bad = vec![];
    for who in ["Dauthi Voidwalker", "Fallen Shinobi", "Silent-Blade Oni", "Triple Triad"] {
        for how in ["lock", "split second"] {
            let z = free_play(who, "Fact or Fiction", how, 1);
            if z.iter().any(|x| x.starts_with('0')) {
                bad.push(format!("{who} under a {how}: {z:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// every deck's own lines, every other part of the line out, a card that stops lines out: the rating of the last part is
/// one number whatever the caster's hand and library hold
#[test]
#[ignore = "adv6: the rating reads the caster's hand in two real decks, open"]
fn a_real_decks_rating_does_not_read_its_hand() {
    let mut bad = vec![];
    let (mut cells, mut rated) = (0, 0);
    for d in decks() {
        let base = game_of(&[&d.key, "dack-fayden-white-stax", KRAUM], 1);
        for i in combos::deck_combos(&base, P) {
            let cmb = combos::all()[i];
            if combos::quiet(cmb) {
                continue;
            }
            for last in 0..cmb.groups.len() {
                let of = |grp: &[&str]| {
                    base.player(P)
                        .deck_names
                        .iter()
                        .copied()
                        .chain(base.player(P).commanders())
                        .find(|&c| grp.contains(&&*base.db.get(c).name))
                };
                let Some(c) = of(cmb.groups[last]) else { continue };
                for h in HOSERS.into_iter().filter(|h| *h != "Angel's Grace" && *h != "Phyrexian Revoker") {
                    let mut ratings: Vec<(u64, f64)> = vec![];
                    for seed in 1..7 {
                        let mut g = game_of(&[&d.key, "dack-fayden-white-stax", KRAUM], seed);
                        lands(&mut g, P, "Command Tower", 7, false);
                        for (k, grp) in cmb.groups.iter().enumerate() {
                            let Some(x) = of(grp).filter(|_| k != last) else { continue };
                            if g.db.get(x).perm {
                                let n = g.db.get(x).name.to_string();
                                ready_perm(&mut g, P, &n);
                            }
                        }
                        perm(&mut g, R, h);
                        let pl = g.player_mut(P);
                        for _ in 0..6 {
                            let x = pl.library.pop().unwrap();
                            pl.hand.push(x);
                        }
                        let ctx = Ctx { x: 2, ..Ctx::default() };
                        let it = stack::spell_item(&mut g, P, c, ctx, 1.0);
                        g.stack.push(it.clone());
                        ratings.push((seed, stack::danger_to(&g, Q, &it)));
                    }
                    cells += 1;
                    rated += usize::from(ratings[0].1 >= 7.0);
                    if ratings.iter().any(|x| x.1 != ratings[0].1) {
                        let v: Vec<String> = ratings.iter().map(|x| format!("{:.1}", x.1)).collect();
                        bad.push(format!("{} | {} | {} | {h} | {}", d.key, cmb.name, base.db.get(c).name, v.join(" ")));
                    }
                }
            }
        }
    }
    println!("{cells} cells, {rated} rated 7 or more");
    assert!(rated > 0);
    assert!(bad.is_empty(), "{} of {cells}:\n{}", bad.len(), bad.join("\n"));
}

/// Disrupting Shoal reads the mana value of the spell on the stack: X counted, and of the half that was cast
#[test]
#[ignore = "adv6: Disrupting Shoal reads the printed mana value, open"]
fn disrupting_shoal_reads_the_mana_value_on_the_stack() {
    let mut bad = vec![];
    for (name, ctx, mv) in [
        ("Walking Ballista", Ctx { x: 2, ..Ctx::default() }, 4),
        ("Finale of Devastation", Ctx { x: 3, ..Ctx::default() }, 5),
        ("Wear // Tear", Ctx { mv: Some(2), ..Ctx::default() }, 2),
        ("Counterspell", Ctx::default(), 2),
    ] {
        let mut g = game_of(&[SISAY, KRAUM], 1);
        let c = card(&g, name);
        let it = stack::spell_item(&mut g, P, c, ctx, 1.0);
        g.stack.push(it);
        assert_eq!(cast::spell_mv(&g, c), mv, "{name}");
        if !sim_core::impls::t6_counters::shoal_counters(&g, c, mv) {
            bad.push(format!("{name}, mana value {mv} on the stack"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Gitaxian Probe paid with {U}: a coloured mana was spent on it (Void Mirror, Lavinia, Vexing Bauble let it be)
#[test]
#[ignore = "adv6: the Probe is paid for as it resolves, open"]
fn a_probe_paid_with_blue_mana_is_a_spell_with_mana_spent() {
    let mut g = game_of(&["rograkh-silas-turbo-breach", KRAUM], 1);
    perm(&mut g, Q, "Void Mirror");
    lands(&mut g, P, "Island", 5, false);
    let c = hand(&mut g, P, &["Gitaxian Probe"])[0];
    let n = g.player(P).library.len();
    let life_was = g.player(P).life;
    brain::do_cast(&mut g, P, c, None).unwrap();
    let left = g.player(P).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
    assert_eq!(
        (g.player(P).library.len(), g.player(P).life, left),
        (n - 1, life_was, 4),
        "five Islands open: {{U}} is paid, so Void Mirror does not counter it"
    );
}

// ------------------------------------------------------------------ 3. the X of the spell being rated
/// a card that stops lines but not this one changes nothing: a Walking Ballista cast for X = 0 dies as it enters, with a
/// Narset out as without
#[test]
#[ignore = "adv6: the X is not read once a stopper is out, open"]
fn a_ballista_for_zero_is_no_win_beside_a_stopper_of_other_lines() {
    let i = combos::combo_index("Heliod, Sun-Crowned + Walking").unwrap();
    let rate = |h: Option<&str>, x: i32| {
        let mut g = game_of(&["heliod-mono-white-stax", KRAUM], 1);
        ready_perm(&mut g, P, "Heliod, Sun-Crowned");
        lands(&mut g, P, "Plains", 8, false);
        if let Some(h) = h {
            perm(&mut g, Q, h);
        }
        let c = card(&g, "Walking Ballista");
        combos::line_threat(&g, P, c, Some(x), i).map(|t| t.0)
    };
    println!(
        "X 2: {:?}, Narset {:?}; X 0: {:?}, Narset {:?}",
        rate(None, 2),
        rate(Some("Narset, Parter of Veils"), 2),
        rate(None, 0),
        rate(Some("Narset, Parter of Veils"), 0)
    );
    assert!(rate(None, 2).is_some() && rate(None, 0).is_none());
    assert_eq!(rate(Some("Narset, Parter of Veils"), 2), rate(None, 2));
    assert_eq!(rate(Some("Narset, Parter of Veils"), 0), None);
}
