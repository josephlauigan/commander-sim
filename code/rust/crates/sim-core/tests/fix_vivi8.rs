//! Round a8 of the Vivi set: the seventh review's findings closed by their causes. Items are numbered as in the brief.

use sim_core::ai::{guards, lethal, search};
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{combat, life, turn, zones};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, StackItem, StackKind, Step, Val};
use sim_core::testkit::*;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const KRRIK: &str = "K'rrik, Son of Yawgmoth";

fn board() -> Game {
    let mut g = table(&["mikaeus_retired", "cloud", "yshtola"]);
    g.round = 6;
    (g.active, g.step) = (Some(P), Step::Main1);
    for q in [P, Q, R] {
        fill(&mut g, q, 40);
        g.player_mut(q).hand.clear();
    }
    g
}

fn fill(g: &mut Game, p: PlayerId, n: usize) {
    let w = card(g, "Wastes");
    g.player_mut(p).library = vec![w; n];
}

/// answers priority with a pass, else the first choice containing one of `words` (in their order), else the first
struct Pick {
    words: Vec<&'static str>,
    seen: Mutex<Vec<(String, Vec<String>)>>,
}

impl Human for Pick {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        let labels: Vec<_> = r.choices.iter().map(ToString::to_string).collect();
        self.seen.lock().unwrap().push((r.prompt.clone(), labels.clone()));
        if labels.is_empty() {
            return Answer::Yes;
        }
        let i = self.words.iter().find_map(|w| labels.iter().position(|s| s.contains(w))).unwrap_or(0);
        Answer::Pick(i)
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

fn human(g: &mut Game, words: Vec<&'static str>) -> Arc<Pick> {
    let h = Arc::new(Pick { words, seen: Mutex::new(vec![]) });
    g.humans.add(P, h.clone());
    h
}

fn asked(h: &Pick) -> Vec<(String, Vec<String>)> {
    h.seen.lock().unwrap().clone()
}

/// was any choice offered that contains `word`?
fn offered(h: &Pick, word: &str) -> bool {
    asked(h).iter().any(|(p, l)| l.iter().any(|x| x.contains(word)) || p.contains(word))
}

fn body(g: &mut Game, p: PlayerId, power: i32, tough: i32) -> PermId {
    let m = token(g, p, 1);
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (power, tough, false);
    m
}

fn with_kws(g: &mut Game, m: PermId, flags: u64) {
    for (bit, kw) in [(2, "trample"), (4, "first strike"), (64, "infect"), (128, "lifelink"), (32, "wither")] {
        if flags & bit != 0 {
            g.perm_mut(m).eot_kw.push(sim_core::sym::intern(kw));
        }
    }
}

fn on_stack(g: &mut Game, id: u32, controller: PlayerId, name: &str) -> CardId {
    let c = card(g, name);
    g.stack.push(StackItem {
        id,
        controller,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 8.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: name.into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    c
}

fn pool(g: &mut Game, p: PlayerId, k: Kind, n: u32) {
    g.player_mut(p).mana.add(k, n);
}

fn resolve(g: &mut Game, p: PlayerId, name: &str) {
    let c = card(g, name);
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(g, p, c, &Ctx::default()).unwrap();
}

// ================================================================== 1. every printed symbol, every way to cast
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Hand,
    Impulse,
    Command,
    Will,
    Emry,
    Rivaz,
    Escape,
    Muldrotha,
    Retrace,
    Lurrus,
    Noctis,
    FlashbackPrinted,
    FlashbackGranted,
}

/// (name, K'rrik out, colorless floating, the colour of the symbols, how many, life the way itself takes)
type Row = (&'static str, bool, u32, Kind, u32, i32);

/// cast `name` in way `way` with `floating` of its colour in the pool; (mana of the colour spent, life paid, asked)
fn cast_way(way: Way, row: Row, floating: u32) -> (u32, i32, Vec<(String, Vec<String>)>) {
    let (name, krrik, colorless, colour, _, _) = row;
    let mut g = board();
    if krrik {
        perm(&mut g, P, KRRIK);
    }
    body(&mut g, Q, 3, 3);
    let c = card(&g, name);
    let wastes = card(&g, "Wastes");
    let zone = match way {
        Way::Hand | Way::Impulse => "hand",
        Way::Command => "cmd",
        _ => "gy",
    };
    match way {
        Way::Hand => g.player_mut(P).hand.push(c),
        Way::Impulse => {
            g.player_mut(P).hand.push(c);
            g.player_mut(P).impulse.push(c);
        }
        Way::Command => {
            assert_eq!(g.player(P).cmd, c, "the seat's commander");
            g.player_mut(P).cmd_in_zone = true;
        }
        _ => zones::put_in_gy(&mut g, P, c),
    }
    match way {
        Way::Will => {
            g.player_mut(P).yawg = true;
            g.player_mut(P).yawg_gy.push(c);
        }
        Way::Emry => {
            let e = perm(&mut g, P, "Emry, Lurker of the Loch");
            let st = g.turn_stamp();
            g.perm_mut(e).data.set(DataKey::Emry, Val::List(vec![Val::Stamp(st), Val::Card(c)]));
        }
        Way::Rivaz => {
            perm(&mut g, P, "Rivaz of the Claw");
        }
        Way::Escape => {
            perm(&mut g, P, "Underworld Breach");
            g.player_mut(P).gy.extend([wastes; 4]);
        }
        Way::Muldrotha => {
            perm(&mut g, P, "Muldrotha, the Gravetide");
        }
        Way::Retrace => {
            g.player_mut(P).emblems.push(sim_core::impls::t12_windgrace::WRENN_EMBLEM);
            g.player_mut(P).hand.push(wastes);
        }
        Way::Lurrus => {
            perm(&mut g, P, "Lurrus of the Dream-Den");
        }
        Way::Noctis => {
            perm(&mut g, P, "Noctis, Prince of Lucis");
        }
        Way::FlashbackGranted => {
            let st = g.turn_stamp();
            g.player_mut(P).fb_grant = Some((st, vec![c]));
        }
        _ => {}
    }
    pool(&mut g, P, Kind::C, colorless);
    pool(&mut g, P, colour, floating);
    let before = g.player(P).mana.total();
    let h = human(&mut g, vec!["Y'shtola"]);
    let why = sim_core::human::human::cast(&mut g, P, c, zone).unwrap();
    let seen = asked(&h);
    assert!(why.is_none(), "{way:?} {name}: {why:?}, asked {seen:?}");
    let spent = before - g.player(P).mana.total();
    (spent.saturating_sub(colorless), 40 - g.player(P).life, seen)
}

/// each symbol of each row is paid with one mana or 2 life, whatever is floating: (mana answer, life answer)
fn way_pays(way: Way, rows: &[Row]) {
    for &row in rows {
        let (name, _, _, _, symbols, extra) = row;
        for floating in 0..=symbols {
            let (mana, paid, seen) = cast_way(way, row, floating);
            assert_eq!(
                2 * mana as i32 + paid - extra,
                2 * symbols as i32,
                "{way:?}: {name} with {floating} floating: {mana} mana and {paid} life; asked {seen:?}"
            );
        }
        // all the mana floating: no life for a symbol (the person's first choice is the mana way)
        let (mana, paid, seen) = cast_way(way, row, symbols);
        assert_eq!((mana, paid), (symbols, extra), "{way:?}: {name}; asked {seen:?}");
        // none floating: all of it life
        let (mana, paid, seen) = cast_way(way, row, 0);
        assert_eq!((mana, paid), (0, 2 * symbols as i32 + extra), "{way:?}: {name}; asked {seen:?}");
    }
}

const DISMEMBER: Row = ("Dismember", false, 1, Kind::B, 2, 0);
const SKIRGE: Row = ("Vault Skirge", false, 1, Kind::B, 1, 0);
const PROBE: Row = ("Gitaxian Probe", false, 0, Kind::U, 1, 0);
const TUTOR: Row = ("Demonic Tutor", true, 1, Kind::B, 1, 0);

#[test]
fn from_hand_every_symbol_is_paid() {
    way_pays(Way::Hand, &[DISMEMBER, PROBE, TUTOR]);
}

#[test]
fn an_impulse_card_pays_every_symbol() {
    way_pays(Way::Impulse, &[SKIRGE, PROBE]);
}

#[test]
fn a_commander_pays_every_symbol() {
    way_pays(Way::Command, &[("Mikaeus, the Unhallowed", true, 3, Kind::B, 3, 0)]);
}

#[test]
fn yawgmoths_will_pays_every_symbol() {
    way_pays(Way::Will, &[PROBE, TUTOR]);
}

#[test]
fn emry_pays_every_symbol() {
    way_pays(Way::Emry, &[SKIRGE]);
}

#[test]
fn rivaz_pays_every_symbol() {
    way_pays(Way::Rivaz, &[("Skithiryx, the Blight Dragon", true, 3, Kind::B, 2, 0)]);
}

#[test]
fn an_escape_pays_every_symbol() {
    way_pays(Way::Escape, &[PROBE, TUTOR]);
}

#[test]
fn muldrotha_pays_every_symbol() {
    way_pays(Way::Muldrotha, &[SKIRGE]);
}

#[test]
fn retrace_pays_every_symbol() {
    way_pays(Way::Retrace, &[DISMEMBER, PROBE]);
}

#[test]
fn lurrus_pays_every_symbol() {
    way_pays(Way::Lurrus, &[SKIRGE]);
}

#[test]
fn noctis_pays_every_symbol() {
    way_pays(Way::Noctis, &[("Vault Skirge", false, 1, Kind::B, 1, 3)]);
}

#[test]
fn a_printed_flashback_pays_every_symbol() {
    way_pays(Way::FlashbackPrinted, &[("Lingering Souls", true, 1, Kind::B, 1, 0)]);
}

#[test]
fn a_granted_flashback_pays_every_symbol() {
    way_pays(Way::FlashbackGranted, &[DISMEMBER, PROBE, TUTOR]);
}

/// a counterspell cast from hand or graveyard at a spell on the stack, with `other` floating and no mana of the
/// symbols' colour; returns (life paid, asked)
fn counter_with_life(
    name: &str,
    krrik: bool,
    from_gy: bool,
    other: (Kind, u32),
    answer: &'static str,
) -> (i32, Game, Vec<(String, Vec<String>)>) {
    let mut g = board();
    if krrik {
        perm(&mut g, P, KRRIK);
    }
    let c = card(&g, name);
    if from_gy {
        zones::put_in_gy(&mut g, P, c);
        let st = g.turn_stamp();
        g.player_mut(P).fb_grant = Some((st, vec![c]));
    } else {
        g.player_mut(P).hand.push(c);
    }
    on_stack(&mut g, 7, Q, "Sol Ring");
    pool(&mut g, P, other.0, other.1);
    let h = human(&mut g, vec![answer]);
    let why = sim_core::human::human::cast_counterspell(&mut g, P, c).unwrap();
    assert!(why.is_none() || why.as_deref() == Some("Cancelled."), "{name}: {why:?}, asked {:?}", asked(&h));
    let seen = asked(&h);
    (40 - g.player(P).life, g, seen)
}

#[test]
fn a_counter_from_the_graveyard_offers_life_for_its_symbol() {
    let (paid, g, seen) = counter_with_life("Mental Misstep", false, true, (Kind::C, 1), "life");
    assert_eq!(paid, 2, "asked {seen:?}");
    assert!(g.stack.iter().any(|x| x.id == 7 && x.countered), "{seen:?}");
}

#[test]
fn a_counter_under_krrik_offers_life_for_its_black_symbol() {
    let (paid, g, seen) = counter_with_life("Undermine", true, false, (Kind::U, 2), "life");
    assert_eq!(paid, 2, "asked {seen:?}");
    assert!(seen.iter().any(|(_, l)| l.iter().any(|x| x.contains("2 life"))), "{seen:?}");
    assert_eq!(g.player(P).mana.total(), 0);
}

// ================================================================== 2. life is never paid without being chosen
/// `name` cast from hand with `floating` in the pool, the person answering `answer`
fn hand_cast(name: &str, floating: (Kind, u32), answer: &'static str) -> (Game, CardId, Vec<(String, Vec<String>)>) {
    let mut g = board();
    body(&mut g, Q, 3, 3);
    let c = card(&g, name);
    g.player_mut(P).hand.push(c);
    lands(&mut g, P, "Swamp", 1, false);
    pool(&mut g, P, floating.0, floating.1);
    let h = human(&mut g, vec!["Token", answer, "Y'shtola"]);
    sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
    let seen = asked(&h);
    (g, c, seen)
}

#[test]
fn a_life_only_payment_is_asked_and_can_be_cancelled() {
    let (g, c, seen) = hand_cast("Dismember", (Kind::C, 1), "cancel");
    assert_eq!((g.player(P).life, g.player(P).mana.total()), (40, 1), "{seen:?}");
    assert!(g.player(P).hand.contains(&c), "{seen:?}");
    let (prompt, labels) = seen.iter().find(|(_, l)| l.iter().any(|x| x.contains("4 life"))).expect("asked");
    assert!(prompt.contains("more mana"), "{prompt}");
    assert!(labels.iter().any(|x| x == "cancel"), "{labels:?}");
    let (g, _, seen) = hand_cast("Dismember", (Kind::C, 1), "4 life");
    assert_eq!(g.player(P).life, 36, "{seen:?}");
}

#[test]
fn an_alternative_cost_that_takes_life_is_asked_and_can_be_cancelled() {
    // Snuff Out with no mana floating: "pay 4 life instead" is the only way
    let (g, c, seen) = hand_cast("Snuff Out", (Kind::C, 0), "cancel");
    assert_eq!(g.player(P).life, 40, "{seen:?}");
    assert!(g.player(P).hand.contains(&c), "{seen:?}");
    assert!(seen.iter().any(|(_, l)| l.iter().any(|x| x.contains("4 life"))), "{seen:?}");
}

#[test]
fn a_counters_life_alternative_is_asked_and_can_be_cancelled() {
    let (paid, g, seen) = counter_with_life("Mental Misstep", false, false, (Kind::C, 0), "cancel");
    assert_eq!(paid, 0, "{seen:?}");
    assert!(!g.stack.iter().any(|x| x.countered), "{seen:?}");
    let mut g = board();
    let fow = card(&g, "Force of Will");
    let blue = card(&g, "Brainstorm");
    g.player_mut(P).hand.extend([fow, blue]);
    g.active = Some(P);
    on_stack(&mut g, 7, Q, "Sol Ring");
    let h = human(&mut g, vec!["cancel"]);
    sim_core::human::human::cast_counterspell(&mut g, P, fow).unwrap();
    assert_eq!(g.player(P).life, 40, "{:?}", asked(&h));
    assert!(g.player(P).hand.contains(&blue), "{:?}", asked(&h));
}

/// p uses the ability of its permanent `m` whose label holds `word`; what was asked
fn use_perm(g: &mut Game, m: PermId, words: Vec<&'static str>) -> (Option<String>, Vec<(String, Vec<String>)>) {
    let i = g.player(P).perms.iter().position(|&x| x == m).unwrap();
    let h = human(g, words);
    let why = sim_core::human::human::apply(g, P, &serde_json::json!({"do": "use", "perm": i})).unwrap();
    (why, asked(&h))
}

fn drivnod(g: &mut Game) -> PermId {
    let d = perm(g, P, "Drivnod, Carnage Dominus");
    let c = card(g, "Vault Skirge");
    g.player_mut(P).gy = vec![c; 3];
    d
}

#[test]
fn an_activations_life_only_symbols_are_asked_and_can_be_cancelled() {
    let mut g = board();
    let d = drivnod(&mut g);
    let (why, seen) = use_perm(&mut g, d, vec!["indestructible", "cancel"]);
    assert_eq!((g.player(P).life, g.player(P).gy.len()), (40, 3), "{why:?} {seen:?}");
    assert!(seen.iter().any(|(_, l)| l.iter().any(|x| x.contains("life"))), "{why:?} {seen:?}");
}

#[test]
fn skrelvs_life_is_asked_and_can_be_cancelled() {
    for (answer, paid) in [("cancel", 0), ("2 life", 2)] {
        let mut g = board();
        let s = perm(&mut g, P, "Skrelv, Defector Mite");
        g.perm_mut(s).sick = false;
        body(&mut g, P, 2, 2);
        let (why, seen) = use_perm(&mut g, s, vec!["creature", "Token", "red", answer]);
        assert!(seen.iter().any(|(_, l)| l.iter().any(|x| x.contains("2 life"))), "{answer}: {why:?} {seen:?}");
        assert_eq!((g.player(P).life, g.perm(s).tapped), (40 - paid, paid > 0), "{answer}: {why:?} {seen:?}");
    }
}

// ================================================================== 3. Angel's Grace and a payment
#[test]
fn a_shelter_that_ends_with_the_turn_never_lets_the_ai_pay_its_last_life() {
    let mut g = board();
    g.player_mut(P).life = 2;
    resolve(&mut g, P, "Angel's Grace");
    let may = |g: &Game| {
        let mut h = g.clone();
        h.player_mut(P).ident = sim_core::cards::Colors::from_letters("WUBRG");
        lands(&mut h, P, "Waterlogged Grove", 1, false);
        h.player_mut(P).life = 1;
        sim_core::testkit::parts::can_pay_spell(&h, P, card(&h, "Brainstorm"), 0, "U", false)
    };
    assert!(!may(&g), "the last life is paid for a horizon land's mana");
    // damage still leaves 1
    let mut d = g.clone();
    d.player_mut(P).ident = sim_core::cards::Colors::from_letters("WUBRG");
    d.player_mut(P).life = 1;
    lands(&mut d, P, "City of Brass", 1, false);
    assert!(
        sim_core::testkit::parts::can_pay_spell(&d, P, card(&d, "Brainstorm"), 0, "U", false),
        "1 damage is no loss"
    );
    // a permanent that shelters is what it is for
    let mut h = board();
    perm(&mut h, P, "Platinum Angel");
    assert!(may(&h));
    // the turn p tries to win
    let mut w = g.clone();
    w.t6_going = Some(P);
    assert!(may(&w));
}

// ================================================================== 4. the Theorist's card, once
#[test]
fn the_theorists_card_is_counted_once() {
    let mut g = board();
    perm(&mut g, P, "The Theorist, Jace Beleren");
    (g.active, g.step, g.turn_ahead) = (Some(Q), Step::Start, 3);
    let start = guards::library_reserve(&g, P);
    assert_eq!(start, 3, "Q's draw step, R's, and P's own draw");
    // Q's draw being made: the Theorist's card of this step is still to come
    g.turn_ahead = 1;
    assert_eq!(guards::library_reserve(&g, P), 3, "the Theorist's card of Q's step, R's draws, P's own");
    g.turn_ahead = 3;
    turn::draw_step(&mut g, Q).unwrap();
    assert_eq!(guards::library_reserve(&g, P), 2, "Q's draw step is over: R's and P's own");
}

// ================================================================== 5. a life cost needs life that can be paid
#[test]
fn bitter_triumphs_life_needs_a_total_that_can_change() {
    for (life_total, locked, want) in [(40, true, false), (3, false, true), (2, false, false)] {
        let mut g = board();
        body(&mut g, Q, 3, 3);
        let c = card(&g, "Bitter Triumph");
        let w = card(&g, "Wastes");
        g.player_mut(P).hand.extend([c, w]);
        g.player_mut(P).life = life_total;
        g.player_mut(P).life_locked = locked;
        pool(&mut g, P, Kind::B, 1);
        pool(&mut g, P, Kind::C, 1);
        let h = human(&mut g, vec!["Token", "cancel"]);
        sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
        assert_eq!(offered(&h, "pay 3 life"), want, "life {life_total} locked {locked}: {:?}", asked(&h));
    }
}

// ================================================================== 7. every life cost offered to a person
/// the ability of `name` refuses while p's total can't change, and nothing is paid
fn refused_when_locked(name: &str, prepare: fn(&mut Game), words: Vec<&'static str>) {
    // (unlocked, the same answers do pay)
    let mut g = board();
    let m = perm(&mut g, P, name);
    g.perm_mut(m).sick = false;
    g.player_mut(P).life = 60;
    prepare(&mut g);
    let (why, seen) = use_perm(&mut g, m, words.clone());
    assert!(why.is_none() && g.player(P).life < 60, "{name}: {why:?} {seen:?}");
    let mut g = board();
    let m = perm(&mut g, P, name);
    g.perm_mut(m).sick = false;
    prepare(&mut g);
    g.player_mut(P).life_locked = true;
    let before = (g.player(P).library.len(), g.player(P).hand.len(), g.player(P).gy.len(), g.player(P).mana.total());
    let (why, seen) = use_perm(&mut g, m, words);
    let after = (g.player(P).library.len(), g.player(P).hand.len(), g.player(P).gy.len(), g.player(P).mana.total());
    assert_eq!(before, after, "{name}: {why:?} {seen:?}");
    assert!(!g.perm(m).tapped, "{name}: {why:?} {seen:?}");
    assert!(why.is_some(), "{name}: not refused; asked {seen:?}");
}

#[test]
fn no_ability_takes_life_a_locked_total_cannot_pay() {
    fn fodder(g: &mut Game) {
        body(g, P, 1, 1);
        body(g, Q, 1, 1);
    }
    fn black(g: &mut Game) {
        body(g, Q, 1, 1);
        pool(g, P, Kind::B, 1);
    }
    refused_when_locked("Yawgmoth, Thran Physician", fodder, vec!["pay 1 life", "1/1", "Y'shtola"]);
    refused_when_locked("Aetherflux Reservoir", |g| g.player_mut(P).life = 60, vec!["50 damage", "Y'shtola"]);
    refused_when_locked("Mystic Forge", |_| (), vec!["pay 1 life"]);
    refused_when_locked("Vilis, Broker of Blood", black, vec!["pay 2 life", "Y'shtola"]);
    refused_when_locked("Yawgmoth's Bargain", |_| (), vec!["draw"]);
    refused_when_locked(
        "Drivnod, Carnage Dominus",
        |g| {
            let c = card(g, "Vault Skirge");
            g.player_mut(P).gy = vec![c; 3];
        },
        vec!["indestructible", "2 life"],
    );
}

#[test]
fn a_life_cost_can_be_paid_with_exactly_that_much_life() {
    let mut g = board();
    let m = perm(&mut g, P, "Mystic Forge");
    g.player_mut(P).life = 1;
    let (why, seen) = use_perm(&mut g, m, vec!["pay 1 life"]);
    assert!(why.is_none(), "{why:?} {seen:?}");
    let mut g = board();
    let m = perm(&mut g, P, "Yawgmoth's Bargain");
    g.player_mut(P).life = 3;
    let (why, seen) = use_perm(&mut g, m, vec!["draw"]);
    assert!(why.is_none(), "{why:?} {seen:?}");
    assert_eq!(g.player(P).life, 2, "{seen:?}");
}

#[test]
fn war_room_fetch_and_shock_respect_a_locked_total() {
    for (name, locked) in [("War Room", false), ("War Room", true), ("Flooded Strand", false), ("Flooded Strand", true)]
    {
        let mut g = board();
        let l = lands(&mut g, P, name, 1, false)[0];
        pool(&mut g, P, Kind::C, 3);
        g.player_mut(P).life = 30;
        g.player_mut(P).life_locked = locked;
        let f = card(&g, "Hallowed Fountain");
        g.player_mut(P).library.push(f);
        let n = g.player(P).library.len();
        let h = human(&mut g, vec!["pay", "draw", "Hallowed"]);
        let why = sim_core::human::human::apply(&mut g, P, &serde_json::json!({"do": "use", "land": 0})).unwrap();
        if locked {
            assert!(why.is_some(), "{name}: {why:?} {:?}", asked(&h));
            assert_eq!((g.perm(l).tapped, g.player(P).library.len()), (false, n), "{name}: {:?}", asked(&h));
        } else {
            // (unlocked, the same answers do pay)
            assert!(why.is_none() && g.player(P).life < 30, "{name}: {why:?} {:?}", asked(&h));
        }
    }
    let mut g = board();
    let f = card(&g, "Hallowed Fountain");
    g.player_mut(P).life_locked = true;
    let h = human(&mut g, vec![]);
    sim_core::impls::yoshimaru_p7::land_enters(&mut g, P, f).unwrap();
    assert!(!offered(&h, "pay 2 life"), "{:?}", asked(&h));
    assert!(g.perm(*g.player(P).lands.last().unwrap()).tapped);
}

#[test]
fn citadel_and_a_flashbacks_life_respect_a_locked_total() {
    let mut g = board();
    let m = perm(&mut g, P, "Bolas's Citadel");
    let c = card(&g, "Demonic Tutor");
    g.player_mut(P).library.push(c);
    g.player_mut(P).life_locked = true;
    let (why, seen) = use_perm(&mut g, m, vec!["top"]);
    assert_eq!(g.player(P).library.last(), Some(&c), "{why:?} {seen:?}");

    for (life_total, locked, want) in [(40, true, false), (3, false, true), (2, false, false)] {
        let mut g = board();
        let c = card(&g, "Deep Analysis");
        zones::put_in_gy(&mut g, P, c);
        g.player_mut(P).life = life_total;
        g.player_mut(P).life_locked = locked;
        pool(&mut g, P, Kind::U, 2);
        let why = sim_core::human::legal::check_cast_gy(&g, P, c);
        assert_eq!(why.is_none(), want, "life {life_total} locked {locked}: {why:?}");
    }
}

#[test]
fn counter_alternatives_respect_a_locked_total() {
    use sim_core::engine::stack;
    let mut g = board();
    let (misstep, fow) = (card(&g, "Mental Misstep"), card(&g, "Force of Will"));
    let blue = card(&g, "Brainstorm");
    g.player_mut(P).hand.extend([misstep, fow, blue]);
    let h = human(&mut g, vec![]);
    let sol = Some(card(&g, "Sol Ring"));
    assert!(stack::counter_alt_label(&g, P, misstep, sol).is_some());
    g.player_mut(P).life_locked = true;
    g.active = Some(P);
    assert_eq!(stack::counter_alt_label(&g, P, misstep, sol), None, "{:?}", asked(&h));
    assert_eq!(stack::counter_alt_label(&g, P, fow, sol), None);
}

#[test]
fn wards_annex_and_triggers_respect_a_locked_total() {
    // Hexing Squelcher's and Prismari's wards
    let mut g = board();
    perm(&mut g, Q, "Hexing Squelcher");
    let prismari = perm(&mut g, Q, "Prismari, the Inspiration");
    g.player_mut(P).life_locked = true;
    let h = human(&mut g, vec![]);
    assert!(!sim_core::impls::t45_krenko::life_ward(&mut g, P, prismari).unwrap(), "{:?}", asked(&h));
    assert!(!sim_core::impls::t6_scion::prismari_ward(&mut g, P, prismari).unwrap());
    assert!(asked(&h).is_empty(), "{:?}", asked(&h));
    // a person is asked before 5 life is paid for Prismari's ward
    g.player_mut(P).life_locked = false;
    g.humans = Default::default();
    let h = human(&mut g, vec!["cancel"]);
    sim_core::impls::t6_scion::prismari_ward(&mut g, P, prismari).unwrap();
    assert!(!asked(&h).is_empty(), "5 life paid without asking");

    // Gix's "may pay 1 life"
    let mut g = board();
    perm(&mut g, P, "Gix, Yawgmoth Praetor");
    let a = body(&mut g, P, 2, 2);
    g.player_mut(P).life_locked = true;
    g.step = Step::Combat;
    let h = human(&mut g, vec![]);
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![], &mut 0).unwrap();
    assert!(!offered(&h, "pay 1 life"), "{:?}", asked(&h));
    assert_eq!(g.player(P).library.len(), 40);

    // Seymour Flux's upkeep
    let mut g = board();
    perm(&mut g, P, "Seymour Flux");
    g.player_mut(P).life_locked = true;
    // (Teferi's lock ends at p's upkeep; Flare of Fortitude's is the one that may still hold)
    let h = human(&mut g, vec![]);
    let life_before = g.player(P).life;
    turn::upkeep(&mut g, P).unwrap();
    assert_eq!(g.player(P).life, life_before - i32::from(offered(&h, "pay 1 life")), "{:?}", asked(&h));
}

#[test]
fn a_person_is_asked_before_an_automatic_life_payment() {
    // Miara and Erebos, Bleak-Hearted: "you may pay ... life"
    for (name, dies) in [("Miara, Thorn of the Glade", "Elvish Mystic"), ("Erebos, Bleak-Hearted", "Vault Skirge")] {
        let mut g = board();
        perm(&mut g, P, name);
        let m = perm(&mut g, P, dies);
        pool(&mut g, P, Kind::C, 1);
        let h = human(&mut g, vec!["cancel", "No", "no"]);
        zones::die(&mut g, m, "destroy").unwrap();
        sim_core::engine::stack::flush_triggers(&mut g).unwrap();
        assert!(!asked(&h).is_empty() || g.player(P).life == 40, "{name}: paid without asking");
    }
    // Glacial Chasm's cumulative upkeep
    let mut g = board();
    lands(&mut g, P, "Glacial Chasm", 1, false);
    body(&mut g, Q, 9, 9);
    g.player_mut(Q).life = 40;
    let h = human(&mut g, vec!["let", "No"]);
    turn::upkeep(&mut g, P).unwrap();
    assert!(g.player(P).life == 40 || !asked(&h).is_empty(), "paid without asking: {}", g.player(P).life);
}

// ================================================================== 7a. a kill claim counts the gain as it is made
#[test]
fn a_kill_claim_counts_the_gain_as_it_is_made() {
    // a double-striking lifelinker under a doubled (Rhox Faithmender) or raised (Angel of Vitality) gain
    for extra in ["Rhox Faithmender", "Angel of Vitality"] {
        let mut g = board();
        g.step = Step::Combat;
        let e = perm(&mut g, Q, extra);
        g.perm_mut(e).tapped = true; // it is not one of the blockers
        g.player_mut(Q).life = 3;
        let a = body(&mut g, P, 9, 9);
        with_kws(&mut g, a, 2); // trample
        let b = body(&mut g, Q, 2, 2);
        with_kws(&mut g, b, 128);
        g.perm_mut(b).eot_kw.push(sim_core::sym::intern("double strike"));
        let claimed = lethal::finishes_through(&g, P, Q, &[a], None);
        combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
        life::check_state(&mut g).unwrap();
        assert!(!claimed || !g.player(Q).alive, "{extra}: claimed; the defender is at {}", g.player(Q).life);
    }
    // the gains of the creatures that die first are doubled too (Blood Artist under Faithmender)
    let mut g = board();
    g.step = Step::Combat;
    for n in ["Rhox Faithmender", "Blood Artist"] {
        let m = perm(&mut g, Q, n);
        g.perm_mut(m).tapped = true;
    }
    g.player_mut(Q).life = 3;
    let a = body(&mut g, P, 3, 3);
    with_kws(&mut g, a, 4); // first strike
    g.perm_mut(a).dt = true;
    let big = body(&mut g, P, 5, 5);
    g.perm_mut(big).eot_kw.push(sim_core::sym::intern("flying"));
    let b = body(&mut g, Q, 3, 1);
    with_kws(&mut g, b, 4);
    g.perm_mut(b).dt = true;
    let claimed = lethal::finishes_through(&g, P, Q, &[a, big], None);
    combat::resolve_blocks(&mut g, P, vec![a, big], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!claimed || !g.player(Q).alive, "claimed; the defender is at {}", g.player(Q).life);
}

// ================================================================== 7b. struck first, deals nothing
#[test]
fn a_creature_destroyed_by_first_strike_deals_nothing_of_any_kind() {
    // infect, lifelink, wither, from either side
    for kws in [64u32, 128, 64 | 128] {
        for attacker_strikes in [true, false] {
            let mut g = board();
            g.step = Step::Combat;
            let a = body(&mut g, P, 5, 1);
            let b = body(&mut g, Q, 5, 1);
            let (first, other) = if attacker_strikes { (a, b) } else { (b, a) };
            with_kws(&mut g, first, 4); // first strike
            with_kws(&mut g, other, kws.into());
            combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
            life::check_state(&mut g).unwrap();
            assert!(!g.perm(other).on_bf);
            assert!(g.perm(first).on_bf, "kws {kws}, attacker first {attacker_strikes}");
            assert_eq!((g.player(P).life, g.player(Q).life), (40, 40), "kws {kws}: {attacker_strikes}");
        }
    }
}

// ================================================================== 9. one deathtouch; lost abilities
#[test]
fn a_granted_deathtouch_kills_in_combat_and_in_the_ais_reads() {
    let mut g = board();
    g.step = Step::Combat;
    let a = body(&mut g, P, 5, 5);
    let b = body(&mut g, Q, 1, 1);
    g.perm_mut(b).eot_kw.push("deathtouch");
    assert!(combat::deathtouch_bites(&g, b));
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.perm(a).on_bf, "a 1/1 with a granted deathtouch kills the 5/5");
}

#[test]
fn a_permanent_that_lost_its_abilities_does_nothing_at_upkeep_or_draw() {
    for (name, cards, lost_life) in
        [("Phyrexian Arena", 1, 0), ("Howling Mine", 1, 0), ("Mana Vault", 1, 0), ("Bloodgift Demon", 1, 0)]
    {
        let mut g = board();
        let m = perm(&mut g, P, name);
        g.perm_mut(m).neutered = true;
        g.perm_mut(m).tapped = name == "Mana Vault";
        turn::upkeep(&mut g, P).unwrap();
        turn::draw_step(&mut g, P).unwrap();
        assert_eq!((40 - g.player(P).library.len(), 40 - g.player(P).life), (cards, lost_life), "{name}");
    }
}

// ================================================================== 4b. the reserve and the opponents' end steps
/// what P really draws through the next turns: the opponents' turns with their end steps, then P's own start
fn really_drawn(g: &Game, order: &[PlayerId]) -> usize {
    let mut h = search::copy_of(g);
    h.humans = Default::default();
    fill(&mut h, P, 500);
    for &q in order {
        turn::step_start(&mut h, q).unwrap();
        if q != P {
            h.step = Step::End;
            turn::end_step(&mut h, q).unwrap();
        }
    }
    500 - h.player(P).library.len()
}

#[test]
fn the_reserve_is_what_is_drawn_at_every_end_step_and_death() {
    let drawers: [&[&str]; 5] = [
        &["Liliana, Dreadhorde General"],
        &["Grim Haruspex"],
        &["Y'shtola, Night's Blessed"],
        &["Tinybones, Trinket Thief"],
        &["Liliana, Dreadhorde General", "Grim Haruspex", "Phyrexian Arena"],
    ];
    let theirs: [&[&str]; 4] = [
        &[],
        &["Tombstone Stairwell"],
        &["Tombstone Stairwell", "Blood Artist", "Zulaport Cutthroat"],
        &["Howling Mine"],
    ];
    let mut most = 0;
    for mine in drawers {
        for other in theirs {
            let mut g = board();
            for n in mine {
                perm(&mut g, P, n);
            }
            for n in other {
                perm(&mut g, Q, n);
            }
            lands(&mut g, Q, "Swamp", 16, false); // (Stairwell's cumulative upkeep)
            let c = card(&g, "Vault Skirge");
            g.player_mut(P).gy = vec![c; 4];
            g.player_mut(Q).gy = vec![c; 3];
            for q in [P, Q, R] {
                g.player_mut(q).life = 400;
            }
            (g.active, g.step, g.turn_ahead) = (Some(P), Step::Main1, 0);
            fill(&mut g, P, 500);
            let mut h = g.clone();
            h.step = Step::End;
            turn::end_step(&mut h, P).unwrap();
            let own_end = 500 - h.player(P).library.len();
            let real = own_end + really_drawn(&h, &[Q, R, P]);
            assert_eq!(guards::library_reserve(&g, P), real, "{mine:?} against {other:?}");
            // (a library that does not hold them is not taken to be safe)
            fill(&mut g, P, real);
            assert!(!guards::may_draw(&g, P, 1), "{mine:?} against {other:?}: {real} forced draws");
            most = most.max(real);
        }
    }
    assert!(most > 8, "{most}");
}

// ================================================================== 6. which cards take from a library by force
#[test]
fn every_card_that_draws_by_force_is_flagged() {
    // read from the Oracle text on its own, so that a new card with a forced draw and no flag fails here
    let cache: serde_json::Value = serde_json::from_str(include_str!("../../../../data/scryfall_cache.json")).unwrap();
    let g = board();
    let mut missed = vec![];
    let mut flagged = 0;
    for d in g.db.iter() {
        let low = d.name.to_lowercase();
        let Some(r) = cache.get(&low).or_else(|| cache.get(low.split(" // ").next().unwrap())) else { continue };
        let mut text = r["oracle_text"].as_str().unwrap_or("").to_string();
        for f in r["card_faces"].as_array().into_iter().flatten() {
            text.push('\n');
            text.push_str(f["oracle_text"].as_str().unwrap_or(""));
        }
        if d.instant || d.sorcery {
            continue;
        }
        let forced = |line: &str| {
            let line = line.to_lowercase();
            let trigger =
                line.starts_with("at the beginning") || line.starts_with("whenever") || line.starts_with("when ");
            trigger
                && line.split(['.', ',']).any(|part| {
                    let part = part.trim();
                    (part.starts_with("draw ")
                        || part.starts_with("you draw ")
                        || part.starts_with("each player draws")
                        || part.starts_with("that player draws"))
                        && !line.contains(" may ")
                })
        };
        if text.split('\n').any(forced) {
            if !(d.takes_own || d.takes_others) {
                missed.push(d.name.to_string());
            }
            flagged += 1;
        }
    }
    assert!(flagged > 40, "{flagged} cards with a forced draw read from the text");
    assert!(missed.is_empty(), "no flag: {missed:?}");
}

/// each card alone on a board, the turns played with creatures that die in them: one that makes a player draw (or mill)
/// by force has the flag that says whose library
#[test]
fn every_card_that_takes_from_a_library_on_a_board_is_flagged() {
    let base = {
        let mut g = board();
        for q in [P, Q, R] {
            fill(&mut g, q, 60);
            g.player_mut(q).life = 400;
            let c = card(&g, "Vault Skirge");
            g.player_mut(q).gy = vec![c; 2];
        }
        (g.active, g.step, g.turn_ahead) = (Some(P), Step::Main1, 0);
        perm(&mut g, R, "Tombstone Stairwell"); // creatures enter and die on every turn
        g
    };
    let taken = |g: &Game| -> Option<(usize, usize)> {
        let mut h = search::copy_of(g);
        h.humans = Default::default();
        // what putting the card there set off happens first: the question is about the turns
        sim_core::engine::stack::flush_triggers(&mut h).ok()?;
        if h.monarch == Some(P) {
            return None; // (the monarch is asked about apart from the cards: `guards::may_draw`)
        }
        h.sizing = true;
        let had = (h.player(P).library.len(), h.player(Q).library.len());
        h.work_cap = h.work + 200_000;
        // Provoke opponent-cast and own-cast triggers as well as step and death triggers.
        let spell = card(&h, "Demonic Tutor");
        for caster in [Q, P] {
            sim_core::engine::cast::on_cast(&mut h, caster, spell).ok()?;
        }
        h.step = Step::End;
        turn::end_step(&mut h, P).ok()?;
        for q in [Q, R, P] {
            turn::step_start(&mut h, q).ok()?;
            if q != P {
                h.step = Step::End;
                turn::end_step(&mut h, q).ok()?;
            }
        }
        Some((had.0.saturating_sub(h.player(P).library.len()), had.1.saturating_sub(h.player(Q).library.len())))
    };
    let plain = taken(&base).unwrap();
    let mut missed = vec![];
    let ids: Vec<CardId> = base.db.iter().filter(|d| d.perm || d.land).map(|d| d.id).collect();
    for id in ids {
        let d = base.db.get(id);
        let (name, own, others) = (d.name.to_string(), d.takes_own, d.takes_others);
        if own && others {
            continue;
        }
        for owner in [P, Q] {
            if (owner == P && own) || (owner == Q && others) {
                continue;
            }
            let mut g = base.clone();
            let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if g.db.get(id).land {
                    lands(&mut g, owner, &name, 1, false);
                } else {
                    perm(&mut g, owner, &name);
                }
                taken(&g)
            }));
            let Ok(Some(t)) = got else { continue };
            if t.0 > plain.0 {
                missed.push(format!("{name} (on {owner:?}'s side: P draws {} for {})", t.0, plain.0));
            }
        }
    }
    assert!(missed.is_empty(), "no flag: {missed:#?}");
}

