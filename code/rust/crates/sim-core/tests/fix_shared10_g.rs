//! Remaining card regressions from the round-8 brief.
use sim_core::control::Answer;
use sim_core::engine::{cast, stack, ward, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
fn game() -> Game {
    let mut g = table(&["arzakon_retired", "krenko-mono-red-goblins", "captain_sisay"]);
    g.round = 6;
    g.active = Some(P);
    g.step = Step::Main1;
    for p in [P, Q, PlayerId(2)] {
        g.player_mut(p).hand.clear();
    }
    g
}
fn person(g: &mut Game, p: PlayerId, want: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        Answer::Pick(r.choices.iter().position(|s| s.contains(want)).unwrap_or(0))
    }));
    g.humans.add(p, h.clone());
    h
}
fn resolve(g: &mut Game, name: &str, ctx: Ctx) {
    let c = hand(g, P, &[name])[0];
    cast::cast_card(g, P, c, "hand", ctx).unwrap();
    stack::settle_stack(g).unwrap();
}
#[test]
fn chrome_mox_obeys_no_artifact_mana() {
    let mut g = game();
    let m = perm(&mut g, P, "Chrome Mox");
    g.perm_mut(m).colors = sim_core::cards::Colors::from_letters("U");
    perm(&mut g, Q, "Collector Ouphe");
    assert!(!sim_core::engine::mana::can_pay(&g, P, 0, "U", false));
}
#[test]
fn rector_searches_only_after_dying_and_exiling_itself() {
    let mut g = game();
    let enchantment = card(&g, "Rhystic Study");
    g.player_mut(P).library = vec![enchantment];
    person(&mut g, P, "yes");
    resolve(&mut g, "Academy Rector", Ctx::default());
    assert!(g.player(P).library.contains(&enchantment));
    let rector = g.player(P).perms.iter().copied().find(|&m| g.perm(m).cd == g.db.id("Academy Rector")).unwrap();
    zones::die(&mut g, rector, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P).exile.contains(&card(&g, "Academy Rector")));
    assert!(g.player(P).perms.iter().any(|&m| g.perm(m).cd == Some(enchantment)));
}
#[test]
fn final_parting_requires_two_cards_and_a_person_assigns_destinations() {
    let mut g = game();
    let a = card(&g, "Sol Ring");
    let b = card(&g, "Dark Ritual");
    g.player_mut(P).library = vec![a, b];
    let h = person(&mut g, P, "Sol Ring");
    resolve(&mut g, "Final Parting", Ctx::default());
    assert!(g.player(P).hand.contains(&a));
    assert!(g.player(P).gy.contains(&b));
    assert!(g.player(P).library.is_empty());
    assert!(!h.asked().iter().any(|r| r.choices.iter().any(|s| s == "find nothing")));
}
#[test]
fn defiler_enters_with_exiles_greatest_mana_value_and_has_sacrifice_ward() {
    let mut g = game();
    let c = card(&g, "Blightsteel Colossus");
    g.player_mut(Q).exile.push(c);
    let u = perm(&mut g, P, "Ulamog, the Defiler");
    assert_eq!(g.perm(u).plus, 12);
    assert_eq!(sim_core::impls::eldrazi_core::annihilator_n(&g, u), Some(12));
    assert!(ward::has_ward(&g, u));
    assert!(!ward::pay_ward(&mut g, Q, u).unwrap());
    assert_eq!(sim_core::engine::values::epow(&g, u), 19);
}
#[test]
fn mycospawn_search_is_a_persons_choice() {
    let mut g = game();
    let a = card(&g, "Forest");
    let b = card(&g, "Island");
    g.player_mut(P).library = vec![a, b];
    person(&mut g, P, "Island");
    resolve(&mut g, "Sowing Mycospawn", Ctx::default());
    assert!(g.player(P).lands.iter().any(|&m| g.perm(m).cd == Some(b)));
    assert!(g.player(P).library.contains(&a));
}
#[test]
fn ikoria_can_search_only_the_graveyard_without_shuffling_or_search_trigger() {
    let mut g = game();
    let c = card(&g, "Sakura-Tribe Elder");
    g.player_mut(P).gy.push(c);
    let h = person(&mut g, P, "graveyard");
    let before = g.player(P).library.clone();
    resolve(&mut g, "Invasion of Ikoria // Zilortha, Apex of Ikoria", Ctx { x: 2, ..Default::default() });
    assert!(h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("graveyard"))));
    assert_eq!(g.player(P).library, before);
    assert!(g.player(P).perms.iter().any(|&m| g.perm(m).cd == Some(c)));
}
#[test]
fn overture_triggers_sorcery_cast_and_copy_listeners() {
    let mut g = game();
    lands(&mut g, P, "Island", 6, false);
    perm(&mut g, P, "Archmage Emeritus");
    perm(&mut g, P, "Rona, Sheoldred's Faithful");
    let c = hand(&mut g, P, &["Jidoor, Aristocratic Capital // Overture"])[0];
    let opt = sim_core::ai::brain::main_options(&mut g, P, false)
        .unwrap()
        .into_iter()
        .find(|o| o.label.contains("Overture"))
        .unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P, &opt.act.unwrap()).unwrap());
    assert_eq!(g.player(Q).life, 39);
    assert_eq!(g.player(P).hand.len(), 2); // the exiled land and the magecraft draw
    assert!(g.player(P).hand.contains(&c));
}
#[test]
fn wrenn_can_ping_a_player_without_waiting_for_a_creature_to_leave() {
    let mut g = game();
    let w = perm(&mut g, P, "Wrenn and Six");
    perm(&mut g, P, "Thor, Asgard's Avenger");
    g.player_mut(Q).life = 1;
    let options = sim_core::impls::common::walker_options(&mut g, w, P, Some(false)).unwrap();
    let a = options.into_iter().find(|o| o.label.contains("-1")).expect("face ping offered").act.unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P, &a).unwrap());
    assert_eq!(g.player(Q).life, -1);
}
