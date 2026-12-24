//! Repairs after the fifth shared-deck review: the Finale's reading, Containment Priest and creature lands, and the
//! rest of the round by item.

use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::{cast, combat, life, stack, turn, zones};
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

// ------------------------------------------------------------------ claims of the other lines against play

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn roll(&mut self, n: u64) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n) as usize
    }
    fn one<'a>(&mut self, names: &[&'a str]) -> &'a str {
        names[self.roll(names.len() as u64)]
    }
    fn of(&mut self, odds: u64) -> bool {
        self.roll(odds) != 0
    }
}

/// p's main phase at a table where the opponents have random life, libraries, creatures and whatever stops a line
fn hostile(key: &str, seed: u64, d: &mut Dice) -> Game {
    const LOCKS: [&str; 16] = [
        "Authority of the Consuls",
        "Soul Warden",
        "Rest in Peace",
        "Leyline of Sanctity",
        "Platinum Angel",
        "Blind Obedience",
        "Ghostly Prison",
        "Propaganda",
        "Containment Priest",
        "Cursed Totem",
        "Aven Mindcensor",
        "Rule of Law",
        "Phyrexian Unlife",
        "Shalai, Voice of Plenty",
        "Drannith Magistrate",
        "Collector Ouphe",
    ];
    let mut g = table_with(&[key, KR, KRENKO, EDGAR], seed, 40);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    for q in [Q, R, S] {
        g.player_mut(q).life = [1, 6, 14, 40, 95, 900][d.roll(6)];
        let keep = 1 + d.roll(60);
        g.player_mut(q).library.truncate(keep);
        for _ in 0..d.roll(4) {
            let (pow, tgh) = (1 + d.roll(9) as i32, 1 + d.roll(18) as i32);
            let m = body(&mut g, q, pow, tgh);
            if !d.of(4) {
                g.perm_mut(m).fly = true;
            }
        }
        if !d.of(5) {
            let n = d.one(&LOCKS);
            if g.db.id(n).is_some() {
                perm(&mut g, q, n);
            }
        }
    }
    g
}

/// boards of a line until `want` claims were played out: (claims, boards, takes that did not happen, deaths not claimed)
fn claims_against_play(
    lines: &[&str],
    want: usize,
    build: impl Fn(u64, &mut Dice) -> Game,
) -> (usize, u64, Vec<String>, usize) {
    let (mut claims, mut wrong_yes, mut wrong_no, mut seed) = (0, vec![], 0, 0);
    while claims < want && seed < 20_000 {
        let mut d = Dice::new(seed + 1);
        let mut g = build(seed, &mut d);
        settle(&mut g);
        seed += 1;
        let ready: Vec<usize> = lines
            .iter()
            .map(|n| combos::combo_index(n).unwrap_or_else(|| panic!("{n}")))
            .filter(|&i| combos::ready_to_go(&g, P, i))
            .collect();
        if ready.is_empty() {
            continue;
        }
        let i = ready[d.roll(ready.len() as u64)];
        let takes = combos::all()[i].takes.unwrap()(&g, P);
        if takes.who.is_empty() || takes.chance.is_some() {
            continue;
        }
        claims += 1;
        combos::attempt(&mut g, P, i as i64).unwrap();
        settle(&mut g);
        let alive: Vec<PlayerId> = takes.who.iter().copied().filter(|&q| g.player(q).alive).collect();
        if !alive.is_empty() {
            wrong_yes.push(format!("seed {}: {} claimed {:?}, alive {alive:?}", seed - 1, lines[0], takes.who));
        }
        wrong_no += usize::from([Q, R, S].iter().any(|q| !g.player(*q).alive && !takes.who.contains(q)));
    }
    (claims, seed, wrong_yes, wrong_no)
}

fn holds_in_play(lines: &[&str], build: impl Fn(u64, &mut Dice) -> Game + Send) {
    big(|| {
        let (claims, boards, wrong_yes, wrong_no) = claims_against_play(lines, 300, build);
        eprintln!(
            "PLAYOUT {}: {boards} boards, {claims} claims, wrong yes {}, wrong no {wrong_no}",
            lines[0],
            wrong_yes.len()
        );
        assert!(claims >= 300, "only {claims} claims on {boards} boards");
        assert!(wrong_yes.is_empty(), "{} wrong: {:?}", wrong_yes.len(), &wrong_yes[..wrong_yes.len().min(8)]);
    });
}

