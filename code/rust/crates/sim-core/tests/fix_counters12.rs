//! Round 12 counterspell repair regressions. Oracle: committed Scryfall cache.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, stack, zones};
use sim_core::hooks::Action;
use sim_core::state::{Ctx, DataKey, Step, Val};
use std::sync::{Arc, Mutex};

type Eye = Box<dyn FnMut(&Game, &Request) -> Answer + Send>;
struct Watch(Mutex<Eye>);
impl Human for Watch {
    fn ask(&self, g: &Game, _: PlayerId, r: Request) -> Answer {
        (self.0.lock().unwrap())(g, &r)
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
    fn autopass(&self) -> Option<&'static str> {
        Some("all")
    }
}
fn watch(g: &mut Game, p: PlayerId, f: impl FnMut(&Game, &Request) -> Answer + Send + 'static) {
    g.humans.add(p, Arc::new(Watch(Mutex::new(Box::new(f)))));
}
fn priority(r: &Request) -> bool {
    r.kind == "priority" || r.kind == "respond"
}
fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).gy.clear();
    }
    g.log = Some(vec![]);
    g
}
fn log(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}
fn choice(r: &Request, text: &str) -> Option<Answer> {
    r.choices.iter().position(|x| x.contains(text)).map(Answer::Pick)
}
/// a person at p who takes these choices in turn (the first choice once they run out), and passes
fn person(g: &mut Game, p: PlayerId, wants: &[&'static str]) {
    let mut wants: std::collections::VecDeque<_> = wants.to_vec().into();
    watch(g, p, move |_, r| {
        if priority(r) {
            Answer::Action(json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else if let Some(a) = wants.front().and_then(|w| choice(r, w)) {
            wants.pop_front();
            a
        } else {
            Answer::Pick(0)
        }
    });
}
fn mana(g: &mut Game, p: PlayerId) {
    pool(g, p, &[('W', 12), ('U', 12), ('B', 12), ('R', 12), ('G', 12), ('C', 12)]);
}

#[test]
fn overture_checks_that_its_player_may_still_be_targeted() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Jidoor, Aristocratic Capital // Overture"])[0];
    mana(&mut g, P1);
    let before = g.player(P0).library.len();
    hand(&mut g, P0, &["Veil of Summer"]);
    pool(&mut g, P0, &[('G', 1)]);
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        Answer::Pick(0)
    });
    person(&mut g, P1, &["Overture", "Tymna"]);
    let why = sim_core::human::cards::cast_from_hand(&mut g, P1, c).unwrap();
    assert!(why.is_none(), "{why:?} {}", log(&g));
    assert!(log(&g).contains("Veil of Summer"), "{}", log(&g));
    assert!(g.player(P0).library.len() + 1 >= before, "hexproof from blue: not milled: {}", log(&g));
}

#[test]
fn settles_land_search_is_seen_as_a_search() {
    let mut g = game();
    g.active = Some(P0);
    g.step = Step::Combat;
    let a = perm(&mut g, P0, "Serra Angel");
    g.in_combat = vec![a];
    perm(&mut g, P1, "Archivist of Oghma");
    let c = hand(&mut g, P1, &["Settle the Wreckage"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx { victim: Some(P0), ..Ctx::default() }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(a).on_bf);
    assert_eq!(g.player(P1).hand.len(), 1, "an opponent searched: Archivist draws: {}", log(&g));
}

#[test]
fn a_free_fused_wear_tear_costs_nothing() {
    let mut g = game();
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Phyrexian Arena");
    let c = hand(&mut g, P1, &["Wear // Tear"])[0];
    person(&mut g, P1, &["Sol Ring", "Phyrexian Arena"]);
    pool(&mut g, P1, &[('W', 1)]);
    let t = perms_named(&g, P0, "Sol Ring")[0];
    let ctx = Ctx { target: Some(t), ..Ctx::default() };
    let r = cast::cast_held(&mut g, P1, c, "hand", "hand", ctx, |_| Ok(true)).unwrap();
    assert!(r.was_cast());
    assert_eq!(pool_total(&g, P1), 1, "cast without paying its mana cost, both halves: {}", log(&g));
}

#[test]
fn an_ai_copy_of_removal_keeps_its_only_target() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    let c = g.db.id("Swords to Plowshares").unwrap();
    let ctx = Ctx { target: Some(m), ..Ctx::default() };
    assert_eq!(cast::spell_targets(&g, P1, c, Some(&ctx)).target, Some(m));
    // ... and one whose target no AI would choose
    let own = game_with_own();
    let (g, m) = own;
    let ctx = Ctx { target: Some(m), ..Ctx::default() };
    assert_eq!(cast::spell_targets(&g, P1, c, Some(&ctx)).target, Some(m), "new targets are optional (CR 707.10c)");
}

