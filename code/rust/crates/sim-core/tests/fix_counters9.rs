//! The seventh-round review of the counterspell, redirect and priority-stop set.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, mana, stack};
use sim_core::state::{DataKey, Step, Val};
use sim_core::sym::intern;

fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "zirda"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn logged(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}

fn counters(g: &Game, p: PlayerId, name: &str) -> Vec<(i32, i64)> {
    perms_named(g, p, name).iter().map(|&m| (g.perm(m).plus, g.perm(m).data.int(DataKey::CastX))).collect()
}

// ------------------------------------------------------------------ 1. `Ctx::x` is the X chosen

/// {X}{X}: eight lands pay for X = 4, on the spell and on what enters
#[test]
fn an_ai_ballista_cast_records_the_x_chosen() {
    let mut g = game();
    lands(&mut g, P1, "Island", 9, false);
    let c = hand(&mut g, P1, &["Walking Ballista"])[0];
    assert!(sim_core::ai::brain::do_cast(&mut g, P1, c, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(counters(&g, P1, "Walking Ballista"), [(4, 4)], "nine lands: X is 4, the ninth is not spent");
}

/// a combo's Ballista has its X: two mana on X is X = 1
#[test]
fn a_combo_ballista_has_its_x() {
    let mut g = game();
    perm(&mut g, P1, "Heliod, Sun-Crowned");
    lands(&mut g, P1, "Plains", 8, false);
    hand(&mut g, P1, &["Walking Ballista"]);
    let i = sim_core::impls::combos::combo_index("Heliod, Sun-Crowned + Walking Ballista").unwrap();
    sim_core::impls::combos::attempt(&mut g, P1, i as i64).unwrap();
    let v: Vec<i64> =
        perms_named(&g, P1, "Walking Ballista").iter().map(|&m| g.perm(m).data.int(DataKey::CastX)).collect();
    assert_eq!(v, [1], "{}", logged(&g));
}

/// card code that pays what `cost_of` says and casts with no X recorded: the {X}{X} permanent has the X it paid for
#[test]
fn a_priced_x_is_recorded_on_a_card_code_cast() {
    for name in ["Chalice of the Void", "Hangarback Walker"] {
        let mut g = game();
        lands(&mut g, P1, "Island", 6, false);
        for _ in 0..4 {
            hand(&mut g, P0, &["Sol Ring", "Arcane Signet", "Swords to Plowshares"]);
        }
        let c = hand(&mut g, P1, &[name])[0];
        let (gn, pips) = mana::cost_of(&g, P1, c);
        assert!(gn >= 2, "{name}: the AI prices an X of 1 or more, {gn}");
        let pay = |h: &mut Game| mana::pay_spell(h, P1, c, gn, &pips, false);
        let r = cast::cast_held(&mut g, P1, c, intern("hand"), intern("hand"), Default::default(), pay).unwrap();
        assert!(r.resolved(), "{name}");
        stack::settle_stack(&mut g).unwrap();
        let m = perms_named(&g, P1, name);
        assert_eq!(m.len(), 1, "{name}: {}", logged(&g));
        assert_eq!(g.perm(m[0]).data.int(DataKey::CastX), i64::from(gn / 2), "{name}: {}", logged(&g));
    }
}

/// a person's X counters are the X they chose, a tax is not X
#[test]
fn a_persons_ballista_has_the_x_chosen() {
    let mut g = game();
    perm(&mut g, P0, "Sphere of Resistance");
    hand(&mut g, P1, &["Walking Ballista"]);
    pool(&mut g, P1, &[('C', 7)]);
    main(&mut g, P1, vec![act(json!({"do":"cast","card":0})), by_text("X = 3")]);
    assert_eq!(counters(&g, P1, "Walking Ballista"), [(3, 3)], "{}", logged(&g));
}

/// 107.3b: a spell cast without paying its mana cost has X = 0, the {X} tags included
#[test]
fn a_person_is_not_asked_for_the_x_of_a_free_spell() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Secure the Wastes"])[0];
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).exile.push(c);
    let dauthi = perm(&mut g, P1, "Dauthi Voidwalker");
    let st = g.turn_stamp();
    g.perm_mut(dauthi).data.set(DataKey::Dauthi, Val::List(vec![Val::Stamp(st), Val::Card(c)]));
    pool(&mut g, P1, &[('W', 4)]);
    let h = main(&mut g, P1, vec![act(json!({"do":"cast","zone":"ex","card":c.0}))]);
    stack::settle_stack(&mut g).unwrap();
    assert!(!logged(&g).contains("choose X"), "{:?}", h.told());
    assert!(perms_named(&g, P1, "Warrior").is_empty(), "X is 0: {}", logged(&g));
    assert_eq!(pool_total(&g, P1), 4, "nothing was paid for X: {}", logged(&g));
}
