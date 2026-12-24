//! Independent rules regressions for E1a; assertions state the rules result, including currently failing cases.
mod play_common;
use play_common::*;
use sim_core::engine::{cast, combat, stack, tutors, zones};
use sim_core::hooks::TrigAct;
use sim_core::rng::Rng;
use sim_core::state::{Ctx, StackItem, StackKind};

const KOZILEK: &str = "Kozilek, Butcher of Truth";
const DARKSTEEL: &str = "Darksteel Colossus";
const CRUSHER: &str = "Ulamog's Crusher";

fn tbl() -> Game {
    let mut g = table(&["molecule_man", "kefka", "seph", "sauron"]);
    set_commander(&mut g, PlayerId(0), "Ulamog, the Infinite Gyre"); // the molecule_man deck's own commander is Molecule Man since 2026-12-14
    g.log = Some(vec![]);
    g
}

fn filler(g: &mut Game, p: PlayerId) {
    let c = take(g, p, "Sol Ring");
    g.player_mut(p).gy.push(c);
}

#[test]
fn hushbringer_does_not_stop_a_titans_from_anywhere_trigger() {
    // Wizards' Throne of Eldraine release notes, Hushbringer's last ruling: this exact exception still triggers.
    let mut g = tbl();
    perm(&mut g, P1, "Hushbringer");
    let k = perm(&mut g, P0, KOZILEK);
    filler(&mut g, P0);
    zones::die(&mut g, k, "sac").unwrap();
    stack::flush_if_idle(&mut g).unwrap();
    assert!(g.player(P0).gy.is_empty(), "Kozilek triggers from the graveyard even under Hushbringer: {:?}", g.log);
}

#[test]
fn metamorph_copy_of_kozilek_does_not_shuffle_when_it_dies() {
    // CR 603.6c: 'from anywhere' is not LTB; the object in the graveyard is Metamorph, with no shuffle ability.
    let mut g = tbl();
    perm(&mut g, P1, KOZILEK);
    let meta = take(&mut g, P0, "Phyrexian Metamorph");
    let m = zones::enter(&mut g, P0, meta, zones::Enter::default()).unwrap();
    assert_eq!(g.perm(m).cd, Some(card(&g, KOZILEK)));
    assert_eq!(g.perm(m).phys, Some(meta));
    filler(&mut g, P0);
    zones::die(&mut g, m, "sac").unwrap();
    assert!(g.player(P0).gy.contains(&meta), "Metamorph must remain in the graveyard: {:?}", g.log);
    assert_eq!(g.player(P0).gy.len(), 2);
}

#[test]
fn stolen_kozileks_graveyard_trigger_is_controlled_by_its_owner() {
    let mut g = tbl();
    let k = perm(&mut g, P0, KOZILEK);
    g.player_mut(P0).perms.retain(|&m| m != k);
    g.player_mut(P1).perms.push(k);
    g.perm_mut(k).owner = P1;
    assert_eq!(g.perm(k).orig, P0);
    // Hold resolution so we can inspect who will order the trigger in APNAP.
    g.resolving += 1;
    zones::die(&mut g, k, "sac").unwrap();
    g.resolving -= 1;
    let t = g.trig_queue.iter().find(|t| matches!(t.act, TrigAct::GyShuffle { .. })).unwrap();
    assert_eq!(t.controller, P0, "a card in a graveyard has no controller; its owner controls this trigger");
}

#[test]
fn token_colossus_replacement_prevents_blood_artist_death_trigger() {
    let mut g = tbl();
    perm(&mut g, P1, "Blood Artist");
    let d = perm(&mut g, P0, DARKSTEEL);
    let t = zones::token_copy_of(&mut g, P2, d, &[]).unwrap()[0];
    let lives: Vec<_> = g.players.iter().map(|p| p.life).collect();
    zones::die(&mut g, t, "sac").unwrap();
    assert!(!g.perm(t).on_bf);
    assert_eq!(
        g.players.iter().map(|p| p.life).collect::<Vec<_>>(),
        lives,
        "a token Colossus goes to the library instead of dying; Blood Artist must not trigger: {:?}",
        g.log
    );
}

#[test]
fn opposing_dauthi_does_not_stop_a_token_kozileks_shuffle() {
    // Dauthi replaces cards entering opponents' graveyards. A token isn't a card (CR 111.6).
    let mut g = tbl();
    perm(&mut g, P1, "Dauthi Voidwalker");
    let k = perm(&mut g, P0, KOZILEK);
    let t = zones::token_copy_of(&mut g, P2, k, &[]).unwrap()[0];
    filler(&mut g, P2);
    zones::die(&mut g, t, "sac").unwrap();
    assert!(g.player(P2).gy.is_empty(), "the token still arrives and triggers: {:?}", g.log);
}