fn game_with_own() -> (Game, PermId) {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    (g, m)
}

#[test]
fn every_regeneration_path_taps_clears_damage_and_leaves_combat() {
    for path in ["shield", "jar", "hollow", "ezuri", "self", "turn"] {
        let mut g = game();
        let name = match path {
            "jar" | "hollow" => "Wurmcoil Engine",
            "ezuri" => "Elvish Archdruid",
            "self" => "Knight of the Holy Nimbus",
            _ => "Serra Angel",
        };
        let m = perm(&mut g, P0, name);
        match path {
            "shield" => {
                let stamp = g.turn_stamp();
                g.perm_mut(m).data.set(DataKey::RegenShield, Val::Stamp(stamp));
            }
            "jar" => {
                perm(&mut g, P0, "Welding Jar");
            }
            "hollow" => {
                lands(&mut g, P0, "Yavimaya Hollow", 1, false);
                lands(&mut g, P0, "Forest", 1, false);
            }
            "ezuri" => {
                perm(&mut g, P0, "Ezuri, Renegade Leader");
                lands(&mut g, P0, "Forest", 2, false);
            }
            "self" => {
                lands(&mut g, P0, "Forest", 2, false);
            }
            "turn" => {
                g.player_mut(P0).regen_turn = Some(g.turn_stamp());
            }
            _ => unreachable!(),
        }
        sim_core::human::combos::mark(&mut g, m, 1);
        g.in_combat = vec![m];
        g.blocking = vec![m];
        zones::die(&mut g, m, "destroy").unwrap();
        assert!(g.perm(m).on_bf, "{path}: {}", log(&g));
        assert!(g.perm(m).tapped, "{path}");
        assert!(!g.in_combat.contains(&m) && !g.blocking.contains(&m), "{path}: removed from combat");
        assert_eq!(sim_core::human::combos::marked(&g, m), 0, "{path}: damage removed");
    }
}

fn walker_announces(name: &str, index: i64, human: bool, expected: usize) {
    let mut g = game();
    let m = perm(&mut g, P1, name);
    g.perm_mut(m).loyalty = Some(30);
    for c in ["Grave Titan", "Rhystic Study", "Ragavan, Nimble Pilferer"] {
        perm(&mut g, P0, c);
    }
    perm(&mut g, P1, "Elvish Archdruid");
    zones::amass(&mut g, P1, 1).unwrap();
    for p in [P0, P1] {
        lands(&mut g, p, "Forest", 3, true);
    }
    if human {
        person(&mut g, P1, &[]);
    }
    let seen = Arc::new(Mutex::new(None));
    let eye = seen.clone();
    watch(&mut g, P2, move |g, r| {
        if priority(r) {
            if let Some(it) = g.stack.iter().find(|it| it.ctx.source == Some(m)) {
                *eye.lock().unwrap() = Some(
                    it.ctx.target.iter().count() + it.ctx.perms.len() + it.ctx.face.iter().count() + it.ctx.faces.len(),
                );
            }
            Answer::Action(json!({"do":"pass"}))
        } else {
            Answer::Pick(0)
        }
    });
    let opts = sim_core::impls::common::walker_options(&mut g, m, P1, Some(false)).unwrap();
    let act = opts
        .into_iter()
        .filter_map(|o| o.act)
        .find(|a| matches!(a, Action::Ability { arg, .. } if *arg == index))
        .unwrap_or_else(|| panic!("{name}: no ability {index}"));
    let Action::Ability { src, f, arg } = act else { unreachable!() };
    assert!(f(&mut g, src, P1, arg).unwrap(), "{name}: {}", log(&g));
    assert_eq!(*seen.lock().unwrap(), Some(expected), "{name}, human={human}: targets on stack: {}", log(&g));
}
macro_rules! announced_walker {
    ($test:ident, $card:literal, $index:literal, $count:literal) => {
        #[test]
        fn $test() {
            for human in [false, true] {
                walker_announces($card, $index, human, $count);
            }
        }
    };
}
announced_walker!(dakkon_announces, "Dakkon, Shadow Slayer", 1, 1);
announced_walker!(freyalise_announces, "Freyalise, Llanowar's Fury", 1, 1);
announced_walker!(garruk_announces, "Garruk Wildspeaker", 0, 2);
announced_walker!(jace_announces, "Jace, the Mind Sculptor", 2, 1);
announced_walker!(kaito_announces, "Kaito, Bane of Nightmares", 2, 1);
announced_walker!(kaya_announces, "Kaya, Geist Hunter", 0, 1);
announced_walker!(nissa_announces, "Nissa of Shadowed Boughs", 0, 1);
announced_walker!(oko_announces, "Oko, Thief of Crowns", 1, 1);
announced_walker!(tamiyo_announces, "Tamiyo, Field Researcher", 1, 2);
announced_walker!(teferi_announces, "Teferi, Hero of Dominaria", 1, 1);
announced_walker!(aetherspark_announces, "The Aetherspark", 0, 1);
announced_walker!(tyvar_kell_announces, "Tyvar Kell", 0, 1);
announced_walker!(vraska_announces, "Vraska, Golgari Queen", 1, 1);

