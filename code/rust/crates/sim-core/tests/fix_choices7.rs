//! Repairs for the fifth review of the card choices (adv_fix_choices6.rs). Oracle source:
//! code/data/scryfall_cache.json.

use sim_core::ai::brain;
use sim_core::engine::{control, mana};
use sim_core::ids::{CardId, PlayerId};
use sim_core::impls::combos;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;

use sim_core::engine::cast::{self, CastOutcome};
use sim_core::engine::stack;
use sim_core::state::{CastLock, Ctx, LockEnd, LockKind};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const SISAY: &str = "sisay-legends-toolbox";
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";

fn game_of(keys: &[&str], seed: u64) -> Game {
    let mut g = table_with(keys, seed, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

// ------------------------------------------------------------------ speed: the name-to-lines table
/// the gate `plan_lines` and `offer` used: does any piece name of the line sit in p's hand or on p's battlefield
fn old_gate(g: &Game, p: PlayerId, i: usize) -> bool {
    let pl = g.player(p);
    let out = pl.perms.iter().filter(|&&m| !g.perm(m).phased).filter_map(|&m| g.perm(m).cd);
    let held: Vec<&str> = pl.hand.iter().copied().chain(out).map(|c| &*g.db.get(c).name).collect();
    combos::all()[i].groups.iter().any(|grp| grp.iter().any(|n| held.contains(n)))
}

/// on every deck, over boards holding random halves of its lines' pieces, the table offers what the old test offered
#[test]
fn the_piece_table_gates_the_lines_as_the_name_test_did() {
    let (mut boards, mut touched, mut offered) = (0, 0, 0);
    for d in decks() {
        for seed in 1..9u64 {
            let mut g = game_of(&[&d.key, KRAUM], seed);
            for i in combos::deck_combos(&g, P) {
                for grp in combos::all()[i].groups {
                    for name in grp.iter().filter(|n| d.cards.iter().any(|c| &**c == **n)) {
                        let c = card(&g, name);
                        match g.rng.below(seed.min(5) + 3) {
                            0 => {
                                hand(&mut g, P, &[name]);
                            }
                            1..=4 if g.db.get(c).perm => {
                                let m = perm(&mut g, P, name);
                                g.perm_mut(m).sick = false;
                                g.perm_mut(m).phased = g.rng.below(8) == 0;
                            }
                            _ => {}
                        }
                    }
                }
            }
            lands(&mut g, P, "Command Tower", 12, false);
            let t = combos::touched_lines(&g, P);
            for (i, &x) in t.iter().enumerate() {
                assert_eq!(x, old_gate(&g, P, i), "{} seed {seed}, {}", d.key, combos::all()[i].name);
                touched += usize::from(x);
            }
            for (i, _) in combos::plan_lines(&g, P, false) {
                let c = combos::all()[i];
                assert!(old_gate(&g, P, i) || !c.steps.is_empty() && (c.ready)(&g, P).0, "{} {}", d.key, c.name);
                offered += 1;
            }
            boards += 1;
        }
    }
    assert!(boards > 400 && touched > 400 && offered > 30, "{boards} {touched} {offered}");
}

// ------------------------------------------------------------------ A: a final cost and a printed one
/// `Cost::stated` and `Cost::parts` are for tests: card code takes a cost from the pipeline and hands it back whole
#[test]
fn no_source_file_makes_or_splits_a_cost_of_its_own() {
    let mut todo = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
    let (mut files, mut bad) = (0, vec![]);
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).unwrap() {
            let f = e.unwrap().path();
            if f.is_dir() {
                todo.push(f);
            } else if f.extension().is_some_and(|x| x == "rs")
                && !f.ends_with("engine/cost.rs")
                && !f.ends_with("testkit.rs")
            {
                files += 1;
                let text = std::fs::read_to_string(&f).unwrap();
                if text.contains("Cost::stated") || text.contains(".parts()") {
                    bad.push(f.display().to_string());
                }
            }
        }
    }
    assert!(files > 100 && bad.is_empty(), "{files} {bad:?}");
}

/// the taxes and reducer of the price tests, each with its controller: what Q's spell then costs more (or less)
const PRICE_CHANGERS: [&[(PlayerId, &str)]; 7] = [
    &[],
    &[(R, "Defense Grid")],
    &[(R, "Thorn of Amethyst")],
    &[(R, "Trinisphere")],
    &[(R, "Grand Arbiter Augustin IV")],
    &[(Q, "Pearl Medallion"), (Q, "Ruby Medallion")],
    &[(Q, "Pearl Medallion"), (Q, "Ruby Medallion"), (R, "Defense Grid"), (R, "Thorn of Amethyst")],
];

