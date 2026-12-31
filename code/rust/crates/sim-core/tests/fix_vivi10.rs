//! Regression tests for the defects of the ninth round's own review, and the guards it found untested.
use sim_core::ai::brain;
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{combat, mana, turn, zones};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::partials;
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn board() -> Game {
    let mut g = table(&["mikaeus_retired", "cloud", "yshtola"]);
    g.round = 6;
    (g.active, g.step) = (Some(P), Step::Main1);
    g.log = Some(vec![]);
    let w = card(&g, "Wastes");
    for p in [P, Q, PlayerId(2)] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).library = vec![w; 100];
    }
    g
}

/// a person who takes the first of `words` found among a choice's labels
struct Pick {
    words: Vec<&'static str>,
    seen: Mutex<Vec<String>>,
}
impl Human for Pick {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        self.seen.lock().unwrap().push(r.prompt.clone());
        let labels: Vec<_> = r.choices.iter().map(ToString::to_string).collect();
        if labels.is_empty() {
            return Answer::No;
        }
        Answer::Pick(self.words.iter().find_map(|w| labels.iter().position(|s| s.contains(w))).unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

fn person(g: &mut Game, words: Vec<&'static str>) -> Arc<Pick> {
    let h = Arc::new(Pick { words, seen: Mutex::new(vec![]) });
    g.humans.add(P, h.clone());
    h
}

fn give(g: &mut Game, name: &str) -> CardId {
    let c = card(g, name);
    g.player_mut(P).hand.push(c);
    c
}

fn untapped(g: &Game, ls: &[PermId]) -> usize {
    ls.iter().filter(|&&l| !g.perm(l).tapped).count()
}

fn on_bf(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

// ------------------------------------------------------------------ prices that hold life
#[test]
fn a_black_wipe_under_krrik_pays_its_life() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    lands(&mut g, P, "Wastes", 2, false);
    body(&mut g, Q, 4, 4);
    let c = give(&mut g, "Damnation");
    assert!(brain::cast_wipe(&mut g, P, c, Some(Q)).unwrap(), "{:?}", g.log);
    assert_eq!(g.player(P).life, 36, "{{B}}{{B}} paid with 4 life: {:?}", g.log);
}

fn body(g: &mut Game, p: PlayerId, pow: i32, tgh: i32) -> PermId {
    let m = token(g, p, 1);
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (pow, tgh, false);
    m
}

// ------------------------------------------------------------------ mana or life
/// Q's Sol Ring on the stack, for P to counter
fn ring_on_stack(g: &mut Game) -> u32 {
    use sim_core::state::{StackItem, StackKind};
    let ring = card(g, "Sol Ring");
    let id = g.stack_pushes + 1;
    g.stack_pushes = id;
    g.stack.push(StackItem {
        id,
        controller: Q,
        card: Some(ring),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: "Sol Ring".to_string(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    id
}

#[test]
fn mental_misstep_takes_the_mana_when_the_life_total_is_locked() {
    let mut g = board();
    g.active = Some(Q);
    let c = give(&mut g, "Mental Misstep");
    let islands = lands(&mut g, P, "Island", 1, false);
    g.player_mut(P).life_locked = true;
    let id = ring_on_stack(&mut g);
    assert!(sim_core::engine::stack::cast_counter_spell(&mut g, P, c, id).unwrap(), "{:?}", g.log);
    assert_eq!((g.player(P).life, untapped(&g, &islands)), (40, 0));
}

#[test]
fn mental_misstep_still_pays_trinisphere_when_it_takes_the_life() {
    let mut g = board();
    g.active = Some(Q);
    let c = give(&mut g, "Mental Misstep");
    let islands = lands(&mut g, P, "Island", 3, false);
    perm(&mut g, Q, "Trinisphere");
    let id = ring_on_stack(&mut g);
    assert!(sim_core::engine::stack::cast_counter_spell(&mut g, P, c, id).unwrap(), "{:?}", g.log);
    assert_eq!((g.player(P).life, untapped(&g, &islands)), (38, 0), "2 life and {{3}}");
}

#[test]
fn the_probe_takes_blue_mana_when_three_mana_is_up() {
    let mut g = board();
    let islands = lands(&mut g, P, "Island", 3, false);
    let c = give(&mut g, "Gitaxian Probe");
    assert!(brain::do_cast_with(&mut g, P, c, None, Ctx::default()).unwrap());
    assert_eq!((g.player(P).life, untapped(&g, &islands)), (40, 2));
}

#[test]
fn the_probe_never_takes_the_last_life() {
    let mut g = board();
    g.player_mut(P).life = 2;
    let c = card(&g, "Gitaxian Probe");
    assert_eq!(mana::cost_of(&g, P, c), (0, "U".to_string()));
    g.player_mut(P).life = 3;
    assert_eq!(mana::cost_of(&g, P, c), (0, String::new()));
}

#[test]
fn the_pile_keeps_its_two_blue_sources_when_three_mana_is_up() {
    let mut g = table_with(&["thrasios", "sauron"], 1, 40);
    g.log = Some(vec![]);
    g.active = Some(P);
    lands(&mut g, P, "Island", 2, false);
    lands(&mut g, P, "Wastes", 1, false);
    let probe = card(&g, "Gitaxian Probe");
    let l: Vec<CardId> = ["Island", "Thassa's Oracle"].iter().map(|n| card(&g, n)).collect();
    let pl = g.player_mut(P);
    pl.hand = vec![probe];
    pl.library = l;
    pl.gy = vec![];
    pl.stats.insert("doomsday", 1);
    sim_core::impls::doomsday::run_pile(&mut g, P).unwrap();
    assert!(g.over && g.winner == Some(P), "{:?}", g.log);
    assert_eq!(g.player(P).life, 38, "{:?}", g.log);
}

// ------------------------------------------------------------------ Jaxis
#[test]
fn a_blitzed_jaxis_is_sacrificed_by_one_delayed_trigger() {
    for spent in [false, true] {
        let mut g = board();
        let c = give(&mut g, "Jaxis, the Troublemaker");
        g.player_mut(P).mana.add(Kind::C, 1);
        g.player_mut(P).mana.add(Kind::R, 1);
        assert!(partials::jaxis_blitz_go(&mut g, P, c.0 as i64).unwrap());
        let m = *g.player(P).perms.last().unwrap();
        if spent {
            // the delayed trigger is gone (countered): no second one behind it
            g.perm_mut(m).data.remove(DataKey::CopySac);
        }
        turn::end_step(&mut g, P).unwrap();
        assert_eq!(on_bf(&g, m), spent, "{:?}", g.log);
    }
}

// ------------------------------------------------------------------ a person refuses a payment "or else"
#[test]
fn a_cancelled_pact_payment_loses_the_game() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    g.player_mut(P).pact_debts.push((2, "B".into()));
    g.player_mut(P).mana.add(Kind::C, 2);
    g.player_mut(P).mana.add(Kind::B, 1);
    person(&mut g, vec!["cancel"]);
    turn::upkeep(&mut g, P).unwrap();
    assert!(!g.player(P).alive, "{:?}", g.log);
}

// ------------------------------------------------------------------ guards the ninth round added
#[test]
fn coloured_mana_of_the_paid_lands_needs_a_payable_life_total() {
    for name in ["Spire of Industry", "Starting Town"] {
        let mut g = board();
        lands(&mut g, P, name, 1, false);
        perm(&mut g, P, "Vault Skirge");
        assert!(mana::can_pay(&g, P, 0, "B", false), "{name}");
        g.player_mut(P).life_locked = true;
        assert!(mana::can_pay(&g, P, 1, "", false), "{name}: colourless is free");
        assert!(!mana::can_pay(&g, P, 0, "B", false), "{name}: the life can't be paid");
    }
}

#[test]
fn krriks_ability_life_stops_at_the_floor_for_the_ai() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    g.player_mut(P).life = 19;
    assert!(mana::can_pay(&g, P, 0, "BB", false), "19 - 4 = 15");
    g.player_mut(P).life = 18;
    assert!(!mana::can_pay(&g, P, 0, "BB", false), "18 - 4 is under 15");
}

#[test]
fn jaxis_copies_carry_the_delayed_sacrifice() {
    let mut g = board();
    perm(&mut g, P, "Jaxis, the Troublemaker");
    perm(&mut g, P, "Vault Skirge");
    give(&mut g, "Wastes");
    g.player_mut(P).mana.add(Kind::R, 1);
    let situation = brain::Situation::new(&g, P);
    let options = brain::hook_options(&mut g, P, &situation, Some(false)).unwrap();
    let action = options.iter().find(|o| o.label.starts_with("Jaxis copies")).unwrap().act.as_ref().unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P, action).unwrap());
    let copy = *g.player(P).perms.last().unwrap();
    assert!(g.perm(copy).token);
    turn::end_step(&mut g, P).unwrap();
    assert!(!on_bf(&g, copy), "{:?}", g.log);
}

/// p's permanent `name`, having lost its abilities
fn blank(g: &mut Game, name: &str) -> PermId {
    let m = perm(g, P, name);
    g.perm_mut(m).neutered = true;
    m
}

#[test]
fn a_permanent_without_abilities_does_not_regenerate_itself() {
    let mut g = board();
    lands(&mut g, P, "Swamp", 2, false);
    let m = blank(&mut g, "Skithiryx, the Blight Dragon");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!on_bf(&g, m), "{:?}", g.log);
}