announced_walker!(emperor_announces, "The Wandering Emperor", 0, 1);
announced_walker!(wrenn_announces, "Wrenn and Six", 1, 1);

#[test]
fn heliod_and_high_noon_announce_their_targets() {
    for name in ["Heliod, Sun-Crowned", "High Noon"] {
        for human in [false, true] {
            let mut g = game();
            let m = perm(&mut g, P1, name);
            let c = g.perm(m).card();
            let t = perm(&mut g, P1, "Grave Titan");
            g.perm_mut(t).sick = false;
            g.player_mut(P0).life = 4;
            lands(&mut g, P1, "Plains", 3, false);
            lands(&mut g, P1, "Mountain", 6, false);
            if human {
                person(&mut g, P1, &[]);
                mana(&mut g, P1);
            }
            let seen = Arc::new(Mutex::new(false));
            let eye = seen.clone();
            watch(&mut g, P2, move |g, r| {
                if priority(r) {
                    if let Some(it) = g.stack.iter().find(|it| it.card == Some(c)) {
                        *eye.lock().unwrap() |= it.ctx.target.is_some() || it.ctx.face.is_some();
                    }
                    Answer::Action(json!({"do":"pass"}))
                } else {
                    Answer::Pick(0)
                }
            });
            if name == "Heliod, Sun-Crowned" && human {
                let ab = sim_core::human::cards::abilities(&g, P1, m).unwrap().remove(0);
                (ab.act)(&mut g, P1, m).unwrap();
            } else {
                let opts = g.registry.get(c).unwrap().options.unwrap()(&mut g, m, P1, Some(false)).unwrap();
                let Action::Ability { src, f, arg } = opts
                    .first()
                    .and_then(|o| o.act.clone())
                    .unwrap_or_else(|| panic!("{name}, human={human}: no ability"))
                else {
                    unreachable!()
                };
                assert!(f(&mut g, src, P1, arg).unwrap());
            }
            assert!(*seen.lock().unwrap(), "{name}, human={human}: target on stack: {}", log(&g));
        }
    }
}

announced_walker!(grist_announces_its_reflexive_trigger, "Grist, the Hunger Tide", 1, 1);

#[test]
fn redirecting_a_multi_target_ability_does_not_duplicate_a_target() {
    let mut g = game();
    let src = perm(&mut g, P1, "Garruk Wildspeaker");
    lands(&mut g, P1, "Command Tower", 1, true);
    lands(&mut g, P1, "Ancient Tomb", 1, true);
    lands(&mut g, P1, "Forest", 1, true);
    let ls = g.player(P1).lands.clone();
    let rule = sim_core::state::AimRule {
        ok: Arc::new(|g, m| !stack::rule::nonland(g, m)),
        more: true,
        each: true,
        any: false,
        numbered: None,
    };
    let ctx =
        Ctx { source: Some(src), target: Some(ls[0]), perms: vec![ls[1]], aim_rule: Some(rule), ..Ctx::default() };
    let card = g.db.id("Garruk Wildspeaker").unwrap();
    let mut it = stack::spell_item(&mut g, P1, card, ctx, 5.0);
    it.kind = sim_core::state::StackKind::Ability;
    it.zone = "ability";
    let id = stack::push_item(&mut g, it);
    hand(&mut g, P0, &["Deflecting Swat"]);
    pool(&mut g, P0, &[('R', 3)]);
    let seen = Arc::new(Mutex::new(0));
    let eye = seen.clone();
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        if r.prompt.contains("new target") {
            *eye.lock().unwrap() += 1;
            assert!(
                r.choices.iter().skip(1).all(|s| !s.contains("Command Tower") && !s.contains("Ancient Tomb")),
                "already targeted lands cannot be chosen again: {r:?}"
            );
        }
        Answer::Pick(0)
    });
    stack::window_pushed(&mut g, P1, id, false).unwrap();
    assert_eq!(*seen.lock().unwrap(), 2);
}
#[test]
fn grist_may_decline_the_sacrifice() {
    let mut g = game();
    let grist = perm(&mut g, P1, "Grist, the Hunger Tide");
    g.perm_mut(grist).loyalty = Some(5);
    let mine = perm(&mut g, P1, "Llanowar Elves");
    let theirs = perm(&mut g, P0, "Grave Titan");
    watch(&mut g, P1, |_, r| {
        if priority(r) {
            Answer::Action(json!({"do":"pass"}))
        } else if r.prompt.contains("sacrifice a creature?") {
            Answer::Decline
        } else {
            Answer::Pick(0)
        }
    });
    let opts = sim_core::impls::common::walker_options(&mut g, grist, P1, Some(false)).unwrap();
    let act = opts.into_iter().filter_map(|o| o.act).find(|a| matches!(a, Action::Ability { arg: 1, .. })).unwrap();
    let Action::Ability { src, f, arg } = act else { unreachable!() };
    assert!(f(&mut g, src, P1, arg).unwrap());
    assert!(g.perm(mine).on_bf && g.perm(theirs).on_bf);
    assert_eq!(g.perm(grist).loyalty, Some(3));
}