/// Q answers on P's turn with `answer` and `n` of `land` untapped, under `changers`: every answer is cast exactly when
/// `n` reaches `price`, and then exactly `price` mana leaves
fn answers_at(
    answer: &str,
    land: &str,
    changers: &[(PlayerId, &str)],
    price: usize,
    run: &dyn Fn(&mut Game, CardId),
    make: &dyn Fn() -> Game,
    bad: &mut Vec<String>,
) {
    for n in 0..=price + 4 {
        let mut g = make();
        for &(who, name) in changers {
            perm(&mut g, who, name);
        }
        for q in 1..g.players.len() {
            g.players[q].hand.clear();
        }
        let c = hand(&mut g, Q, &[answer])[0];
        lands(&mut g, Q, land, n, false);
        // (a split card is priced as the half cast: in the hand the card has both halves' colours, CR 709.4)
        let spell = if answer == "Wear // Tear" { sim_core::impls::faces::face(&g, "Wear") } else { c };
        assert_eq!(mana::cost_of(&g, Q, spell).total() as usize, price, "{answer} under {changers:?}");
        run(&mut g, c);
        let held = g.player(Q).hand.contains(&c);
        let left = g.player(Q).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
        let right = if n < price { held && left == n } else { !held && left == n - price };
        if !right {
            bad.push(format!(
                "{answer} under {changers:?}, {n} {land}: in hand {held}, untapped {left} (price {price})"
            ));
        }
    }
}

#[test]
fn an_ai_answer_to_a_combo_pays_the_taxed_price_once() {
    let mut bad = vec![];
    // Swords to Plowshares {W}; Wear {1}{R}
    let swords = [1, 4, 2, 3, 2, 1, 4];
    let wear = [2, 5, 3, 3, 3, 1, 5];
    for (k, changers) in PRICE_CHANGERS.into_iter().enumerate() {
        for (answer, land, price) in
            [("Swords to Plowshares", "Plains", swords[k]), ("Wear // Tear", "Mountain", wear[k])]
        {
            let make = || game_of(&[SISAY, "aurelia-boros-extra-combats", KRAUM], 1);
            let run = |g: &mut Game, _c: CardId| {
                let key =
                    perm(g, P, if answer == "Wear // Tear" { "Basalt Monolith" } else { "Kinnan, Bonder Prodigy" });
                sim_core::ai::combo_interrupted(g, P, "test", &[key]).unwrap();
            };
            answers_at(answer, land, changers, price, &run, &make, &mut bad);
        }
    }
    assert!(bad.is_empty(), "{} of them:\n{}", bad.len(), bad.join("\n"));
}