#[test]
fn a_permanent_without_abilities_has_no_leave_trigger() {
    let mut g = board();
    let theirs = perm(&mut g, Q, "Arcane Signet");
    let sphere = perm(&mut g, P, "Detention Sphere");
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert!(!on_bf(&g, theirs), "the Sphere holds it");
    g.perm_mut(sphere).neutered = true;
    zones::die(&mut g, sphere, "destroy").unwrap();
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert!(!g.player(Q).perms.iter().any(|&m| g.perm(m).cd == Some(card(&g, "Arcane Signet"))), "{:?}", g.log);
}

#[test]
fn a_permanent_without_abilities_has_no_self_exiled_trigger() {
    let mut g = board();
    let m = blank(&mut g, "Liliana the Repentant");
    zones::exile_perm(&mut g, m).unwrap();
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(P).stats.get("lili_left_exiled").copied().unwrap_or(0), 0);
}

#[test]
fn a_supplier_without_abilities_mills_nothing_as_it_dies() {
    let mut g = board();
    let m = perm(&mut g, P, "Stitcher's Supplier");
    let before = g.player(P).library.len();
    g.perm_mut(m).neutered = true;
    zones::die(&mut g, m, "sac").unwrap();
    assert_eq!(g.player(P).library.len(), before);
}

