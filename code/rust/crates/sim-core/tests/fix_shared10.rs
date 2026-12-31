//! Follow-up regressions for the shared engine repair.
use sim_core::control::Answer;
use sim_core::engine::life;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::state::{Game, Step};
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
#[test]
fn a_person_orders_damage_replacements_for_their_creature() {
    let mut g = game();
    perm(&mut g, P, "Fiery Emancipation");
    perm(&mut g, Q, "Gisela, Blade of Goldnight");
    let m = token(&mut g, Q, 1);
    g.perm_mut(m).tgh = 20;
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        Answer::Pick(r.choices.iter().position(|s| s.contains("multiply")).unwrap_or(0))
    }));
    g.humans.add(Q, h.clone());
    assert_eq!(life::damage_creatures(&mut g, P, None, &[(m, 3)]).unwrap(), 4);
    assert!(!h.asked_kind("replacement").is_empty());
}
#[test]
fn noncombat_infect_uses_the_sources_poison_replacements() {
    let mut g = game();
    let src = perm(&mut g, P, "Blightsteel Colossus");
    perm(&mut g, P, "Vorinclex, Monstrous Raider");
    g.damage_src = Some(src);
    g.player_mut(Q).life_locked = true;
    assert_eq!(life::lose_life_dealt(&mut g, Q, 3, Some(P), "burn", None).unwrap(), 3);
    assert_eq!((g.player(Q).life, g.player(Q).poison), (40, 6));
}
#[test]
fn razia_redirect_does_not_apply_its_controllers_multiplier_again() {
    let mut g = game();
    perm(&mut g, P, "Razia, Boros Archangel");
    perm(&mut g, P, "Fiery Emancipation");
    let saved = token(&mut g, P, 2);
    let hit = token(&mut g, Q, 5);
    let bolt = card(&g, "Lightning Bolt");
    sim_core::engine::removal::apply_removal(&mut g, Some(Q), saved, "dmg3", Some(bolt)).unwrap();
    assert!(g.perm(saved).on_bf);
    assert!(g.perm(hit).on_bf);
    assert_eq!(life::marked(&g, hit), 3);
}
#[test]
fn mystic_confluence_unpaid_ward_stops_its_draw_mode() {
    let mut g = game();
    let target = perm(&mut g, Q, "Kappa Cannoneer");
    let before = g.player(P).hand.clone();
    sim_core::human::confluence::resolve_rest(&mut g, P, &[target], 1).unwrap();
    assert!(g.perm(target).on_bf);
    assert_eq!(g.player(P).hand, before);
}
#[test]
fn a_person_can_return_the_entering_bounce_land_itself() {
    let mut g = game();
    lands(&mut g, P, "Forest", 1, false);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        Answer::Pick(r.choices.iter().position(|s| s.contains("Simic Growth Chamber")).unwrap_or(0))
    }));
    g.humans.add(P, h.clone());
    let c = card(&g, "Simic Growth Chamber");
    sim_core::engine::turn::land_put_in(&mut g, P, c, Default::default()).unwrap();
    assert!(g.player(P).hand.contains(&c));
    assert_eq!(g.player(P).lands.len(), 1);
    assert_eq!(h.asked_kind("choose").len(), 1);
}
#[test]
fn hand_activation_locks_cover_cycling_and_channel_before_costs() {
    use sim_core::state::{DataKey, Val};
    for name in [
        "Ash Barrens",
        "Boseiju, Who Endures",
        "Sokenzan, Crucible of Defiance",
        "Takenuma, Abandoned Mire",
        "Eiganjo, Seat of the Empire",
        "Talon Gates of Madara",
    ] {
        let mut g = game();
        let c = hand(&mut g, P, &[name])[0];
        let n = perm(&mut g, Q, "Pithing Needle");
        g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
        let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Pick(0)));
        g.humans.add(P, h);
        for col in "CWUBRG".chars() {
            g.player_mut(P).pool.add(col, 20);
        }
        let before = g.player(P).pool.clone();
        assert!(sim_core::human::cards::cast_from_hand(&mut g, P, c).unwrap().is_some(), "{name}");
        assert!(g.player(P).hand.contains(&c), "{name}");
        assert_eq!(g.player(P).pool, before, "{name}");
    }
}