// ------------------------------------------------------------------ one card, one zone
/// every zone card c is in
fn zones_of(g: &Game, c: CardId) -> Vec<String> {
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

/// what meets the cast: nothing, something that counters it, something that forbids it, a tax nobody can pay
const MEETS: [&str; 9] = [
    "nothing",
    "Jin-Gitaxias, Progress Tyrant",
    "Vexing Bauble",
    "Counterspell",
    "lock",
    "split second",
    "Drannith Magistrate",
    "Rule of Law",
    "Defense Grid",
];

/// P has cast a spell this turn, as the engine records one
fn spend_the_turns_spell(g: &mut Game) {
    let (st, c) = (g.turn_stamp(), card(g, "Counterspell"));
    g.player_mut(P).spells_this_turn = 1;
    g.player_mut(P).turn_casts = Some((st, vec![c]));
}

fn meet(g: &mut Game, how: &str) {
    match how {
        "nothing" => {}
        "Counterspell" => {
            lands(g, R, "Island", 2, false);
            hand(g, R, &["Counterspell"]);
        }
        "lock" => {
            let st = g.turn_stamp();
            g.locks_used = true;
            g.player_mut(P).cast_locks.push(CastLock { kind: LockKind::AllSpells, end: LockEnd::Turn(st) });
        }
        "split second" => {
            let c = card(g, "Angel's Grace");
            let it = stack::spell_item(g, R, c, Ctx::default(), 0.0);
            g.stack.push(it);
            g.locks_used = true;
        }
        "Defense Grid" => {
            g.active = Some(R); // P has no land to pay {3} with on another seat's turn
            perm(g, R, how);
        }
        name => {
            spend_the_turns_spell(g);
            perm(g, R, name);
        }
    }
}

/// after a free play (from the hand, another player's exile, the graveyard, or held by the effect), whatever meets it,
/// the card is in exactly one zone, and a card that was not cast is where it was
#[test]
fn after_any_free_play_the_card_is_in_one_zone() {
    let mut bad = vec![];
    let (mut cast, mut not) = (0, 0);
    for name in ["Wurmcoil Engine", "Craterhoof Behemoth", "Fact or Fiction", "Power Artifact", "Swords to Plowshares"]
    {
        for from in ["hand", "exile", "mgy", "held"] {
            for how in MEETS {
                for seed in 1..3 {
                    let mut g = game_of(&[SISAY, KRAUM, "jin_gitaxias_retired", "krenko-mono-red-goblins"], seed);
                    let c = card(&g, name);
                    for p in &mut g.players {
                        p.library.retain(|&x| x != c);
                    }
                    perm(&mut g, Q, "Sol Ring"); // a host for the Aura, a creature for the removal
                    perm(&mut g, Q, "Llanowar Elves");
                    let owner = if from == "exile" || from == "held" { Q } else { P };
                    match from {
                        "hand" => g.player_mut(P).hand.push(c),
                        "exile" => g.player_mut(Q).exile.push(c),
                        "mgy" => g.player_mut(P).gy.push(c),
                        _ => {}
                    }
                    meet(&mut g, how);
                    let was = zones_of(&g, c);
                    let zone = match from {
                        "held" => "exile",
                        z => z,
                    };
                    let ctx = cast::spell_targets(&g, P, c, None);
                    let went = if !cast::pay_free(&mut g, P, c, zone).unwrap().ok() {
                        CastOutcome::NotCast
                    } else if from == "held" {
                        sim_core::testkit::parts::cast_held(&mut g, P, c, owner, ctx).unwrap()
                    } else {
                        let ctx = Ctx { owner: (owner != P).then_some(owner), ..ctx };
                        cast::cast_outcome(&mut g, P, c, sim_core::sym::intern(zone), ctx).unwrap()
                    };
                    let z = zones_of(&g, c);
                    let right = if went.was_cast() {
                        cast += 1;
                        z.len() == 1
                    } else {
                        not += 1;
                        z == was
                    };
                    if !right {
                        bad.push(format!("{name} from {from}, {how}, seed {seed}: {went:?} {was:?} -> {z:?}"));
                    }
                }
            }
        }
    }
    assert!(cast > 50 && not > 50, "cast {cast}, not cast {not}");
    assert!(bad.is_empty(), "{} of them:\n{}", bad.len(), bad.join("\n"));
}

/// a Spirit Guide cast as a creature is not paid for by exiling itself: the card would leave the hand in the payment
#[test]
fn a_spirit_guide_is_no_mana_for_itself() {
    for n in [1, 2, 3] {
        let mut g = game_of(&[SISAY, KRAUM], 1);
        lands(&mut g, P, "Mountain", n, false);
        let c = hand(&mut g, P, &["Simian Spirit Guide"])[0];
        let cost = mana::cost_of(&g, P, c);
        assert_eq!(mana::can_pay_spell(&g, P, c, &cost, false), n >= 3, "{n} Mountains");
        let paid = mana::pay_spell(&mut g, P, c, &cost, false).unwrap().ok();
        assert_eq!((paid, g.player(P).hand.contains(&c)), (n >= 3, true), "{n} Mountains");
    }
}

// ------------------------------------------------------------------ L: what was spent belongs to the spell
/// P casts Freestrider Commando for no mana; Q counters it; P's Mystic Snake, paid for, counters that and enters first.
/// The Commando then enters as a spell no mana was spent on, with its two counters
#[test]
fn a_creature_entering_in_response_does_not_change_what_was_spent_on_the_spell() {
    let mut seen = false;
    for seed in 1..12u64 {
        let mut g = game_of(&[SISAY, KRAUM], seed);
        hand(&mut g, P, &["Mystic Snake"]);
        hand(&mut g, Q, &["Counterspell"]);
        lands(&mut g, P, "Tropical Island", 4, false);
        lands(&mut g, Q, "Island", 2, false);
        let x = card(&g, "Freestrider Commando");
        cast::clear_mana_record(&mut g);
        let through = sim_core::engine::stack::cast_begin(
            &mut g,
            P,
            x,
            sim_core::sym::intern("hand"),
            Ctx::default(),
            10.0,
            vec![],
        )
        .unwrap();
        if sim_core::engine::stack::cast_finish(&mut g, P, through).unwrap().is_none() {
            continue;
        }
        let snake = g.player(P).perms.iter().any(|&m| name(&g, m) == "Mystic Snake");
        sim_core::engine::zones::enter(
            &mut g,
            P,
            x,
            sim_core::engine::zones::Enter { was_cast: true, ..Default::default() },
        )
        .unwrap();
        let m = *g.player(P).perms.iter().find(|&&m| name(&g, m) == "Freestrider Commando").unwrap();
        assert_eq!(g.perm(m).plus, 2, "seed {seed}, after Snake {snake}");
        seen |= snake;
    }
    assert!(seen, "no seed had the counter war");
}

fn name(g: &Game, m: sim_core::ids::PermId) -> String {
    g.perm(m).cd.map_or(String::new(), |c| g.db.get(c).name.to_string())
}

// ------------------------------------------------------------------ the DRAWS table
/// does Laboratory Maniac, cast into an empty library, read as a win with `name` out and `set` done to the board?
fn maniac_wins_with(name: &str, set: impl Fn(&mut Game, sim_core::ids::PermId)) -> bool {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    g.player_mut(P).library.clear();
    let m = perm(&mut g, P, name);
    g.perm_mut(m).sick = false;
    set(&mut g, m);
    let c = card(&g, "Laboratory Maniac");
    cast::spell_imp(&g, P, c, &Ctx::default()).0 >= cast::WIN_IMP
}

#[test]
fn a_draw_ability_costs_and_asks_what_its_text_says() {
    use sim_core::state::{DataKey, Val};
    let lands_of = |n: usize| {
        move |g: &mut Game, _: sim_core::ids::PermId| {
            lands(g, P, "Command Tower", n, false);
        }
    };
    // Diary of Dreams: {5} less one for each page counter
    assert!(!maniac_wins_with("Diary of Dreams", lands_of(4)));
    assert!(maniac_wins_with("Diary of Dreams", |g, m| {
        lands(g, P, "Command Tower", 2, false);
        g.perm_mut(m).data.set(DataKey::Counters, Val::Int(3));
    }));
    // War Room: life equal to the colours of the commander's identity
    let war_room = |life: i32| {
        move |g: &mut Game, _: sim_core::ids::PermId| {
            lands(g, P, "Command Tower", 3, false);
            g.player_mut(P).life = life;
        }
    };
    let colours = game_of(&[KRAUM, SISAY], 1).player(P).ident.count() as i32;
    assert!(colours > 2);
    assert!(!maniac_wins_with("War Room", war_room(colours)));
    assert!(maniac_wins_with("War Room", war_room(colours + 1)));
    // Skullport Merchant: another creature or a Treasure
    assert!(!maniac_wins_with("Skullport Merchant", |g, _| {
        lands(g, P, "Command Tower", 2, false);
        g.player_mut(P).treasures = 0; // (the one it made as it entered)
    }));
    assert!(maniac_wins_with("Skullport Merchant", |g, _| {
        lands(g, P, "Command Tower", 2, false);
        g.player_mut(P).treasures = 1;
    }));
    // Commissar Severina Raine: {2} and another creature
    assert!(!maniac_wins_with("Commissar Severina Raine", lands_of(2)));
    assert!(maniac_wins_with("Commissar Severina Raine", |g, _| {
        lands(g, P, "Command Tower", 2, false);
        perm(g, P, "Birds of Paradise");
    }));
    // Cryptbreaker: three untapped Zombies, itself one of them
    let zombies = |n: usize| {
        move |g: &mut Game, _: sim_core::ids::PermId| {
            for _ in 0..n {
                sim_core::engine::zones::make_tokens(
                    g,
                    P,
                    sim_core::engine::zones::Tokens {
                        types: vec!["zombie"],
                        ..sim_core::engine::zones::Tokens::new(1, 2)
                    },
                )
                .unwrap();
            }
        }
    };
    assert!(!maniac_wins_with("Cryptbreaker", zombies(1)));
    assert!(maniac_wins_with("Cryptbreaker", zombies(2)));
    // Black Panther: {3} and a +1/+1 counter on a land to move
    assert!(!maniac_wins_with("Black Panther, Wakandan King", lands_of(3)));
    assert!(maniac_wins_with("Black Panther, Wakandan King", |g, _| {
        lands(g, P, "Command Tower", 3, false);
        let l = g.player(P).lands[0];
        g.perm_mut(l).plus = 1;
    }));
}

// ------------------------------------------------------------------ C: a rating reads public information only
/// for every line of every deck and each of its pieces, on open and hosed boards: dealing the caster's hidden cards
/// (hand and library) again changes neither the line's rating nor the spell's
#[test]
fn no_rating_reads_the_casters_hidden_cards() {
    let hosers = [None, Some("Cursed Totem"), Some("Solemnity"), Some("Rule of Law"), Some("Drannith Magistrate")];
    let (mut asked, mut rated) = (0, 0);
    for d in decks() {
        let base = game_of(&[&d.key, KRAUM], 1);
        for i in combos::deck_combos(&base, P) {
            let groups = combos::all()[i].groups;
            let pieces: Vec<&str> = groups
                .iter()
                .filter_map(|grp| grp.iter().copied().find(|n| d.cards.iter().any(|c| &**c == *n)))
                .collect();
            for (k, &name) in pieces.iter().enumerate() {
                for (h, hoser) in hosers.iter().enumerate() {
                    let mut g = game_of(&[&d.key, KRAUM], (k + h) as u64);
                    for (j, &other) in pieces.iter().enumerate() {
                        let id = card(&g, other);
                        if j != k && g.db.get(id).perm {
                            let m = perm(&mut g, P, other);
                            if g.perm(m).on_bf {
                                g.perm_mut(m).sick = false;
                            }
                        }
                    }
                    lands(&mut g, P, "Command Tower", 12, false);
                    if let Some(x) = hoser {
                        perm(&mut g, Q, x);
                    }
                    let c = card(&g, name);
                    if let Some(at) = g.player(P).library.iter().position(|&y| y == c) {
                        g.player_mut(P).library.remove(at);
                    }
                    g.player_mut(P).hand.clear();
                    g.player_mut(P).hand.push(c);
                    let ctx = Ctx { x: 3, ..Ctx::default() };
                    let mut first = None;
                    for deal in 0..6 {
                        let mut pool: Vec<CardId> = g.player(P).library.clone();
                        pool.extend(g.player(P).hand.iter().copied().filter(|&y| y != c));
                        for n in (1..pool.len()).rev() {
                            pool.swap(n, g.rng.below(n as u64 + 1) as usize);
                        }
                        // the first deals: the payoffs on top, then at the bottom
                        if deal < 2 {
                            let pay = |y: &CardId| {
                                ["Thassa's Oracle", "Walking Ballista", "Finale of Devastation"]
                                    .contains(&&*g.db.get(*y).name)
                            };
                            pool.sort_by_key(|y| pay(y) == (deal == 0));
                        }
                        let hand = pool.split_off(pool.len().saturating_sub(6));
                        let pl = g.player_mut(P);
                        pl.library = pool;
                        pl.hand.clear();
                        pl.hand.extend(hand);
                        pl.hand.push(c);
                        let now = (combos::line_threat(&g, P, c, Some(3), i), cast::spell_imp(&g, P, c, &ctx));
                        rated += usize::from(now.0.is_some());
                        match &first {
                            None => first = Some(now),
                            Some(f) => assert_eq!(
                                f,
                                &now,
                                "{} {}: {name} beside {hoser:?}, deal {deal}",
                                d.key,
                                combos::all()[i].name
                            ),
                        }
                        asked += 1;
                    }
                }
            }
        }
    }
    assert!(asked > 3000 && rated > 500, "{asked} {rated}");
}

// ------------------------------------------------------------------ item 11: stoppers on the board in other ways
#[allow(dead_code)]
#[path = "fix_shared5_table.rs"]
mod table;

const STOPPERS: [&str; 10] = [
    "Platinum Angel",
    "Hushbringer",
    "Elesh Norn, Mother of Machines",
    "Cursed Totem",
    "Solemnity",
    "Rest in Peace",
    "Narset, Parter of Veils",
    "Rule of Law",
    "Drannith Magistrate",
    "Opposition Agent",
];

/// how a stopper sits on the board
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sits {
    Works,
    PhasedOut,
    Neutered,
}

/// row r's board (the other seats' hands empty) with the stoppers `on`: (card, seat, how it sits)
fn row_with(r: &table::Row, on: &[(&str, PlayerId, Sits)]) -> Game {
    let mut g = table::build(r);
    for q in 1..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    for &(name, q, sits) in on {
        let c = card(&g, name);
        for pl in &mut g.players {
            pl.library.retain(|&x| x != c);
        }
        let was: Vec<_> = g.players.iter().map(|pl| (pl.gy.clone(), pl.exile.clone())).collect();
        let m = perm(&mut g, q, name);
        // (one that cannot work was never there as it entered: what Rest in Peace exiled is put back)
        if sits != Sits::Works {
            for (pl, (gy, exile)) in g.players.iter_mut().zip(was) {
                pl.gy = gy;
                pl.exile = exile;
            }
        }
        g.perm_mut(m).phased = sits == Sits::PhasedOut;
        g.perm_mut(m).neutered = sits == Sits::Neutered;
    }
    g
}

fn engine_takes(mut g: Game, i: usize, kills: bool) -> bool {
    if !combos::ready_to_go(&g, P, i) {
        return false;
    }
    if !kills {
        return true;
    }
    combos::attempt(&mut g, P, i as i64).unwrap();
    let _ = sim_core::engine::life::check_state(&mut g);
    g.winner == Some(P) || g.lattice_lock == Some(P) || (1..4).any(|q| !g.player(PlayerId(q)).alive)
}

/// for each piece of line i that P holds (out, in hand, the commander): is it rated a line piece?
fn read_by(g: &Game, i: usize) -> Vec<(&'static str, bool)> {
    let mut v = vec![];
    for name in combos::all()[i].groups.iter().flat_map(|g| g.iter().copied()) {
        let pl = g.player(P);
        let out = pl.perms.iter().chain(&pl.lands).filter_map(|&m| g.perm(m).cd);
        let Some(c) = out.chain(pl.hand.iter().copied()).chain(pl.commanders()).find(|&c| &*g.db.get(c).name == name)
        else {
            continue;
        };
        let x = if g.db.get(c).xcount > 0 { Some(20) } else { Some(0) };
        v.push((name, combos::line_threat(g, P, c, x, i).is_some()));
    }
    v
}

/// every row of the sweep table (not the quiet lines), each case of `cases`: the pieces the rating reads with nothing
/// out are rated as the engine plays the line. `same_as_nothing`: the stoppers cannot work, so the rating is as with none
fn sweep(cases: &[Vec<(&str, PlayerId, Sits)>]) {
    let (mut bad, mut checked) = (vec![], 0);
    for (n, r) in table::rows().iter().enumerate() {
        let i = combos::combo_index(r.line).unwrap();
        if combos::quiet(combos::all()[i]) {
            continue;
        }
        let kills = engine_takes(row_with(r, &[]), i, true);
        let base = read_by(&row_with(r, &[]), i);
        let read: Vec<&str> = base.iter().filter(|x| x.1).map(|x| x.0).collect();
        // p's permanents besides the stoppers (a stopper entering may set off the board's own Cloudstone Curio: that is
        // another board, not this case)
        let others = |g: &Game, case: &[(&str, PlayerId, Sits)]| {
            let mut v: Vec<&str> = g.player(P).perms.iter().map(|&m| g.perm(m).name).collect();
            v.retain(|n| !case.iter().any(|x| x.0 == *n));
            v
        };
        for case in cases {
            let g = row_with(r, case);
            if others(&g, case) != others(&row_with(r, &[]), case) {
                continue;
            }
            let engine = engine_takes(g, i, kills);
            let says = read_by(&row_with(r, case), i);
            checked += 1;
            let off: Vec<&str> = says.iter().filter(|x| read.contains(&x.0) && x.1 != engine).map(|x| x.0).collect();
            if !off.is_empty() {
                bad.push(format!("row {n:2} | {} | {case:?} | engine {engine} | off for {off:?}", r.line));
            }
        }
    }
    assert!(checked > 100);
    assert!(bad.is_empty(), "{} of {checked}:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn a_stopper_of_the_casters_own_is_rated_as_the_engine_plays_it() {
    let cases: Vec<_> = STOPPERS.iter().map(|&s| vec![(s, P, Sits::Works)]).collect();
    sweep(&cases);
}

#[test]
fn two_stoppers_at_once_are_rated_as_the_engine_plays_them() {
    let cases: Vec<_> = (0..STOPPERS.len())
        .map(|k| {
            let other = STOPPERS[(k + 3) % STOPPERS.len()];
            vec![(STOPPERS[k], Q, Sits::Works), (other, R, Sits::Works)]
        })
        .collect();
    sweep(&cases);
}

#[test]
fn a_phased_or_neutered_stopper_is_rated_as_the_engine_plays_it() {
    let cases: Vec<_> =
        STOPPERS.iter().flat_map(|&s| [vec![(s, Q, Sits::PhasedOut)], vec![(s, Q, Sits::Neutered)]]).collect();
    sweep(&cases);
}

/// and a trigger that waits keeps the record of the spell it is about: Satoru's draw for a creature cast with no mana,
/// resolving after another spell was paid for
#[test]
fn a_waiting_enters_trigger_keeps_what_was_spent_on_its_creature() {
    let mut g = game_of(&[SISAY, KRAUM], 1);
    perm(&mut g, P, "Satoru, the Infiltrator");
    let x = card(&g, "Llanowar Elves");
    g.resolving += 1;
    (g.entering_spent, g.entering_colored) = (0, false);
    let how = sim_core::engine::zones::Enter { was_cast: true, ..Default::default() };
    sim_core::engine::zones::enter(&mut g, P, x, how).unwrap();
    g.resolving -= 1;
    (g.entering_spent, g.entering_colored) = (3, true); // the next spell's
    let before = g.player(P).hand.len();
    stack::flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(P).hand.len(), before + 1);
}

/// a spell on the stack is probed with what was paid for it back: with one Sea tapped for Demonic Consultation, the
/// Oracle still to be cast is stopped by Rule of Law and by nothing else
#[test]
fn a_spell_on_the_stack_is_probed_with_its_mana_back() {
    let r = row_of("Thassa's Oracle + Demonic");
    let i = combos::combo_index(r.line).unwrap();
    let rated = |stopper: Option<&str>| {
        let mut g = table::build(&r);
        for q in 1..4 {
            g.player_mut(PlayerId(q)).hand.clear();
        }
        if let Some(s) = stopper {
            perm(&mut g, Q, s);
        }
        let c = card(&g, "Demonic Consultation");
        g.player_mut(P).hand.retain(|&x| x != c);
        let m = g.player(P).lands[0];
        g.perm_mut(m).tapped = true;
        let it = stack::spell_item(&mut g, P, c, Ctx::default(), 0.0);
        g.stack.push(it);
        combos::line_threat(&g, P, c, Some(0), i).map(|x| x.0)
    };
    // (the Oracle in hand is hidden: the line may go on from here)
    assert_eq!(rated(None), Some(7.0));
    assert_eq!(rated(Some("Llanowar Elves")), Some(7.0), "nothing that stops it");
    assert_eq!(rated(Some("Rule of Law")), None);
}

// ------------------------------------------------------------------ J: overload is paid as Winds is cast
#[test]
fn an_ai_overloading_winds_of_abandon_pays_for_it_as_it_is_cast() {
    for (n, thalia, spent, left) in [(5, false, 2, 1), (6, false, 6, 0), (6, true, 3, 2), (7, true, 7, 0)] {
        let mut g = game_of(&[SISAY, KRAUM], 1);
        lands(&mut g, P, "Plains", n, false);
        if thalia {
            perm(&mut g, Q, "Thalia, Guardian of Thraben");
        }
        perm(&mut g, Q, "Birds of Paradise");
        perm(&mut g, Q, "Llanowar Elves");
        let c = hand(&mut g, P, &["Winds of Abandon"])[0];
        assert!(brain::do_cast(&mut g, P, c, None).unwrap(), "{n} lands, Thalia {thalia}");
        let tapped = g.player(P).lands.iter().filter(|&&m| g.perm(m).tapped).count();
        assert_eq!(tapped, spent, "{n} lands, Thalia {thalia}");
        let creatures = g.player(Q).perms.iter().filter(|&&m| g.is_creature(m)).count();
        assert_eq!(creatures, left, "{n} lands, Thalia {thalia}");
    }
}

// ------------------------------------------------------------------ item 11: a copied spell, a stolen token
/// a copy of a spell that would win is rated as the spell is: the seat with a counter answers it
#[test]
fn a_copy_of_the_winning_spell_is_countered_as_the_spell_would_be() {
    let r = row_of("Ad Nauseam into");
    for (name, countered) in [("Ad Nauseam", true), ("Brainstorm", false)] {
        let mut g = table::build(&r);
        for q in 1..4 {
            g.player_mut(PlayerId(q)).hand.clear();
        }
        let force = hand(&mut g, Q, &["Counterspell"])[0];
        lands(&mut g, Q, "Island", 2, false);
        let c = card(&g, name);
        for pl in &mut g.players {
            pl.hand.retain(|&x| x != c);
            pl.library.retain(|&x| x != c);
        }
        g.player_mut(P).exile.push(c);
        let through = cast::cast_spell_copy(&mut g, P, c, None).unwrap();
        assert_eq!(through, !countered, "{name}");
        assert_eq!(g.player(Q).gy.contains(&force), countered, "{name}");
        assert!(g.player(P).exile.contains(&c), "{name}: the card stays where it was");
    }
}

/// Manaform Hellkite's token is exiled at the next end step whoever controls it by then; phased out then, it stays for
/// good (the delayed trigger is used up)
#[test]
fn a_stolen_hellkite_token_is_exiled_and_a_phased_one_stays() {
    for (stolen, phased) in [(true, false), (false, true), (true, true)] {
        let mut g = game_of(&[SISAY, KRAUM], 1);
        lands(&mut g, P, "Command Tower", 2, false);
        let hk = perm(&mut g, P, "Manaform Hellkite");
        g.perm_mut(hk).sick = false;
        let c = hand(&mut g, P, &["Night's Whisper"])[0];
        assert!(brain::do_cast(&mut g, P, c, None).unwrap());
        let token = g.player(P).perms.iter().copied().find(|&m| g.perm(m).token).expect("the Dragon");
        if stolen {
            assert!(control::gain_control(&mut g, Q, token, control::Duration::Permanent));
        }
        g.perm_mut(token).phased = phased;
        sim_core::engine::turn::end_step(&mut g, P).unwrap();
        assert_eq!(g.perm(token).on_bf, phased, "stolen {stolen}, phased {phased}");
        g.perm_mut(token).phased = false;
        sim_core::engine::turn::end_step(&mut g, Q).unwrap();
        assert_eq!(g.perm(token).on_bf, phased, "a later end step: stolen {stolen}, phased {phased}");
    }
}

// ------------------------------------------------------------------ item 11: commander damage, poison, two Graces
/// Q and R each hold Angel's Grace with {W} open: one of them answers an opponent's win, the other keeps the card
#[test]
fn one_grace_stops_a_win_and_the_second_is_kept() {
    let mut g = game_of(&[KRAUM, SISAY, SISAY], 1);
    for q in [Q, R] {
        hand(&mut g, q, &["Angel's Grace"]);
        lands(&mut g, q, "Plains", 1, false);
    }
    let mut takes = sim_core::impls::line_check::Takes::default();
    (takes.who, takes.alt, takes.alt_who, takes.outright) = (vec![Q, R], true, vec![Q, R], true);
    sim_core::ai::win_over(&mut g, P, &takes, "combo").unwrap();
    assert!(!g.over && g.player(Q).alive && g.player(R).alive);
    let held = [Q, R].iter().filter(|&&q| !g.player(q).hand.is_empty()).count();
    assert_eq!(held, 1, "one Grace cast, one kept");
}

/// lethal commander damage and ten poison counters do not take out a player Angel's Grace protects, and a player who
/// cannot lose anyway keeps the card
#[test]
fn angels_grace_outlasts_commander_damage_and_poison() {
    for (poison, angel) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut g = game_of(&[KRAUM, SISAY], 1);
        hand(&mut g, Q, &["Angel's Grace"]);
        lands(&mut g, Q, "Plains", 1, false);
        if angel {
            perm(&mut g, Q, "Platinum Angel");
        }
        if poison {
            g.player_mut(Q).poison = 10;
        } else {
            g.player_mut(Q).cmd_dmg[0] = 21;
        }
        sim_core::engine::life::check_state(&mut g).unwrap();
        assert!(g.player(Q).alive, "poison {poison}, angel {angel}");
        assert_eq!(g.player(Q).hand.len(), usize::from(angel), "poison {poison}, angel {angel}");
    }
}

