//! Repairs after the fifth shared-deck review: the Finale's reading, Containment Priest and creature lands, and the
//! rest of the round by item.

use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::{cast, life, stack, turn, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{combos, urza_loop};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);
const KIN: &str = "kinnan-bonder-mana-combo";
const KR: &str = "kraum-tymna-blue-breach-midrange";
const KRENKO: &str = "krenko-mono-red-goblins";
const EDGAR: &str = "edgar-markov-mardu-vampires";
const MARWYN: &str = "marwyn-mono-green-elves";

fn big<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, f).unwrap().join().unwrap()
    })
}

fn seats(keys: &[&str]) -> Game {
    let mut g = table(keys);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..keys.len() {
        g.player_mut(PlayerId(q as u8)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

fn body(g: &mut Game, who: PlayerId, p: i32, t: i32) -> PermId {
    let m = token(g, who, p.max(1));
    g.perm_mut(m).pow = p;
    g.perm_mut(m).tgh = t;
    m
}

fn creatures(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count()
}

// ------------------------------------------------------------------ a creature land under Containment Priest

/// Dryad Arbor is a creature that wasn't cast however it comes: played or fetched, it is exiled, and nothing that
/// watches lands entering sees it
#[test]
fn a_creature_land_never_enters_past_the_priest() {
    for (priest, fetched) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut g = seats(&[MARWYN, KR]);
        perm(&mut g, P, "Rampaging Baloths");
        if priest {
            perm(&mut g, Q, "Containment Priest");
        }
        settle(&mut g);
        let before = creatures(&g, P);
        let arbor = card(&g, "Dryad Arbor");
        if fetched {
            g.player_mut(P).library = vec![arbor];
            let c = hand(&mut g, P, &["Windswept Heath"])[0];
            turn::play_land_card(&mut g, P, c, "hand").unwrap();
        } else {
            let c = hand(&mut g, P, &["Dryad Arbor"])[0];
            turn::play_land_card(&mut g, P, c, "hand").unwrap();
        }
        settle(&mut g);
        let there = g.player(P).lands.iter().filter(|&&l| g.perm(l).card() == arbor).count();
        assert_eq!(there, usize::from(!priest), "priest {priest} fetched {fetched}: {:?}", g.log);
        assert_eq!(g.player(P).exile.contains(&arbor), priest, "{:?}", g.log);
        // Baloths: a 4/4 for each land that entered (the Heath, and the Arbor where it got in)
        let entered = usize::from(fetched) + usize::from(!priest);
        assert_eq!(creatures(&g, P), before + entered, "priest {priest} fetched {fetched}: {:?}", g.log);
        assert_eq!(g.player(P).lands_played, 1);
    }
}

// ------------------------------------------------------------------ the Finale's reading

const THRASIOS_LINE: &str = "Thrasios (draw";

/// Kinnan, Basalt and Thrasios out, both creatures tapped, Finale in hand
fn finale_board() -> Game {
    let mut g = seats(&[KIN, KR, KRENKO, EDGAR]);
    for n in ["Kinnan, Bonder Prodigy", "Basalt Monolith", "Thrasios, Triton Hero"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
        g.perm_mut(m).tapped = n.contains(',');
    }
    lands(&mut g, P, "Forest", 2, false);
    hand(&mut g, P, &["Finale of Devastation"]);
    g.player_mut(P).library = vec![card(&g, "Wastes"); 10];
    for q in [Q, R, S] {
        g.player_mut(q).life = 900;
    }
    g
}

fn taken(g: &Game) -> Vec<PlayerId> {
    let i = combos::combo_index(THRASIOS_LINE).unwrap();
    if combos::ready_to_go(g, P, i) { combos::all()[i].takes.unwrap()(g, P).who } else { vec![] }
}

/// menace: one creature cannot block it, so it gets past a lone blocker
#[test]
fn one_blocker_does_not_stop_a_menace_attacker() {
    let mut g = finale_board();
    let a = body(&mut g, P, 1, 1);
    g.perm_mut(a).eot_kw.push("menace");
    body(&mut g, P, 1, 1);
    body(&mut g, R, 2, 2);
    g.player_mut(S).life = 5000;
    let mut who = taken(&g);
    who.sort_by_key(|q| q.0);
    assert_eq!(who, vec![Q, R], "{:?}", g.log);
}

/// the flying of a creature card is read as the creature will have it
#[test]
fn the_found_creature_flies_over_a_ground_blocker() {
    let mut g = finale_board();
    let birds = card(&g, "Birds of Paradise");
    g.player_mut(P).library.push(birds);
    body(&mut g, Q, 2, 2);
    g.player_mut(R).life = 5000;
    g.player_mut(S).life = 5000;
    assert_eq!(taken(&g), vec![Q], "{:?}", g.log);
}

// ------------------------------------------------------------------ W1: attackers to spare

/// the walker takes what kills it and no more; the rest stays on the player
#[test]
fn a_walker_gets_no_attacker_it_can_do_without() {
    for (powers, loyalty, sent) in [(&[1, 2, 4][..], 5, &[1, 4][..]), (&[2, 3], 3, &[3]), (&[1, 1, 5], 5, &[5])] {
        let mut g = seats(&["arzakon", KR]);
        let w = perm(&mut g, Q, "Karn, the Great Creator");
        g.perm_mut(w).loyalty = Some(loyalty);
        let atk: Vec<PermId> = powers.iter().map(|&p| body(&mut g, P, p, p)).collect();
        let mut got: Vec<i32> =
            sim_core::engine::combat::walker_attacks(&g, P, &atk, Q, &[]).iter().map(|x| g.perm(x.0).pow).collect();
        got.sort_unstable();
        assert_eq!(got, sent, "{powers:?} at {loyalty}");
    }
}

/// of the attackers one player can't block, only as many as kill it are kept from the others
#[test]
fn a_certain_kill_holds_back_no_more_than_it_needs() {
    let mut g = seats(&["arzakon", KR, KRENKO]);
    g.player_mut(Q).life = 3;
    g.player_mut(R).life = 3;
    let atk: Vec<PermId> = (0..2).map(|_| body(&mut g, P, 3, 3)).collect();
    let split = sim_core::engine::combat::split_attack(&g, P, Q, &atk, &[]);
    let at = |q| split.iter().find(|x| x.0 == q).map_or(0, |x| x.1.len());
    assert_eq!((at(Q), at(R)), (1, 1), "{split:?}");
}

// ------------------------------------------------------------------ mandatory loops run until a player is out

/// every drain with every feeder, started by a life gain and by a life loss: nothing cuts the loop short
#[test]
fn a_drain_and_a_feeder_run_until_the_opponents_are_out() {
    for drain in sim_core::impls::t4::DRAINERS {
        for feeder in sim_core::impls::t4::FEEDERS {
            for by_loss in [false, true] {
                let mut g = seats(&[MARWYN, KR]);
                perm(&mut g, P, drain);
                perm(&mut g, P, feeder);
                settle(&mut g);
                if by_loss {
                    life::lose_life(&mut g, Q, 1, Some(P), "burn", None).unwrap();
                } else {
                    life::gain(&mut g, P, 1).unwrap();
                }
                settle(&mut g);
                assert!(!g.player(Q).alive, "{drain} + {feeder} (loss {by_loss}): Q at {}", g.player(Q).life);
            }
        }
    }
}

// ------------------------------------------------------------------ a land put onto the battlefield

/// "enters tapped unless ..." is the land's own, fetched as well as played
#[test]
fn a_fetched_land_asks_its_own_condition() {
    for (name, basics, tapped) in [
        ("Canopy Vista", 0, true),
        ("Canopy Vista", 2, false),
        ("Prairie Stream", 0, true),
        ("Prairie Stream", 2, false),
    ] {
        let mut g = seats(&[KR, KRENKO]);
        lands(&mut g, P, "Swamp", basics, false);
        let found = card(&g, name);
        g.player_mut(P).library = vec![found];
        let c = hand(&mut g, P, &["Flooded Strand"])[0];
        turn::play_land_card(&mut g, P, c, "hand").unwrap();
        settle(&mut g);
        let l = g.player(P).lands.iter().copied().find(|&l| g.perm(l).card() == found).expect("fetched");
        assert_eq!(g.perm(l).tapped, tapped, "{name} with {basics} basics: {:?}", g.log);
    }
}

// ------------------------------------------------------------------ searches

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cs;
}

/// a person who takes the first choice of everything, and what they were offered in searches
fn searcher(g: &mut Game) -> Arc<Mutex<Vec<Vec<String>>>> {
    let asked: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
    let seen = asked.clone();
    let h = ScriptHuman::from_fn(move |r| {
        if r.kind == "search" {
            seen.lock().unwrap().push(r.choices.clone());
        }
        match r.kind {
            "priority" | "respond" => Answer::Action(serde_json::json!({"do": "pass"})),
            _ if r.choices.is_empty() => Answer::Yes,
            _ => Answer::Pick(0),
        }
    });
    g.humans.add(P, Arc::new(h));
    asked
}

/// floating mana of every colour (a person pays from the pool)
fn fill_pool(g: &mut Game) {
    for col in ['W', 'U', 'B', 'R', 'G'] {
        g.player_mut(P).pool.add(col, 4);
    }
}

/// Archivist of Oghma sees every search once, the AI's and a person's, whether it finds anything or not
#[test]
fn every_search_is_shuffled_and_seen_once() {
    let found = ["Island", "Island", "Sol Ring", "Swamp", "Forest"];
    for name in ["Demonic Tutor", "Vampiric Tutor", "Nature's Lore", "Farseek", "Rampant Growth", "Cultivate"] {
        for person in [false, true] {
            for empty in [false, true] {
                let mut g = seats(&[KR, KRENKO]);
                perm(&mut g, Q, "Archivist of Oghma");
                settle(&mut g);
                lands(&mut g, P, "Bayou", 3, false);
                lands(&mut g, P, "Underground Sea", 2, false);
                if empty {
                    library(&mut g, P, &["Lightning Bolt", "Lightning Bolt"]);
                } else {
                    library(&mut g, P, &found);
                }
                // Demonic and Vampiric Tutor always find a card
                if empty && name.ends_with("Tutor") {
                    continue;
                }
                let life = g.player(Q).life;
                if person {
                    searcher(&mut g);
                    fill_pool(&mut g);
                    let c = hand(&mut g, P, &[name])[0];
                    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None, "{name}");
                } else {
                    let c = hand(&mut g, P, &[name])[0];
                    assert!(brain::do_cast(&mut g, P, c, None).unwrap(), "{name}");
                }
                settle(&mut g);
                assert_eq!(g.player(Q).life, life + 1, "{name} person {person} empty {empty}: {:?}", g.log);
            }
        }
    }
}