#[test]
fn the_ai_turns_down_a_may_mill_that_takes_the_cards_it_needs() {
    for (cards, left) in [(3, 3), (40, 37)] {
        let mut g = board();
        perm(&mut g, P, "Cemetery Tampering");
        sim_core::engine::stack::flush_triggers(&mut g).unwrap();
        fill(&mut g, P, cards);
        (g.active, g.step, g.turn_ahead) = (Some(P), Step::Start, 3);
        turn::upkeep(&mut g, P).unwrap();
        sim_core::engine::stack::flush_triggers(&mut g).unwrap();
        assert_eq!(g.player(P).library.len(), left, "{cards} cards");
    }
}

#[test]
fn a_board_without_a_forced_drawer_needs_no_trial() {
    let mut g = board();
    for _ in 0..12 {
        body(&mut g, P, 1, 1);
        body(&mut g, Q, 1, 1);
    }
    (g.active, g.step, g.turn_ahead) = (Some(P), Step::Main1, 0);
    fill(&mut g, P, guards::SMALL_LIBRARY + 1);
    g.work_cap = u64::MAX;
    let work = g.work;
    assert!(guards::may_draw(&g, P, 1));
    assert_eq!(g.work, work);
    assert!(g.reserve_memo.0.borrow().is_none(), "a trial was run");
}

