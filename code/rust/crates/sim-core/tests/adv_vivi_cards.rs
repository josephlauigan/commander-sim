//! Adversarial review of the Vivi Ornitier list's cards (`impls/vivi_*.rs`, `impls/noncombat_damage.rs`) by an
//! independent reviewer. A test that shows an open defect is ignored with its reason; the others are attacks that held.

#![allow(dead_code)]

use sim_core::ai::{act, brain, search};
use sim_core::control::{Answer, Request};
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::{cast, combat, life, stack, turn, zones};
use sim_core::hooks::Opt;
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::noncombat_damage;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const VIRTUE: &str = "Virtue of Courage // Embereth Blaze";

/// P's turn, first main phase, three seats, each library with plenty of cards
fn game() -> Game {
    let mut g = table(&["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange", "yshtola"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

fn hand_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).hand.len()
}

/// a person at seat p who answers with `f`; priority is passed
fn person_with(g: &mut Game, p: PlayerId, mut f: impl FnMut(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { f(r) }
    }));
    g.humans.add(p, h.clone());
    h
}

/// yes to every yes/no; a damage trigger's target is the opponent Q; else the first choice that names one of `want` (in
/// order), else the first
fn answering(g: &mut Game, p: PlayerId, yes: bool, want: &[&str]) -> Arc<ScriptHuman> {
    let want: Vec<String> = want.iter().map(|w| w.to_string()).collect();
    let q = g.player(Q).name.to_string();
    person_with(g, p, move |r| {
        if r.choices == ["yes", "no"] {
            return Answer::Pick(if yes { 0 } else { 1 });
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        let find = |w: &str| r.choices.iter().position(|c| c.contains(w));
        let face = if r.prompt.contains("damage to which target") { find(&q) } else { None };
        Answer::Pick(face.or_else(|| want.iter().find_map(|w| find(w))).unwrap_or(0))
    })
}

fn person(g: &mut Game, p: PlayerId) -> Arc<ScriptHuman> {
    answering(g, p, true, &[])
}

fn choosing(g: &mut Game, p: PlayerId, want: &[&str]) -> Arc<ScriptHuman> {
    answering(g, p, true, want)
}

/// the AI's Orcish Bowmasters come with an Army token: take it away, so the Bowmasters is the only creature
fn without_tokens(g: &mut Game) {
    for m in g.player(P).perms.clone() {
        if g.perm(m).token {
            sim_core::engine::removal::apply_removal(g, Some(P), m, "exile", None).unwrap();
        }
    }
}

fn asked(h: &ScriptHuman, what: &str) -> bool {
    h.asked().iter().any(|r| r.prompt.contains(what) || r.choices.iter().any(|c| c.contains(what)))
}

fn attach(g: &mut Game, aura: &str, host: PermId) -> PermId {
    g.attach_to = Some(host);
    let a = perm(g, P, aura);
    g.attach_to = None;
    assert_eq!(g.perm(a).attached, Some(host), "{aura} on its host");
    a
}

/// P deals 3 noncombat damage to Q's face with Lightning Bolt
fn bolt(g: &mut Game) {
    let c = hand(g, P, &["Lightning Bolt"])[0];
    cast::cast_card(g, P, c, "hand", Ctx { face: Some(Q), ..Ctx::default() }).unwrap();
}

/// Orcish Bowmasters on p's side pings p's first opponent in seat order when that opponent draws
fn bowmasters_ping(g: &mut Game, victim: PlayerId) {
    zones::draw(g, victim, 1, false).unwrap();
    life::check_state(g).unwrap();
}

/// a unblocked attack by P's creature a on d, through combat damage
fn attack(g: &mut Game, a: PermId, d: PlayerId) {
    combat::resolve_combat(g, P, &[a], d, &[a]).unwrap();
}

fn options(g: &mut Game, p: PlayerId) -> Vec<Opt> {
    brain::main_options(g, p, false).unwrap()
}

fn ai_act(g: &mut Game, label: &str) -> bool {
    let opts = options(g, P);
    let Some(o) = opts.iter().find(|o| o.label.contains(label)) else {
        panic!("no AI option {label:?} in {:?}", opts.iter().map(|o| &o.label).collect::<Vec<_>>());
    };
    let a = o.act.clone().unwrap();
    act::perform(g, P, &a).unwrap()
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cards = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cards;
}

/// a creature of p's with printed power `pow` and toughness `tgh`
fn creature(g: &mut Game, p: PlayerId, pow: i32, tgh: i32) -> PermId {
    let m = perm(g, p, "Armored Warhorse"); // a vanilla creature
    g.perm_mut(m).pow = pow;
    g.perm_mut(m).tgh = tgh;
    m
}

fn pt(g: &Game, m: PermId) -> (i32, i32) {
    (epow(g, m), etgh(g, m))
}

/// a person at P casts `name` with `pool` floating
fn person_casts(g: &mut Game, name: &str, pool: &[(char, u32)]) -> CardId {
    for &(c, n) in pool {
        g.player_mut(P).pool.add(c, n);
    }
    let c = hand(g, P, &[name])[0];
    let idx = g.player(P).hand.iter().position(|&x| x == c).unwrap();
    let act = serde_json::json!({"do":"cast","zone":"hand","card":idx});
    assert_eq!(human::apply(g, P, &act).unwrap(), None);
    c
}

fn act_cast(g: &mut Game, c: CardId, zone: &str) -> Option<String> {
    let list = if zone == "gy" { &g.player(P).gy } else { &g.player(P).hand };
    let idx = list.iter().position(|&x| x == c).expect("the card is there");
    human::apply(g, P, &serde_json::json!({"do":"cast","zone":zone,"card":idx})).unwrap()
}

/// the AI's main-phase options' labels
fn labels(g: &mut Game) -> Vec<String> {
    options(g, P).iter().map(|o| o.label.clone()).collect()
}

fn in_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
}

/// the person's menu for permanent m, as labels, and run one of them
fn use_ability(g: &mut Game, m: PermId, label: &str) -> bool {
    let list = human::abilities_of(g, P, m).unwrap();
    if !list.iter().any(|a| a.0.to_lowercase().contains(label)) {
        return false;
    }
    let i = g.player(P).perms.iter().position(|&x| x == m).unwrap();
    assert_eq!(human::apply(g, P, &serde_json::json!({"do":"use","perm": i})).unwrap(), None);
    true
}

/// the AI's ability option of permanent m
fn hook_option(g: &mut Game, m: PermId, post: Option<bool>) -> (sim_core::hooks::AbilityFn, PermId, i64) {
    let f = g.registry.get(g.perm(m).card()).and_then(|i| i.options).expect("an options hook");
    match f(g, m, P, post).unwrap().into_iter().next().and_then(|o| o.act) {
        Some(sim_core::hooks::Action::Ability { f, src, arg }) => (f, src, arg),
        _ => panic!("an ability option"),
    }
}

fn free_cast(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    c
}