// ------------------------------------------------------------------ item 11: a person and a free play
/// a person who may play an opponent's exiled card free and backs out at the target leaves it where it was; choosing a
/// target casts it, and it is then in one zone
#[test]
fn a_person_backing_out_of_a_free_cast_leaves_the_card_in_exile() {
    use sim_core::control::{Answer, Request};
    for back_out in [true, false] {
        let mut g = game_of(&[KRAUM, SISAY], 1);
        let c = card(&g, "Swords to Plowshares");
        for p in &mut g.players {
            p.library.retain(|&x| x != c);
        }
        g.player_mut(Q).exile.push(c);
        g.player_mut(P).free_play.push(c);
        perm(&mut g, Q, "Llanowar Elves");
        perm(&mut g, P, "Birds of Paradise");
        let h = std::sync::Arc::new(sim_core::human::script::ScriptHuman::from_fn(move |r: &Request| {
            if r.kind == "priority" {
                return Answer::Action(serde_json::json!({"do":"pass"}));
            }
            if back_out {
                Answer::Cancel
            } else if r.choices.is_empty() {
                Answer::Yes
            } else {
                Answer::Pick(0)
            }
        }));
        g.humans.add(P, h);
        // (backing out reaches the person's action loop as `Cancelled`)
        let said = sim_core::human::human::cast(&mut g, P, c, "ex");
        let z = zones_of(&g, c);
        if back_out {
            assert_eq!(z, ["1exile"], "{said:?}");
        } else {
            assert_eq!(z, ["1gy"], "{said:?}");
        }
    }
}