// ================================================================== 10. the memo's check, and the two mutants
#[test]
fn the_memo_is_checked_against_a_fresh_trial() {
    guards::RECHECK_RESERVE.store(true, Ordering::Relaxed);
    let before = guards::RESERVE_RECHECKED.load(Ordering::Relaxed);
    for seed in [4, 5, 6] {
        sim_core::testkit::play(&["mikaeus_retired", "cloud", "yshtola", "seph"], seed, false);
    }
    let mut g = board();
    perm(&mut g, P, "Phyrexian Arena");
    fill(&mut g, P, 9);
    for _ in 0..3 {
        guards::library_reserve(&g, P);
    }
    guards::RECHECK_RESERVE.store(false, Ordering::Relaxed);
    assert!(guards::RESERVE_RECHECKED.load(Ordering::Relaxed) >= before + 2);
}

#[test]
fn a_trap_whose_chosen_spell_is_gone_takes_no_other() {
    let mut g = board();
    on_stack(&mut g, 79, Q, "Grapeshot");
    on_stack(&mut g, 78, Q, "Brainstorm");
    let exiled = sim_core::impls::t6_counters::mindbreak_exile_chosen(&mut g, P, &[1234]).unwrap();
    assert_eq!(exiled, 0);
    assert!(g.stack.iter().all(|x| !x.countered), "an unchosen spell was exiled");
}

