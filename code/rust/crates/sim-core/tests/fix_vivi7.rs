//! Repairs after the sixth review of the Vivi set (`adv_vivi_cards6.rs`), by cause: the reserve's memo (D1), paying
//! life against taking damage (D2, D9), the chosen spell against its card (D3), amounts that life can pay (D4), who may
//! be targeted (D5), where the reserve's trial stops (D6), zero damage and deathtouch (D7) and the library size below
//! which the reserve is asked (D8).

use sim_core::ai::{guards, lethal, search};
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{combat, life, mana, turn};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, Game, StackItem, StackKind, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

fn board() -> Game {
    let mut g = table(&["cloud", "yshtola", "mikaeus_retired"]);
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

/// the reserve a game with no memo gives, against the one `g` answers with
fn cached_and_fresh(g: &Game) -> (usize, usize) {
    let cached = guards::library_reserve(g, P);
    let mut fresh = search::copy_of(g);
    fresh.reserve_memo = Default::default();
    (cached, guards::library_reserve(&fresh, P))
}

// ------------------------------------------------------------------ D1: the memo
#[test]
fn the_memo_answers_as_a_fresh_trial_after_a_land_is_sacrificed_to_it() {
    let mut g = board();
    perm(&mut g, P, "The Gitrog Monster");
    let l = lands(&mut g, P, "Wastes", 4, false);
    let before = guards::library_reserve(&g, P);
    turn::remove_land(&mut g, P, l[0], None);
    let (cached, fresh) = cached_and_fresh(&g);
    assert!(fresh < before, "three lands: the upkeep sacrifice is not forced: {before} to {fresh}");
    assert_eq!(cached, fresh);
}

// ------------------------------------------------------------------ D6: where the trial stops
/// the reserve in each step, for a board whose only draws are the draw step and (`arena`) an upkeep
fn by_step(active: PlayerId, step: Step, ahead: u8, arena: bool) -> usize {
    let mut g = board();
    if arena {
        perm(&mut g, P, "Phyrexian Arena");
    }
    (g.active, g.step, g.turn_ahead) = (Some(active), step, ahead);
    guards::library_reserve(&g, P)
}

#[test]
fn the_trial_stops_at_the_next_main_phase_in_every_step() {
    for arena in [false, true] {
        let whole = 1 + usize::from(arena);
        // p's own turn: the upkeep (what is left of it), the draw step before and after its draw
        assert_eq!(by_step(P, Step::Start, 3, arena), whole, "own upkeep, arena {arena}");
        assert_eq!(by_step(P, Step::Start, 2, arena), 1, "own draw step before the draw, arena {arena}");
        assert_eq!(by_step(P, Step::Start, 1, arena), 0, "own draw step after the draw, arena {arena}");
        // in the main phase or later, the next one is next turn's
        for step in [Step::Main1, Step::Combat, Step::Main2, Step::End] {
            assert_eq!(by_step(P, step, 0, arena), whole, "own {step:?}, arena {arena}");
        }
        for q in [Q, R] {
            for (step, ahead) in
                [(Step::Start, 3), (Step::Start, 2), (Step::Start, 1), (Step::Main1, 0), (Step::End, 0)]
            {
                assert_eq!(by_step(q, step, ahead, arena), whole, "opponent's {step:?} {ahead}, arena {arena}");
            }
        }
    }
}

#[test]
fn a_real_draw_step_draw_is_taken_when_only_this_turn_is_left_to_cover() {
    // three cards: the draw step takes one, Sylvan Library the other two. Nothing more is owed before the main phase
    let mut g = board();
    perm(&mut g, P, "Sylvan Library");
    let ring = card(&g, "Sol Ring");
    g.player_mut(P).library = vec![ring; 3];
    turn::step_start(&mut g, P).unwrap();
    assert!(g.player(P).alive && !g.player(P).decked);
    assert!(g.player(P).life < 40, "Sylvan Library drew and paid for a card: {}", g.player(P).life);
}

// ------------------------------------------------------------------ D8: the size below which the reserve is asked
#[test]
fn a_board_of_many_draw_sources_is_asked_about_at_any_library_size() {
    for n in [21, 40, 60] {
        let mut g = board();
        g.player_mut(P).life = 200; // (the Arenas' life loss must not end p first)
        for _ in 0..n {
            perm(&mut g, P, "Phyrexian Arena");
        }
        fill(&mut g, P, n + 1);
        assert!(!guards::may_draw(&g, P, 1), "{n} Arenas and the draw step need all {} cards", n + 1);
        fill(&mut g, P, n + 2);
        assert!(guards::may_draw(&g, P, 1), "{n} Arenas: one card to spare");
    }
}

// ------------------------------------------------------------------ D2, D9: a payment or damage
fn can(g: &Game, name: &str, pips: &str) -> bool {
    sim_core::testkit::parts::can_pay_spell(g, P, card(g, name), 0, pips, false)
}

/// p at `life` with one `land` and a colour identity of everything
fn painful(land: &str, life: i32) -> Game {
    let mut g = board();
    g.player_mut(P).life = life;
    lands(&mut g, P, land, 1, false);
    g.player_mut(P).ident = sim_core::cards::Colors::from_letters("WUBRG");
    g
}

#[test]
fn a_locked_life_total_forbids_payments_and_allows_damage() {
    // "pay 1 life" is a cost; a painland's 1 damage is not
    for (land, pips, name, allowed) in [
        ("Horizon Canopy", "W", "Swords to Plowshares", false),
        ("Mount Doom", "B", "Fatal Push", false),
        ("Underground River", "U", "Brainstorm", true),
        ("City of Brass", "U", "Brainstorm", true),
    ] {
        let mut g = painful(land, 1);
        g.player_mut(P).life_locked = true;
        assert_eq!(can(&g, name, pips), allowed, "{land}");
    }
}

#[test]
fn prevented_damage_does_not_keep_the_ai_from_a_painful_land() {
    // protection from everything prevents the damage; it does nothing for a payment
    for (land, pips, name, allowed) in
        [("City of Brass", "U", "Brainstorm", true), ("Horizon Canopy", "W", "Swords to Plowshares", false)]
    {
        let mut g = painful(land, 1);
        g.player_mut(P).ring_prot = true;
        assert_eq!(can(&g, name, pips), allowed, "{land}");
    }
}

#[test]
fn a_player_kept_in_the_game_may_pay_the_last_life() {
    for shelter in ["Phyrexian Unlife", "Platinum Angel"] {
        let mut g = painful("Horizon Canopy", 1);
        perm(&mut g, P, shelter);
        assert!(can(&g, "Swords to Plowshares", "W"), "{shelter}");
    }
}

#[test]
fn a_shock_land_needs_a_life_total_that_can_pay() {
    let mut g = board();
    let c = card(&g, "Hallowed Fountain");
    // (it pays only for a land that casts something this turn)
    let spell = card(&g, "Brainstorm");
    g.player_mut(P).hand = vec![spell];
    assert!(turn::pays_for_land(&g, P, c, 2));
    g.player_mut(P).life_locked = true;
    assert!(!turn::pays_for_land(&g, P, c, 2), "a locked total can't pay 2 life");
}

#[test]
fn a_fetch_land_stays_while_its_life_cannot_be_paid() {
    let mut g = board();
    let l = lands(&mut g, P, "Flooded Strand", 1, false)[0];
    let island = card(&g, "Hallowed Fountain");
    g.player_mut(P).library.push(island);
    g.player_mut(P).life_locked = true;
    turn::crack_fetch(&mut g, P, l).unwrap();
    assert!(g.player(P).lands.contains(&l), "{:?}", g.log);
    assert_eq!(g.player(P).life, 40);
}

// ------------------------------------------------------------------ D3: the chosen spell, not its card
#[test]
fn a_trap_exiles_the_chosen_copy_of_a_card() {
    let mut g = board();
    let trap = hand(&mut g, P, &["Mindbreak Trap"])[0];
    on_stack(&mut g, 77, P, "Brainstorm", "copy"); // p's own copy, under the others
    on_stack(&mut g, 79, Q, "Grapeshot", "hand");
    on_stack(&mut g, 78, Q, "Brainstorm", "hand");
    // first the Grapeshot, then the opponent's Brainstorm, then no more
    let h = human(&mut g, vec!["Grapeshot (Y'shtola", "Brainstorm (Y'shtola", "done"]);
    g.player_mut(P).mana.add(Kind::U, 4);
    let result = sim_core::human::human::cast_counterspell(&mut g, P, trap).unwrap();
    assert!(result.is_none(), "{result:?}, asked {:?}", h.seen.lock().unwrap());
    // (the two chosen are dealt with, our own copy stays)
    let gone: Vec<u32> = g.stack.iter().filter(|x| x.countered).map(|x| x.id).collect();
    assert_eq!(gone, [79, 78], "asked {:?}", h.seen.lock().unwrap());
}

#[test]
fn a_counter_is_priced_and_checked_against_the_chosen_spell() {
    // the AI's picker is asked about one item: the lower copy, which the counter may target
    let mut g = board();
    let c = hand(&mut g, P, &["Sink into Stupor // Soporific Springs"])[0];
    on_stack(&mut g, 77, Q, "Brainstorm", "hand");
    on_stack(&mut g, 78, P, "Brainstorm", "copy");
    g.player_mut(P).mana.add(Kind::U, 4);
    let why = sim_core::human::legal::check_counter_at(&g, P, c, &g.stack[0]);
    assert!(why.is_none(), "{why:?}");
    assert!(sim_core::human::legal::check_counter_at(&g, P, c, &g.stack[1]).is_some(), "our own spell");
}

// ------------------------------------------------------------------ D4: amounts that life can pay
/// K'rrik out, `colorless` C and `black` B in the pool, p at `life` (`locked`): cast `name` paying the most life
/// offered; (the X offered at most, life after)
fn krrik_x(
    name: &str,
    colorless: u32,
    black: u32,
    life: i32,
    locked: bool,
    words: Vec<&'static str>,
) -> (usize, i32, Game) {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = hand(&mut g, P, &[name])[0];
    (g.player_mut(P).life, g.player_mut(P).life_locked) = (life, locked);
    g.player_mut(P).mana.add(Kind::C, colorless);
    g.player_mut(P).mana.add(Kind::B, black);
    let h = human(&mut g, words);
    let problem = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
    assert!(problem.is_none(), "{name}: {problem:?}, asked {:?}", h.seen.lock().unwrap());
    let seen = h.seen.lock().unwrap().clone();
    let top = seen.iter().find(|s| s.contains("choose X")).map_or(0, |s| s.matches("\"X = ").count().saturating_sub(1));
    let left = g.player(P).life;
    (top, left, g)
}

#[test]
fn x_is_offered_against_the_life_that_can_pay_black_symbols() {
    for name in ["The Meathook Massacre", "Damnable Pact"] {
        // 3 C and 2 B: with no life X is 3; each {B} paid with life frees one more for X
        for (life, locked, top, words) in [
            (40, false, 5, vec!["Y'shtola", "X = 5", "4 life"]),
            (3, false, 4, vec!["Y'shtola", "X = 4", "2 life"]),
            (1, false, 3, vec!["Y'shtola", "X = 3"]),
            (40, true, 3, vec!["Y'shtola", "X = 3"]),
        ] {
            let (offered, after, g) = krrik_x(name, 3, 2, life, locked, words);
            assert_eq!(offered, top, "{name} at {life} (locked {locked})");
            let paid = 2 * (top - 3) as i32;
            // (The Meathook Massacre takes no life from us; the Pact's loss goes to the opponent chosen)
            assert_eq!(after, life - paid, "{name} at {life} (locked {locked}): {:?}", g.log);
        }
    }
}

#[test]
fn toxic_deluge_offers_no_x_to_a_locked_life_total() {
    let mut g = board();
    let c = hand(&mut g, P, &["Toxic Deluge"])[0];
    g.player_mut(P).life_locked = true;
    g.player_mut(P).mana.add(Kind::B, 3);
    let h = human(&mut g, vec!["X = 3"]);
    let problem = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
    assert!(problem.is_none(), "{problem:?}");
    let seen = h.seen.lock().unwrap();
    assert!(!seen.iter().any(|s| s.contains("X = 1")), "{seen:?}");
}

#[test]
fn bitter_triumphs_three_life_counts_against_the_life_krrik_would_take() {
    // K'rrik out, {2} floating, 4 life: 2 life for the {B} and 3 more for the Triumph is one life too many
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let t = body(&mut g, Q, 3, 3, false);
    g.player_mut(P).life = 4;
    let c = hand(&mut g, P, &["Bitter Triumph"])[0];
    g.player_mut(P).mana.add(Kind::C, 2);
    let h = human(&mut g, vec!["pay 3 life"]);
    let why = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
    assert!(why.is_some(), "asked {:?}", h.seen.lock().unwrap());
    assert!(g.player(P).life == 4 && g.player(P).hand == [c] && g.perm(t).on_bf, "{why:?}");
}

// ------------------------------------------------------------------ D5: who may be targeted
#[test]
fn bloodgift_demon_skips_a_player_with_shroud_and_one_under_protection() {
    let mut g = board();
    perm(&mut g, P, "Bloodgift Demon");
    perm(&mut g, Q, "Solitary Confinement");
    g.player_mut(P).life = 5;
    g.player_mut(Q).life = 1;
    turn::step_start(&mut g, P).unwrap();
    assert_eq!(g.player(Q).life, 1, "shroud: {:?}", g.log);

    // nobody may be targeted: the ability is removed (CR 603.3d), nobody draws
    let mut g = board();
    perm(&mut g, P, "Bloodgift Demon");
    g.player_mut(P).ring_prot = false;
    for q in [Q, R] {
        g.player_mut(q).ring_prot = true;
    }
    perm(&mut g, P, "Solitary Confinement");
    assert!(sim_core::engine::values::target_players(&g, P, sim_core::cards::Colors::from_letters("B")).is_empty());
    turn::upkeep(&mut g, P).unwrap();
    for q in [P, Q, R] {
        assert_eq!((g.player(q).library.len(), g.player(q).life), (40, 40), "{q:?}");
    }
}

#[test]
fn a_person_is_not_offered_a_player_who_cannot_be_targeted() {
    let mut g = board();
    perm(&mut g, P, "Bloodgift Demon");
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    perm(&mut g, R, "Solitary Confinement");
    let h = human(&mut g, vec![]);
    turn::upkeep(&mut g, P).unwrap();
    let seen = h.seen.lock().unwrap();
    let asked = seen.iter().find(|s| s.contains("Bloodgift")).expect("asked");
    assert!(!asked.contains("Y'shtola") && !asked.contains("Mikaeus"), "{asked}");
}

// ------------------------------------------------------------------ D7: no damage, no death
#[test]
fn a_creature_that_deals_no_damage_kills_nothing_by_deathtouch() {
    for blocker_has_it in [true, false] {
        let mut g = board();
        g.step = Step::Combat;
        let a = body(&mut g, P, i32::from(blocker_has_it) * 3, 3, !blocker_has_it);
        let b = body(&mut g, Q, i32::from(!blocker_has_it) * 3, 3, blocker_has_it);
        // (the side with power 3 kills by ordinary damage; make its foe too tough for that)
        g.perm_mut(if blocker_has_it { b } else { a }).tgh = 9;
        combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
        life::check_state(&mut g).unwrap();
        let struck = if blocker_has_it { a } else { b };
        assert!(g.perm(struck).on_bf, "blocker has deathtouch: {blocker_has_it}; {:?}", g.log);
    }
}

#[test]
fn prevented_damage_does_not_kill_by_deathtouch() {
    // Gisela prevents half of 1 damage, rounded up: all of it
    let mut g = board();
    g.step = Step::Combat;
    perm(&mut g, P, "Gisela, Blade of Goldnight");
    let a = body(&mut g, P, 1, 9, false);
    let b = body(&mut g, Q, 1, 1, true);
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.perm(a).on_bf, "{:?}", g.log);
}

