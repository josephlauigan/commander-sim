//! General-path defects found by the A–E follow-up sweeps.
use sim_core::control::Answer;
use sim_core::engine::{life, stack, turn};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::state::{Ctx, DataKey, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
fn game() -> sim_core::state::Game {
    let mut g = table(&["arzakon_retired", "krenko-mono-red-goblins", "captain_sisay"]);
    g.round = 6;
    g.active = Some(P);
    g.step = Step::Main1;
    for p in [P, Q, PlayerId(2)] {
        g.player_mut(p).hand.clear();
    }
    g
}
#[test]
fn noncombat_battle_damage_uses_the_shared_amount_and_lifelink() {
    let mut g = game();
    let w = sim_core::impls::card_models3::battle_enter(
        &mut g,
        Q,
        card(&game(), "Invasion of Ikoria // Zilortha, Apex of Ikoria"),
        20,
    )
    .unwrap();
    let src = perm(&mut g, P, "Inferno Titan");
    g.perm_mut(src).lifelink = true;
    perm(&mut g, P, "Fiery Emancipation");
    sim_core::impls::model_gaps_a4::ping(&mut g, P, src, sim_core::impls::model_gaps_a4::Tgt::Perm(w), 2).unwrap();
    assert_eq!(sim_core::impls::card_models3::defense(&g, w), 14);
    assert_eq!(g.player(P).life, 46);
}
#[test]
fn bounce_land_returning_itself_still_triggers_landfall_once() {
    let mut g = game();
    perm(&mut g, P, "Tatyova, Benthic Druid");
    let c = card(&g, "Simic Growth Chamber");
    let n = g.player(P).hand.len();
    turn::land_put_in(&mut g, P, c, Default::default()).unwrap();
    assert_eq!(g.player(P).life, 41);
    assert_eq!(g.player(P).hand.len(), n + 2); // returned land and one draw
}
#[test]
fn life_locked_unlife_poison_uses_the_damage_sources_counter_replacement() {
    let mut g = game();
    perm(&mut g, Q, "Phyrexian Unlife");
    perm(&mut g, P, "Vorinclex, Monstrous Raider");
    g.player_mut(Q).life = 0;
    g.player_mut(Q).life_locked = true;
    life::lose_life(&mut g, Q, 3, Some(P), "burn", None).unwrap();
    assert_eq!(g.player(Q).poison, 6);
}
#[test]
fn spell_copies_settle_ward_independently_with_changed_targets() {
    let mut g = game();
    let a = perm(&mut g, Q, "Kappa Cannoneer");
    let b = perm(&mut g, Q, "Kappa Cannoneer");
    let c = card(&g, "Lightning Bolt");
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        Answer::Pick(r.choices.iter().position(|s| s.contains("yes") || s.contains("keep")).unwrap_or(0))
    }));
    g.humans.add(P, h.clone());
    g.player_mut(P).pool.add('C', 8);
    sim_core::engine::cast::copy_spell(&mut g, P, c, Some(&Ctx { target: Some(a), ..Default::default() }), false)
        .unwrap();
    sim_core::engine::cast::copy_spell(&mut g, P, c, Some(&Ctx { target: Some(b), ..Default::default() }), false)
        .unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(life::marked(&g, a), 3);
    assert_eq!(life::marked(&g, b), 3);
    assert_eq!(h.asked().iter().filter(|r| r.prompt.contains("ward")).count(), 2);
    assert_eq!(g.player(P).pool.total(), 0);
    let _ = (DataKey::In, Val::Bool(true));
}