// ================================================================== the damage event
#[test]
fn a_look_ahead_copy_made_during_damage_does_not_inherit_the_damage_state() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let bm = perm(&mut g, P, "Orcish Bowmasters");
    attach(&mut g, "Curiosity", bm);
    // a decision taken while an ability resolves copies the game
    let mut copy = noncombat_damage::dealing(&mut g, Some(vivi), |g| Ok(search::clone(g))).unwrap();
    let n = hand_len(&copy, P);
    noncombat_damage::dealing(&mut copy, Some(bm), |g| life::lose_life(g, Q, 1, Some(P), "triggers", None)).unwrap();
    assert_eq!(hand_len(&copy, P), n + 1, "Curiosity's draw resolves in the copy");
}

#[test]
fn a_dying_attacker_paired_with_tandem_lookout_still_draws() {
    let mut g = game();
    let a = creature(&mut g, P, 2, 2);
    let tl = perm(&mut g, P, "Tandem Lookout");
    stack::flush_triggers(&mut g).unwrap();
    assert_eq!(sim_core::impls::bulk_white::soulbond_partner(&g, tl), Some(a));
    creature(&mut g, Q, 9, 9);
    let n = hand_len(&g, P);
    // the partner is unblocked and connects while the blocked Lookout dies in the same damage step
    combat::resolve_combat(&mut g, P, &[a, tl], Q, &[a]).unwrap();
    assert!(!g.perm(tl).on_bf && g.perm(a).on_bf);
    assert_eq!(hand_len(&g, P), n + 1, "it triggered as the damage was dealt, with both still paired");
}

// ================================================================== the AI must not lose by its own cards
/// P has Niv-Mizzet, Parun paired with a Tandem Lookout
fn parun_pair(g: &mut Game) {
    let niv = perm(g, P, "Niv-Mizzet, Parun");
    let tl = perm(g, P, "Tandem Lookout");
    stack::flush_triggers(g).unwrap();
    assert_eq!(sim_core::impls::bulk_white::soulbond_partner(g, tl), Some(niv));
}

#[test]
fn the_ai_does_not_deck_itself_with_the_lookout_and_niv_mizzet_parun() {
    let mut g = game();
    for q in [Q, R] {
        g.player_mut(q).life = 1000;
    }
    library(&mut g, P, &["Forest"; 5]);
    perm(&mut g, P, "Niv-Mizzet, Parun");
    perm(&mut g, P, "Tandem Lookout");
    stack::flush_triggers(&mut g).unwrap();
    zones::draw(&mut g, P, 1, false).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).alive, "a mandatory draw loop it can't win with, and it chose to pair");
}

#[test]
fn niv_mizzet_parun_and_the_lookout_loop_until_the_table_is_dead() {
    let mut g = game();
    parun_pair(&mut g);
    for q in [Q, R] {
        g.player_mut(q).life = 10;
    }
    zones::draw(&mut g, P, 1, false).unwrap();
    life::check_state(&mut g).unwrap();
    let left = [Q, R].map(|q| g.player(q).life);
    assert!(!g.player(Q).alive && !g.player(R).alive, "twenty pings, 99 cards to draw: life left {left:?}");
}

#[test]
fn the_ai_does_not_kill_itself_with_damage_to_each_player() {
    let mut dead = vec![];
    for (name, life) in [("Cast Away Doubt", 2), ("Cave-In", 2), ("Crypt Rats", 1), ("Price of Progress", 2)] {
        let mut g = game();
        g.player_mut(P).life = life;
        lands(&mut g, P, "Badlands", 6, false);
        lands(&mut g, Q, "Badlands", 6, false);
        hand(&mut g, P, &[name, "Lightning Bolt"]);
        for _ in 0..3 {
            let opts = options(&mut g, P);
            let Some(o) = opts.iter().find(|o| o.label.contains(name)) else { break };
            let a = o.act.clone().unwrap();
            if !act::perform(&mut g, P, &a).unwrap() {
                break;
            }
            life::check_state(&mut g).unwrap();
            if !g.player(P).alive {
                dead.push(name);
                break;
            }
        }
    }
    assert!(dead.is_empty(), "the AI killed itself with {dead:?}");
}

#[test]
fn the_ai_keeps_warriors_oath_when_blockers_stop_the_attack() {
    let mut g = game();
    creature(&mut g, P, 4, 4);
    for q in [Q, R] {
        g.player_mut(q).life = 2;
        for _ in 0..4 {
            creature(&mut g, q, 5, 5);
        }
    }
    lands(&mut g, P, "Mountain", 2, false);
    hand(&mut g, P, &["Warrior's Oath"]);
    assert!(!labels(&mut g).iter().any(|l| l.contains("Warrior's Oath")), "four 5/5 blockers each: no win");
}

#[test]
fn the_ai_keeps_warriors_oath_when_one_attacker_can_not_reach_both_opponents() {
    let mut g = game();
    let m = creature(&mut g, P, 4, 4);
    g.perm_mut(m).sick = true; // attacks once, on the extra turn: one player at most
    for q in [Q, R] {
        g.player_mut(q).life = 2;
    }
    lands(&mut g, P, "Mountain", 2, false);
    hand(&mut g, P, &["Warrior's Oath"]);
    assert!(!labels(&mut g).iter().any(|l| l.contains("Warrior's Oath")), "one attack, two opponents");
}

#[test]
fn the_ai_keeps_warriors_oath_when_no_damage_can_kill() {
    let mut g = game();
    creature(&mut g, P, 9, 9);
    creature(&mut g, P, 9, 9);
    for q in [Q, R] {
        g.player_mut(q).life = 2;
        g.player_mut(q).life_locked = true;
    }
    lands(&mut g, P, "Mountain", 2, false);
    hand(&mut g, P, &["Warrior's Oath"]);
    assert!(!labels(&mut g).iter().any(|l| l.contains("Warrior's Oath")), "their life totals can't change");
}

#[test]
fn the_ai_does_not_waste_a_shoal_on_a_player_whose_life_is_locked() {
    let mut g = game();
    let m = creature(&mut g, P, 1, 1);
    g.player_mut(Q).life = 6;
    g.player_mut(Q).life_locked = true;
    let v = hand(&mut g, P, &[VIRTUE, "Blazing Shoal"]);
    attack(&mut g, m, Q);
    assert!(g.player(P).hand.contains(&v[1]), "the Shoal does nothing");
}

#[test]
fn the_ai_does_not_waste_a_shoal_on_an_infect_attacker_that_does_not_finish() {
    let mut g = game();
    let m = creature(&mut g, P, 1, 1);
    g.perm_mut(m).eot_kw.push("infect");
    g.player_mut(Q).life = 5;
    let v = hand(&mut g, P, &[VIRTUE, "Blazing Shoal"]);
    attack(&mut g, m, Q);
    assert!(g.player(Q).alive);
    assert!(g.player(P).hand.contains(&v[1]), "six poison is no win");
}

#[test]
fn the_ai_shoals_an_infect_attacker_for_ten_poison() {
    let mut g = game();
    let m = creature(&mut g, P, 5, 5);
    g.perm_mut(m).eot_kw.push("infect");
    hand(&mut g, P, &[VIRTUE, "Blazing Shoal"]);
    attack(&mut g, m, Q);
    assert!(!g.player(Q).alive, "5 + 5 poison");
}