/// a person's Doomsday under an opponent's Opposition Agent: every card of theirs is left in one zone, and nothing the
/// Agent's controller took is in their library
#[test]
fn doomsday_under_opposition_agent_leaves_each_card_in_one_zone() {
    use sim_core::control::{Answer, Request};
    let mut g = game_of(&[KRAUM, SISAY], 1);
    let c = card(&g, "Doomsday");
    // (the other seat's library goes, so that a card is one seat's)
    g.player_mut(Q).library.clear();
    let all: Vec<CardId> = g.player(P).library.iter().copied().filter(|&x| x != c).collect();
    g.player_mut(P).library.retain(|&x| x != c);
    g.player_mut(P).hand.push(c);
    perm(&mut g, Q, "Opposition Agent");
    g.player_mut(P).pool.add('B', 3);
    let h = std::sync::Arc::new(sim_core::human::script::ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P, h);
    let life = g.player(P).life;
    let said = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
    assert_eq!(g.player(P).life, life - (life + 1) / 2, "{said:?}");
    for &x in &all {
        let copies = all.iter().filter(|&&y| y == x).count(); // (basic lands)
        assert_eq!(zones_of(&g, x).len(), copies, "{}: {:?}", g.db.get(x).name, zones_of(&g, x));
    }
    let taken = g.player(Q).hand.iter().filter(|x| all.contains(x)).count();
    assert_eq!(taken, 5, "the Agent's controller took the five");
    assert!(g.player(P).library.is_empty());
}

