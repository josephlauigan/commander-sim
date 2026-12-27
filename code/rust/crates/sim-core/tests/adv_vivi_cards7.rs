//! Adversarial review of round a7 of the Vivi set (`d4f45f154..8726213bd`). An `#[ignore]`d test is an open defect and
//! fails with `--ignored`; the rest are attacks that held.

use sim_core::ai::{guards, lethal, search};
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{combat, life, turn};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, Game, StackItem, StackKind, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

fn board() -> Game {
    let mut g = table(&["cloud", "yshtola", "mikaeus"]);
    g.round = 6;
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

struct Pick {
    words: Vec<&'static str>,
    seen: Mutex<Vec<String>>,
}

impl Human for Pick {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        let labels: Vec<_> = r.choices.iter().map(ToString::to_string).collect();
        self.seen.lock().unwrap().push(format!("{}: {labels:?}", r.prompt));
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

fn body(g: &mut Game, p: PlayerId, power: i32, tough: i32, dt: bool) -> PermId {
    let m = token(g, p, 1);
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick, x.dt) = (power, tough, false, dt);
    m
}

fn on_stack(g: &mut Game, id: u32, controller: PlayerId, name: &str, zone: &'static str) -> CardId {
    let c = card(g, name);
    g.stack.push(StackItem {
        id,
        controller,
        card: Some(c),
        ctx: Ctx::default(),
        zone,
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

// ------------------------------------------------------------------ a person's Phyrexian and K'rrik symbols
/// where the card is cast from
#[derive(Clone, Copy, Debug, PartialEq)]
enum From {
    Hand,
    YawgmothsWill,
    Breach,
}

/// a person casts `name` with `colorless` C and `black` B floating, answering `words` (else the first choice); returns
/// (black mana spent, life paid, what was asked). `symbols` {B} are printed
fn cast_from(from: From, name: &str, krrik: bool, colorless: u32, black: u32) -> (u32, i32, Vec<String>) {
    let mut g = board();
    (g.active, g.step) = (Some(P), Step::Main1);
    if krrik {
        perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    }
    body(&mut g, Q, 3, 3, false);
    let c = card(&g, name);
    if from == From::Hand {
        g.player_mut(P).hand.push(c);
    } else {
        g.player_mut(P).gy.push(c);
    }
    if from == From::YawgmothsWill {
        g.player_mut(P).yawg = true;
        g.player_mut(P).yawg_gy.push(c);
    }
    if from == From::Breach {
        perm(&mut g, P, "Underworld Breach");
        let w = card(&g, "Wastes");
        g.player_mut(P).gy.extend([w; 4]);
    }
    g.player_mut(P).mana.add(Kind::C, colorless);
    g.player_mut(P).mana.add(Kind::B, black);
    let before = g.player(P).mana.total();
    let h = human(&mut g, vec!["Y'shtola"]);
    let zone = if from == From::Hand { "hand" } else { "gy" };
    let why = sim_core::human::human::cast(&mut g, P, c, zone).unwrap();
    let seen = h.seen.lock().unwrap().clone();
    assert!(why.is_none(), "{from:?} {name}: {why:?}, asked {seen:?}");
    let spent = before - g.player(P).mana.total();
    (spent - colorless, 40 - g.player(P).life, seen)
}

/// each {B} or {B/P} is paid with one mana or 2 life, whatever is floating
fn symbols_paid(from: From) {
    for (name, krrik, colorless, symbols) in
        [("Dismember", false, 1, 2), ("Vault Skirge", false, 1, 1), ("Demonic Tutor", true, 1, 1)]
    {
        for black in 0..=symbols {
            let (mana, life, seen) = cast_from(from, name, krrik, colorless, black);
            assert_eq!(
                2 * mana as i32 + life,
                2 * symbols as i32,
                "{from:?}: {name} with {black} B floating: {mana} mana and {life} life paid; asked {seen:?}"
            );
        }
    }
}

#[test]
fn a_cast_from_hand_pays_every_symbol_with_mana_or_life() {
    symbols_paid(From::Hand);
}

#[test]
#[ignore = "a7-1: from the graveyard the symbols the pool can't pay are neither asked about nor charged"]
fn a_cast_with_yawgmoths_will_pays_every_symbol_with_mana_or_life() {
    symbols_paid(From::YawgmothsWill);
}

#[test]
#[ignore = "a7-1: the same with an escape (Underworld Breach)"]
fn an_escape_pays_every_symbol_with_mana_or_life() {
    symbols_paid(From::Breach);
}

// ------------------------------------------------------------------ Angel's Grace and a paid life
#[test]
#[ignore = "a7-2: Angel's Grace counts as a shelter for a payment; it floors damage only, and it ends with the turn"]
fn the_ai_does_not_pay_its_last_life_under_angels_grace() {
    let mut g = board();
    (g.active, g.step) = (Some(P), Step::Main1);
    g.player_mut(P).life = 1;
    let c = card(&g, "Angel's Grace");
    let resolve = g.registry.get(c).unwrap().resolve.unwrap();
    resolve(&mut g, P, c, &Ctx::default()).unwrap();
    let l = lands(&mut g, P, "Flooded Strand", 1, false)[0];
    let f = card(&g, "Hallowed Fountain");
    g.player_mut(P).library.push(f);
    turn::crack_fetch(&mut g, P, l).unwrap();
    turn::end_step(&mut g, P).unwrap();
    turn::step_start(&mut g, Q).unwrap();
    assert!(
        g.player(P).alive,
        "paid the last life for a fetch land and lost as the turn ended: life {}",
        g.player(P).life
    );
}

#[test]
fn damage_under_angels_grace_still_leaves_one_life() {
    let mut g = board();
    (g.active, g.step) = (Some(P), Step::Main1);
    g.player_mut(P).life = 1;
    let c = card(&g, "Angel's Grace");
    let resolve = g.registry.get(c).unwrap().resolve.unwrap();
    resolve(&mut g, P, c, &Ctx::default()).unwrap();
    g.player_mut(P).ident = sim_core::cards::Colors::from_letters("WUBRG");
    lands(&mut g, P, "City of Brass", 1, false);
    assert!(sim_core::engine::mana::can_pay_spell(&g, P, card(&g, "Brainstorm"), 0, "U", false), "1 damage is no loss");
    life::lose_life(&mut g, P, 1, Some(P), "other", Some(true)).unwrap();
    turn::end_step(&mut g, P).unwrap();
    turn::step_start(&mut g, Q).unwrap();
    assert!(g.player(P).alive && g.player(P).life == 1);
}

// ------------------------------------------------------------------ Bitter Triumph's 3 life
#[test]
#[ignore = "a7-5 (older): the 3 life is offered at any life total when no Phyrexian life is paid, and to a locked one"]
fn bitter_triumphs_three_life_needs_three_life_that_can_be_paid() {
    for (life, locked) in [(2, false), (40, true)] {
        let mut g = board();
        let t = body(&mut g, Q, 3, 3, false);
        (g.player_mut(P).life, g.player_mut(P).life_locked) = (life, locked);
        let c = hand(&mut g, P, &["Bitter Triumph"])[0];
        g.player_mut(P).mana.add(Kind::B, 2);
        let h = human(&mut g, vec!["pay 3 life"]);
        let why = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
        let seen = h.seen.lock().unwrap().clone();
        assert!(
            g.perm(t).on_bf && g.player(P).life == life,
            "at {life} (locked {locked}) it was cast: life {}, {why:?}, asked {seen:?}",
            g.player(P).life
        );
    }
}

// ------------------------------------------------------------------ the reserve against what is really drawn
/// the cards p's library loses from here to its next main phase in the real steps, each opponent's end step included
fn really_drawn(g: &Game, order: &[PlayerId]) -> usize {
    let mut h = search::copy_of(g);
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
fn the_reserve_is_what_is_drawn_with_skips_extra_sources_and_a_player_gone() {
    let sets: [&[&str]; 7] = [
        &[],
        &["Phyrexian Arena"],
        &["Necropotence", "Phyrexian Arena"],
        &["Solitary Confinement", "Phyrexian Arena"],
        &["The Theorist, Jace Beleren", "Phyrexian Arena"],
        &["The Theorist, Jace Beleren", "Necropotence"],
        &["Howling Mine", "Phyrexian Arena"],
    ];
    for names in sets {
        for gone in [false, true] {
            let mut g = board();
            for n in names {
                perm(&mut g, P, n);
            }
            if names.contains(&"Solitary Confinement") {
                let w = card(&g, "Wastes");
                g.player_mut(P).hand.push(w); // its upkeep discard
            }
            if gone {
                g.player_mut(R).alive = false;
            }
            (g.active, g.step, g.turn_ahead) = (Some(P), Step::Main1, 0);
            fill(&mut g, P, 500);
            let order: &[PlayerId] = if gone { &[Q, P] } else { &[Q, R, P] };
            let real = really_drawn(&g, order);
            assert_eq!(guards::library_reserve(&g, P), real, "{names:?}, R gone {gone}");
        }
    }
}

#[test]
#[ignore = "a7-3: during an opponent's draw (`turn_ahead` 1) the Theorist's draw still to come this step is not counted"]
fn an_opponents_draw_still_owes_the_theorists_draw() {
    // `draw_step` sets `turn_ahead` to 1, makes the draw, then runs `theorist_draws`: a question asked by the draw's
    // own triggers comes before the Theorist's card of this step
    let mut g = board();
    perm(&mut g, P, "The Theorist, Jace Beleren");
    (g.active, g.step, g.turn_ahead) = (Some(Q), Step::Start, 1);
    fill(&mut g, P, 40);
    // Q's draw step, R's, and P's own draw
    assert_eq!(guards::library_reserve(&g, P), 3);
}

#[test]
#[ignore = "a7-4 (known open, worse than stated): Tombstone Stairwell makes the opponents' end steps draw many cards"]
fn the_reserve_covers_what_dies_in_the_opponents_end_steps() {
    // Mikaeus (owned) has the Stairwell, Yawgmoth (t5) has Liliana, Dreadhorde General: a matched pair
    let mut g = board();
    perm(&mut g, P, "Liliana, Dreadhorde General");
    for n in ["Tombstone Stairwell", "Blood Artist", "Zulaport Cutthroat", "Grave Pact"] {
        perm(&mut g, Q, n);
    }
    lands(&mut g, Q, "Swamp", 16, false);
    let c = card(&g, "Vault Skirge");
    g.player_mut(P).gy = vec![c; 10];
    g.player_mut(Q).gy = vec![c; 6];
    for q in [P, Q, R] {
        g.player_mut(q).life = 400; // (the drains must not end the game first)
    }
    (g.active, g.step, g.turn_ahead) = (Some(P), Step::Main1, 0);
    fill(&mut g, P, 21);
    let (reserve, may) = (guards::library_reserve(&g, P), guards::may_draw(&g, P, 1));
    let real = really_drawn(&g, &[Q, R, P]);
    assert!(real >= 21, "the board draws {real}");
    assert!(!may, "a draw is allowed with 21 cards and {real} forced draws to come: reserve {reserve}");
}

// ------------------------------------------------------------------ the memo
#[test]
fn the_memo_follows_every_change_that_moves_the_reserve() {
    // one game object asked again and again, against a game that has never been asked
    let mut rng = sim_core::rng::Rng::from_u64(91_177);
    let names = ["Phyrexian Arena", "Howling Mine", "Necropotence", "The Theorist, Jace Beleren", "Bloodgift Demon"];
    let mut g = board();
    let (mut changes, mut last) = (0, usize::MAX);
    for step in 0..400 {
        match rng.next_u64() % 9 {
            0 => {
                let n = names[(rng.next_u64() % 5) as usize];
                let who = [P, Q, R][(rng.next_u64() % 3) as usize];
                perm(&mut g, who, n);
            }
            1 | 2 => {
                let who = [P, Q, R][(rng.next_u64() % 3) as usize];
                let k = rng.next_u64() as usize;
                let ms = g.player(who).perms.clone();
                if !ms.is_empty() {
                    sim_core::engine::zones::die(&mut g, ms[k % ms.len()], "sac").unwrap();
                }
            }
            3 => g.player_mut(P).life = 1 + (rng.next_u64() % 40) as i32,
            4 => g.player_mut(P).life_locked = rng.next_u64() % 2 == 0,
            5 => {
                (g.active, g.step, g.turn_ahead) = [
                    (Some(P), Step::Main1, 0),
                    (Some(P), Step::Start, 3),
                    (Some(P), Step::Start, 2),
                    (Some(P), Step::Start, 1),
                    (Some(Q), Step::Start, 3),
                    (Some(R), Step::End, 0),
                ][(rng.next_u64() % 6) as usize];
            }
            6 => fill(&mut g, P, 5 + (rng.next_u64() % 40) as usize),
            7 => g.player_mut(Q).ring_prot = rng.next_u64() % 2 == 0,
            _ => {
                let ms = g.player(P).perms.clone();
                if let Some(&m) = ms.last() {
                    g.perm_mut(m).phased = rng.next_u64() % 2 == 0;
                }
            }
        }
        let asked = guards::library_reserve(&g, P);
        let again = guards::library_reserve(&g, P);
        let mut fresh = search::copy_of(&g);
        fresh.reserve_memo = Default::default();
        let real = guards::library_reserve(&fresh, P);
        assert_eq!((asked, again), (real, real), "step {step}");
        changes += usize::from(asked != last);
        last = asked;
    }
    assert!(changes > 30, "{changes} changes of the reserve");
}

// ------------------------------------------------------------------ chosen stack items
#[test]
fn a_chosen_spell_that_has_left_the_stack_is_not_replaced_by_another_copy_of_its_card() {
    for zone in ["hand", "copy"] {
        let mut g = board();
        on_stack(&mut g, 80, Q, "Brainstorm", zone); // the same card, not chosen
        on_stack(&mut g, 81, Q, "Grapeshot", "hand");
        // 79, a chosen Brainstorm, has left the stack
        let n = sim_core::impls::t6_counters::mindbreak_exile_chosen(&mut g, P, &[79, 81]).unwrap();
        assert_eq!(n, 1, "only the Grapeshot is exiled ({zone})");
        let kept = g.stack.iter().find(|x| x.id == 80).expect("the other Brainstorm stays on the stack");
        assert!(!kept.countered, "{zone}");
    }
}

#[test]
fn the_same_spell_chosen_twice_is_exiled_once() {
    let mut g = board();
    on_stack(&mut g, 79, Q, "Brainstorm", "hand");
    let n = sim_core::impls::t6_counters::mindbreak_exile_chosen(&mut g, P, &[79, 79]).unwrap();
    assert_eq!(n, 1);
}

// ------------------------------------------------------------------ who may be targeted
#[test]
fn target_player_follows_shroud_hexproof_and_protection() {
    use sim_core::cards::Colors;
    use sim_core::engine::values::{may_target_player, target_opponents, target_players};
    let none = Colors::NONE;
    for (shield, own, others) in
        [("", true, true), ("Solitary Confinement", false, false), ("Shalai, Voice of Plenty", true, false)]
    {
        let mut g = board();
        if !shield.is_empty() {
            perm(&mut g, Q, shield);
        }
        assert_eq!(may_target_player(&g, Q, Q, none), own, "{shield}: its controller");
        assert_eq!(may_target_player(&g, P, Q, none), others, "{shield}: an opponent");
        assert_eq!(target_players(&g, P, none).contains(&Q), others);
        assert_eq!(target_opponents(&g, P, none).contains(&Q), others);
        assert!(!target_opponents(&g, Q, none).contains(&Q), "never its own opponent");
    }
    let mut g = board();
    g.player_mut(Q).ring_prot = true;
    assert!(!may_target_player(&g, Q, Q, none) && !may_target_player(&g, P, Q, none), "protection from everything");
    let mut g = board();
    g.player_mut(Q).alive = false;
    assert_eq!(target_players(&g, P, none), [P, R], "a player who left");
}

#[test]
fn an_ai_whose_bauble_has_nobody_to_target_keeps_it() {
    for name in ["Mishra's Bauble", "Urza's Bauble"] {
        let mut g = board();
        (g.active, g.step) = (Some(P), Step::Main1);
        let m = perm(&mut g, P, name);
        let imp = g.registry.get(card(&g, name)).unwrap().options.unwrap();
        assert_eq!(imp(&mut g, m, P, None).unwrap().len(), 1, "{name}");
        for q in [P, Q, R] {
            g.player_mut(q).ring_prot = true;
        }
        assert!(imp(&mut g, m, P, None).unwrap().is_empty(), "{name}: nobody may be targeted");
        assert!(g.perm(m).on_bf);
    }
}

// ------------------------------------------------------------------ deathtouch without damage
fn with_kws(g: &mut Game, m: PermId, flags: u64) {
    for (bit, kw) in [
        (2, "trample"),
        (4, "first strike"),
        (8, "double strike"),
        (16, "indestructible"),
        (32, "wither"),
        (64, "infect"),
        (128, "lifelink"),
    ] {
        if flags & bit != 0 {
            g.perm_mut(m).eot_kw.push(sim_core::sym::intern(kw));
        }
    }
}

#[test]
fn no_creature_without_power_kills_in_combat() {
    let base = board();
    let mut rng = sim_core::rng::Rng::from_u64(550_123);
    for case in 0..20_000 {
        let mut g = base.clone();
        g.step = Step::Combat;
        if case % 3 == 0 {
            perm(&mut g, [P, Q][(case / 3) % 2], "Fiery Emancipation");
        }
        let (fa, fb) = (rng.next_u64() % 256, rng.next_u64() % 256);
        let attacker_powerless = rng.next_u64() % 2 == 0;
        let strong = (rng.next_u64() % 4) as i32;
        let (pa, pb) = if attacker_powerless { (0, strong) } else { (strong, 0) };
        let a = body(&mut g, P, pa, 1 + (rng.next_u64() % 4) as i32, fa & 1 != 0);
        let b = body(&mut g, Q, pb, 1 + (rng.next_u64() % 4) as i32, fb & 1 != 0);
        with_kws(&mut g, a, fa);
        with_kws(&mut g, b, fb);
        combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
        life::check_state(&mut g).unwrap();
        let foe = if attacker_powerless { b } else { a };
        assert!(g.perm(foe).on_bf, "case {case}: {pa}/{fa:b} against {pb}/{fb:b}: {:?}", g.log);
    }
}

#[test]
fn kill_claims_hold_with_wither_infect_and_two_doublers() {
    let base = board();
    let mut rng = sim_core::rng::Rng::from_u64(88_301);
    let (mut claims, mut wrong) = (vec![], vec![]);
    for case in 0..12_000 {
        let mut g = base.clone();
        g.step = Step::Combat;
        g.player_mut(Q).life = 1 + (rng.next_u64() % 16) as i32;
        for (k, p, n) in [
            (0, P, "Fiery Emancipation"),
            (0, P, "Gisela, Blade of Goldnight"),
            (1, Q, "Gisela, Blade of Goldnight"),
            (2, Q, "Fiery Emancipation"),
        ] {
            if case % 5 == k {
                perm(&mut g, p, n);
            }
        }
        let (mut attackers, mut desc) = (vec![], vec![]);
        for (p, n) in [(P, 1 + rng.next_u64() % 3), (Q, 1 + rng.next_u64() % 3)] {
            for _ in 0..n {
                let power = (rng.next_u64() % if rng.next_u64() % 2 == 0 { 2 } else { 7 }) as i32;
                let flags = rng.next_u64() % 256;
                let tough = 1 + (rng.next_u64() % 7) as i32;
                let mut flags = flags & if case % 2 == 0 { 0xff } else { 0x9f };
                if p == Q {
                    flags &= if case % 5 == 2 { 0x3f } else { 0xbf }; // (a7-6 and a7-7 below: lifelink, infect)
                }
                let m = body(&mut g, p, power, tough, flags & 1 != 0);
                with_kws(&mut g, m, flags);
                desc.push(format!("{p:?} {power}/{tough} {flags:b}"));
                if p == P {
                    attackers.push(m);
                }
            }
        }
        let blockers: Vec<_> = g.player(Q).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
        if !lethal::finishes_through(&g, P, Q, &attackers, None) {
            continue;
        }
        claims.push(case);
        let dies = blocks(&g, &attackers, &blockers).into_iter().all(|assignment| {
            let mut h = g.clone();
            combat::resolve_blocks(&mut h, P, attackers.clone(), Q, assignment, &mut 0).unwrap();
            life::check_state(&mut h).unwrap();
            !h.player(Q).alive
        });
        if !dies {
            wrong.push(format!("case {case}, life {}: {desc:?}", g.player(Q).life));
        }
    }
    eprintln!("{} claims, {} wrong", claims.len(), wrong.len());
    assert!(claims.len() > 200);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "a7-6 (older): the life a lifelink blocker gains is counted without its controller's damage multiplier"]
fn a_kill_claim_counts_a_tripled_lifelink_gain() {
    let mut g = board();
    g.step = Step::Combat;
    perm(&mut g, Q, "Fiery Emancipation");
    g.player_mut(Q).life = 3;
    let a = body(&mut g, P, 9, 9, false);
    with_kws(&mut g, a, 2); // trample
    let b = body(&mut g, Q, 2, 2, false);
    with_kws(&mut g, b, 128); // lifelink: 2 damage, tripled, is 6 life
    let claimed = lethal::finishes_through(&g, P, Q, &[a], None);
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!claimed || !g.player(Q).alive, "the kill was claimed; the defender is at {}", g.player(Q).life);
}

#[test]
#[ignore = "a7-7 (older): an infect creature killed by first strike still gives its -1/-1 counters"]
fn an_infect_blocker_killed_by_first_strike_deals_no_damage() {
    let mut g = board();
    g.step = Step::Combat;
    let a = body(&mut g, P, 5, 1, false);
    with_kws(&mut g, a, 4); // first strike
    let b = body(&mut g, Q, 1, 1, false);
    with_kws(&mut g, b, 64); // infect
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.perm(b).on_bf);
    assert!(g.perm(a).on_bf, "the attacker struck first and died all the same");
}

#[test]
fn a_good_blocker_is_one_that_kills_and_survives() {
    let base = board();
    let mut rng = sim_core::rng::Rng::from_u64(30_771);
    let mut good = 0;
    for case in 0..12_000 {
        let mut g = base.clone();
        g.step = Step::Combat;
        let mut side = |g: &mut Game, p: PlayerId| {
            let r = rng.next_u64();
            body(g, p, (r % 4) as i32, 1 + ((r >> 8) % 4) as i32, (r >> 16) % 2 == 0)
        };
        let (a, b) = (side(&mut g, P), side(&mut g, Q));
        let says = combat::good_blockers(&g, Q, a, P).contains(&b);
        combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
        life::check_state(&mut g).unwrap();
        assert_eq!(says, !g.perm(a).on_bf && g.perm(b).on_bf, "case {case}");
        good += usize::from(says);
    }
    assert!(good > 1000, "{good}");
}

fn blocks(g: &Game, attackers: &[PermId], blockers: &[PermId]) -> Vec<Vec<(PermId, PermId)>> {
    let Some((&b, rest)) = blockers.split_first() else { return vec![vec![]] };
    let mut out = vec![];
    for tail in blocks(g, attackers, rest) {
        for &a in attackers {
            if combat::can_block(g, b, a) && !tail.iter().any(|x| x.0 == a) {
                let mut next = tail.clone();
                next.push((a, b));
                out.push(next);
            }
        }
        out.push(tail);
    }
    out
}
