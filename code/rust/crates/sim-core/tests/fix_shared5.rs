//! Fourth repair round on the shared-cause set: what a line delivers follows from its real finisher (Urza's {5}, the
//! draw loops, the rocks under Hullbreaker Horror, Agent of Treachery blinked without end), and the windows the table
//! and a person get before a shortcut loop. The review's own attacks are in `adv_fix_shared3.rs`.

use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::{life, stack};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);
const JIN: &str = "jin_gitaxias_retired";
const KIN: &str = "kinnan-bonder-mana-combo";
const CHU: &str = "chulane-bant-value-combo";
const BRAGO: &str = "brago-azorius-blink-control";
const YW: &str = "yawgmoth-mono-black-aristocrats";

fn four(key: &str) -> Game {
    let mut g =
        table(&[key, "kraum-tymna-blue-breach-midrange", "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"]);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    g.player_mut(P).hand.clear();
    g
}

/// P's library: forty Wastes, then `names`, the last one on top
fn lib(g: &mut Game, names: &[&str]) {
    let mut v = vec![card(g, "Wastes"); 40];
    v.extend(names.iter().map(|n| card(g, n)));
    g.player_mut(P).library = v;
}

fn ps(g: &mut Game, names: &[&str]) {
    for n in names {
        let m = perm(g, P, n);
        g.perm_mut(m).sick = false;
    }
}

fn idx(part: &str) -> usize {
    combos::combo_index(part).unwrap_or_else(|| panic!("no line {part}"))
}

/// "-" not offered, "W" a full win, "L" offered and no win by itself, else the seats taken out
fn show(g: &Game, part: &str) -> String {
    let i = idx(part);
    if !combos::ready_to_go(g, P, i) {
        return "-".into();
    }
    let Some(f) = combos::all()[i].takes else { return "L".into() };
    let t = f(g, P);
    if t.full(g, P) { "W".into() } else { t.who.iter().map(|q| q.0.to_string()).collect() }
}

fn go(g: &mut Game, part: &str) {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn_scoped(s, || {
                combos::attempt(g, P, idx(part) as i64).unwrap();
                stack::settle_stack(g).unwrap();
                life::check_state(g).unwrap();
            })
            .unwrap()
            .join()
            .unwrap();
    });
}

fn alive(g: &Game) -> [bool; 3] {
    [Q, R, S].map(|q| g.player(q).alive)
}

// ================================================================== Urza's {5}
const MONOLITH: &str = "Power Artifact";

fn urza(library: &[&str]) -> Game {
    let mut g = four(JIN);
    ps(&mut g, &["Rings of Brighthearth", "Basalt Monolith", "Urza, Lord High Artificer"]);
    lands(&mut g, P, "Island", 2, false);
    lib(&mut g, library);
    g
}

#[test]
fn a_ballista_or_a_launcher_urza_finds_free_is_no_finisher() {
    // X = 0, and no haste for {T}
    assert_eq!(show(&urza(&["Walking Ballista"]), MONOLITH), "-");
    assert_eq!(show(&urza(&["Rocket Launcher"]), MONOLITH), "-");
    // the {5} shuffles each time: the Staff found first draws the Ballista, which is cast for real; the Ballista found
    // first is cast for X = 0. Offered at that half
    let g = urza(&["Staff of Domination", "Walking Ballista"]);
    let takes = combos::all()[idx(MONOLITH)].takes.unwrap()(&g, P);
    assert_eq!(takes.chance, Some(0.5));
    assert_eq!(show(&urza(&["Thassa's Oracle"]), MONOLITH), "W");
}

#[test]
fn urza_finds_a_reservoir_only_with_spells_to_feed_it() {
    let mut names = vec!["Mind Stone"; 20];
    names.push("Aetherflux Reservoir");
    let mut g = urza(&names);
    assert_eq!(show(&g, MONOLITH), "W");
    perm(&mut g, Q, "Platinum Angel");
    assert_eq!(show(&g, MONOLITH), "23", "the Reservoir's shots are damage");
    assert_eq!(show(&urza(&["Mind Stone", "Sol Ring", "Aetherflux Reservoir"]), MONOLITH), "-", "it can't pay 50");
}