fn spell(g: &Game, name: &str, countered_by: Option<&str>) -> StackItem {
    StackItem {
        id: 10,
        controller: P0,
        card: Some(card(g, name)),
        ctx: Ctx::default(),
        zone: "hand".into(),
        imp: 5.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: name.into(),
        passed: vec![],
        countered: countered_by.is_some(),
        countered_by: countered_by.map(|n| card(g, n)),
    }
}

#[test]
fn settled_commander_countered_to_exile_does_not_shuffle() {
    let mut g = tbl();
    let u = g.player(P0).cmd;
    g.player_mut(P0).set_cmd_zone(u, false);
    filler(&mut g, P0);
    g.stack.push(spell(&g, "Ulamog, the Infinite Gyre", Some("Dissipate")));
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P0).cmd_zone_of(u));
    assert_eq!(g.player(P0).gy.len(), 1, "Dissipate sends it toward exile, so no graveyard trigger: {:?}", g.log);
}

#[test]
fn settled_countered_kozilek_shuffle_precedes_underlying_draw_spell() {
    let mut g = tbl();
    let k = card(&g, KOZILEK);
    // With no library, the shuffle must replenish it before the next spell, Harmonize, resolves.
    g.player_mut(P0).library.clear();
    for name in ["Island", "Swamp", "Mountain", "Forest"] {
        let c = card(&g, name);
        g.player_mut(P0).gy.push(c);
    }
    let hand_before = g.player(P0).hand.len();
    let mut draw_spell = spell(&g, "Harmonize", None);
    draw_spell.id = 9;
    g.stack.push(draw_spell);
    g.stack.push(spell(&g, KOZILEK, Some("Counterspell")));
    stack::settle_stack(&mut g).unwrap();
    assert!(
        g.player(P0).alive,
        "shuffle trigger must resolve above Harmonize, preventing an empty-library loss: {:?}",
        g.log
    );
    assert!(!g.player(P0).decked, "the draw must not be attempted before shuffling: {:?}", g.log);
    assert_eq!(g.player(P0).hand.len(), hand_before + 3, "the underlying draw spell must actually draw three");
    assert!(g.player(P0).gy.iter().all(|&c| c != k));
}

#[test]
#[ignore = "ELD-CAST: proposed limit, cast triggers resolve before the spell is put on the stack"]
fn cast_spell_is_already_on_stack_while_its_cast_trigger_waits() {
    use std::sync::atomic::{AtomicBool, Ordering};
    struct Observe(std::sync::Arc<AtomicBool>);
    impl Human for Observe {
        fn ask(&self, g: &Game, _: PlayerId, r: Request) -> Answer {
            if &*r.kind == "priority"
                && g.stack.iter().any(|it| it.kind == StackKind::Trigger && it.name.contains(KOZILEK))
            {
                self.0.store(true, Ordering::Relaxed);
                assert!(
                    g.stack.iter().any(|it| it.kind == StackKind::Spell && it.card == Some(card(g, KOZILEK))),
                    "the Kozilek spell must be counterable beneath its trigger; stack: {:?}",
                    g.stack.iter().map(|it| (&it.name, it.kind)).collect::<Vec<_>>()
                );
            }
            Answer::Action(json!({"do": "pass"}))
        }
        fn tell(&self, _: PlayerId, _: sim_core::sym::Sym, _: &str) {}
        fn autopass(&self) -> Option<&'static str> {
            Some("all")
        }
    }
    let mut g = tbl();
    let observed = std::sync::Arc::new(AtomicBool::new(false));
    g.humans.add(P1, std::sync::Arc::new(Observe(observed.clone())));
    let c = hand(&mut g, P0, &[KOZILEK])[0];
    assert!(
        cast::cast_card(&mut g, P0, c, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert!(observed.load(Ordering::Relaxed), "the trigger's priority window must actually be observed");
}

#[test]
fn teysa_does_not_double_the_titans_own_graveyard_trigger() {
    // This ability triggers from the graveyard, not as an ability of a permanent Teysa's controller controls.
    let mut g = tbl();
    perm(&mut g, P0, "Teysa Karlov");
    let k = perm(&mut g, P0, KOZILEK);
    g.resolving += 1;
    zones::die(&mut g, k, "sac").unwrap();
    g.resolving -= 1;
    assert_eq!(g.trig_queue.iter().filter(|t| matches!(t.act, TrigAct::GyShuffle { .. })).count(), 1);
}

#[test]
fn ordinary_sacrifice_keeps_death_drain_zones_and_rng() {
    let mut g = tbl();
    perm(&mut g, P1, "Blood Artist");
    let victim = perm(&mut g, P0, "Llanowar Elves");
    let rng_before = g.rng.clone();
    let life_before: i32 = g.players.iter().map(|p| p.life).sum();
    zones::die(&mut g, victim, "sac").unwrap();
    assert!(!g.perm(victim).on_bf);
    assert!(g.player(P0).gy.contains(&card(&g, "Llanowar Elves")));
    assert_eq!(g.player(P1).life, 41);
    assert_eq!(g.players.iter().map(|p| p.life).sum::<i32>(), life_before);
    assert_eq!(g.rng, rng_before);
    assert!(g.trig_queue.is_empty());
}

#[test]
fn colossus_without_abilities_goes_to_graveyard() {
    let mut g = tbl();
    let d = perm(&mut g, P0, DARKSTEEL);
    sim_core::impls::rules::transform_away(&mut g, d, "elk").unwrap();
    zones::die(&mut g, d, "sac").unwrap();
    assert!(g.player(P0).gy.contains(&card(&g, DARKSTEEL)), "the lost replacement cannot apply: {:?}", g.log);
}

#[test]
fn mill_moves_original_top_cards_before_colossus_shuffle() {
    // Mill is one event, not N sequential mill-one events (CR 701.17a).
    let mut g = tbl();
    let d = card(&g, DARKSTEEL);
    let a = card(&g, "Sol Ring");
    let b = card(&g, "Llanowar Elves");
    let below = card(&g, "Island");
    g.player_mut(P0).library = vec![below, b, a, d];
    g.player_mut(P0).gy.clear();
    g.rng = Rng::from_u64(1);
    zones::mill(&mut g, P0, 3).unwrap();
    let gy = &g.player(P0).gy;
    assert_eq!(gy.len(), 2, "only the two non-Colossi among the original top three arrive: {:?}", g.log);
    assert!(gy.contains(&a) && gy.contains(&b) && !gy.contains(&below), "milled the wrong cards: {gy:?}");
}

#[test]
fn surveilled_colossus_leaves_the_kept_card_on_top() {
    let mut g = tbl();
    let d = card(&g, DARKSTEEL);
    let keep = card(&g, "Sol Ring");
    let a = card(&g, "Island");
    let b = card(&g, "Llanowar Elves");
    g.player_mut(P0).library = vec![a, b, d, keep];
    g.rng = Rng::from_u64(7);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        assert!(r.prompt.starts_with("Surveil"), "unexpected prompt: {}", r.prompt);
        Answer::Pick(if r.prompt.contains("Darksteel") { 1 } else { 0 })
    }));
    g.humans.add(P0, h);
    // CR 701.24g: a simultaneous shuffle and placement on top preserves the specified position.
    sim_core::human::choices::scry(&mut g, P0, 2, true).unwrap();
    assert_eq!(g.player(P0).library.last(), Some(&keep));
    assert_eq!(g.player(P0).library.len(), 4);
    assert!(g.player(P0).library.contains(&d));
    assert!(g.player(P0).gy.is_empty());
}