#[test]
fn mikaeus_gives_no_undying_to_a_creature_without_abilities() {
    let mut g = board();
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    let m = blank(&mut g, "Vault Skirge");
    zones::die(&mut g, m, "sac").unwrap();
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    let skirge = card(&g, "Vault Skirge");
    assert!(g.player(P).gy.contains(&skirge), "{:?}", g.log);
}

#[test]
fn a_damage_doubler_without_abilities_doubles_nothing() {
    let mut g = board();
    let m = perm(&mut g, P, "Fiery Emancipation");
    assert_eq!(combat::fiery(&g, P), 3);
    g.perm_mut(m).neutered = true;
    assert_eq!(combat::fiery(&g, P), 1);
}

#[test]
fn the_vault_asks_no_life_of_a_locked_total() {
    let mut g = board();
    g.player_mut(P).life_locked = true;
    let h = person(&mut g, vec!["no"]);
    let c = card(&g, "Lim-Dûl's Vault");
    g.registry.get(c).unwrap().resolve.unwrap()(&mut g, P, c, &Default::default()).unwrap();
    assert!(!h.seen.lock().unwrap().iter().any(|p| p.contains("pay 1 life")), "{:?}", h.seen.lock().unwrap());
}

#[test]
fn a_blitz_mark_is_read_by_its_death_draw() {
    let mut g = board();
    let m = perm(&mut g, P, "Jaxis, the Troublemaker");
    g.perm_mut(m).data.set(DataKey::Blitz, Val::Bool(true));
    zones::die(&mut g, m, "sac").unwrap();
    assert_eq!(g.player(P).library.len(), 99);
}