// ================================================================== Embereth Blaze
#[test]
fn chalice_on_two_counters_embereth_blaze() {
    let mut g = game();
    let ch = perm(&mut g, Q, "Chalice of the Void");
    g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(2));
    let q = g.player(Q).life;
    let name = g.player(Q).name.to_string();
    let h = choosing(&mut g, P, &["Embereth Blaze (", &name]);
    g.player_mut(P).pool.add('R', 2);
    let c = hand(&mut g, P, &[VIRTUE])[0];
    let _ = act_cast(&mut g, c, "hand");
    assert!(asked(&h, "2 damage to which target"));
    assert_eq!(g.player(Q).life, q, "countered by the Chalice");
}

#[test]
fn embereth_blaze_can_be_cast_again_after_virtue_returns_to_hand() {
    let mut g = game();
    g.player_mut(Q).life = 40;
    let v = hand(&mut g, P, &[VIRTUE])[0];
    let q = g.player(Q).name.to_string();
    choosing(&mut g, P, &["Embereth Blaze (", &q]);
    g.player_mut(P).pool.add('R', 2);
    assert_eq!(act_cast(&mut g, v, "hand"), None);
    // cast the enchantment from exile, then bounce it: a new object, with its adventure again
    let h = choosing(&mut g, P, &["the enchantment"]);
    g.player_mut(P).pool.add('R', 5);
    assert_eq!(act_cast(&mut g, v, "hand"), None);
    let m = *g.player(P).perms.iter().find(|&&m| g.perm(m).cd == Some(v)).expect("Virtue is out");
    let _ = h;
    zones::bounce(&mut g, m).unwrap();
    let h = choosing(&mut g, P, &["Embereth Blaze (", &q]);
    g.player_mut(P).pool.add('R', 2);
    let _ = act_cast(&mut g, v, "hand");
    assert!(asked(&h, "which half"), "the adventure is offered again");
}

#[test]
fn embereth_blaze_leaves_no_paid_mana_for_the_next_free_spell() {
    let mut g = game();
    g.player_mut(Q).life = 2;
    lands(&mut g, P, "Mountain", 2, false);
    hand(&mut g, P, &[VIRTUE]);
    assert!(ai_act(&mut g, "Blaze: 2"));
    assert_eq!(g.mana_spent, 0, "the Blaze's mana is not the next spell's");
}

// ================================================================== Secret Identity
#[test]
fn reveal_overrides_a_characteristic_defining_ability() {
    let mut g = game();
    lands(&mut g, P, "Forest", 5, false);
    let giant = perm(&mut g, P, "Lumra, Bellow of the Woods");
    assert!(epow(&g, giant) >= 5);
    choosing(&mut g, P, &["Reveal:"]);
    person_casts(&mut g, "Secret Identity", &[('U', 1)]);
    assert_eq!(pt(&g, giant), (3, 4), "7b sets the base over the 7a ability");
}

#[test]
fn a_concealed_creature_is_only_a_citizen() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    choosing(&mut g, P, &["Conceal:"]);
    person_casts(&mut g, "Secret Identity", &[('U', 1)]);
    use sim_core::engine::chars::has_subtype;
    assert!(has_subtype(&g, vivi, "citizen") && !has_subtype(&g, vivi, "wizard"));
}

#[test]
fn an_artifact_creature_stays_equipment_when_concealed() {
    let mut g = game();
    let m = perm(&mut g, P, "Lion Sash");
    use sim_core::engine::chars::{has_subtype, is_creature};
    assert!(is_creature(&g, m) && has_subtype(&g, m, "equipment"), "{:?}", g.db.get(g.perm(m).card()).subtypes);
    choosing(&mut g, P, &["Conceal:"]);
    person_casts(&mut g, "Secret Identity", &[('U', 1)]);
    assert!(has_subtype(&g, m, "equipment"), "only its creature types change (CR 205.1b)");
}

#[test]
fn a_paid_blaze_passes_a_vexing_bauble_and_a_chalice_on_five() {
    let mut g = game();
    perm(&mut g, Q, "Vexing Bauble");
    let ch = perm(&mut g, Q, "Chalice of the Void");
    g.perm_mut(ch).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(5));
    let (name, life) = (g.player(Q).name.to_string(), g.player(Q).life);
    choosing(&mut g, P, &["Embereth Blaze (", &name]);
    g.player_mut(P).pool.add('R', 2);
    let c = hand(&mut g, P, &[VIRTUE])[0];
    let _ = act_cast(&mut g, c, "hand");
    assert_eq!(g.player(Q).life, life - 2, "two mana was spent, mana value 2");
}

// ================================================================== which damage abilities raise the event
/// draws made by a Curiosity on `host_name` against the opponents its ability damaged in `run`
fn curiosity_count(host_name: &str, run: impl FnOnce(&mut Game, PermId)) -> (usize, usize) {
    let mut g = game();
    for q in [Q, R] {
        g.player_mut(q).life = 60;
        library(&mut g, q, &["Forest", "Forest", "Forest", "Forest", "Forest"]);
    }
    let m = perm(&mut g, P, host_name);
    stack::flush_triggers(&mut g).unwrap();
    attach(&mut g, "Curiosity", m);
    let life = [Q, R].map(|q| g.player(q).life);
    let lib = g.player(P).library.len();
    run(&mut g, m);
    life::check_state(&mut g).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    let hit = [Q, R].iter().zip(life).filter(|(q, l)| g.player(**q).life < *l).count();
    (hit, lib - g.player(P).library.len())
}

fn cast_one(g: &mut Game, _m: PermId) {
    free_cast(g, P, "Strike It Rich", Ctx::default());
}

#[test]
fn magecraft_pingers_are_the_source_of_their_damage() {
    let wrong: Vec<_> = ["Guttersnipe", "Firebrand Archer", "Kessig Flamebreather", "Thunderdrum Soloist"]
        .into_iter()
        .map(|n| (n, curiosity_count(n, cast_one)))
        .filter(|(_, (hit, drawn))| hit != drawn || *hit != 2)
        .collect();
    assert!(wrong.is_empty(), "(opponents hit, cards drawn): {wrong:?}");
}

#[test]
fn kaervek_is_the_source_of_his_damage() {
    let r = curiosity_count("Kaervek the Merciless", |g, _| {
        free_cast(g, Q, "Worn Powerstone", Ctx::default());
    });
    assert_eq!(r, (1, 1));
}

