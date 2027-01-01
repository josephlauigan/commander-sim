//! Fourth adversarial pass over the Vivi list's branch: the third repair round (casts refused before anything moves,
//! punishers, the empty library, Ad Nauseam, removal aim, trial copies, predicted kills). A test marked
//! `advv4: ..., open` fails because of a real defect; every other test is an attack that holds.

use sim_core::ai::{act, brain, guards, lethal};
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{cast, combat, life, removal, turn, zones};
use sim_core::human::Target;
use sim_core::human::legal;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::rng::Rng;
use sim_core::state::{Ctx, DataKey, Game, Step};
use sim_core::tag::Tag;
use sim_core::testkit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const SEATS: [PlayerId; 3] = [P, Q, R];

/// P plays deck `key` in main 1 against two others, all hands empty
fn seat3(key: &str) -> Game {
    let mut g = table(&[key, "yshtola", "cloud"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g.round = 6;
    for q in SEATS {
        g.player_mut(q).hand.clear();
    }
    g
}

/// `n` of each basic for p
fn mana(g: &mut Game, p: PlayerId, n: usize) {
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"] {
        lands(g, p, l, n, false);
    }
}

/// p's library is `n` copies of a card
fn fill(g: &mut Game, p: PlayerId, name: &str, n: usize) {
    g.player_mut(p).library = vec![card(g, name); n];
}

fn untapped_lands(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&l| !g.perm(l).tapped).count()
}

/// where each copy of the card lies: "P hand", "Q exile", "hidden" (under a hideaway land) ...
fn places(g: &Game, name: &str) -> Vec<String> {
    let c = card(g, name);
    let mut out = vec![];
    for (q, who) in SEATS.into_iter().zip(["P", "Q", "R"]) {
        let pl = g.player(q);
        let exiled = pl.exile.iter().filter(|&&x| x == c).count();
        let on = pl.perms.iter().filter(|&&m| g.perm(m).cd == Some(c)).count();
        let of = |zone: &[CardId]| zone.iter().filter(|&&x| x == c).count();
        for (zone, n) in
            [("library", of(&pl.library)), ("hand", of(&pl.hand)), ("gy", of(&pl.gy)), ("exile", exiled), ("bf", on)]
        {
            out.extend(std::iter::repeat_n(format!("{who} {zone}"), n));
        }
        let hidden = |l: &&PermId| {
            g.perm(**l).data.get(DataKey::Hidden).is_some_and(|v| format!("{v:?}").contains(&format!("{c:?}")))
        };
        out.extend(pl.lands.iter().filter(hidden).map(|_| "hidden".to_string()));
    }
    out
}