/// "search your library for a card" has no quality to fail to find (CR 701.23d)
#[test]
fn a_search_for_any_card_offers_no_way_out() {
    for name in ["Demonic Tutor", "Diabolic Tutor", "Vampiric Tutor", "Imperial Seal", "Gamble", "Intuition"] {
        let mut g = seats(&[KR, KRENKO]);
        fill_pool(&mut g);
        library(&mut g, P, &["Island", "Sol Ring", "Swamp", "Forest"]);
        let asked = searcher(&mut g);
        let c = hand(&mut g, P, &[name])[0];
        assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None, "{name}");
        settle(&mut g);
        let asked = asked.lock().unwrap();
        assert!(!asked.is_empty(), "{name} asked");
        assert!(asked.iter().all(|c| c.iter().all(|x| x != "find nothing")), "{name}: {asked:?}");
    }
}

// ------------------------------------------------------------------ creatures that die together

/// a death watcher among them, first in the order, still sees the rest die
#[test]
fn creatures_hit_together_die_together() {
    for name in ["Golgari Charm", "Doomwake Giant", "Thundermaw Hellkite", "Olivia's Wrath"] {
        let mut g = seats(&[KR, KRENKO]);
        let artist = perm(&mut g, Q, "Zulaport Cutthroat");
        g.perm_mut(artist).fly = true;
        for _ in 0..3 {
            let m = body(&mut g, Q, 1, 1);
            g.perm_mut(m).fly = true;
        }
        if name == "Olivia's Wrath" {
            perm(&mut g, P, "Vampire Nighthawk"); // one Vampire: -1/-1
        }
        settle(&mut g);
        let (mine, theirs) = (g.player(P).life, g.player(Q).life);
        if name == "Doomwake Giant" || name == "Thundermaw Hellkite" {
            let c = card(&g, name);
            zones::enter(&mut g, P, c, zones::Enter::default()).unwrap();
        } else {
            fill_pool(&mut g);
            searcher(&mut g);
            let c = hand(&mut g, P, &[name])[0];
            if name == "Golgari Charm" {
                // (a person is not asked for the Charm's mode: reported open)
                let ctx = Ctx { mode: Some("shrink"), ..Ctx::default() };
                cast::cast_card(&mut g, P, c, "hand", ctx).unwrap();
            } else {
                assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None, "{name}");
            }
        }
        settle(&mut g);
        assert_eq!(creatures(&g, Q), 0, "{name}: {:?}", g.log);
        assert_eq!((g.player(P).life, g.player(Q).life), (mine - 4, theirs + 4), "{name}: {:?}", g.log);
    }
}