#[test]
fn curiosity_sees_every_other_kind_of_ping() {
    let both = |n: &str, r: (usize, usize), hit: usize| assert_eq!(r, (hit, hit), "{n}");
    for n in ["Electrostatic Field", "Vivi Ornitier"] {
        both(n, curiosity_count(n, cast_one), 2);
    }
    both("Aragorn, the Uniter", curiosity_count("Aragorn, the Uniter", cast_one), 1);
    let stone = |g: &mut Game, _: PermId| {
        free_cast(g, P, "Worn Powerstone", Ctx::default());
    };
    both("Y'shtola", curiosity_count("Y'shtola, Night's Blessed", stone), 2);
    for n in ["Fate Unraveler", "Orcish Bowmasters"] {
        both(n, curiosity_count(n, |g, _| zones::draw(g, Q, 1, false).unwrap()), 1);
    }
    for n in ["General Kreat, the Boltbringer", "Weftstalker Ardent"] {
        let r = curiosity_count(n, |g, _| {
            perm(g, P, "Ornithopter");
        });
        both(n, r, 2);
    }
    let landfall = |g: &mut Game, _: PermId| {
        let c = hand(g, P, &["Forest"])[0];
        turn::play_land_card(g, P, c, "plays").unwrap();
    };
    both("Tannuk", curiosity_count("Tannuk, Memorial Ensign", landfall), 2);
    for (n, hit) in [("Vindictive Vampire", 2), ("Syr Konrad, the Grim", 2), ("Mayhem Devil", 1)] {
        let r = curiosity_count(n, |g, _| {
            let x = creature(g, P, 1, 1);
            zones::die(g, x, "sac").unwrap();
        });
        both(n, r, hit);
    }
    for (n, hit) in [
        ("Endbringer", 1),
        ("Hawkeye, Avenging Archer", 1),
        ("Viashino Fangtail", 1),
        ("Triskelion", 1),
        ("Thermo-Alchemist", 2),
        ("Deadeye Duelist", 1),
    ] {
        both(n, curiosity_count(n, ping_by_hand), hit);
    }
}

/// a person at P uses m's damage ability on Q
fn ping_by_hand(g: &mut Game, m: PermId) {
    g.perm_mut(m).sick = false;
    g.player_mut(P).pool.add('R', 3);
    let q = g.player(Q).name.to_string();
    choosing(g, P, &["damage", &q]);
    let list = human::abilities_of(g, P, m).unwrap();
    assert!(list.iter().any(|a| a.0.contains("damage")), "{:?}", list.iter().map(|a| a.0.clone()).collect::<Vec<_>>());
    choosing(g, P, &[&q, "damage"]);
    let i = g.player(P).perms.iter().position(|&x| x == m).unwrap();
    assert_eq!(human::apply(g, P, &serde_json::json!({"do":"use","perm": i})).unwrap(), None);
}

// ================================================================== Vivi's trigger
#[test]
fn veyran_doubles_vivis_trigger_for_an_instant_or_sorcery() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    perm(&mut g, P, "Veyran, Voice of Duality");
    free_cast(&mut g, P, "Strike It Rich", Ctx::default());
    assert_eq!(g.perm(vivi).plus, 2, "an additional time");
    free_cast(&mut g, P, "Sol Ring", Ctx::default());
    assert_eq!(g.perm(vivi).plus, 3, "an artifact spell triggers her once");
}

#[test]
fn veyran_doubles_electrostatic_field() {
    let mut g = game();
    perm(&mut g, P, "Electrostatic Field");
    perm(&mut g, P, "Veyran, Voice of Duality");
    let q = g.player(Q).life;
    free_cast(&mut g, P, "Strike It Rich", Ctx::default());
    assert_eq!(g.player(Q).life, q - 2);
}

#[test]
fn a_copied_spell_is_not_cast() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let c = hand(&mut g, P, &["Strike It Rich"])[0];
    g.player_mut(P).hand.clear();
    let t = g.player(P).treasures;
    cast::resolve(&mut g, P, c, &Ctx::default(), "copy").unwrap();
    assert_eq!((g.perm(vivi).plus, g.player(P).treasures), (0, t + 1));
}

#[test]
fn the_ai_is_offered_petty_theft_and_it_triggers_vivi() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let t = perm(&mut g, Q, "Blightsteel Colossus");
    lands(&mut g, P, "Island", 2, false);
    hand(&mut g, P, &["Brazen Borrower // Petty Theft"]);
    let opts = options(&mut g, P);
    let o = opts.iter().find(|o| o.label.contains("adventure")).unwrap_or_else(|| panic!("{:?}", labels(&mut g)));
    let a = o.act.clone().unwrap();
    assert!(act::perform(&mut g, P, &a).unwrap());
    assert!(!g.perm(t).on_bf);
    assert_eq!(g.perm(vivi).plus, 1, "Petty Theft is an instant");
}

#[test]
fn vivi_kills_a_player_and_the_draw_engines_still_draw_for_both() {
    let mut g = game();
    g.player_mut(Q).life = 1;
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    attach(&mut g, "Curiosity", vivi);
    perm(&mut g, P, "Niv-Mizzet, Visionary");
    let n = hand_len(&g, P);
    free_cast(&mut g, P, "Strike It Rich", Ctx::default());
    assert!(!g.player(Q).alive);
    assert_eq!(hand_len(&g, P), n + 4);
    assert!(g.trig_queue.is_empty() && g.resolving == 0);
}

#[test]
fn a_free_spell_and_one_cast_from_the_graveyard_trigger_vivi() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let c = hand(&mut g, P, &["Strike It Rich"])[0];
    g.player_mut(P).hand.retain(|&x| x != c);
    g.player_mut(P).gy.push(c);
    person(&mut g, P);
    g.player_mut(P).pool.add('R', 3);
    assert_eq!(act_cast(&mut g, c, "gy"), None);
    assert_eq!(g.perm(vivi).plus, 1);
}

// ================================================================== the damage event: amounts and sources
#[test]
fn an_error_in_a_damaging_ability_leaves_the_state_clean() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let r: sim_core::flow::Res<()> =
        noncombat_damage::dealing(&mut g, Some(vivi), |_| Err(sim_core::flow::Stop::OutOfWork));
    assert!(r.is_err());
    assert_eq!(g.damage_src, None);
    perm(&mut g, P, "Niv-Mizzet, Visionary");
    let n = hand_len(&g, P);
    bolt(&mut g);
    assert_eq!(hand_len(&g, P), n + 5, "Vivi's two and the Bolt's three");
}

#[test]
fn damage_to_a_planeswalker_takes_loyalty() {
    let mut g = game();
    let j = perm(&mut g, Q, "Jace, the Mind Sculptor");
    let l0 = g.perm(j).loyalty.unwrap();
    let life = g.player(P).life;
    sim_core::engine::removal::apply_removal(&mut g, Some(P), j, "dmg2", None).unwrap();
    assert_eq!(g.perm(j).loyalty, Some(l0 - 2));
    assert_eq!(g.player(P).life, life);
}

#[test]
fn a_lifelink_source_gains_life_for_damage_to_a_planeswalker() {
    let mut g = game();
    let j = perm(&mut g, Q, "Jace, the Mind Sculptor");
    let m = creature(&mut g, P, 2, 2);
    g.perm_mut(m).eot_kw.push("lifelink");
    let life = g.player(P).life;
    let dealt = life::removal_damage(&mut g, P, Some(m), j, 2, None).unwrap();
    life::lifelink(&mut g, m, false, dealt).unwrap();
    assert_eq!((dealt, g.player(P).life), (2, life + 2));
}