// ------------------------------------------------------------------ item 9: a piece the cast card fetches
fn row_of(line: &str) -> table::Row {
    table::rows().into_iter().find(|r| r.line == line).unwrap_or_else(|| panic!("no row {line}"))
}

/// what Godo, the commander, is rated on row board `g`: cast from the command zone, or (`on_stack`) already cast, with
/// the mana tapped for it
fn godo_rating(g: &mut Game, on_stack: bool) -> f64 {
    let c = card(g, "Godo, Bandit Warlord");
    if !on_stack {
        return cast::spell_imp(g, P, c, &Ctx::default()).0;
    }
    g.player_mut(P).cmd_in_zone = false;
    for m in g.player(P).lands.clone().into_iter().take(6) {
        g.perm_mut(m).tapped = true;
    }
    let it = stack::spell_item(g, P, c, Ctx::default(), 0.0);
    g.stack.push(it.clone());
    stack::danger_to(g, Q, &it)
}

/// with Peter Parker's Camera or Jaxis out, Godo fetches what his line still needs: a win. Not with the Equipment gone
/// from the library, the search limited or taken over, or neither copier out
#[test]
fn godo_is_a_win_when_the_copier_is_out_and_the_equipment_is_his_to_fetch() {
    for line in ["Peter Parker's Camera copies", "then Jaxis copies"] {
        let r = row_of(line);
        for on_stack in [false, true] {
            let mut g = table::build(&r);
            assert!(godo_rating(&mut g, on_stack) >= cast::WIN_IMP, "{line}, stack {on_stack}");
            let mut g = table::build(&r);
            for m in g.player(P).perms.clone() {
                sim_core::engine::zones::die(&mut g, m, "sac").unwrap();
            }
            assert!(godo_rating(&mut g, on_stack) < cast::WIN_IMP, "{line}: no copier, stack {on_stack}");
            for stopper in ["Aven Mindcensor", "Opposition Agent"] {
                let mut g = table::build(&r);
                perm(&mut g, Q, stopper);
                assert!(godo_rating(&mut g, on_stack) < cast::WIN_IMP, "{line} beside {stopper}, stack {on_stack}");
            }
            let mut g = table::build(&r);
            let helm = card(&g, "Helm of the Host");
            g.player_mut(P).library.retain(|&x| x != helm);
            g.player_mut(P).gy.push(helm);
            assert!(godo_rating(&mut g, on_stack) < cast::WIN_IMP, "{line}: the Helm is gone, stack {on_stack}");
        }
    }
}

/// a line that takes nobody out as it goes off is very likely, not a win: the table has a turn left. The lock is a win
#[test]
fn a_line_with_no_kill_at_once_is_not_rated_a_win() {
    let mut seen = 0;
    for (line, slow) in [
        ("Miirym + Astral", true),
        ("Peregrine Drake + Deadeye", true),
        ("Peregrine Drake + Archaeomancer", true),
        ("Displacer Kitten", true),
        ("Dark Depths", true),
    ] {
        let r = row_of(line);
        let g = table::build(&r);
        let i = combos::combo_index(r.line).unwrap();
        assert_eq!(combos::all()[i].takes.is_none(), slow, "{line}");
        let pl = g.player(P);
        for c in pl.perms.iter().filter_map(|&m| g.perm(m).cd).chain(pl.hand.iter().copied()) {
            if let Some((imp, _)) = combos::line_threat(&g, P, c, Some(3), i) {
                assert!(imp <= cast::LIKELY_IMP, "{line}: {} rated {imp}", g.db.get(c).name);
                seen += 1;
            }
        }
    }
    assert!(seen > 6, "{seen}");
}