fn creature_out(g: &mut Game, name: &str) {
    let m = perm(g, P, name);
    g.perm_mut(m).sick = false;
}

#[test]
fn horror_claims_hold_in_play() {
    const ROCKS: [&str; 5] = ["Mox Amber", "Sol Ring", "Mox Opal", "Grim Monolith", "Mana Vault"];
    holds_in_play(&["Hullbreaker Horror + Kinnan + two rocks cast between each other"], |seed, d| {
        let mut g = hostile(KIN, seed, d);
        creature_out(&mut g, "Kinnan, Bonder Prodigy");
        perm(&mut g, P, d.one(&ROCKS));
        let second = d.one(&ROCKS);
        if !g.player(P).perms.iter().any(|&m| &*g.perm(m).name == second) {
            hand(&mut g, P, &[second]);
        }
        if d.of(2) {
            creature_out(&mut g, "Hullbreaker Horror");
        } else {
            hand(&mut g, P, &["Hullbreaker Horror"]);
        }
        lands(&mut g, P, "Island", 4 + d.roll(5), false);
        lands(&mut g, P, "Forest", d.roll(5), false);
        match d.roll(4) {
            0 => creature_out(&mut g, "Thrasios, Triton Hero"),
            1 => {
                let t = card(&g, "Thrasios, Triton Hero");
                g.player_mut(P).library.retain(|&c| c != t);
            }
            _ => {}
        }
        if d.of(3) {
            hand(&mut g, P, &["Finale of Devastation"]);
        }
        if d.of(3) {
            let b = card(&g, "Walking Ballista");
            g.player_mut(P).library.push(b);
        }
        for _ in 0..d.roll(3) {
            let (pow, tgh) = (1 + d.roll(4) as i32, 1 + d.roll(4) as i32);
            body(&mut g, P, pow, tgh);
        }
        g
    });
}

#[test]
fn horror_and_urza_claims_hold_in_play() {
    const FREE: [&str; 6] =
        ["Ornithopter", "Mishra's Bauble", "Mox Opal", "Lotus Petal", "Welding Jar", "Tormod's Crypt"];
    holds_in_play(&["Hullbreaker Horror + Urza / Sol Ring + free artifacts"], |seed, d| {
        let mut g = hostile("urza-mono-blue-artifacts", seed, d);
        if d.of(4) {
            creature_out(&mut g, "Urza, Lord High Artificer");
        }
        if !d.of(2) {
            perm(&mut g, P, "Sol Ring");
        }
        if d.of(2) {
            creature_out(&mut g, "Hullbreaker Horror");
        } else {
            hand(&mut g, P, &["Hullbreaker Horror"]);
        }
        let first = d.roll(6);
        hand(&mut g, P, &[FREE[first]]);
        if d.of(2) {
            perm(&mut g, P, FREE[(first + 1 + d.roll(5)) % 6]);
        }
        lands(&mut g, P, "Island", 3 + d.roll(8), false);
        // (the line's payoff: in hand, or still to be found)
        if d.of(3) {
            hand(&mut g, P, &["Walking Ballista"]);
        } else {
            let b = card(&g, "Walking Ballista");
            g.player_mut(P).library.push(b);
        }
        g
    });
}