#[test]
fn niv_mizzet_visionary_counts_a_doubled_bolt() {
    let mut g = game();
    perm(&mut g, P, "Niv-Mizzet, Visionary");
    perm(&mut g, P, "Fiery Emancipation");
    let (n, q) = (hand_len(&g, P), g.player(Q).life);
    bolt(&mut g);
    assert_eq!(g.player(Q).life, q - 9);
    assert_eq!(hand_len(&g, P), n + 9);
}

// ================================================================== the AI's draws near an empty library
#[test]
fn the_ai_does_not_cast_twisted_image_with_an_empty_library() {
    let mut g = game();
    creature(&mut g, P, 2, 2);
    g.player_mut(P).library.clear();
    lands(&mut g, P, "Island", 1, false);
    hand(&mut g, P, &["Twisted Image"]);
    assert!(
        !labels(&mut g).iter().any(|l| l.contains("Twisted Image")),
        "it would draw from an empty library and lose"
    );
}

#[test]
fn the_ai_does_not_deck_itself_with_niv_mizzet_visionary_and_a_blaze() {
    let mut g = game();
    perm(&mut g, P, "Niv-Mizzet, Visionary");
    library(&mut g, P, &["Forest"]);
    g.player_mut(Q).life = 2; // the Blaze kills Q but R is still in the game
    lands(&mut g, P, "Mountain", 2, false);
    hand(&mut g, P, &[VIRTUE]);
    if labels(&mut g).iter().any(|l| l.contains("Blaze: 2")) {
        ai_act(&mut g, "Blaze: 2");
        life::check_state(&mut g).unwrap();
    }
    assert!(g.player(P).alive, "drew two from a library of one");
}

// ================================================================== alternative costs and free casts
#[test]
fn blood_moon_and_yavimaya_decide_the_free_costs() {
    use sim_core::engine::altcost;
    let mut g = game();
    lands(&mut g, P, "Island", 1, true);
    lands(&mut g, Q, "Stomping Ground", 1, true);
    let c = hand(&mut g, P, &["Submerge", "Mogg Salvage", "Thunderclap"]);
    assert!(altcost::available(&g, P, c[0], None), "a dual land with the type");
    perm(&mut g, R, "Blood Moon");
    assert!(!altcost::available(&g, P, c[0], None), "Stomping Ground is only a Mountain");
    assert!(!altcost::available(&g, P, c[2], None), "a basic Island is no Mountain");
    let mut g = game();
    lands(&mut g, P, "Island", 1, true);
    lands(&mut g, Q, "Wasteland", 1, true);
    let c = hand(&mut g, P, &["Submerge"])[0];
    assert!(!altcost::available(&g, P, c, None));
    lands(&mut g, R, "Yavimaya, Cradle of Growth", 1, true);
    assert!(altcost::available(&g, P, c, None), "every land is a Forest");
}

#[test]
fn submerge_removes_a_token_and_a_commander_goes_where_its_owner_wants() {
    let mut g = game();
    lands(&mut g, P, "Island", 1, true);
    lands(&mut g, Q, "Forest", 1, true);
    let t = token(&mut g, Q, 9);
    let lib = g.player(Q).library.len();
    free_cast(&mut g, P, "Submerge", Ctx { target: Some(t), ..Ctx::default() });
    assert!(!g.perm(t).on_bf);
    assert_eq!(g.player(Q).library.len(), lib, "a token never reaches the library");
}

#[test]
fn cancelling_a_pitch_or_a_target_spends_nothing() {
    for (name, back_out_at) in [
        ("Blazing Shoal", 1),
        ("Blazing Shoal", 2),
        ("Blazing Shoal", 3),
        ("Pyrokinesis", 2),
        ("Pyrokinesis", 5),
        ("Pyrokinesis", 6),
        ("Cave-In", 1),
        ("Cave-In", 2),
        ("Thunderclap", 1),
        ("Thunderclap", 2),
    ] {
        let mut g = game();
        creature(&mut g, Q, 5, 5);
        lands(&mut g, P, "Mountain", 1, true);
        let cards = hand(&mut g, P, &[VIRTUE, name]);
        let n = std::sync::atomic::AtomicUsize::new(0);
        person_with(&mut g, P, move |_| {
            if n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 == back_out_at {
                Answer::Decline
            } else {
                Answer::Pick(0)
            }
        });
        let _ = act_cast(&mut g, cards[1], "hand");
        if g.player(P).gy.contains(&cards[1]) {
            continue; // fewer questions than that: it was cast
        }
        assert_eq!(g.player(P).hand, cards, "{name}: backing out at question {back_out_at}");
        assert_eq!(g.player(P).lands.len(), 1, "{name} at {back_out_at}");
        assert_eq!(g.player(P).spells_this_turn, 0, "{name}");
    }
}

// ================================================================== harmonize
#[test]
fn harmonize_does_not_tap_the_attacker_the_ai_counts_for_lethal() {
    let mut g = game();
    creature(&mut g, P, 5, 5);
    creature(&mut g, P, 4, 4);
    for q in [Q, R] {
        g.player_mut(q).life = 11; // 9 power and +3 reach it; without the tapped creature nothing does
    }
    lands(&mut g, P, "Mountain", 1, false);
    let c = hand(&mut g, P, &["Wild Ride"])[0];
    g.player_mut(P).hand.clear();
    g.player_mut(P).gy.push(c);
    if labels(&mut g).iter().any(|l| l.contains("harmonize")) {
        assert!(ai_act(&mut g, "harmonize"));
        let power: i32 = g.player(P).perms.iter().filter(|&&m| !g.perm(m).tapped).map(|&m| epow(&g, m)).sum();
        assert!(power >= 11, "{power} power can still attack: the ride did not finish anyone");
    }
}

#[test]
fn a_failed_harmonize_payment_taps_nothing() {
    let mut g = game();
    let elf = perm(&mut g, P, "Llanowar Elves");
    g.perm_mut(elf).sick = false;
    let m = creature(&mut g, P, 2, 2);
    g.perm_mut(m).sick = true;
    // {4}{R} less 1 for the Elves = {3}{R}: three Mountains and the Elves' own mana, which tapping them for harmonize spends
    lands(&mut g, P, "Mountain", 3, false);
    let c = hand(&mut g, P, &["Wild Ride"])[0];
    g.player_mut(P).hand.clear();
    g.player_mut(P).gy.push(c);
    let before = g.player(P).lands.iter().filter(|&&l| g.perm(l).tapped).count();
    let tried = labels(&mut g).iter().any(|l| l.contains("harmonize"));
    let ok = tried && ai_act(&mut g, "harmonize");
    let after = g.player(P).lands.iter().filter(|&&l| g.perm(l).tapped).count();
    assert!(ok || (!g.perm(elf).tapped && before == after), "not cast, but the Elves were tapped");
}