// ------------------------------------------------------------------ damage stays on a creature

/// two sources' damage in one turn adds up, a sweep's too, and it is gone after the turn
#[test]
fn damage_adds_up_until_cleanup() {
    let mut g = seats(&[KR, KRENKO]);
    let m = body(&mut g, Q, 4, 4);
    life::damage_creatures(&mut g, P, None, &[(m, 2)]).unwrap();
    assert!(g.perm(m).on_bf);
    life::damage_creatures(&mut g, P, None, &[(m, 1)]).unwrap();
    assert!(g.perm(m).on_bf, "3 of 4");
    life::damage_creatures(&mut g, P, None, &[(m, 1)]).unwrap();
    assert!(!g.perm(m).on_bf, "4 of 4: {:?}", g.log);

    let n = body(&mut g, Q, 4, 4);
    life::damage_creatures(&mut g, P, None, &[(n, 3)]).unwrap();
    turn::step_start(&mut g, Q).unwrap();
    life::damage_creatures(&mut g, P, None, &[(n, 3)]).unwrap();
    assert!(g.perm(n).on_bf, "last turn's damage is gone: {:?}", g.log);
}

// ------------------------------------------------------------------ a partial kill against the whole table

/// the Finale now reaches one opponent; next turn, with Kinnan, Thrasios and a third creature untapped, all of them. It
/// is kept, unless the opponent it takes out now is the one who threatens most
#[test]
fn a_partial_kill_waits_for_the_table_unless_it_takes_the_threat() {
    for threat in [R, Q] {
        let mut g = finale_board();
        body(&mut g, P, 2, 2);
        let m = body(&mut g, P, 2, 2);
        g.perm_mut(m).tapped = true;
        body(&mut g, R, 2, 2);
        g.player_mut(S).life = 900;
        for n in ["Sol Ring", "Mana Crypt", "Thran Dynamo"] {
            perm(&mut g, threat, n);
        }
        settle(&mut g);
        let taken = taken(&g);
        assert!(!taken.is_empty() && !taken.contains(&R), "{taken:?}");
        let offered = brain::main_options(&mut g, P, false).unwrap().iter().any(|o| o.label.contains(THRASIOS_LINE));
        assert_eq!(offered, taken.contains(&threat), "threat {threat:?}, taken {taken:?}: {:?}", g.log);
    }
}