#[test]
fn godo_claims_hold_in_play() {
    const LINES: [&str; 11] = [
        "Godo + Helm of the Host (Hammer of Nazahn out)",
        "Godo + Helm of the Host (Brass Squire attaches)",
        "Godo + Helm of the Host (Magnetic Theft attaches)",
        "Godo + Helm of the Host (equip {5})",
        "Godo + Peter Parker's Camera copies the enter trigger",
        "Godo + Hammer first, then a copy spell on Godo",
        "Godo + Hammer first, then Cursed Mirror / Sculpting Steel as Godo",
        "Godo + Hammer first, then Jaxis copies Godo",
        "Dualcaster Mage + a copy spell",
        "Goblin Welder + Goblin Engineer, then Godo",
        "Godo already out, Hammer out: Cursed Mirror / Sculpting Steel as a second Godo",
    ];
    holds_in_play(&LINES, |seed, d| {
        let mut g = hostile(KR, seed, d);
        let family = d.roll(8);
        hand(&mut g, P, &["Godo, Bandit Warlord"]);
        for n in ["Helm of the Host", "Hammer of Nazahn"] {
            let c = card(&g, n);
            g.player_mut(P).library.push(c);
        }
        if family != 3 && d.of(2) {
            perm(&mut g, P, "Hammer of Nazahn");
        }
        match family {
            0 => creature_out(&mut g, "Brass Squire"),
            1 => {
                hand(&mut g, P, &["Magnetic Theft"]);
            }
            2 => {
                perm(&mut g, P, "Peter Parker's Camera");
            }
            4 => {
                hand(&mut g, P, &[d.one(&["Twinflame", "Molten Duplication", "Heat Shimmer", "Electroduplicate"])]);
                if d.of(2) {
                    hand(&mut g, P, &["Dualcaster Mage"]);
                    creature_out(&mut g, "Ornithopter");
                }
            }
            5 => {
                hand(&mut g, P, &[d.one(&["Cursed Mirror", "Sculpting Steel"])]);
            }
            6 => creature_out(&mut g, "Jaxis, the Troublemaker"),
            7 => {
                creature_out(&mut g, "Goblin Welder");
                hand(&mut g, P, &["Goblin Engineer"]);
                perm(&mut g, P, "Mind Stone");
            }
            _ => {}
        }
        if family == 7 && !d.of(3) {
            perm(&mut g, P, "Sol Ring");
        }
        lands(&mut g, P, "Mountain", 6 + d.roll(10), false);
        for _ in 0..d.roll(2) {
            body(&mut g, P, 2, 2);
        }
        g
    });
}

#[test]
fn prismari_claims_hold_in_play() {
    holds_in_play(
        &["Scion as Prismari + Underworld Breach + Manamorphose + Brain Freeze (at the table)"],
        |seed, d| {
            let mut g = hostile("scion_retired", seed, d);
            creature_out(&mut g, "Scion of the Ur-Dragon");
            let prismari = card(&g, "Prismari, the Inspiration");
            g.player_mut(P).library.retain(|&c| c != prismari);
            g.player_mut(P).library.push(prismari);
            if d.of(2) {
                perm(&mut g, P, "Underworld Breach");
            } else {
                hand(&mut g, P, &["Underworld Breach"]);
            }
            hand(&mut g, P, &["Manamorphose", "Brain Freeze"]);
            for _ in 0..d.roll(30) {
                let c = card(&g, "Island");
                g.player_mut(P).gy.push(c);
            }
            lands(&mut g, P, "Steam Vents", 3 + d.roll(10), false);
            lands(&mut g, P, "Forest", d.roll(3), false);
            g
        },
    );
}

#[test]
fn wrathful_claims_hold_in_play() {
    holds_in_play(&["Wrathful Red Dragon + Blasphemous Act"], |seed, d| {
        let mut g = hostile("miirym-temur-dragons", seed, d);
        creature_out(&mut g, "Wrathful Red Dragon");
        if !d.of(3) {
            creature_out(&mut g, "Miirym, Sentinel Wyrm");
        }
        if !d.of(4) {
            creature_out(&mut g, "Twinflame Tyrant");
        }
        hand(&mut g, P, &["Blasphemous Act"]);
        lands(&mut g, P, "Mountain", 2 + d.roll(8), false);
        g
    });
}

/// Phyrexian Unlife with life left outlasts any one attack; unlimited damage still gets there, ten poison after the
/// last life (the Finale's claim, then Urza's loop played out)
#[test]
fn unlife_outlasts_one_attack_but_not_unlimited_damage() {
    big(|| {
        let mut g = finale_board();
        body(&mut g, P, 1, 1);
        g.player_mut(R).life = 5000;
        g.player_mut(S).life = 5000;
        assert_eq!(taken(&g), vec![Q]);
        perm(&mut g, Q, "Phyrexian Unlife");
        settle(&mut g);
        assert_eq!(taken(&g), Vec::<PlayerId>::new());

        let i = combos::combo_index("Power Artifact / Rings of Brighthearth + Monolith").unwrap();
        let mut wins = 0;
        for seed in 0..40 {
            let mut g = urza_full(seed);
            perm(&mut g, Q, "Phyrexian Unlife");
            settle(&mut g);
            combos::attempt(&mut g, P, i as i64).unwrap();
            settle(&mut g);
            // (the loop finds its Ballista or not; when it does, the player under Unlife goes too)
            assert_eq!(g.player(Q).alive, g.player(R).alive, "seed {seed}: Q at {}", g.player(Q).life);
            wins += u32::from(!g.player(Q).alive);
        }
        assert!(wins >= 20, "{wins} of 40");
    });
}