// ================================================================== Agent of Treachery blinked without end
fn agent_board(name: &str) -> (Game, &'static str) {
    let mut g = four(BRAGO);
    let part = match name {
        "kitten" => {
            ps(&mut g, &["Displacer Kitten", "Archaeomancer", "Peregrine Drake", "Agent of Treachery"]);
            lands(&mut g, P, "Plains", 3, false);
            hand(&mut g, P, &["Momentary Blink"]);
            "Displacer Kitten +"
        }
        "flicker" => {
            ps(&mut g, &["Archaeomancer", "Peregrine Drake", "Agent of Treachery"]);
            lands(&mut g, P, "Island", 5, false);
            hand(&mut g, P, &["Ghostly Flicker"]);
            "Peregrine Drake + Archaeomancer"
        }
        _ => {
            ps(&mut g, &["Deadeye Navigator", "Peregrine Drake", "Agent of Treachery"]);
            lands(&mut g, P, "Island", 5, false);
            "Peregrine Drake + Deadeye"
        }
    };
    (g, part)
}

#[test]
fn the_agent_loop_takes_every_permanent_and_makes_the_mana() {
    for name in ["kitten", "flicker", "deadeye"] {
        let (mut g, part) = agent_board(name);
        let mut theirs: Vec<PermId> = vec![];
        for q in [Q, R, S] {
            theirs.push(perm(&mut g, q, "Llanowar Elves"));
            theirs.extend(lands(&mut g, q, "Forest", 2, false));
        }
        let hexproof = perm(&mut g, Q, "Invisible Stalker");
        assert_eq!(show(&g, part), "L", "{name}");
        let label = format!("combo: {}", combos::all()[idx(part)].name);
        let u =
            brain::main_options(&mut g, P, false).unwrap().iter().find(|o| o.label.contains(&label)).map(|o| o.utility);
        assert!(u.is_some_and(|u| u > 8.0 && u < 14.0), "{name}: {u:?}");
        go(&mut g, part);
        assert_eq!((g.winner, alive(&g)), (None, [true; 3]), "{name}");
        let pl = g.player(P);
        let stolen = |m: &PermId| pl.perms.contains(m) || pl.lands.contains(m);
        assert!(theirs.iter().all(stolen), "{name}: every permanent it can target");
        assert!(!stolen(&hexproof), "{name}: hexproof");
        assert!(theirs.iter().all(|m| pl.perms.iter().filter(|x| *x == m).count() <= 1), "{name}: listed once");
        assert!(g.player(P).mana.total() >= 100, "{name}: {}", g.player(P).mana.total());
    }
}

// ================================================================== the draw loops' finisher
fn aluren(library: &[&str]) -> Game {
    let mut g = four(CHU);
    ps(&mut g, &["Aluren", "Chulane, Teller of Tales"]);
    hand(&mut g, P, &["Shrieking Drake"]);
    lib(&mut g, library);
    g
}

#[test]
fn a_draw_loop_needs_a_finisher_and_the_draws() {
    const LINE: &str = "Aluren + Chulane";
    assert_eq!(show(&aluren(&["Thassa's Oracle"]), LINE), "W");
    assert_eq!(show(&aluren(&["Laboratory Maniac"]), LINE), "W");
    assert_eq!(show(&aluren(&[]), LINE), "-", "drawing the library wins nothing");
    for stop in ["Notion Thief", "Narset, Parter of Veils"] {
        let mut g = aluren(&["Thassa's Oracle"]);
        perm(&mut g, Q, stop);
        assert_eq!(show(&g, LINE), "-", "{stop}");
    }
    // Craterhoof attacks: an opponent who can't lose is spared, the ones it can reach are not
    let mut g = aluren(&["Craterhoof Behemoth"]);
    lands(&mut g, P, "Forest", 8, false);
    for _ in 0..3 {
        token(&mut g, P, 1);
    }
    // (the last Drake's trigger returns a creature, so five stay, +5/+5: Chulane 7, three tokens 6 each and Craterhoof
    // 10 are 35, which takes nobody from 40)
    assert_eq!(show(&g, LINE), "-");
    for q in [Q, R, S] {
        g.player_mut(q).life = 6;
    }
    assert_eq!(show(&g, LINE), "W");
    perm(&mut g, Q, "Platinum Angel");
    assert_eq!(show(&g, LINE), "23");
}

// ================================================================== Hullbreaker Horror + Kinnan
fn horror(rock: &str, held: &str, library: &[&str]) -> Game {
    let mut g = four(KIN);
    ps(&mut g, &["Hullbreaker Horror", "Kinnan, Bonder Prodigy", rock]);
    lib(&mut g, library);
    hand(&mut g, P, &[held]);
    g
}