#[test]
fn a_persons_loyalty_targets_are_not_limited_to_the_ais_value_threshold() {
    let mut g = game();
    let m = perm(&mut g, P1, "Freyalise, Llanowar's Fury");
    let t = perm(&mut g, P1, "Sol Ring");
    person(&mut g, P1, &["Sol Ring"]);
    let opts = sim_core::impls::common::walker_options(&mut g, m, P1, Some(false)).unwrap();
    let act = opts
        .into_iter()
        .filter_map(|o| o.act)
        .find(|a| matches!(a, Action::Ability { arg: 1, .. }))
        .expect("a person can destroy their own low-value artifact");
    let Action::Ability { src, f, arg } = act else { unreachable!() };
    assert!(f(&mut g, src, P1, arg).unwrap());
    assert!(!g.perm(t).on_bf);
}

#[test]
fn fused_mana_spent_includes_both_halves_with_taxes_and_reducers() {
    for (extra, expected) in [(None, 3), (Some("Thalia, Guardian of Thraben"), 4), (Some("Goblin Electromancer"), 2)] {
        let mut g = game();
        if let Some(name) = extra {
            perm(&mut g, P1, name);
        }
        perm(&mut g, P0, "Sol Ring");
        perm(&mut g, P0, "Phyrexian Arena");
        let c = hand(&mut g, P1, &["Wear // Tear"])[0];
        // (split.rs asks which half, or both fused, before the targets)
        person(&mut g, P1, &["fused", "Sol Ring", "Phyrexian Arena"]);
        mana(&mut g, P1);
        let seen = Arc::new(Mutex::new(None));
        let eye = seen.clone();
        watch(&mut g, P0, move |g, r| {
            if priority(r) {
                if let Some(it) = g.stack.iter().find(|it| it.card == Some(c)) {
                    *eye.lock().unwrap() = Some(it.ctx.mana_spent);
                }
                Answer::Action(json!({"do":"pass"}))
            } else {
                Answer::Pick(0)
            }
        });
        sim_core::human::human::cast(&mut g, P1, c, "hand").unwrap();
        assert_eq!(*seen.lock().unwrap(), Some(expected), "{extra:?}: both halves, one tax/reduction: {}", log(&g));
    }
}

#[test]
fn a_regenerated_attacker_deals_no_combat_damage() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    let stamp = g.turn_stamp();
    g.perm_mut(m).data.set(DataKey::RegenShield, Val::Stamp(stamp));
    g.in_combat = vec![m];
    zones::die(&mut g, m, "destroy").unwrap();
    let life = g.player(P0).life;
    sim_core::engine::combat::resolve_combat(&mut g, P1, &[m], P0, &[m]).unwrap();
    assert_eq!(g.player(P0).life, life, "an attacker removed from combat deals no damage");
}

#[test]
fn garruk_can_announce_two_lands_with_only_one_of_its_controllers() {
    let mut g = game();
    let m = perm(&mut g, P1, "Garruk Wildspeaker");
    lands(&mut g, P1, "Forest", 1, true);
    lands(&mut g, P0, "Island", 1, false);
    let act = sim_core::impls::common::walker_options(&mut g, m, P1, Some(false))
        .unwrap()
        .into_iter()
        .filter_map(|o| o.act)
        .find(|a| matches!(a, Action::Ability { arg: 0, .. }))
        .unwrap();
    let Action::Ability { src, f, arg } = act else { unreachable!() };
    assert!(f(&mut g, src, P1, arg).unwrap(), "Garruk can target an opponent's land too");
    assert!(!g.perm(g.player(P1).lands[0]).tapped);
    assert_eq!(g.perm(m).loyalty, Some(4));
}

#[test]
fn colored_mana_spent_on_x_is_recorded_as_colored() {
    let mut g = game();
    perm(&mut g, P0, "Void Mirror");
    let c = hand(&mut g, P1, &["Walking Ballista"])[0];
    person(&mut g, P1, &["X = 1"]);
    pool(&mut g, P1, &[('U', 2)]);
    sim_core::human::human::cast(&mut g, P1, c, "hand").unwrap();
    assert!(!perms_named(&g, P1, "Walking Ballista").is_empty(), "blue mana paid X: {}", log(&g));
}