#[test]
fn crusher_without_abilities_may_stay_home() {
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    sim_core::impls::rules::transform_away(&mut g, c, "elk").unwrap();
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|_| Answer::Picks(vec![])));
    g.humans.add(P0, h.clone());
    let attack = sim_core::human::combat::human_attack(&mut g, P0, 1).unwrap();
    assert!(attack.is_none(), "its attack requirement was removed, so declining is legal: {attack:?}");
    assert_eq!(h.asked().len(), 1);
}

#[test]
fn zero_power_crusher_still_has_to_attack() {
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    g.perm_mut(c).pow = 0; // a power-only reduction, still 8 toughness and able to attack
    assert_eq!(sim_core::engine::values::epow(&g, c), 0);
    assert!(sim_core::human::combat::can_attack(&g, P0, c));
    combat::combat(&mut g, P0).unwrap();
    assert!(g.perm(c).tapped, "zero power is not a restriction on attacking: {:?}", g.log);
}

#[test]
fn ordinary_shuffle_keeps_pre_pr_rng_and_library_order() {
    // Differential reference is exactly the old shuffle_library body, with no search listeners in this fixture.
    let mut g = tbl();
    let mut expected_lib = g.player(P0).library.clone();
    let mut expected_rng = g.rng.clone();
    expected_rng.shuffle(&mut expected_lib);
    tutors::shuffle_library(&mut g, P0);
    assert_eq!(g.player(P0).library, expected_lib);
    assert_eq!(g.rng, expected_rng);
}

#[test]
fn ordinary_mill_matches_pre_pr_zone_and_rng_result() {
    let mut g = table(&["kefka", "seph", "sauron"]);
    let a = card(&g, "Island");
    let b = card(&g, "Llanowar Elves");
    let c = card(&g, "Sol Ring");
    g.player_mut(P0).library = vec![a, b, c];
    let mut reference = g.clone();
    for _ in 0..2 {
        let x = reference.player_mut(P0).library.pop().unwrap();
        reference.player_mut(P0).gy.push(x);
    }
    zones::mill(&mut g, P0, 2).unwrap();
    assert_eq!(g.player(P0).library, reference.player(P0).library);
    assert_eq!(g.player(P0).gy, reference.player(P0).gy);
    assert_eq!(g.rng, reference.rng);
    assert!(g.trig_queue.is_empty());
}