#[test]
fn the_horror_line_needs_a_finisher_it_can_reach() {
    const LINE: &str = "Hullbreaker Horror + Kinnan";
    // Kinnan's ability puts a Ballista in with no counters
    assert_eq!(show(&horror("Sol Ring", "Mox Amber", &["Walking Ballista"]), LINE), "-");
    // with {G} and {U} without limit it finds Thrasios, who draws the Ballista
    let g = horror("Sol Ring", "Mox Amber", &["Thrasios, Triton Hero", "Walking Ballista"]);
    assert_eq!(show(&g, LINE), "W");
    let g = horror("Sol Ring", "Mana Vault", &["Thrasios, Triton Hero", "Walking Ballista"]);
    assert_eq!(show(&g, LINE), "-", "colourless mana activates no Kinnan");
}

#[test]
fn a_void_mirror_counters_rocks_paid_with_no_coloured_mana() {
    let mut g = horror("Sol Ring", "Mana Vault", &[]);
    hand(&mut g, P, &["Walking Ballista"]);
    assert_eq!(show(&g, "Hullbreaker Horror + Kinnan"), "W", "control");
    perm(&mut g, Q, "Void Mirror");
    assert_eq!(show(&g, "Hullbreaker Horror + Kinnan"), "-");
}

// ================================================================== a person and the shortcut loops
/// a person who passes everything and notes the prompts
fn watcher(g: &mut Game, q: PlayerId) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    let h = ScriptHuman::from_fn(move |r| match r.kind {
        "priority" => {
            s.lock().unwrap().push(r.prompt.to_string());
            Answer::Action(serde_json::json!({"do":"pass"}))
        }
        _ if r.choices.is_empty() => Answer::Yes,
        _ => Answer::Pick(0),
    });
    g.humans.add(q, Arc::new(h));
    seen
}

fn rings() -> Game {
    let mut g = four(JIN);
    ps(&mut g, &["Rings of Brighthearth", "Basalt Monolith"]);
    lands(&mut g, P, "Island", 2, false);
    hand(&mut g, P, &["Walking Ballista"]);
    g
}

#[test]
fn a_person_answers_a_shortcut_loop_before_it_takes_them_out() {
    // passes: they die as the AI does
    let mut g = rings();
    lands(&mut g, R, "Plains", 3, false);
    hand(&mut g, R, &["Teferi's Protection"]);
    let seen = watcher(&mut g, R);
    go(&mut g, MONOLITH);
    assert_eq!(alive(&g), [false; 3]);
    assert!(seen.lock().unwrap().iter().any(|p| p.contains("combo loop")), "{:?}", seen.lock().unwrap());
    // casts the Protection in that window: their life total can't change, and they live
    let mut g = rings();
    hand(&mut g, R, &["Teferi's Protection"]);
    let mut cast = false;
    let h = ScriptHuman::from_fn(move |r| match r.kind {
        "priority" if r.prompt.contains("combo loop") && !std::mem::replace(&mut cast, true) => {
            Answer::Action(serde_json::json!({"do":"cast", "card":0}))
        }
        "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
        _ if r.choices.is_empty() => Answer::Yes,
        _ => Answer::Pick(0),
    });
    g.humans.add(R, Arc::new(h));
    for c in "CCW".chars() {
        g.player_mut(R).pool.add(c, 1); // (their three Plains, tapped)
    }
    go(&mut g, MONOLITH);
    assert_eq!(alive(&g), [false, true, false]);
}

/// Vito + Conqueror with a Platinum Angel across the table: the loop would never end, and a creature half can go
fn endless(outlet: bool) -> Game {
    let mut g = four(YW);
    ps(&mut g, &["Vito, Thorn of the Dusk Rose", "Bloodthirsty Conqueror"]);
    if outlet {
        ps(&mut g, &["Goblin Bombardment"]);
    }
    perm(&mut g, Q, "Platinum Angel");
    g
}

#[test]
fn the_ai_breaks_an_endless_drain_with_a_sacrifice_or_it_is_a_draw() {
    let mut g = endless(true);
    life::gain(&mut g, P, 1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!((g.over, alive(&g)), (false, [true, false, false]));
    let mut g = endless(false);
    life::gain(&mut g, P, 1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!((g.over, g.winner, g.wintype), (true, None, Some("draw")));
}

#[test]
fn a_person_chooses_whether_to_break_an_endless_drain() {
    // they are asked, not sacrificed for: passing makes it a draw
    let mut g = endless(true);
    let seen = watcher(&mut g, P);
    life::gain(&mut g, P, 1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(seen.lock().unwrap().iter().any(|p| p.contains("combo loop")), "{:?}", seen.lock().unwrap());
    assert_eq!((g.over, g.winner), (true, None));
    let on = |g: &Game, n: &str| g.player(P).perms.iter().any(|&m| g.perm(m).on_bf && g.perm(m).name == n);
    assert!(on(&g, "Vito, Thorn of the Dusk Rose") && on(&g, "Bloodthirsty Conqueror"));
}