/// a person who answers the first spell cast by somebody else with this card, once, and says yes to everything
struct Answers(CardId, &'static str, AtomicBool);

impl Human for Answers {
    fn ask(&self, g: &Game, seat: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            let held = g.player(seat).hand.iter().position(|&x| x == self.0);
            let now = r.prompt.contains(" casts ") && r.data["stack"].as_array().is_some_and(|s| !s.is_empty());
            if let Some(i) = held.filter(|_| now && !self.2.swap(true, Ordering::SeqCst)) {
                return Answer::Action(serde_json::json!({"do": "cast", "card": i}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(r.choices.iter().position(|c| c.contains(self.1)).unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

/// Q is a person holding `name`, with the mana for it, who picks what contains `aim`
fn answers_with(g: &mut Game, name: &str, aim: &'static str) {
    let c = hand(g, Q, &[name])[0];
    g.player_mut(Q).mana.add(Kind::U, 8);
    g.player_mut(Q).mana.add(Kind::W, 3);
    g.humans.add(Q, Arc::new(Answers(c, aim, AtomicBool::new(false))));
}

/// P plays the option whose label contains `what`; what `perform` said
fn play(g: &mut Game, what: &str) -> bool {
    let opts = brain::main_options(g, P, false).unwrap();
    let labels: Vec<&String> = opts.iter().map(|o| &o.label).collect();
    let o =
        opts.iter().find(|o| o.act.is_some() && o.label.contains(what)).unwrap_or_else(|| panic!("{what}: {labels:?}"));
    let done = act::perform(g, P, o.act.as_ref().unwrap()).unwrap();
    life::check_state(g).unwrap();
    done
}

fn silence(g: &mut Game) {
    let c = card(g, "Silence");
    cast::resolve(g, Q, c, &Ctx::default(), "hand").unwrap();
}

/// the ways a spell can go wrong
const COUNTERS: [&str; 5] = ["Counterspell", "Force of Negation", "Dissipate", "Memory Lapse", "Bilbo's Gambit"];

/// P with a hideaway land over Divination and all it needs to play it
fn hideaway(land: &str) -> Game {
    let mut g = seat3("cloud");
    mana(&mut g, P, 2);
    token(&mut g, P, 10);
    fill(&mut g, P, "Island", 20);
    let c = card(&g, "Divination");
    g.player_mut(P).library.push(c);
    let land = card(&g, land);
    let l = g.add_land(P, land, true);
    sim_core::cardcode::land_etb(&mut g, P, l).unwrap();
    g.perm_mut(l).tapped = false;
    let now = g.turn_stamp();
    g.player_mut(P).atk_count = (Some(now), 3);
    assert_eq!(places(&g, "Divination"), ["hidden"]);
    g
}

/// P with a Dauthi Voidwalker that holds Q's Damnation
fn voidwalker() -> Game {
    let mut g = seat3("yuriko-dimir-ninjas");
    mana(&mut g, P, 2);
    let d = perm(&mut g, P, "Dauthi Voidwalker");
    g.perm_mut(d).sick = false;
    let c = card(&g, "Damnation");
    g.player_mut(Q).gy.push(c);
    life::check_state(&mut g).unwrap();
    assert_eq!(places(&g, "Damnation"), ["Q exile"]);
    g
}

/// P with Chandra and Divination on top of the library
fn chandra() -> Game {
    let mut g = seat3("prosper-rakdos-exile-treasure");
    mana(&mut g, P, 2);
    perm(&mut g, P, "Chandra, Torch of Defiance");
    let c = card(&g, "Divination");
    g.player_mut(P).library.push(c);
    g
}

/// P with a card-code spell in hand and what it needs
fn own_way(spell: &str) -> Game {
    let mut g = seat3("lathril-golgari-elves");
    mana(&mut g, P, 2);
    let a = perm(&mut g, P, "Serra Angel");
    g.perm_mut(a).sick = false;
    perm(&mut g, Q, "Smothering Tithe");
    hand(&mut g, P, &[spell]);
    g
}

// ================================================================== 2. every card in exactly one zone
#[test]
fn a_spell_cast_in_a_cards_own_way_ends_in_one_zone() {
    let mut wrong = vec![];
    for spell in ["Golgari Charm", "Hunter's Insight"] {
        for by in COUNTERS.into_iter().chain(["Silence"]) {
            let mut g = own_way(spell);
            if by == "Silence" {
                // (a locked play is not offered at all, `brain::unlocked`: one picked before the lock is still performed,
                // and moves nothing)
                let opts = brain::main_options(&mut g, P, false).unwrap();
                let o = opts.iter().find(|o| o.label.contains(spell)).unwrap_or_else(|| panic!("{spell}: not offered"));
                silence(&mut g);
                act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
                life::check_state(&mut g).unwrap();
            } else {
                answers_with(&mut g, by, "");
                play(&mut g, spell);
            }
            let at = places(&g, spell);
            if at.len() != 1 {
                wrong.push(format!("{spell} against {by}: {at:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_card_an_effect_holds_is_not_moved_or_paid_for_when_a_lock_forbids_it() {
    let mut wrong = vec![];
    for land in ["Mosswort Bridge", "Windbrisk Heights"] {
        let mut g = hideaway(land);
        silence(&mut g);
        play(&mut g, land);
        let at = places(&g, "Divination");
        if at != ["hidden"] {
            wrong.push(format!("{land}: {at:?}"));
        }
    }
    let mut g = voidwalker();
    // (a locked free play is not offered: one picked before the lock is still performed, and moves nothing)
    let opts = brain::main_options(&mut g, P, false).unwrap();
    let o = opts.iter().find(|o| o.label.contains("Dauthi Voidwalker") || o.label.contains("play Damnation"));
    let o = o.unwrap_or_else(|| panic!("not offered before the lock"));
    silence(&mut g);
    act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
    life::check_state(&mut g).unwrap();
    let at = places(&g, "Damnation");
    if at != ["Q exile"] {
        wrong.push(format!("Dauthi Voidwalker: {at:?}"));
    }
    let mut g = chandra();
    let before = untapped_lands(&g, P);
    silence(&mut g);
    play(&mut g, "Chandra");
    let (at, paid) = (places(&g, "Divination"), before - untapped_lands(&g, P));
    if at != ["P exile"] || paid > 0 {
        wrong.push(format!("Chandra: {at:?}, {paid} mana paid"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// where the card is held, the card, and the board
type Site = (&'static str, &'static str, fn() -> Game);

#[test]
fn a_card_an_effect_holds_is_in_one_zone_whether_cast_countered_or_refused() {
    let sites: [Site; 4] = [
        ("Mosswort Bridge", "Divination", || hideaway("Mosswort Bridge")),
        ("Windbrisk Heights", "Divination", || hideaway("Windbrisk Heights")),
        ("Dauthi Voidwalker", "Damnation", voidwalker),
        ("Chandra", "Divination", chandra),
    ];
    for (site, name, make) in sites {
        let owner = if site == "Dauthi Voidwalker" { "Q" } else { "P" };
        let mut g = make();
        assert!(play(&mut g, site));
        assert_eq!(places(&g, name), [format!("{owner} gy")], "{site}: cast");
        for (by, zone) in COUNTERS.into_iter().zip(["gy", "exile", "exile", "library", "hand"]) {
            let mut g = make();
            answers_with(&mut g, by, "");
            play(&mut g, site);
            assert_eq!(places(&g, name), [format!("{owner} {zone}")], "{site}: countered by {by}");
        }
    }
    // casting it would kill: refused, and it stays where the effect holds it
    for land in ["Mosswort Bridge", "Windbrisk Heights"] {
        let mut g = hideaway(land);
        perm(&mut g, Q, "Painful Quandary");
        g.player_mut(P).life = 4;
        let offered = brain::main_options(&mut g, P, false).unwrap();
        assert!(offered.iter().all(|o| !o.label.contains(land)), "{land}: left out");
        assert_eq!(places(&g, "Divination"), ["hidden"]);
    }
}

#[test]
fn an_ability_that_may_cast_a_harmful_spell_is_still_used() {
    // Chandra's first +1: exile the top card, you may cast it; if you don't, 2 damage to each opponent
    let mut g = seat3("prosper-rakdos-exile-treasure");
    mana(&mut g, P, 2);
    perm(&mut g, P, "Chandra, Torch of Defiance");
    perm(&mut g, Q, "Painful Quandary"); // 5 life for a spell
    fill(&mut g, P, "Divination", 40);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    let plus = opts.iter().find(|o| o.act.is_some() && o.label.contains("Chandra, Torch of Defiance +1")).unwrap();
    let a = plus.act.as_ref().unwrap();
    g.player_mut(P).life = 4;
    // used, it does no harm: the cast is declined and the opponents are hit
    let mut h = g.clone();
    let sim_core::hooks::Action::Ability { src, f, arg } = a else { panic!("an ability") };
    f(&mut h, *src, P, *arg).unwrap();
    life::check_state(&mut h).unwrap();
    assert_eq!((h.player(P).life, g.player(R).life - h.player(R).life), (4, 2));
    assert_eq!(places(&h, "Divination").iter().filter(|x| *x == "P exile").count(), 1);
    assert!(!guards::kills_player(&g, P, a), "refused as deadly");
}

#[test]
#[ignore = "advv4: a spell cast by card code and countered goes to the graveyard whatever the counter says, open"]
fn a_countered_spell_goes_where_the_counter_sends_it() {
    // 46 places cast through `counter_window` and push the card into the graveyard; Ephemerate stands for them
    let mut wrong = vec![];
    for (by, want) in COUNTERS.into_iter().zip(["P gy", "P exile", "P exile", "P library", "P hand"]) {
        let mut g = seat3("tymna_esior");
        mana(&mut g, P, 2);
        let m = perm(&mut g, P, "Serra Angel");
        hand(&mut g, P, &["Ephemerate"]);
        answers_with(&mut g, by, "");
        assert!(!sim_core::impls::mine::ephemerate_cast(&mut g, P, m, "value").unwrap(), "{by} counters it");
        let at = places(&g, "Ephemerate");
        if at != [want] {
            wrong.push(format!("{by}: {at:?}, not {want}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// ================================================================== 4. punishers
/// P at `life_` with a wipe in hand beside Q's `watcher` and creatures of both; does P survive casting it?
fn wipe_beside(wipe: &str, watcher: &str, life_: i32) -> bool {
    let mut g = seat3("noctis");
    mana(&mut g, P, 3);
    perm(&mut g, Q, watcher);
    for _ in 0..10 {
        token(&mut g, Q, 3);
    }
    for _ in 0..3 {
        token(&mut g, P, 1);
    }
    g.player_mut(P).life = life_;
    hand(&mut g, P, &[wipe]);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    if let Some(o) = opts.iter().find(|o| o.act.is_some() && o.label.contains(wipe)) {
        act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        life::check_state(&mut g).unwrap();
    }
    g.player(P).alive || g.winner == Some(P)
}

#[test]
fn a_wipe_is_not_cast_into_the_deaths_that_kill_its_caster() {
    let mut dead = vec![];
    for wipe in ["Damnation", "Toxic Deluge", "Blasphemous Act"] {
        for watcher in ["Bastion of Remembrance", "The Meathook Massacre", "Poison-Tip Archer"] {
            for at in [7, 9, 12] {
                if !wipe_beside(wipe, watcher, at) {
                    dead.push(format!("{wipe} beside {watcher} at {at} life"));
                }
            }
        }
    }
    assert!(dead.is_empty(), "{dead:#?}");
}

#[test]
fn at_six_life_or_less_a_wipe_is_not_cast_into_the_deaths_that_kill_its_caster() {
    for wipe in ["Damnation", "Toxic Deluge", "Blasphemous Act"] {
        for watcher in ["Bastion of Remembrance", "The Meathook Massacre", "Poison-Tip Archer", "Zulaport Cutthroat"] {
            for at in 1..=6 {
                assert!(wipe_beside(wipe, watcher, at), "{wipe} beside {watcher} at {at}");
            }
        }
    }
}

#[test]
fn every_permanent_that_takes_life_for_a_death_is_a_punisher() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let read = |f: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path.join(f)).unwrap()).unwrap()
    };
    let (cards, cache) = (read("cards.json"), read("scryfall_cache.json"));
    let mut missing = vec![];
    for c in cards["cards"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let rec = &cache[name.to_lowercase()];
        let mut text = rec["oracle_text"].as_str().unwrap_or("").to_lowercase();
        for f in rec["card_faces"].as_array().into_iter().flatten() {
            text = format!("{text}\n{}", f["oracle_text"].as_str().unwrap_or("").to_lowercase());
        }
        let punishes = |l: &str| {
            let Some((head, does)) = l.split_once("whenever ").and_then(|x| x.1.split_once(',')) else { return false };
            let taken =
                ["each opponent loses", "target opponent loses", "target player loses", "damage to each opponent"];
            head.contains("creature") && head.contains(" dies") && taken.iter().any(|t| does.contains(t))
        };
        let db = sim_core::testkit::db();
        if text.lines().any(punishes) && guards::death_take(db.get(db.id(name).unwrap())).is_none() {
            missing.push(name.to_string());
        }
    }
    assert!(missing.is_empty(), "{} missing: {missing:?}", missing.len());
}

/// P with `rocks` Thran Dynamos at `life_` casts a draw spell beside Q's `watcher`: does it live?
fn draw_beside(spell: &str, watcher: &str, rocks: usize, life_: i32) -> bool {
    let mut g = seat3("jin_gitaxias_retired");
    mana(&mut g, P, 2);
    for _ in 0..rocks {
        perm(&mut g, P, "Thran Dynamo");
    }
    perm(&mut g, Q, watcher);
    g.player_mut(P).life = life_;
    hand(&mut g, P, &[spell]);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    if let Some(o) = opts.iter().find(|o| o.act.is_some() && o.label.contains(spell)) {
        act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        life::check_state(&mut g).unwrap();
    }
    g.player(P).alive || g.winner == Some(P)
}

#[test]
fn a_big_draw_spell_is_not_cast_to_death_beside_a_draw_punisher() {
    let mut dead = vec![];
    for watcher in ["Orcish Bowmasters", "Sheoldred, the Apocalypse"] {
        for (rocks, at) in [(12, 36), (12, 40), (16, 50)] {
            if !draw_beside("Stroke of Genius", watcher, rocks, at) {
                dead.push(format!("{watcher}: {rocks} rocks at {at} life"));
            }
        }
    }
    assert!(dead.is_empty(), "{dead:?}");
}

#[test]
fn a_draw_spell_paid_by_lands_is_not_cast_to_death_beside_a_draw_punisher() {
    for watcher in ["Orcish Bowmasters", "Sheoldred, the Apocalypse", "Fate Unraveler"] {
        for at in 1..=24 {
            assert!(draw_beside("Stroke of Genius", watcher, 0, at), "{watcher} at {at}");
        }
    }
}

#[test]
fn what_the_punisher_really_does_decides() {
    let wheel = |board: &dyn Fn(&mut Game)| {
        let mut g = seat3("urza-mono-blue-artifacts");
        mana(&mut g, P, 3);
        g.player_mut(P).life = 14;
        g.player_mut(R).hand = vec![card(&g, "Island"); 7];
        let c = hand(&mut g, P, &["Windfall"])[0];
        board(&mut g);
        let cast = brain::do_cast(&mut g, P, c, None).unwrap();
        life::check_state(&mut g).unwrap();
        (cast, g.player(P).alive)
    };
    let sheoldred = |g: &mut Game| perm(g, Q, "Sheoldred, the Apocalypse");
    assert_eq!(wheel(&|_| {}), (true, true), "nobody watches");
    assert_eq!(
        wheel(&|g| {
            sheoldred(g);
        }),
        (false, true),
        "seven draws are fourteen life"
    );
    assert_eq!(
        wheel(&|g| {
            let m = sheoldred(g);
            g.perm_mut(m).phased = true;
        }),
        (true, true),
        "phased out"
    );
    assert_eq!(
        wheel(&|g| {
            let m = sheoldred(g);
            g.perm_mut(m).neutered = true;
        }),
        (true, true),
        "without abilities"
    );
    assert_eq!(
        wheel(&|g| {
            perm(g, P, "Sheoldred, the Apocalypse");
        }),
        (true, true),
        "P's own"
    );
    assert_eq!(
        wheel(&|g| {
            sheoldred(g);
            perm(g, P, "Platinum Angel");
        }),
        (true, true),
        "P can't lose"
    );
    assert_eq!(
        wheel(&|g| {
            sheoldred(g);
            g.player_mut(P).life_locked = true;
        }),
        (true, true),
        "a life lock"
    );
    // two of them, each harmless alone
    let two = |g: &mut Game| {
        perm(g, Q, "Fate Unraveler");
        perm(g, R, "Fate Unraveler");
    };
    assert_eq!(
        wheel(&|g| {
            perm(g, Q, "Fate Unraveler");
        }),
        (true, true)
    );
    assert_eq!(wheel(&two), (false, true));
    // a token copy of Sheoldred
    let copy = |g: &mut Game| {
        let c = card(g, "Sheoldred, the Apocalypse");
        zones::enter_token_copy(g, Q, c).unwrap();
    };
    assert_eq!(wheel(&copy), (false, true), "a token copy");
}

#[test]
fn an_ai_whose_every_play_is_refused_ends_its_turn() {
    for key in ["jin_gitaxias_retired", "arzakon_retired", "kraum-tymna-blue-breach-midrange", "stella-lee-quick-draw"]
    {
        for seed in 0..6 {
            let mut g = table_with(&[key, "yshtola", "cloud"], seed, 40);
            g.round = 6;
            mana(&mut g, P, 3);
            perm(&mut g, Q, "Painful Quandary");
            perm(&mut g, Q, "Sheoldred, the Apocalypse");
            perm(&mut g, Q, "Liesa, Shroud of Dusk");
            g.player_mut(P).life = 2;
            turn::take_turn(&mut g, P).unwrap();
        }
    }
}

// ================================================================== 5. the empty library
/// the cards P needs in the library to live through its next draw step (from R's end step), as the engine plays it
fn needed(g: &Game) -> usize {
    let lives = |n: usize| {
        let mut h = g.clone();
        fill(&mut h, P, "Wastes", n);
        (h.step, h.active) = (Step::End, Some(R));
        turn::step_start(&mut h, P).unwrap();
        life::check_state(&mut h).unwrap();
        h.player(P).alive || h.winner == Some(P)
    };
    (0..12).find(|&n| lives(n)).unwrap()
}

fn before_my_turn(board: &[(PlayerId, &str)]) -> Game {
    let mut g = seat3("arzakon_retired");
    for q in SEATS {
        fill(&mut g, q, "Wastes", 40);
        lands(&mut g, q, "Wastes", 4, true);
    }
    for &(q, n) in board {
        perm(&mut g, q, n);
    }
    g.player_mut(P).hand.clear();
    g
}

#[test]
fn the_reserve_is_what_the_engine_makes_its_player_draw() {
    for board in [
        &[][..],
        &[(P, "Necropotence")],
        &[(P, "Phyrexian Arena")],
        &[(P, "Phyrexian Arena"), (P, "Necropotence")],
        &[(P, "Howling Mine")],
        &[(Q, "Howling Mine")],
        &[(Q, "Howling Mine"), (P, "Necropotence")],
        &[(P, "Laboratory Maniac")],
        &[(P, "Platinum Angel")],
        &[(Q, "Seizan, Perverter of Truth")],
    ] {
        if board.iter().any(|b| seat3("arzakon_retired").db.id(b.1).is_none()) {
            continue;
        }
        let g = before_my_turn(board);
        assert_eq!(guards::library_reserve(&g, P), needed(&g), "{board:?}");
    }
}

#[test]
#[ignore = "advv4: Yawgmoth's Bargain does not skip the draw step (its clause is not modelled), open"]
fn yawgmoths_bargain_skips_the_draw_step_so_an_empty_library_is_no_loss() {
    let g = before_my_turn(&[(P, "Yawgmoth's Bargain")]);
    assert_eq!(needed(&g), 0, "its player draws nothing at the draw step");
    assert_eq!(guards::library_reserve(&g, P), 0);
}

#[test]
fn the_reserve_counts_the_draws_card_code_makes() {
    let mut short = vec![];
    for name in [
        "Sylvan Library",
        "Black Market Connections",
        "Dark Confidant",
        "Bloodgift Demon",
        "Bonehoard Dracosaur",
        "Triple Triad",
    ] {
        let g = before_my_turn(&[(P, name)]);
        let (keeps, needs) = (guards::library_reserve(&g, P), needed(&g));
        if keeps < needs {
            short.push(format!("{name}: keeps {keeps}, needs {needs}"));
        }
    }
    // a Howling Mine P tapped untaps before the draw step
    let mut g = before_my_turn(&[(P, "Howling Mine")]);
    let mine = *g.player(P).perms.last().unwrap();
    g.perm_mut(mine).tapped = true;
    let (keeps, needs) = (guards::library_reserve(&g, P), needed(&g));
    if keeps < needs {
        short.push(format!("a tapped Howling Mine: keeps {keeps}, needs {needs}"));
    }
    assert!(short.is_empty(), "{short:#?}");
}

#[test]
fn ad_nauseam_draws_to_what_must_stay() {
    for (board, left) in [
        (&[][..], 1),
        (&["Necropotence"][..], 0),
        (&["Platinum Angel"][..], 0),
        (&["Laboratory Maniac"][..], 0),
        (&["Phyrexian Arena"][..], 2),
        (&["Howling Mine"][..], 2),
    ] {
        let mut g = seat3("arzakon_retired");
        for b in board {
            perm(&mut g, P, b);
        }
        fill(&mut g, P, "Wastes", 5);
        sim_core::engine::tutors::ad_nauseam(&mut g, P, None).unwrap();
        assert_eq!(g.player(P).library.len(), left, "{board:?}");
        life::check_state(&mut g).unwrap();
        assert!(g.player(P).alive);
    }
}

// ================================================================== 7. removal
/// may p's AI, and a person, aim the spell at a permanent of Q's?
fn may_aim(spell: &str, at: &str) -> (bool, bool) {
    let mut g = seat3("cloud");
    mana(&mut g, P, 3);
    let m = perm(&mut g, Q, at);
    let c = card(&g, spell);
    let t = g.db.get(c).tags.clone();
    // (a card that is no removal, Reprieve: the AI's removal never offers it, and a person is asked no target for it)
    let Some(rem) = t.str(Tag::Rem) else {
        return (false, legal::spell_targets(&g, P, c).is_some_and(|t| t.contains(&Target::Perm(m))));
    };
    let tgt = t.str(Tag::Tgt).unwrap_or("c");
    let ai = removal::legal_targets(&g, P, rem, tgt, t.has(Tag::Mv4), Some(c)).contains(&m);
    (ai, legal::perm_allowed(&g, P, c, m))
}

#[test]
fn a_removal_spell_may_take_everything_its_text_names() {
    let mut never = vec![];
    for (spell, at) in [
        ("Destroy Evil", "Rhystic Study"),
        ("Exorcise", "Rhystic Study"),
        ("Exorcise", "The One Ring"),
        ("Make Your Move", "Rhystic Study"),
        ("Make Your Move", "Sol Ring"),
        ("Rip Apart", "Sol Ring"),
        ("Rip Apart", "Rhystic Study"),
        ("March of Otherworldly Light", "Sol Ring"),
        ("Abrade", "Sol Ring"),
    ] {
        let (ai, person) = may_aim(spell, at);
        if !ai || !person {
            never.push(format!("{spell} at {at}: AI {ai}, person {person}"));
        }
    }
    assert!(never.is_empty(), "{never:#?}");
}

#[test]
fn a_removal_spell_is_not_aimed_at_what_its_text_leaves_out() {
    let mut wrong = vec![];
    for (spell, at) in [("Reprieve", "Rhystic Study"), ("Reprieve", "Grave Titan"), ("Lava Axe", "Serra Angel")] {
        let (ai, person) = may_aim(spell, at);
        if ai || person {
            wrong.push(format!("{spell} at {at}: AI {ai}, person {person}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_new_limits_hold_the_ai_and_a_person() {
    for (spell, at, want) in [
        ("Abrupt Decay", "Rhystic Study", true),
        ("Abrupt Decay", "Smothering Tithe", false),
        ("Despark", "Smothering Tithe", true),
        ("Despark", "Rhystic Study", false),
        ("Putrefy", "Jace, the Mind Sculptor", false),
        ("Putrefy", "Sol Ring", true),
        ("Broken Bond", "Grave Titan", false),
        ("Broken Bond", "Sol Ring", true),
        ("Get Lost", "Jace, the Mind Sculptor", true),
        ("Get Lost", "Rhystic Study", true),
        ("Get Lost", "Sol Ring", false),
        ("Cut Down", "Thalia, Guardian of Thraben", true),
        ("Cut Down", "Serra Angel", false),
        ("Destroy Evil", "Grave Titan", true),
        ("Destroy Evil", "Thalia, Guardian of Thraben", false),
        ("Swords to Plowshares", "Grave Titan", true),
        ("Assassin's Trophy", "Sol Ring", true),
        ("Vindicate", "Jace, the Mind Sculptor", true),
        ("Mortify", "Rhystic Study", true),
        ("Mortify", "Sol Ring", false),
    ] {
        assert_eq!(may_aim(spell, at), (want, want), "{spell} at {at}");
    }
}

#[test]
#[ignore = "advv4: a removal spell whose target is gone takes another permanent instead (CR 608.2b), open"]
fn a_removal_spell_whose_target_is_gone_does_nothing() {
    let mut wrong = vec![];
    for spell in ["Vindicate", "Beast Within", "Mortify", "Utter End", "Murder", "Putrefy", "Unsummon", "Get Lost"] {
        let mut g = seat3("lurrus");
        let a = perm(&mut g, Q, "Thalia, Guardian of Thraben");
        let b = perm(&mut g, Q, "Serra Angel");
        let c = card(&g, spell);
        zones::bounce(&mut g, a).unwrap(); // in response
        cast::resolve(&mut g, P, c, &Ctx { target: Some(a), ..Ctx::default() }, "hand").unwrap();
        if !g.perm(b).on_bf {
            wrong.push(spell.to_string());
        }
    }
    // the same in play: Q answers P's Vindicate with Unsummon on the creature it is aimed at
    let mut g = seat3("lurrus");
    mana(&mut g, P, 2);
    perm(&mut g, Q, "Grave Titan");
    let b = perm(&mut g, Q, "Thalia, Guardian of Thraben");
    let titan = g.player(Q).perms.iter().copied().find(|&m| g.perm(m).name == "Grave Titan").unwrap();
    let c = hand(&mut g, P, &["Vindicate"])[0];
    answers_with(&mut g, "Unsummon", "Grave Titan");
    brain::cast_removal(&mut g, P, c, &[titan], 0, None).unwrap();
    let back = has(&g.player(Q).hand, card(&g, "Grave Titan"));
    if back && (!g.perm(b).on_bf || g.player(Q).perms.iter().filter(|&&m| g.perm(m).token).count() < 2) {
        wrong.push("Vindicate, its target returned to hand by Unsummon".into());
    }
    assert!(back, "Unsummon resolved first");
    assert!(wrong.is_empty(), "another permanent was taken: {wrong:?}");
}

fn has(zone: &[CardId], c: CardId) -> bool {
    zone.contains(&c)
}

#[test]
fn get_lost_removes_its_one_target_and_gives_two_maps() {
    let mut g = seat3("dack-fayden-white-stax");
    mana(&mut g, P, 2);
    let study = perm(&mut g, Q, "Rhystic Study");
    let tithe = perm(&mut g, Q, "Smothering Tithe");
    let c = hand(&mut g, P, &["Get Lost"])[0];
    assert!(brain::cast_removal(&mut g, P, c, &[study], 0, None).unwrap());
    assert!(!g.perm(study).on_bf && g.perm(tithe).on_bf);
    assert_eq!(places(&g, "Get Lost"), ["P gy"]);
}

// ================================================================== 8. trials
#[test]
fn two_trials_of_a_position_agree_and_leave_the_game_alone() {
    let mut g = seat3("kraum-tymna-blue-breach-midrange");
    mana(&mut g, P, 3);
    perm(&mut g, Q, "Sheoldred, the Apocalypse");
    g.player_mut(P).life = 14;
    let c = hand(&mut g, P, &["Windfall"])[0];
    g.player_mut(R).hand = vec![card(&g, "Island"); 5];
    let run = |g: &Game| {
        let t = guards::toll(g, P, |h| brain::do_cast(h, P, c, None));
        (t.life, t.dies)
    };
    let (lib, mut before) = (g.player(P).library.clone(), g.rng.clone());
    assert_eq!(run(&g), run(&g));
    assert_eq!(run(&g).0, 10, "five cards at two life each");
    assert_eq!(g.player(P).library, lib);
    assert_eq!(g.rng.below(1 << 30), before.below(1 << 30));
}

#[test]
fn a_chain_of_cascades_beside_a_punisher_ends_soon() {
    let mut g = seat3("stella-lee-quick-draw");
    mana(&mut g, P, 3);
    perm(&mut g, Q, "Kambal, Consul of Allocation");
    g.player_mut(P).life = 3;
    fill(&mut g, P, "Volcanic Torrent", 60);
    let c = hand(&mut g, P, &["Maelstrom Wanderer"])[0];
    let t = std::time::Instant::now();
    brain::do_cast(&mut g, P, c, None).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).alive);
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
}

// ================================================================== 9. predicted kills
const BODIES: [&str; 14] = [
    "Serra Angel",
    "Vampire Nighthawk",
    "Baneslayer Angel",
    "Wurmcoil Engine",
    "Glistener Elf",
    "Blighted Agent",
    "Goblin Guide",
    "Mirran Crusader",
    "Fencing Ace",
    "Grizzly Bears",
    "Phyrexian Crusader",
    "Elvish Mystic",
    "Goldspan Dragon",
    "Llanowar Elves",
];

/// random small boards on which `finishes_through` claims the kill, each played out against every way to block: the
/// claims made and those that failed
fn claimed_kills(helpers: &[&'static str], boards: usize) -> (usize, Vec<String>) {
    let mut rng = Rng::from_u64(11);
    let known = seat3("cloud");
    let bodies: Vec<&str> = BODIES.into_iter().filter(|n| known.db.id(n).is_some()).collect();
    let (mut claims, mut failed) = (0, vec![]);
    for _ in 0..boards {
        let mut g = known.clone();
        let helper = helpers[rng.below(helpers.len() as u64) as usize];
        if !helper.is_empty() {
            perm(&mut g, Q, helper);
        }
        let mut put = |g: &mut Game, q: PlayerId| {
            let m = perm(g, q, bodies[rng.below(bodies.len() as u64) as usize]);
            g.perm_mut(m).sick = false;
            (m, rng.below(16))
        };
        let (first, dice) = put(&mut g, P);
        let mut atk = vec![first];
        for _ in 0..dice % 3 {
            atk.push(put(&mut g, P).0);
        }
        let mut toughness = dice;
        for _ in 0..(dice / 3) % 3 {
            toughness = put(&mut g, Q).1;
        }
        g.player_mut(Q).life = 1 + toughness as i32;
        g.player_mut(Q).poison = (dice % 10) as _;
        g.step = Step::Combat;
        if !lethal::finishes_through(&g, P, Q, &atk, None) {
            continue;
        }
        claims += 1;
        let free = |b: &PermId| g.is_creature(*b) && !g.perm(*b).tapped;
        let blockers: Vec<PermId> = g.player(Q).perms.iter().copied().filter(free).collect();
        for way in 0..(atk.len() + 1).pow(blockers.len() as u32) {
            let (mut way, mut blocks) = (way, vec![]);
            for &b in &blockers {
                let k = way % (atk.len() + 1);
                way /= atk.len() + 1;
                if k > 0
                    && combat::can_block(&g, b, atk[k - 1])
                    && blocks.iter().all(|x: &(PermId, PermId)| x.0 != atk[k - 1])
                {
                    blocks.push((atk[k - 1], b));
                }
            }
            let mut h = g.clone();
            combat::resolve_blocks(&mut h, P, atk.clone(), Q, blocks.clone(), &mut 0).unwrap();
            life::check_state(&mut h).unwrap();
            if h.player(Q).alive {
                let names = |v: &[PermId]| v.iter().map(|&m| g.perm(m).name).collect::<Vec<_>>().join(", ");
                let q = g.player(Q);
                failed.push(format!(
                    "{helper}: {} into {} at {} life, {} poison",
                    names(&atk),
                    names(&blockers),
                    q.life,
                    q.poison
                ));
                break;
            }
        }
    }
    (claims, failed)
}

#[test]
fn a_claimed_kill_kills_however_the_defender_blocks() {
    let helpers = [
        "",
        "Blood Artist",
        "Zulaport Cutthroat",
        "Cruel Celebrant",
        "The Meathook Massacre",
        "Falkenrath Noble",
        "Daxos, Blessed by the Sun",
        "South Wind Avatar",
        "Conclave Mentor",
        "Platinum Angel",
        "Gisela, Blade of Goldnight",
    ];
    let (claims, failed) = claimed_kills(&helpers, 6000);
    assert!(claims > 300, "{claims}");
    assert!(failed.is_empty(), "{} of {claims}: {:#?}", failed.len(), &failed[..failed.len().min(5)]);
}

#[test]
fn a_claimed_kill_through_phyrexian_unlife_kills() {
    let (claims, failed) = claimed_kills(&["Phyrexian Unlife"], 20000);
    assert!(claims > 0);
    assert!(failed.is_empty(), "{} of {claims}: {:#?}", failed.len(), &failed[..failed.len().min(5)]);
}

// ================================================================== 10, 11. the visible top card; Uro
#[test]
fn a_trial_keeps_the_top_card_only_where_its_player_may_see_it() {
    let top_of = |board: Option<(PlayerId, &str)>| {
        let mut g = seat3("cloud");
        fill(&mut g, P, "Wastes", 60);
        let c = card(&g, "Grave Titan");
        g.player_mut(P).library.push(c);
        if let Some((q, n)) = board {
            perm(&mut g, q, n);
        }
        let mut kept = 0;
        for seed in 0..20 {
            let mut h = g.clone();
            guards::hide(&mut h, P, &mut Rng::from_u64(seed));
            kept += usize::from(h.player(P).library.last() == Some(&c));
        }
        kept
    };
    assert!(top_of(None) < 5, "hidden");
    for n in
        ["Courser of Kruphix", "Elven Chorus", "Realmwalker", "Conspicuous Snoop", "Bolas's Citadel", "Mystic Forge"]
    {
        assert_eq!(top_of(Some((P, n))), 20, "{n}");
        assert!(top_of(Some((Q, n))) < 5, "{n} of an opponent shows nothing of P's");
    }
}

#[test]
fn only_the_uro_that_escaped_stays() {
    let uro = "Uro, Titan of Nature's Wrath";
    let escaped = || {
        let mut g = seat3("cloud");
        mana(&mut g, P, 3);
        let c = card(&g, uro);
        let i = card(&g, "Island");
        g.player_mut(P).gy = vec![i, i, i, i, i, i];
        g.player_mut(P).gy.push(c);
        g
    };
    let on = |g: &Game| g.player(P).perms.iter().copied().find(|&m| g.perm(m).name == uro);
    let mut g = escaped();
    assert!(play(&mut g, "escape Uro"));
    let m = on(&g).expect("it escaped");
    // phased out and in: the same permanent
    let mut h = g.clone();
    h.perm_mut(m).phased = true;
    h.perm_mut(m).phased = false;
    life::check_state(&mut h).unwrap();
    assert!(on(&h).is_some());
    // blinked: a new object that did not escape
    let mut h = g.clone();
    sim_core::impls::t2::blink(&mut h, P, m).unwrap();
    life::check_state(&mut h).unwrap();
    assert!(on(&h).is_none(), "a blinked Uro is sacrificed");
    // a token copy of the escaped Uro did not escape either
    let mut h = g.clone();
    let c = card(&h, uro);
    let before = h.player(Q).perms.len();
    zones::enter_token_copy(&mut h, Q, c).unwrap();
    life::check_state(&mut h).unwrap();
    assert_eq!(h.player(Q).perms.len(), before, "the copy is sacrificed");
    // both triggers of a doubled enter see the escape
    let mut g = escaped();
    perm(&mut g, P, "Elesh Norn, Mother of Machines");
    assert!(play(&mut g, "escape Uro"));
    assert!(on(&g).is_some(), "with Elesh Norn");
    // countered, it is not on the battlefield, and is in one zone
    let mut g = escaped();
    answers_with(&mut g, "Counterspell", "");
    play(&mut g, "escape Uro");
    assert_eq!(places(&g, uro), ["P gy"]);
    // the next one, cast from the hand, did not escape
    let mut g = escaped();
    g.player_mut(P).gy.clear();
    let c = hand(&mut g, P, &[uro])[0];
    assert!(brain::do_cast(&mut g, P, c, None).unwrap());
    assert!(on(&g).is_none(), "cast from the hand");
}

// ================================================================== 6. a draw from an empty library
#[test]
fn a_loss_by_drawing_is_still_named_so_and_is_forgotten_by_a_player_who_could_not_lose() {
    let mut g = seat3("cloud");
    g.player_mut(P).library.clear();
    zones::draw(&mut g, P, 1, false).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.player(P).alive);
    assert_eq!(g.player(P).death_kind, "decked");
    let mut g = seat3("cloud");
    let angel = perm(&mut g, P, "Platinum Angel");
    g.player_mut(P).library.clear();
    zones::draw(&mut g, P, 1, false).unwrap();
    life::check_state(&mut g).unwrap();
    zones::bounce(&mut g, angel).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).alive, "that draw is behind it (CR 704.5b)");
}

// ================================================================== 14. a person beside a punisher is never refused
#[test]
fn a_person_may_make_the_play_that_kills() {
    let mut g = seat3("urza-mono-blue-artifacts");
    mana(&mut g, P, 3);
    g.humans.add(P, Arc::new(ScriptHuman::from_fn(|_| Answer::Decline)));
    perm(&mut g, Q, "Sheoldred, the Apocalypse");
    g.player_mut(P).life = 2;
    let c = hand(&mut g, P, &["Windfall"])[0];
    assert!(!guards::kills_caster(&g, P, c, |h| cast::cast_card(h, P, c, "hand", Ctx::default())));
}

#[test]
fn every_spell_of_the_list_ends_in_one_zone_for_the_ai_and_a_person() {
    for name in [
        "Twisted Image",
        "Invert // Invent",
        "Blazing Shoal",
        "Wild Ride",
        "Crowd's Favor",
        "Secret Identity",
        "Boomerang Basics",
        "Gut Shot",
        "Strike It Rich",
        "Cave-In",
        "Mogg Salvage",
        "Submerge",
        "Thunderclap",
        "Pyrokinesis",
        "Merchant Scroll",
        "Warrior's Oath",
        "Dizzy Spell",
        "Sea Gate Restoration // Sea Gate, Reborn",
        "Shatterskull Smashing // Shatterskull, the Hammer Pass",
        "Virtue of Courage // Embereth Blaze",
        "Curiosity",
        "Ophidian Eye",
    ] {
        for human in [false, true] {
            for beside in ["Sol Ring", "Kambal, Consul of Allocation"] {
                let mut g = seat3("cloud");
                mana(&mut g, P, 3);
                for (q, n) in
                    [(P, "Serra Angel"), (Q, "Grizzly Bears"), (Q, "Serra Angel"), (Q, "Sol Ring"), (Q, beside)]
                {
                    if g.db.id(n).is_some() {
                        let m = perm(&mut g, q, n);
                        g.perm_mut(m).sick = false;
                    }
                }
                let c = hand(&mut g, P, &[name, "Island"])[0];
                if human {
                    g.humans.add(
                        P,
                        Arc::new(ScriptHuman::from_fn(|r| {
                            if r.kind == "priority" {
                                Answer::Action(serde_json::json!({"do": "pass"}))
                            } else if r.choices.is_empty() {
                                Answer::Yes
                            } else {
                                Answer::Pick(0)
                            }
                        })),
                    );
                }
                cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
                life::check_state(&mut g).unwrap();
                let at = places(&g, name);
                assert_eq!(at.len(), 1, "{name}, a person {human}, beside {beside}: {at:?}");
            }
        }
    }
}