// ------------------------------------------------------------------ Urza's odds on a full library

/// an Urza board with every kind of draw engine still among some ninety cards
fn urza_full(seed: u64) -> Game {
    let mut g = table_with(&["urza-mono-blue-artifacts", KR, KRENKO, EDGAR], seed, 40);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    lands(&mut g, P, "Island", 3, false);
    let engines = [
        "Walking Ballista",
        "Fabricate",
        "Trinket Mage",
        "Mystic Forge",
        "The One Ring",
        "Sensei's Divining Top",
        "Thought Monitor",
        "Thoughtcast",
        "Brainstorm",
        "Ponder",
    ];
    let mut library: Vec<CardId> = engines.iter().map(|n| card(&g, n)).collect();
    for (n, k) in [("Island", 45), ("Counterspell", 15), ("Mind Stone", 22)] {
        library.extend(std::iter::repeat_n(card(&g, n), k));
    }
    g.player_mut(P).library = library;
    for n in ["Urza, Lord High Artificer", "Basalt Monolith", "Rings of Brighthearth"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    g
}

/// too many states to work out: the odds are played out, in well under a second, and hold against the loop itself
#[test]
fn urzas_odds_on_a_full_library_are_quick_and_hold() {
    big(|| {
        let i = combos::combo_index("Power Artifact / Rings of Brighthearth + Monolith").unwrap();
        let start = std::time::Instant::now();
        let odds = urza_loop::chance(&urza_full(1), P, &[]).unwrap();
        let took = start.elapsed();
        assert!(took.as_millis() < 1500, "{took:?}");
        let (games, mut wins) = (600, 0);
        for seed in 0..games {
            let mut g = urza_full(seed);
            assert!(combos::ready_to_go(&g, P, i), "control: offered");
            combos::attempt(&mut g, P, i as i64).unwrap();
            settle(&mut g);
            wins += u32::from([Q, R, S].iter().all(|&q| !g.player(q).alive));
        }
        let (want, sd) = (odds * f64::from(games as u32), (odds * (1.0 - odds) * f64::from(games as u32)).sqrt());
        eprintln!("odds {odds:.3} in {took:?}; won {wins} of {games}");
        assert!((want - f64::from(wins)).abs() < 4.0 * sd + 1.0, "offered at {want:.0} of {games}, won {wins}");
    });
}
