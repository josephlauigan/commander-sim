//! Independent adversarial review of d90d71073..4bb883497. Oracle: the committed Scryfall cache.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, stack};
use sim_core::hooks::Action;
use sim_core::state::{Ctx, Step};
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
    let mut g = table(&["tymna_esior", "seph", "zirda"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g.log = Some(vec![]);
    g
}
fn log(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}
fn choose(r: &Request, text: &str) -> Answer {
    Answer::Pick(r.choices.iter().position(|x| x.contains(text)).unwrap_or_else(|| panic!("{text:?}: {r:?}")))
}
fn person(g: &mut Game, p: PlayerId, wants: &[&'static str]) {
    let mut wants: std::collections::VecDeque<_> = wants.to_vec().into();
    watch(g, p, move |_, r| {
        if priority(r) {
            Answer::Action(json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else if let Some(w) = wants.pop_front() {
            choose(r, w)
        } else {
            Answer::Pick(0)
        }
    });
}
fn mana(g: &mut Game, p: PlayerId) {
    pool(g, p, &[('W', 12), ('U', 12), ('B', 12), ('R', 12), ('G', 12), ('C', 12)]);
}
fn human_cast(g: &mut Game, p: PlayerId, name: &str, wants: &[&'static str]) {
    let c = hand(g, p, &[name])[0];
    mana(g, p);
    person(g, p, wants);
    let why = sim_core::human::human::cast(g, p, c, "hand").unwrap();
    assert!(why.is_none(), "{name}: {why:?}\n{}", log(g));
    stack::settle_stack(g).unwrap();
}
fn perform(g: &mut Game, p: PlayerId, a: &Action) {
    assert!(sim_core::ai::act::perform(g, p, a).unwrap(), "{a:?}\n{}", log(g));
    stack::settle_stack(g).unwrap();
}

/// Two occurrences of "target" may name the same object; Swat changes each occurrence independently (115.7d).
#[test]
#[ignore = "advc9: redirect conflates distinct target clauses, open"]
fn swat_may_change_only_the_artifact_clause_of_decimate() {
    let mut g = game();
    let original = perm(&mut g, P0, "Solemn Simulacrum");
    let ring = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Rhystic Study");
    lands(&mut g, P0, "Forest", 1, false);
    hand(&mut g, P0, &["Deflecting Swat"]);
    mana(&mut g, P0);
    let mut done = false;
    let mut changed = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && g.stack.last().is_some_and(|x| x.name == "Decimate");
            done |= go;
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.prompt.contains("new target") && !changed {
            changed = true;
            choose(r, "Sol Ring")
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    });
    human_cast(&mut g, P1, "Decimate", &["Solemn Simulacrum", "Solemn Simulacrum", "Rhystic Study", "Forest"]);
    assert!(!g.perm(ring).on_bf, "the artifact clause changed: {}", log(&g));
    assert!(!g.perm(original).on_bf, "the unchanged creature clause must still destroy Solemn: {}", log(&g));
}

/// The AI's Commandeer effect must carry its newly selected slots as well as the legacy target fields.
#[test]
#[ignore = "advc9: Commandeer leaves stale slots, open"]
fn ai_commandeer_retargets_all_of_a_bite() {
    let mut g = game();
    let a = perm(&mut g, P1, "Serra Angel");
    let b = perm(&mut g, P0, "Grave Titan");
    let c = g.db.id("Bite Down").unwrap();
    let ctx = cast::spell_targets(&g, P1, c, None);
    let it = stack::spell_item(&mut g, P1, c, ctx, 8.0);
    let id = stack::push_item(&mut g, it);
    assert!(sim_core::impls::t6_counters::commandeer(&mut g, P0, id).unwrap());
    let it = g.stack.pop().unwrap();
    assert_eq!(it.controller, P0);
    cast::resolve(&mut g, P0, c, &it.ctx, "copy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(a).on_bf && g.perm(b).on_bf, "P0's Titan must bite P1's Angel: {}", log(&g));
}

/// Division requires at least one damage per target (601.2d), even though the text says "up to two".
#[test]
#[ignore = "advc9: zero damage allocated to a target, open"]
fn shatterskull_x_one_cannot_announce_two_targets() {
    let mut g = game();
    perm(&mut g, P0, "Serra Angel");
    perm(&mut g, P0, "Baneslayer Angel");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let eye = seen.clone();
    watch(&mut g, P0, move |g, r| {
        if let Some(it) = g.stack.iter().find(|it| it.name.starts_with("Shatterskull Smashing")) {
            let mut ts: Vec<_> = it.ctx.target.into_iter().chain(it.ctx.perms.iter().copied()).collect();
            ts.sort();
            ts.dedup();
            eye.lock().unwrap().push(ts.len());
        }
        if priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    });
    human_cast(&mut g, P1, "Shatterskull Smashing", &["X = 1", "Serra Angel", "Baneslayer Angel"]);
    assert!(!seen.lock().unwrap().is_empty(), "a real spell reached priority");
    assert!(seen.lock().unwrap().iter().all(|&n| n <= 1), "a target got zero damage: {:?}\n{}", seen, log(&g));
}

#[test]
#[ignore = "advc9: Interlude forgets ownership, open"]
fn eerie_interlude_returns_a_stolen_creature_to_its_owner() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    sim_core::impls::marchesa::steal(&mut g, P1, m, false).unwrap();
    human_cast(&mut g, P1, "Eerie Interlude", &["Serra Angel"]);
    assert!(!g.perm(m).on_bf, "{}", log(&g));
    sim_core::impls::galadriel::eot_returns(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(has_perm(&g, P0, "Serra Angel") && !has_perm(&g, P1, "Serra Angel"), "{}", log(&g));
}

/// A free-cast permission does not waive mandatory targets (601.2c).
#[test]
#[ignore = "advc9: free cast accepts missing mandatory target, open"]
fn a_free_ghostly_flicker_needs_two_legal_targets() {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    let c = hand(&mut g, P1, &["Ghostly Flicker"])[0];
    let before = g.player(P1).spells_this_turn;
    let result = cast::cast_held(&mut g, P1, c, "hand", "hand", Ctx::default(), |_| Ok(true)).unwrap();
    assert!(!result.was_cast(), "only one legal target: {result:?}\n{}", log(&g));
    assert!(g.player(P1).hand.contains(&c));
    assert_eq!(g.player(P1).spells_this_turn, before);
}

#[test]
#[ignore = "advc9: Settle valued as a table wipe, open"]
fn settle_is_offered_despite_the_ais_own_larger_board() {
    let mut g = game();
    for _ in 0..6 {
        perm(&mut g, P1, "Grave Titan");
    }
    for _ in 0..3 {
        perm(&mut g, P0, "Baneslayer Angel");
    }
    lands(&mut g, P1, "Plains", 5, false);
    let c = hand(&mut g, P1, &["Settle the Wreckage"])[0];
    let opts = sim_core::ai::brain::main_options(&mut g, P1, false).unwrap();
    assert!(
        opts.iter().any(|o| matches!(o.act, Some(Action::Wipe { card, .. } | Action::Cast { card, .. }) if card == c)),
        "Settle costs no own creatures; options: {opts:?}"
    );
}

#[test]
fn decimate_can_share_a_target_across_two_clauses() {
    let mut g = game();
    let a = perm(&mut g, P0, "Solemn Simulacrum");
    let e = perm(&mut g, P0, "Rhystic Study");
    lands(&mut g, P0, "Forest", 1, false);
    human_cast(&mut g, P1, "Decimate", &["Solemn Simulacrum", "Solemn Simulacrum", "Rhystic Study", "Forest"]);
    assert!(
        !g.perm(a).on_bf && !g.perm(e).on_bf && g.player(P0).lands.iter().all(|&m| g.perm(m).name != "Forest"),
        "{}",
        log(&g)
    );
}

#[test]
fn zero_target_repel_still_draws_a_card() {
    let mut g = game();
    human_cast(&mut g, P1, "Repel the Darkness", &[]);
    assert_eq!(g.player(P1).hand.len(), 1, "{}", log(&g));
}

#[test]
fn zero_x_swine_is_castable_without_creatures() {
    let mut g = game();
    human_cast(&mut g, P1, "Curse of the Swine", &["X = 0"]);
    assert!(g.player(P1).gy.contains(&g.db.id("Curse of the Swine").unwrap()), "{}", log(&g));
}

#[test]
#[ignore = "advc9: legal optional zero target cast blocked, open"]
fn no_target_wave_is_legal() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Dismantling Wave"])[0];
    mana(&mut g, P1);
    assert!(sim_core::human::legal::check_cast(&mut g, P1, c, "hand").is_none());
}

#[test]
fn ghostly_flicker_keeps_a_stolen_creature_and_returns_a_land() {
    let mut g = game();
    let a = perm(&mut g, P0, "Serra Angel");
    sim_core::impls::marchesa::steal(&mut g, P1, a, false).unwrap();
    lands(&mut g, P1, "Island", 1, true);
    human_cast(&mut g, P1, "Ghostly Flicker", &["Serra Angel", "Island"]);
    assert!(!g.perm(a).on_bf && has_perm(&g, P1, "Serra Angel") && !has_perm(&g, P0, "Serra Angel"), "{}", log(&g));
    assert_eq!(g.player(P1).lands.len(), 1);
    assert!(!g.perm(g.player(P1).lands[0]).tapped);
}

#[test]
#[ignore = "advc9: Flicker leaves targeted token in play, open"]
fn ghostly_flicker_exiles_a_targeted_token_permanently() {
    let mut g = game();
    let a = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(a).token = true;
    lands(&mut g, P1, "Island", 1, false);
    human_cast(&mut g, P1, "Ghostly Flicker", &["Serra Angel", "Island"]);
    assert!(!g.perm(a).on_bf && !has_perm(&g, P1, "Serra Angel"), "{}", log(&g));
}

/// A copy inherits modes; Galvanic Iteration does not allow choosing a different one (707.10).
#[test]
#[ignore = "advc9: copy drops chosen modes, open"]
fn galvanic_copy_of_a_persons_charm_keeps_its_mode() {
    let mut g = game();
    let angel = perm(&mut g, P0, "Serra Angel");
    human_cast(&mut g, P1, "Galvanic Iteration", &[]);
    human_cast(&mut g, P1, "Golgari Charm", &["all creatures get -1/-1"]);
    assert_eq!(sim_core::engine::values::epow(&g, angel), 2, "the original and its copy shrink: {}", log(&g));
}

/// The number of targets is copied too: "up to" is not a new choice on a copy (707.10).
#[test]
#[ignore = "advc9: copy adds omitted targets, open"]
fn ai_spell_copy_cannot_add_targets_to_a_zero_target_spell() {
    let mut g = game();
    let a = perm(&mut g, P0, "Serra Angel");
    let c = g.db.id("Repel the Darkness").unwrap();
    person(&mut g, P1, &["no target"]);
    // Put a real zero-target spell through announcement, then use the very context the stack carried.
    let saved = Arc::new(Mutex::new(None));
    let eye = saved.clone();
    watch(&mut g, P0, move |g, r| {
        if let Some(it) = g.stack.iter().find(|it| it.card == Some(c)) {
            *eye.lock().unwrap() = Some(it.ctx.clone());
        }
        if priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    });
    hand(&mut g, P1, &["Repel the Darkness"]);
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    assert!(!g.perm(a).tapped);
    g.humans = sim_core::control::Humans::none();
    let ctx = saved.lock().unwrap().clone().unwrap();
    cast::copy_spell(&mut g, P1, c, Some(&ctx), false).unwrap();
    assert!(!g.perm(a).tapped, "a copy cannot add a target the original omitted: {}", log(&g));
}

#[test]
#[ignore = "advc9: copy cannot replace graveyard target, open"]
fn a_copied_regrowth_can_choose_its_new_controllers_graveyard() {
    let mut failures = Vec::new();
    for human in [false, true] {
        let mut g = game();
        let theirs = g.db.id("Serra Angel").unwrap();
        let mine = g.db.id("Sol Ring").unwrap();
        g.player_mut(P1).gy.push(theirs);
        g.player_mut(P0).gy.push(mine);
        if human {
            person(&mut g, P0, &["Sol Ring"]);
        }
        let c = g.db.id("Regrowth").unwrap();
        cast::copy_spell(&mut g, P0, c, Some(&Ctx { cards: vec![theirs], ..Ctx::default() }), false).unwrap();
        if !g.player(P0).hand.contains(&mine) {
            failures.push(format!("human={human}: {}", log(&g)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_person_may_cast_heliods_intervention_for_zero() {
    let mut g = game();
    human_cast(&mut g, P1, "Heliod's Intervention", &["destroy X", "X = 0"]);
    assert!(g.player(P1).gy.contains(&g.db.id("Heliod's Intervention").unwrap()));
}

#[test]
fn shatterskull_division_stays_with_each_target_when_another_dies() {
    let mut g = game();
    let a = perm(&mut g, P0, "Serra Angel");
    let b = perm(&mut g, P0, "Baneslayer Angel");
    hand(&mut g, P0, &["Swords to Plowshares"]);
    mana(&mut g, P0);
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && g.stack.last().is_some_and(|x| x.name.starts_with("Shatterskull"));
            done |= go;
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.kind == "target" {
            choose(r, "Serra Angel")
        } else {
            Answer::Pick(0)
        }
    });
    human_cast(
        &mut g,
        P1,
        "Shatterskull Smashing",
        &["X = 6", "Serra Angel", "Baneslayer Angel", "8 (the other takes 4)"],
    );
    assert!(!g.perm(a).on_bf && g.perm(b).on_bf, "{}", log(&g));
    assert_eq!(sim_core::human::combos::marked(&g, b), 4, "the lost target's eight damage is not reassigned");
}

#[test]
fn heliods_intervention_x_is_capped_before_payment() {
    let mut g = game();
    let a = perm(&mut g, P0, "Sol Ring");
    let c = hand(&mut g, P1, &["Heliod's Intervention"])[0];
    pool(&mut g, P1, &[('W', 2), ('C', 5)]);
    person(&mut g, P1, &["destroy X", "X = 1", "Sol Ring"]);
    assert!(sim_core::human::human::cast(&mut g, P1, c, "hand").unwrap().is_none());
    assert!(!g.perm(a).on_bf, "{}", log(&g));
    assert_eq!(pool_total(&g, P1), 4, "X=1, not X=5");
}

#[test]
fn an_unaffected_ai_does_not_counter_rivers_rebuke() {
    let mut g = game();
    let target = perm(&mut g, P0, "Serra Angel");
    for _ in 0..4 {
        perm(&mut g, P2, "Grave Titan");
    }
    lands(&mut g, P2, "Island", 2, false);
    let counter = hand(&mut g, P2, &["Counterspell"])[0];
    human_cast(&mut g, P1, "River's Rebuke", &["Tymna/Esior"]);
    assert!(g.player(P2).hand.contains(&counter), "P2 loses nothing to a Rebuke of P0: {}", log(&g));
    assert!(!g.perm(target).on_bf, "{}", log(&g));
}

#[test]
fn an_unaffected_ai_does_not_counter_a_bite_at_another_player() {
    let mut g = game();
    let a = perm(&mut g, P0, "Serra Angel");
    let mine = perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P2, "Consecrated Sphinx");
    lands(&mut g, P2, "Island", 2, false);
    let counter = hand(&mut g, P2, &["Counterspell"])[0];
    let c = hand(&mut g, P1, &["Bite Down"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx { target: Some(a), host: Some(mine), ..Ctx::default() }).unwrap();
    assert!(g.player(P2).hand.contains(&counter) && !g.perm(a).on_bf, "{}", log(&g));
}

#[test]
#[ignore = "advc9: Wave offered without useful legal targets, open"]
fn wave_ai_does_not_spend_a_card_on_only_a_creature() {
    let mut g = game();
    let a = perm(&mut g, P0, "Consecrated Sphinx");
    lands(&mut g, P1, "Plains", 3, false);
    let c = hand(&mut g, P1, &["Dismantling Wave"])[0];
    let opts = sim_core::ai::brain::main_options(&mut g, P1, false).unwrap();
    let rem = opts.into_iter().find_map(|o| o.act.filter(|a| matches!(a, Action::Removal { card, .. } if *card == c)));
    if let Some(a) = rem {
        perform(&mut g, P1, &a);
    }
    assert!(g.player(P1).hand.contains(&c) && g.perm(a).on_bf, "no artifact or enchantment existed: {}", log(&g));
}

#[test]
fn a_restoration_target_is_visible_before_a_counter_stops_the_spell() {
    let mut g = game();
    let card = g.db.id("Sol Ring").unwrap();
    g.player_mut(P1).gy.push(card);
    let m = perm(&mut g, P1, "Serra Angel");
    hand(&mut g, P0, &["Soul-Guide Lantern"]);
    // Counter the actual spell, proving that no later regrow selection or proliferate happens.
    hand(&mut g, P0, &["Counterspell"]);
    mana(&mut g, P0);
    let seen = Arc::new(Mutex::new(false));
    let eye = seen.clone();
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if let Some(it) = g.stack.iter().find(|x| x.name == "Unnatural Restoration") {
            *eye.lock().unwrap() = it.ctx.cards == vec![card];
        }
        if priority(r) {
            let go = !done && g.stack.last().is_some_and(|x| x.name == "Unnatural Restoration");
            done |= go;
            Answer::Action(if go { json!({"do":"cast","card":1}) } else { json!({"do":"pass"}) })
        } else {
            Answer::Pick(0)
        }
    });
    g.perm_mut(m).plus = 1;
    human_cast(&mut g, P1, "Unnatural Restoration", &["Sol Ring"]);
    assert!(*seen.lock().unwrap(), "the card target must be visible when responses begin");
    assert!(g.player(P1).gy.contains(&card) && g.perm(m).plus == 1, "{}", log(&g));
}

/// The common protection route must resolve both of Flicker's targets and put the spell away exactly once.
#[test]
fn ai_flicker_protection_returns_its_second_target_and_uses_one_card() {
    let mut g = game();
    let a = perm(&mut g, P1, "Consecrated Sphinx");
    lands(&mut g, P1, "Island", 4, false);
    let c = hand(&mut g, P1, &["Ghostly Flicker"])[0];
    let kill = g.db.id("Swords to Plowshares").unwrap();
    sim_core::engine::removal::apply_removal(&mut g, Some(P0), a, "exile", Some(kill)).unwrap();
    assert!(!g.perm(a).on_bf && has_perm(&g, P1, "Consecrated Sphinx"), "{}", log(&g));
    assert_eq!(g.player(P1).gy.iter().filter(|&&x| x == c).count(), 1, "{}", log(&g));
    assert!(g.player(P1).lands.iter().any(|&l| !g.perm(l).tapped), "the second target returned untapped: {}", log(&g));
}

#[test]
#[ignore = "advc9: casting a card copy skips targets, open"]
fn mastery_casts_a_targeted_copy_for_a_person() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    let a = perm(&mut g, P0, "Serra Angel");
    let c = g.db.id("Bite Down").unwrap();
    g.player_mut(P1).gy.push(c);
    human_cast(&mut g, P1, "Mizzix's Mastery", &["one target", "Bite Down", "Grave Titan", "Serra Angel"]);
    assert!(!g.perm(a).on_bf, "the copy needs its targets when cast: {}", log(&g));
    assert!(g.player(P1).exile.contains(&c));
}

#[test]
#[ignore = "advc9: permanent copy drops kicker, open"]
fn a_copy_of_kicked_sanctifiers_has_its_kicked_enters_trigger() {
    let mut g = game();
    lands(&mut g, P1, "Plains", 6, false);
    let a = perm(&mut g, P0, "Portal to Phyrexia");
    let b = perm(&mut g, P0, "Panoptic Mirror");
    let c = hand(&mut g, P1, &["Kor Sanctifiers"])[0];
    let ctx = Ctx { kicks: 1, ..Ctx::default() };
    cast::cast_card(&mut g, P1, c, "hand", ctx.clone()).unwrap();
    cast::copy_spell(&mut g, P1, c, Some(&ctx), false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(perms_named(&g, P1, "Kor Sanctifiers").len(), 2, "{}", log(&g));
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf, "both kicked spells have a trigger: {}", log(&g));
}

/// Protection from everything forbids one's own targeting too (702.16b); hexproof is the opponent-only rule.
#[test]
#[ignore = "advc9: self bypasses protection, open"]
fn a_player_with_ring_protection_is_not_their_own_heliod_target() {
    let mut g = game();
    g.player_mut(P1).ring_prot = true;
    let c = hand(&mut g, P1, &["Heliod's Intervention"])[0];
    mana(&mut g, P1);
    watch(&mut g, P1, |_, r| {
        if priority(r) {
            return Answer::Action(json!({"do":"pass"}));
        }
        if r.prompt.contains("choose one") {
            return choose(r, "target player gains");
        }
        if r.kind == "target" {
            assert!(!r.choices.iter().any(|x| x.contains("(you)")), "protection from everything: {:?}", r.choices);
        }
        Answer::Pick(0)
    });
    sim_core::human::human::cast(&mut g, P1, c, "hand").unwrap();
}

#[test]
#[ignore = "advc9: bite drops nonlethal damage, open"]
fn an_ai_bite_marks_nonlethal_damage() {
    let mut g = game();
    let mine = perm(&mut g, P1, "Serra Angel");
    let a = perm(&mut g, P0, "Wurmcoil Engine");
    let c = hand(&mut g, P1, &["Bite Down"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx { host: Some(mine), target: Some(a), ..Ctx::default() }).unwrap();
    assert!(g.perm(a).on_bf);
    assert_eq!(sim_core::human::combos::marked(&g, a), 4, "nonlethal damage is still dealt: {}", log(&g));
}

#[test]
fn eerie_interlude_exiles_tokens_and_does_not_return_them() {
    let mut g = game();
    let a = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(a).token = true;
    human_cast(&mut g, P1, "Eerie Interlude", &["Serra Angel"]);
    sim_core::impls::galadriel::eot_returns(&mut g).unwrap();
    assert!(!g.perm(a).on_bf && !has_perm(&g, P1, "Serra Angel"), "{}", log(&g));
}

#[test]
fn a_person_can_cancel_before_ghostly_flickers_second_target() {
    let mut g = game();
    let a = perm(&mut g, P1, "Serra Angel");
    lands(&mut g, P1, "Island", 1, false);
    let c = hand(&mut g, P1, &["Ghostly Flicker"])[0];
    mana(&mut g, P1);
    let before = pool_total(&g, P1);
    let mut n = 0;
    watch(&mut g, P1, move |_, r| {
        if priority(r) {
            return Answer::Action(json!({"do":"pass"}));
        }
        n += 1;
        if n == 1 { choose(r, "Serra Angel") } else { Answer::Decline }
    });
    assert!(sim_core::human::human::cast(&mut g, P1, c, "hand").unwrap().is_none());
    assert!(g.player(P1).hand.contains(&c) && g.perm(a).on_bf);
    assert_eq!(pool_total(&g, P1), before);
    assert!(g.stack.is_empty());
}

#[test]
fn an_overloaded_vandalblast_ignores_hexproof_on_artifact_lands() {
    let mut g = game();
    lands(&mut g, P0, "Seat of the Synod", 1, false);
    let l = g.player(P0).lands[0];
    g.perm_mut(l).eot_kw.push("hexproof");
    sim_core::engine::removal::apply_wipe(&mut g, P1, "vandal", None, &Ctx::default()).unwrap();
    assert!(!g.perm(l).on_bf, "a wipe does not target: {}", log(&g));
}

/// The target words in the table are checked against unrelated, own, opposing and land objects, in either seat.
#[test]
fn slotted_target_words_and_modes_in_both_seats() {
    let mut failures = vec![];
    for p in [P0, P1] {
        let q = if p == P0 { P1 } else { P0 };
        for (name, modes, targets) in [
            ("Bite Down", vec![], vec!["Serra Angel", "Grave Titan"]),
            ("Hard-Hitting Question", vec![], vec!["Serra Angel", "Grave Titan"]),
            ("Compel Brutality", vec!["a creature you control"], vec!["Serra Angel", "Grave Titan"]),
            ("Compel Brutality", vec!["a planeswalker you control"], vec!["Teferi, Hero of Dominaria", "Grave Titan"]),
            ("Diplomatic Relations", vec![], vec!["Serra Angel", "Grave Titan"]),
            ("Knockout Maneuver", vec![], vec!["Serra Angel", "Grave Titan"]),
            ("Chelonian Tackle", vec![], vec!["Serra Angel", "no target"]),
            ("Burrog Barrage", vec![], vec!["Serra Angel", "no target"]),
            ("Infectious Bite", vec![], vec!["Serra Angel", "Grave Titan"]),
            ("Ghostly Flicker", vec![], vec!["Serra Angel", "Island"]),
            ("Golgari Charm", vec!["destroy target enchantment"], vec!["Phyrexian Arena"]),
            ("Witherbloom Charm", vec!["destroy target nonland"], vec!["Sol Ring"]),
            ("Silverquill Charm", vec!["two +1/+1 counters"], vec!["Serra Angel"]),
            ("Silverquill Charm", vec!["exile target creature"], vec!["Llanowar Elves"]),
            ("Prismari Charm", vec!["return target nonland"], vec!["Grave Titan"]),
            ("Casualties of War", vec!["destroy target artifact", "done"], vec!["Sol Ring"]),
            ("Rabid Attack", vec![], vec!["Serra Angel", "no target"]),
            ("Eerie Interlude", vec![], vec!["Serra Angel", "no target"]),
            ("Baral's Expertise", vec![], vec!["Grave Titan", "no target"]),
            ("Repel the Darkness", vec![], vec!["Grave Titan", "no target"]),
            ("Hidden Strings", vec![], vec!["Island", "Sol Ring", "leave it", "leave it"]),
        ] {
            let mut g = game();
            g.active = Some(p);
            perm(&mut g, p, "Serra Angel");
            perm(&mut g, p, "Teferi, Hero of Dominaria");
            lands(&mut g, p, "Island", 1, false);
            perm(&mut g, q, "Grave Titan");
            perm(&mut g, q, "Llanowar Elves");
            perm(&mut g, q, "Sol Ring");
            perm(&mut g, q, "Phyrexian Arena");
            let c = hand(&mut g, p, &[name])[0];
            mana(&mut g, p);
            let mut wants: std::collections::VecDeque<_> = modes.into_iter().chain(targets).collect();
            let missing = Arc::new(Mutex::new(Vec::new()));
            let eye = missing.clone();
            watch(&mut g, p, move |_, r| {
                if priority(r) {
                    return Answer::Action(json!({"do":"pass"}));
                }
                let Some(w) = wants.pop_front() else { return Answer::Pick(0) };
                match r.choices.iter().position(|x| x.contains(w)) {
                    Some(i) => Answer::Pick(i),
                    None => {
                        eye.lock().unwrap().push(format!("{w}: {:?}", r.choices));
                        Answer::Pick(0)
                    }
                }
            });
            let result = sim_core::human::human::cast(&mut g, p, c, "hand").unwrap();
            if result.is_some() || !missing.lock().unwrap().is_empty() {
                failures.push(format!("P{} {name}: {result:?} {:?}", p.0, missing.lock().unwrap()));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Ten single-target spells go through ordinary AI payment/casting and a person's casting, not a resolver call.
#[test]
fn ten_single_target_spells_use_their_real_cast_paths() {
    for human in [false, true] {
        for (name, victim, kind, dies) in [
            ("Despark", "Serra Angel", "exile", true),
            ("Vanquish the Weak", "Llanowar Elves", "destroy", true),
            ("Exorcise", "Serra Angel", "exile", true),
            ("Make Your Move", "Serra Angel", "destroy", true),
            ("Lightning Helix", "Serra Angel", "dmg3", false),
            ("Lightning Strike", "Serra Angel", "dmg3", false),
            ("Unfriendly Fire", "Serra Angel", "dmg4", true),
            ("Crushing Canopy", "Serra Angel", "destroy", true),
            ("Puncturing Light", "Llanowar Elves", "destroy", true),
            ("Your Fate Ends Here", "Serra Angel", "destroy", true),
        ] {
            let mut g = game();
            let m = perm(&mut g, P0, victim);
            g.in_combat.push(m);
            if human {
                human_cast(&mut g, P1, name, &[victim]);
            } else {
                for basic in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
                    lands(&mut g, P1, basic, 3, false);
                }
                let c = hand(&mut g, P1, &[name])[0];
                assert!(sim_core::ai::brain::cast_removal(&mut g, P1, c, &[m], 0, Some(kind)).unwrap(), "{name}");
                stack::settle_stack(&mut g).unwrap();
            }
            assert_eq!(!g.perm(m).on_bf, dies, "human={human} {name}: {}", log(&g));
        }
    }
}

#[test]
#[ignore = "advc9: Lattice misses modal artifact removal, open"]
fn lattice_is_valued_with_abrades_artifact_mode() {
    let mut g = game();
    lands(&mut g, P1, "Mountain", 8, false);
    hand(&mut g, P1, &["Abrade"]);
    let lattice = hand(&mut g, P1, &["Mycosynth Lattice"])[0];
    assert!(
        sim_core::ai::deck_prio(&g, P1, lattice) > 0.0,
        "Abrade can destroy any newly-artifact permanent; it is not only a creature-damage card"
    );
}

/// Every actual target is illegal: the draw part of Confluence must not resolve (608.2b).
#[test]
#[ignore = "advc9: counter target loss misses fizzle gate, open"]
fn mystic_confluence_does_not_draw_if_its_only_spell_target_is_gone() {
    let mut g = game();
    person(&mut g, P1, &[]);
    let c = g.db.id("Mystic Confluence").unwrap();
    let before = g.player(P1).hand.len();
    g.confluence = Some((1, vec![], 2));
    stack::resolve_counter(&mut g, P1, c, 999_999).unwrap();
    assert_eq!(g.player(P1).hand.len(), before, "all targets were gone: {}", log(&g));
}

#[test]
fn a_countered_flicker_protector_does_not_save_or_duplicate_the_spell() {
    let mut g = game();
    let a = perm(&mut g, P1, "Consecrated Sphinx");
    lands(&mut g, P1, "Island", 4, false);
    let c = hand(&mut g, P1, &["Ghostly Flicker"])[0];
    hand(&mut g, P0, &["Counterspell"]);
    mana(&mut g, P0);
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && g.stack.last().is_some_and(|x| x.name == "Ghostly Flicker");
            done |= go;
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else {
            Answer::Pick(0)
        }
    });
    let kill = g.db.id("Swords to Plowshares").unwrap();
    sim_core::engine::removal::apply_removal(&mut g, Some(P0), a, "exile", Some(kill)).unwrap();
    assert!(!g.perm(a).on_bf && !has_perm(&g, P1, "Consecrated Sphinx"), "{}", log(&g));
    assert_eq!(g.player(P1).gy.iter().filter(|&&x| x == c).count(), 1, "{}", log(&g));
}

#[test]
#[ignore = "advc9: Scepter copy skips targets, open"]
fn a_persons_scepter_casts_bite_down_with_chosen_targets() {
    let mut g = game();
    let c = g.db.id("Bite Down").unwrap();
    let m = perm(&mut g, P1, "Isochron Scepter");
    g.perm_mut(m).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
    g.player_mut(P1).exile.push(c);
    perm(&mut g, P1, "Grave Titan");
    let a = perm(&mut g, P0, "Serra Angel");
    lands(&mut g, P1, "Island", 2, false);
    pool(&mut g, P1, &[('U', 2)]);
    person(&mut g, P1, &["Grave Titan", "Serra Angel"]);
    let f = g.registry.get(g.perm(m).card()).unwrap().options.unwrap();
    let opts = f(&mut g, m, P1, Some(false)).unwrap();
    let action = opts.into_iter().find_map(|o| o.act).unwrap();
    perform(&mut g, P1, &action);
    assert!(!g.perm(a).on_bf, "a new cast needs targets, not empty inherited slots: {}", log(&g));
    assert!(g.player(P1).exile.contains(&c), "the imprinted card stays exiled");
}

#[test]
#[ignore = "advc9: Ballista skips state based player loss, open"]
fn ballista_stops_pinging_an_unlife_player_when_they_have_ten_poison() {
    let mut g = game();
    let c = g.db.id("Walking Ballista").unwrap();
    let m = sim_core::engine::zones::enter(
        &mut g,
        P1,
        c,
        sim_core::engine::zones::Enter { plus: 20, ..Default::default() },
    )
    .unwrap();
    assert!(g.perm(m).on_bf);
    perm(&mut g, P0, "Phyrexian Unlife");
    g.player_mut(P0).life = 0;
    g.player_mut(P0).poison = 9;
    sim_core::ai::brain::main(&mut g, P1, false).unwrap();
    assert!(
        !g.player(P0).alive && g.player(P0).poison == 10,
        "an eliminated player is no longer a target; poison={}\n{}",
        g.player(P0).poison,
        log(&g)
    );
}

#[test]
#[ignore = "advc9: Ballista has no announced target, open"]
fn an_ai_ballista_ping_announces_its_player_target() {
    let mut g = game();
    let c = g.db.id("Walking Ballista").unwrap();
    let m =
        sim_core::engine::zones::enter(&mut g, P1, c, sim_core::engine::zones::Enter { plus: 2, ..Default::default() })
            .unwrap();
    assert!(g.perm(m).on_bf);
    g.player_mut(P0).life = 1;
    let seen = Arc::new(Mutex::new(false));
    let eye = seen.clone();
    watch(&mut g, P0, move |g, r| {
        if priority(r)
            && let Some(it) = g.stack.last().filter(|it| it.name.contains("1 damage"))
        {
            *eye.lock().unwrap() = true;
            assert_eq!(it.ctx.face, Some(P0), "Spellskite/redirects must see what is targeted: {it:?}");
        }
        if priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    });
    let f = g.registry.get(g.perm(m).card()).unwrap().options.unwrap();
    let a = f(&mut g, m, P1, Some(false)).unwrap().into_iter().find_map(|o| o.act).unwrap();
    perform(&mut g, P1, &a);
    assert!(*seen.lock().unwrap());
}

/// Whole games are opt-in evidence for this review, never a broader deck simulation.
#[test]
fn same_seed_review_games() {
    let Ok(out) = std::env::var("ADVC9_GAME_DIR") else { return };
    let keys = [
        "molecule_man",
        "noctis",
        "tymna_esior",
        "zirda",
        "lurrus",
        "jin_gitaxias",
        "captain_sisay",
        "arzakon",
        "mikaeus",
        "dack-fayden-white-stax",
        "kinnan-bonder-mana-combo",
        "kraum-tymna-blue-breach-midrange",
        "rograkh-silas-turbo-breach",
        "rograkh-thrasios-creature-combo",
        "sisay-legends-toolbox",
    ];
    std::fs::create_dir_all(&out).unwrap();
    for key in keys {
        let cedh = [
            "dack-fayden-white-stax",
            "kinnan-bonder-mana-combo",
            "kraum-tymna-blue-breach-midrange",
            "rograkh-silas-turbo-breach",
            "rograkh-thrasios-creature-combo",
            "sisay-legends-toolbox",
        ]
        .contains(&key);
        for seed in 1..=6 {
            let t = if cedh {
                "t6"
            } else if ["noctis", "lurrus", "captain_sisay"].contains(&key) {
                if seed % 2 == 1 { "t3" } else { "t4" }
            } else if key == "tymna_esior" {
                if seed % 2 == 1 { "t5" } else { "t6" }
            } else if seed % 2 == 1 {
                "t4"
            } else {
                "t5"
            };
            let pool = tier(t);
            let k = seed as usize % pool.len();
            let g = sim_core::testkit::play_with(
                &[key, pool[k], pool[(k + 1) % pool.len()], pool[(k + 2) % pool.len()]],
                seed,
                true,
                sim_core::settings::AiMode::Adaptive,
            );
            let text = g.log.as_ref().unwrap().join("\n");
            std::fs::write(format!("{out}/{key}-{seed}.txt"), text).unwrap();
        }
    }
}