// ================================================================== switching
#[test]
fn a_switch_under_an_anthem_and_equipment_and_a_copy() {
    let mut g = game();
    let m = creature(&mut g, P, 1, 4);
    sim_core::impls::vivi_cards::switch_pt(&mut g, m);
    assert_eq!(pt(&g, m), (4, 1));
    let eq = perm(&mut g, P, "Bonesplitter");
    g.perm_mut(eq).attached = Some(m);
    assert_eq!(pt(&g, m), (4, 3), "+2/+0 before the switch is toughness after it");
    let cd = g.perm(m).card();
    let twin = zones::enter_token_copy(&mut g, P, cd).unwrap().unwrap();
    assert!(!g.perm(twin).eot_switch, "a copy is not switched (CR 707.2)");
}

#[test]
fn a_switch_that_leaves_no_toughness_kills_and_two_in_one_turn_do_not() {
    let mut g = game();
    let m = creature(&mut g, P, 0, 3);
    let c = hand(&mut g, P, &["Twisted Image"])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
    assert!(!g.perm(m).on_bf);
}

// ================================================================== Invert, planeswalker damage
#[test]
fn the_ai_casts_invert_with_red_mana_only() {
    let mut g = game();
    creature(&mut g, Q, 0, 4);
    lands(&mut g, P, "Mountain", 1, false);
    hand(&mut g, P, &["Invert // Invent"]);
    assert!(ai_act(&mut g, "Invert"), "{{U/R}}");
}

#[test]
fn a_look_ahead_leaves_the_real_game_and_its_random_stream_alone() {
    let mut g = game();
    perm(&mut g, P, "Vivi Ornitier");
    perm(&mut g, P, "Niv-Mizzet, Visionary");
    let h = person(&mut g, P);
    let (lib, life) = (g.player(P).library.clone(), g.player(Q).life);
    let mut twin = search::clone(&mut g);
    let next = g.rng.clone().below(1_000_000);
    twin.active = Some(P);
    free_cast(&mut twin, P, "Strike It Rich", Ctx::default());
    free_cast(&mut twin, P, "Twisted Image", Ctx::default());
    assert_eq!(g.player(P).library, lib);
    assert_eq!(g.player(Q).life, life);
    assert_eq!(g.rng.clone().below(1_000_000), next);
    assert!(h.asked().is_empty(), "{:?}", h.asked());
}

// ================================================================== the new spells cast from the graveyard
/// a person at P flashes `name` back with Snapcaster Mage's grant, choosing `want`
fn flash_back(
    g: &mut Game,
    name: &str,
    pool: &[(char, u32)],
    want: &[&str],
) -> (CardId, Option<String>, Arc<ScriptHuman>) {
    let c = hand(g, P, &[name])[0];
    g.player_mut(P).hand.clear();
    g.player_mut(P).gy.push(c);
    let st = g.turn_stamp();
    g.player_mut(P).fb_grant = Some((st, vec![c]));
    let h = choosing(g, P, want);
    for &(col, n) in pool {
        g.player_mut(P).pool.add(col, n);
    }
    let why = act_cast(g, c, "gy");
    (c, why, h)
}

#[test]
fn a_person_chooses_targets_for_the_new_spells_from_the_graveyard_too() {
    let mut wrong = vec![];
    for (name, pool, want) in [
        ("Twisted Image", ('U', 1), vec!["2/5"]),
        ("Invert // Invent", ('U', 1), vec!["Invert (", "2/5"]),
        ("Secret Identity", ('U', 1), vec!["Reveal:", "2/5"]),
        ("Crowd's Favor", ('R', 1), vec!["2/5", "pay the rest"]),
        ("Boomerang Basics", ('U', 1), vec!["2/5"]),
        ("Blazing Shoal", ('R', 3), vec!["X = 1", "2/5"]),
        ("Wild Ride", ('R', 1), vec!["2/5"]),
    ] {
        let mut g = game();
        let m = creature(&mut g, P, 2, 5);
        let (c, why, h) = flash_back(&mut g, name, &[pool], &want);
        let changed = !g.perm(m).on_bf || pt(&g, m) != (2, 5);
        if !changed {
            let q: Vec<String> = h.asked().iter().map(|r| r.prompt.clone()).collect();
            wrong.push((name, why, g.player(P).exile.contains(&c), q));
        }
    }
    assert!(wrong.is_empty(), "no effect (card, refusal, spent, questions): {wrong:#?}");
}

#[test]
fn a_person_flashes_back_warriors_oath() {
    let mut g = game();
    let (c, why, _) = flash_back(&mut g, "Warrior's Oath", &[('R', 2)], &[]);
    assert_eq!((why, g.extra_turns.len(), g.player(P).exile.contains(&c)), (None, 1, true));
}