// ------------------------------------------------------------------ L1: every "leaves" effect with an owner gone

/// every card with code for leaving the battlefield goes with an eliminated owner, its own or stolen, without a panic
#[test]
fn every_leaves_effect_survives_its_owner_leaving() {
    big(|| {
        let (db, code) = (db(), registry());
        let names: Vec<&str> = db
            .iter()
            .filter(|d| db.id(&d.name).and_then(|c| code.get(c)).is_some_and(|i| i.leaves.is_some()))
            .map(|d| &*d.name)
            .collect();
        assert!(names.len() >= 20, "{names:?}");
        for name in names {
            for stolen in [false, true] {
                let mut g = seats(&[KR, KRENKO, EDGAR]);
                body(&mut g, P, 2, 2);
                body(&mut g, R, 2, 2);
                perm(&mut g, P, "Sol Ring");
                perm(&mut g, R, "Rhystic Study");
                hand(&mut g, R, &["Swords to Plowshares"]);
                let m = perm(&mut g, Q, name);
                settle(&mut g);
                if stolen && g.perm(m).on_bf {
                    gain_control(&mut g, P, m, Duration::Permanent);
                    settle(&mut g);
                }
                g.player_mut(Q).life = 0;
                life::check_state(&mut g).unwrap();
                settle(&mut g);
                assert!(!g.player(Q).alive, "{name}");
                for pl in &g.players {
                    let left = pl.perms.iter().filter(|&&x| g.perm(x).orig == Q).count();
                    assert_eq!(left, 0, "{name} stolen {stolen}: {:?}", g.log);
                }
            }
        }
    });
}

// ------------------------------------------------------------------ an attacker joins the attack once

/// Paladin Class watches its owner's attacks; it makes no attackers. One 3/3 swings for 3, whoever has the Class
#[test]
fn a_watched_attack_is_not_dealt_twice() {
    for (attacker, class) in [(Q, P), (P, P)] {
        let mut g = seats(&[KR, KRENKO, EDGAR]);
        perm(&mut g, class, "Paladin Class");
        let m = body(&mut g, attacker, 3, 3);
        g.perm_mut(m).sick = false;
        settle(&mut g);
        g.active = Some(attacker);
        let before: i32 = g.players.iter().map(|x| x.life).sum();
        combat::combat(&mut g, attacker).unwrap();
        assert_eq!(before - g.players.iter().map(|x| x.life).sum::<i32>(), 3, "{:?}", g.log);
    }
}

/// no card's attack trigger hands back a creature that is already attacking: what it returns joins the attack
#[test]
fn no_attack_trigger_returns_an_attacker() {
    big(|| {
        let (db, code) = (db(), registry());
        let mut seen = 0;
        for d in db.iter() {
            let Some(f) = db.id(&d.name).and_then(|c| code.get(c)).and_then(|i| i.attack) else { continue };
            seen += 1;
            for who in [P, Q] {
                let mut g = seats(&[KR, KRENKO, EDGAR]);
                let src = perm(&mut g, P, &d.name);
                let atk = [body(&mut g, who, 3, 3), body(&mut g, who, 2, 2)];
                for m in atk {
                    g.perm_mut(m).tapped = true;
                }
                settle(&mut g);
                if !g.perm(src).on_bf {
                    continue;
                }
                g.active = Some(who);
                let made = f(&mut g, src, who, &atk, R).unwrap();
                assert!(made.iter().all(|m| !atk.contains(m)), "{}: {made:?} of {atk:?}", d.name);
            }
        }
        assert!(seen >= 100, "{seen}");
    });
}