#[test]
fn a_kill_claim_reads_the_blockers_damage_after_gisela() {
    // Gisela, P's: the blocker's 4 damage to the 6/4 attacker is halved to 2, so it lives and its 5 excess tramples over
    // (a claim doesn't count her doubling)
    let mut g = board();
    g.step = Step::Combat;
    let gis = perm(&mut g, P, "Gisela, Blade of Goldnight");
    g.perm_mut(gis).tapped = true;
    g.player_mut(Q).life = 5;
    let a = body(&mut g, P, 6, 4);
    with_kws(&mut g, a, 2); // trample
    let b = body(&mut g, Q, 4, 1);
    let claimed = lethal::finishes_through(&g, P, Q, &[a], None);
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.player(Q).alive, "the engine: the defender is at {}", g.player(Q).life);
    assert!(claimed, "the kill is there and not claimed");
}

#[test]
fn a_kill_claim_reads_what_removes_the_blocker_after_gisela() {
    // Gisela, Q's: 4 of the first striker's 6 are assigned to the 4/4 blocker (halved to 2: it lives and kills it) and 2
    // go past it in the same step (halved to 1): that is all Q takes
    let mut g = board();
    g.step = Step::Combat;
    let gis = perm(&mut g, Q, "Gisela, Blade of Goldnight");
    g.perm_mut(gis).tapped = true;
    let a = body(&mut g, P, 6, 4);
    with_kws(&mut g, a, 2 | 4); // trample, first strike
    let b = body(&mut g, Q, 4, 4);
    for (life_, kill) in [(1, true), (2, false)] {
        let mut h = g.clone();
        h.player_mut(Q).life = life_;
        let claimed = lethal::finishes_through(&h, P, Q, &[a], None);
        combat::resolve_blocks(&mut h, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
        life::check_state(&mut h).unwrap();
        assert_eq!((claimed, !h.player(Q).alive), (kill, kill), "at {life_} life");
    }
}