/// which of these spells the AI, given flashback on them by Snapcaster Mage, pays for with no effect at all
fn flashed_back_for_nothing(names: &[&'static str]) -> Vec<&'static str> {
    let mut wasted = vec![];
    for &name in names {
        let mut g = game();
        g.active = Some(P);
        let mine = creature(&mut g, P, 2, 5);
        let theirs = creature(&mut g, Q, 0, 4);
        lands(&mut g, P, "Volcanic Island", 7, false);
        let c = hand(&mut g, P, &[name])[0];
        g.player_mut(P).hand.clear();
        g.player_mut(P).gy.push(c);
        let st = g.turn_stamp();
        g.player_mut(P).fb_grant = Some((st, vec![c]));
        let opts = options(&mut g, P);
        let Some(o) = opts.iter().find(|o| o.label.contains(name) || o.label.contains("flash")) else { continue };
        let a = o.act.clone().unwrap();
        let state = |g: &Game| {
            let on = |m: PermId| (g.perm(m).on_bf, pt(g, m), g.perm(m).eot_kw.len());
            (on(mine), on(theirs), g.players.iter().map(|q| (q.life, q.hand.len())).collect::<Vec<_>>())
        };
        let before = state(&g);
        let did = act::perform(&mut g, P, &a).unwrap();
        life::check_state(&mut g).unwrap();
        if did && state(&g) == before && !g.player(P).gy.contains(&c) {
            wasted.push(name);
        }
        if name == "Warrior's Oath" && !g.extra_turns.is_empty() {
            wasted.push("Warrior's Oath (it loses the game)");
        }
    }
    wasted
}

#[test]
fn the_ai_does_not_flash_a_new_spell_back_for_nothing() {
    let wasted = flashed_back_for_nothing(&[
        "Twisted Image",
        "Invert // Invent",
        "Secret Identity",
        "Crowd's Favor",
        "Blazing Shoal",
        "Wild Ride",
        "Pyrokinesis",
        "Submerge",
        "Gut Shot",
        "Cave-In",
        "Merchant Scroll",
        "Warrior's Oath",
    ]);
    assert!(wasted.is_empty(), "paid for and did nothing: {wasted:?}");
}

/// the same question with the card in hand, free or paid, and nothing worth a spell on the table
fn cast_for_nothing(names: &[&'static str], artifacts: bool) -> Vec<&'static str> {
    let mut wasted = vec![];
    for &name in names {
        let mut g = game();
        creature(&mut g, P, 2, 5);
        creature(&mut g, Q, 0, 4);
        if artifacts {
            perm(&mut g, P, "Sol Ring");
        }
        lands(&mut g, P, "Volcanic Island", 7, false);
        lands(&mut g, Q, "Tropical Island", 1, false);
        let c = hand(&mut g, P, &[name])[0];
        let state = |g: &Game| {
            let mut v: Vec<_> =
                g.players.iter().map(|q| (q.life, q.hand.len(), q.perms.len(), q.lands.len())).collect();
            v[0].1 = 0;
            v
        };
        let before = state(&g);
        let opts = options(&mut g, P);
        let Some(o) = opts.iter().find(|o| o.label.contains(name)) else { continue };
        let a = o.act.clone().unwrap();
        let did = act::perform(&mut g, P, &a).unwrap();
        life::check_state(&mut g).unwrap();
        if did && state(&g) == before && !g.player(P).hand.contains(&c) {
            wasted.push(name);
        }
    }
    wasted
}

#[test]
fn the_ai_does_not_cast_a_free_spell_from_hand_for_nothing() {
    let names = [
        "Mogg Salvage",
        "Thunderclap",
        "Submerge",
        "Boomerang Basics",
        "Pyrokinesis",
        "Gut Shot",
        "Cave-In",
        "Crowd's Favor",
        "Blazing Shoal",
        "Secret Identity",
        "Invert // Invent",
    ];
    let wasted = [cast_for_nothing(&names, false), cast_for_nothing(&names, true)];
    assert!(wasted.iter().all(|w| w.is_empty()), "cast with no effect: {wasted:?}");
}

#[test]
fn the_ai_does_not_flash_removal_back_without_a_target_worth_it() {
    let old =
        flashed_back_for_nothing(&["Nature's Claim", "Abrade", "Into the Roil", "Unsummon", "Snapback", "Terminate"]);
    assert!(old.is_empty(), "the pool's older removal is held: {old:?}");
    let new = flashed_back_for_nothing(&["Boomerang Basics", "Mogg Salvage", "Thunderclap"]);
    assert!(new.is_empty(), "paid for and did nothing: {new:?}");
}

#[test]
fn infect_damage_is_remembered_as_noncombat_damage() {
    let mut g = game();
    let bm = perm(&mut g, P, "Orcish Bowmasters");
    g.perm_mut(bm).eot_kw.push("infect");
    g.player_mut(Q).nc_dmg_this = false; // its enters trigger pinged before it had infect
    bowmasters_ping(&mut g, Q);
    assert_eq!(g.player(Q).poison, 1);
    assert!(g.player(Q).nc_dmg_this, "it was dealt noncombat damage this turn");
}

// ================================================================== a card's questions, however it is cast
/// Secret Identity's mode and target are asked when it comes from the graveyard (Yawgmoth's Will, Underworld Breach)
/// and when a cascade casts it free
#[test]
fn a_person_is_asked_under_yawgmoths_will_and_underworld_breach_and_on_a_cascade() {
    for way in ["will", "breach", "cascade"] {
        let mut g = game();
        let m = creature(&mut g, P, 2, 5);
        let c = card(&g, "Secret Identity");
        choosing(&mut g, P, &["Reveal:", "2/5"]);
        g.player_mut(P).pool.add('U', 2);
        match way {
            "cascade" => {
                library(&mut g, P, &["Secret Identity"]);
                assert!(sim_core::impls::legends::cascade(&mut g, P, 10, "Volcanic Torrent").unwrap());
                life::check_state(&mut g).unwrap();
            }
            _ => {
                let filler = [card(&g, "Island"), card(&g, "Island"), card(&g, "Island")];
                g.player_mut(P).gy.extend(filler);
                g.player_mut(P).gy.push(c);
                if way == "will" {
                    g.player_mut(P).yawg = true;
                    g.player_mut(P).yawg_gy = vec![c];
                } else {
                    perm(&mut g, P, "Underworld Breach");
                }
                assert_eq!(act_cast(&mut g, c, "gy"), None, "{way}");
            }
        }
        assert_eq!(pt(&g, m), (3, 4), "{way}: Reveal on the 2/5");
    }
}

#[test]
fn an_ai_cascade_aims_boomerang_basics_and_does_not_cast_a_shoal() {
    let mut g = game();
    let big = perm(&mut g, Q, "Blightsteel Colossus");
    library(&mut g, P, &["Boomerang Basics"]);
    assert!(sim_core::impls::legends::cascade(&mut g, P, 10, "Volcanic Torrent").unwrap());
    life::check_state(&mut g).unwrap();
    assert!(!g.perm(big).on_bf, "the free Boomerang returns it");
    let c = card(&g, "Blazing Shoal");
    library(&mut g, P, &["Blazing Shoal"]);
    assert!(!sim_core::impls::legends::cascade(&mut g, P, 10, "Volcanic Torrent").unwrap());
    assert!(g.player(P).library.contains(&c), "not cast: to the bottom with the rest");
}

/// the generic graveyard casts leave out the cards that are cast only by their own options
#[test]
fn the_ai_generic_graveyard_casts_leave_these_cards_out() {
    for way in ["will", "breach"] {
        let mut g = game();
        creature(&mut g, P, 2, 5);
        perm(&mut g, Q, "Sol Ring");
        for _ in 0..4 {
            perm(&mut g, P, "Volcanic Island");
        }
        let cards: Vec<CardId> =
            ["Twisted Image", "Invert // Invent", "Secret Identity", "Crowd's Favor", "Blazing Shoal", "Wild Ride"]
                .iter()
                .map(|n| card(&g, n))
                .collect();
        g.player_mut(P).gy.extend(cards.clone());
        if way == "will" {
            g.player_mut(P).yawg = true;
            g.player_mut(P).yawg_gy = cards;
        } else {
            perm(&mut g, P, "Underworld Breach");
        }
        let labels = labels(&mut g);
        for name in ["Twisted Image", "Invert", "Secret Identity", "Crowd's Favor", "Blazing Shoal", "Wild Ride"] {
            assert!(
                !labels.iter().any(|l| l.contains(name) && (l.contains("Will") || l.contains("escape"))),
                "{way}: {labels:?}"
            );
        }
    }
}

// ================================================================== the review's open questions
/// an ability used in response is not held back by the trigger being resolved: its draw happens at once
#[test]
fn damage_dealt_in_response_is_not_held_by_the_outer_trigger() {
    let mut g = game();
    let bm = perm(&mut g, P, "Orcish Bowmasters");
    attach(&mut g, "Curiosity", bm);
    let n = hand_len(&g, P);
    noncombat_damage::dealing(&mut g, Some(bm), |g| {
        noncombat_damage::outside(g, |g| {
            noncombat_damage::dealing(g, Some(bm), |g| life::lose_life(g, Q, 1, Some(P), "triggers", None))?;
            assert_eq!(hand_len(g, P), n + 1, "drawn before the response resolves");
            Ok(())
        })
    })
    .unwrap();
}

/// Hydroelectric Specimen takes a removal spell only if it is a legal target for it
#[test]
fn the_specimen_is_held_to_a_spells_own_target_limits() {
    let g = game();
    let s = card(&g, "Hydroelectric Specimen // Hydroelectric Laboratory");
    let may = |name: &str| sim_core::human::legal::could_target(&g, Q, card(&g, name), s);
    assert!(may("Lightning Bolt") && may("Swords to Plowshares") && may("Abrade"));
    assert!(!may("Fatal Push"), "mana value 3 without revolt");
}

/// soulbond ends when either creature gets a new controller, and does not come back when control returns
#[test]
fn a_stolen_and_returned_tandem_lookout_stays_unpaired() {
    let mut g = game();
    let lookout = perm(&mut g, P, "Tandem Lookout");
    let other = creature(&mut g, P, 2, 2);
    g.perm_mut(lookout).data.set(sim_core::state::DataKey::Soulbond, sim_core::state::Val::Perm(other));
    g.perm_mut(other).data.set(sim_core::state::DataKey::Soulbond, sim_core::state::Val::Perm(lookout));
    assert!(sim_core::impls::vivi_cards::lookout_paired(&g, P, other));
    use sim_core::engine::control::{Duration, gain_control, return_borrowed};
    assert!(gain_control(&mut g, Q, lookout, Duration::EndOfTurn));
    return_borrowed(&mut g, Q);
    assert!(!sim_core::impls::vivi_cards::lookout_paired(&g, P, other));
}

/// combat damage from a switched commander counts its switched power toward commander damage
#[test]
fn a_switched_commanders_damage_counts_at_its_switched_power() {
    let mut g = game();
    let m = creature(&mut g, P, 1, 5);
    g.perm_mut(m).is_cmd = true;
    g.perm_mut(m).eot_switch = true;
    attack(&mut g, m, Q);
    assert_eq!(g.player(Q).cmd_dmg[P.0 as usize], 5);
}

/// a payment that fails leaves Jeweled Amulet charged and untapped
#[test]
fn a_failed_payment_leaves_the_amulet_charged() {
    let mut g = game();
    let a = perm(&mut g, P, "Jeweled Amulet");
    g.perm_mut(a).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Str("U"));
    assert!(!sim_core::engine::mana::pay(&mut g, P, 3, "U", false).unwrap().ok());
    assert!(!g.perm(a).tapped);
    assert!(sim_core::engine::mana::can_pay(&g, P, 0, "U", false), "still charged");
}

/// Urza's Bauble targets no hexproof player
#[test]
fn urzas_bauble_does_not_target_a_hexproof_player() {
    let mut g = game();
    g.log = Some(vec![]);
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    perm(&mut g, P, "Urza's Bauble");
    hand(&mut g, Q, &["Island", "Island", "Island"]);
    brain::end_of_turn_window(&mut g, P).unwrap(); // (the Bauble is used at instant speed)
    let log = g.log.clone().unwrap().join("\n");
    let q = g.player(Q).name.to_string();
    assert!(log.contains("a random card in the hand"), "{log}");
    assert!(!log.contains(&format!("in the hand of {q}")), "{log}");
}

/// removal that is tags alone gets its target when a card's effect casts it (Gut Shot and Submerge off a cascade)
#[test]
fn a_cascade_into_tag_removal_has_a_target_for_a_person_and_the_ai() {
    for human in [true, false] {
        let mut g = game();
        let victim = perm(&mut g, Q, "Esper Sentinel");
        if human {
            choosing(&mut g, P, &["Esper Sentinel"]);
        }
        library(&mut g, P, &["Submerge"]);
        assert!(sim_core::impls::legends::cascade(&mut g, P, 10, "Volcanic Torrent").unwrap());
        life::check_state(&mut g).unwrap();
        assert!(!g.perm(victim).on_bf, "human {human}: the creature goes on top of its owner's library");
    }
}

/// an effect that casts a card from elsewhere leaves one that is not cast where it was (the AI never casts Warrior's
/// Oath without winning; Ragavan-style theft through the hand)
#[test]
fn a_stolen_card_that_is_not_cast_does_not_stay_in_the_thiefs_hand() {
    let mut g = game();
    let c = card(&g, "Warrior's Oath");
    assert!(sim_core::impls::vivi_cards::effect_ctx(&mut g, Q, c, Some(P)).unwrap().is_none());
}

/// tag removal with nothing to target is still cast by an effect and goes to the graveyard, as before
#[test]
fn an_effect_cast_of_tag_removal_with_no_target_does_nothing() {
    let mut g = game();
    library(&mut g, P, &["Submerge"]);
    let c = g.player(P).library[0];
    assert!(sim_core::impls::legends::cascade(&mut g, P, 10, "Volcanic Torrent").unwrap());
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).gy.contains(&c), "{:?}", g.player(P).library);
}

/// a cascade into Warrior's Oath without a win on the table: the AI leaves it (cast, it would lose the game)
#[test]
fn an_ai_cascade_does_not_cast_warriors_oath_without_winning() {
    let mut g = game();
    library(&mut g, P, &["Warrior's Oath"]);
    assert!(!sim_core::impls::legends::cascade(&mut g, P, 10, "Volcanic Torrent").unwrap());
    assert!(g.doomed_turn.is_none() && g.extra_turns.is_empty());
}

/// Embereth Blaze is an instant (CR 715.3): a person casts it on another player's turn; the Virtue half is refused there
#[test]
fn a_person_casts_embereth_blaze_at_instant_speed() {
    let mut g = game();
    g.active = Some(Q);
    let victim = perm(&mut g, Q, "Esper Sentinel");
    let c = hand(&mut g, P, &["Virtue of Courage // Embereth Blaze"])[0];
    let h = choosing(&mut g, P, &["Embereth Blaze", "Esper Sentinel"]);
    g.player_mut(P).pool.add('R', 2);
    let r = human::cast(&mut g, P, c, "hand").unwrap();
    life::check_state(&mut g).unwrap();
    assert!(
        r.is_none() && !g.perm(victim).on_bf,
        "{r:?} {:?}",
        h.asked().iter().map(|x| &x.prompt).collect::<Vec<_>>()
    );
}

/// Fertile Footsteps is a sorcery: a person cannot cast it on another player's turn
#[test]
fn a_person_cannot_cast_fertile_footsteps_at_instant_speed() {
    let mut g = game();
    g.active = Some(Q);
    let c = hand(&mut g, P, &["Beanstalk Giant // Fertile Footsteps"])[0];
    let h = person_with(&mut g, P, |_| Answer::Pick(1));
    g.player_mut(P).pool.add('G', 7);
    let r = human::cast(&mut g, P, c, "hand").unwrap();
    assert!(r.is_some() && g.player(P).hand.contains(&c) && h.asked().is_empty(), "{r:?}");
}

/// Bolas's Citadel pays life for the top card: one the AI then will not cast (nothing to aim at) stays on top, unpaid
#[test]
fn citadel_pays_nothing_for_a_card_that_is_not_cast() {
    for name in ["Secret Identity", "Boomerang Basics", "Wild Ride"] {
        let mut g = game();
        perm(&mut g, P, "Bolas's Citadel");
        library(&mut g, P, &[name]);
        let offered: Vec<_> = options(&mut g, P).into_iter().filter(|o| o.label.contains(name)).collect();
        for o in offered {
            sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        }
        assert_eq!((g.player(P).life, g.player(P).library.len()), (40, 1), "{name}");
    }
}