#[test]
fn small_combat_claims_with_powerless_creatures_survive_every_block() {
    let base = board();
    let mut rng = sim_core::rng::Rng::from_u64(7017);
    let (mut claims, mut false_claims) = (0, vec![]);
    for case in 0..12000 {
        let mut g = base.clone();
        g.step = Step::Combat;
        let life = 1 + (rng.next_u64() % 14) as i32;
        g.player_mut(Q).life = life;
        match case % 6 {
            0 => {
                perm(&mut g, P, "Fiery Emancipation");
            }
            1 => {
                perm(&mut g, Q, "Gisela, Blade of Goldnight");
            }
            2 => {
                perm(&mut g, P, "Gisela, Blade of Goldnight");
            }
            _ => {}
        }
        let mut attackers = vec![];
        let mut desc = vec![];
        for (p, n) in [(P, 1 + (rng.next_u64() % 3)), (Q, rng.next_u64() % 4)] {
            for _ in 0..n {
                // half of them powerless or nearly so
                let power =
                    if rng.next_u64() % 2 == 0 { (rng.next_u64() % 2) as i32 } else { (rng.next_u64() % 8) as i32 };
                let tough = 1 + (rng.next_u64() % 8) as i32;
                let flags = rng.next_u64() % 256;
                let m = body(&mut g, p, power, tough, flags & 1 != 0);
                for (bit, kw) in [
                    (2, "trample"),
                    (4, "first strike"),
                    (8, "double strike"),
                    (16, "indestructible"),
                    (32, "menace"),
                    (64, "lifelink"),
                ] {
                    if flags & bit != 0 {
                        g.perm_mut(m).eot_kw.push(sim_core::sym::intern(kw));
                    }
                }
                desc.push((p, power, tough, flags));
                if p == P {
                    attackers.push(m);
                }
            }
        }
        let blockers: Vec<_> = g.player(Q).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
        if !lethal::finishes_through(&g, P, Q, &attackers, None) {
            continue;
        }
        claims += 1;
        let dies = blocks(&g, &attackers, &blockers).into_iter().all(|assignment| {
            let mut h = g.clone();
            combat::resolve_blocks(&mut h, P, attackers.clone(), Q, assignment, &mut 0).unwrap();
            life::check_state(&mut h).unwrap();
            !h.player(Q).alive
        });
        if !dies {
            false_claims.push(format!("case {case}, life {life}, {desc:?}"));
        }
    }
    eprintln!("12000 boards with powerless creatures: {claims} claims, {} false", false_claims.len());
    assert!(claims > 500);
    assert!(false_claims.is_empty(), "{false_claims:#?}");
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
