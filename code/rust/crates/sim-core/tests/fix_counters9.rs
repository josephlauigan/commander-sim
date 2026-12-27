//! The seventh-round review of the counterspell, redirect and priority-stop set.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, mana, stack};
use sim_core::state::{DataKey, Step, Val};
use sim_core::sym::intern;
use std::sync::{Arc, Mutex};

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

type Eye = Box<dyn FnMut(&Game, &Request) -> Answer + Send>;

/// a person who sees the game with each question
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

fn is_priority(r: &Request) -> bool {
    r.kind == "priority" || r.kind == "respond"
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

// ------------------------------------------------------------------ 2. the effect reads the target the item has

fn marked(g: &Game, m: PermId) -> i32 {
    sim_core::human::combos::marked(g, m)
}

/// P1 (a person) casts `name` at the permanent or player labelled `want`
fn casts_at(g: &mut Game, name: &str, want: &'static str) {
    hand(g, P1, &[name]);
    pool(g, P1, &[('R', 6), ('B', 6), ('W', 6), ('U', 6)]);
    main(g, P1, vec![act(json!({"do":"cast","card":0})), by_text(want)]);
    stack::settle_stack(g).unwrap();
}

/// 120.3: three damage does not destroy a 5/5; three more the same turn does
#[test]
fn damage_is_compared_with_toughness_and_stays_marked() {
    let mut g = game();
    let angel = perm(&mut g, P0, "Baneslayer Angel");
    casts_at(&mut g, "Lightning Strike", "Baneslayer");
    assert!(g.perm(angel).on_bf, "{}", logged(&g));
    assert_eq!(marked(&g, angel), 3, "{}", logged(&g));
    casts_at(&mut g, "Lightning Strike", "Baneslayer");
    assert!(!g.perm(angel).on_bf, "{}", logged(&g));
}

/// a planeswalker loses that much loyalty
#[test]
fn damage_to_a_planeswalker_is_loyalty() {
    let mut g = game();
    let w = perm(&mut g, P0, "Teferi, Hero of Dominaria");
    g.perm_mut(w).loyalty = Some(5);
    let c = hand(&mut g, P1, &["Lightning Strike"])[0];
    lands(&mut g, P1, "Mountain", 2, false);
    cast::cast_card(&mut g, P1, c, "hand", sim_core::state::Ctx { target: Some(w), ..Default::default() }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.perm(w).loyalty, Some(2), "{}", logged(&g));
}

/// 601.2c: the AI's spell of the ability language names its target as it is cast, so it is on the stack item
#[test]
fn an_ai_spell_of_the_ability_language_names_its_target() {
    for name in ["Murder", "Despark", "Unsummon"] {
        let mut g = game();
        let titan = perm(&mut g, P0, "Grave Titan");
        perm(&mut g, P0, "Sol Ring");
        lands(&mut g, P1, "Swamp", 2, false);
        lands(&mut g, P1, "Plains", 1, false);
        lands(&mut g, P1, "Island", 1, false);
        let c = hand(&mut g, P1, &[name])[0];
        let seen = Arc::new(Mutex::new(None));
        let s2 = seen.clone();
        watch(&mut g, P0, move |g, r| {
            if let Some(it) = g.stack.last() {
                s2.lock().unwrap().get_or_insert(it.ctx.target);
            }
            if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
        });
        assert!(sim_core::ai::brain::do_cast(&mut g, P1, c, None).unwrap(), "{name}");
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(*seen.lock().unwrap(), Some(Some(titan)), "{name}: {}", logged(&g));
        assert!(!g.perm(titan).on_bf, "{name}: {}", logged(&g));
    }
}

/// 608.2b: the announced target gets hexproof in response: nothing else is taken in its place
#[test]
fn a_spell_whose_target_became_illegal_takes_no_other() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    lands(&mut g, P1, "Swamp", 3, false);
    let c = hand(&mut g, P1, &["Murder"])[0];
    let pay = |h: &mut Game| mana::pay_spell(h, P1, c, 1, "BB", false);
    let ctx = sim_core::state::Ctx { target: Some(titan), ..Default::default() };
    g.perm_mut(titan).eot_kw.push(intern("hexproof"));
    let r = cast::cast_held(&mut g, P1, c, intern("hand"), intern("hand"), ctx, pay).unwrap();
    assert!(r.was_cast(), "{}", logged(&g));
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(titan).on_bf && g.perm(elf).on_bf, "{}", logged(&g));
}

/// "mana value 4 or greater" is read at announcement, for a person and for the AI
#[test]
fn despark_is_offered_permanents_of_mana_value_four_or_more() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Llanowar Elves");
    let c = hand(&mut g, P1, &["Despark"])[0];
    let person = sim_core::human::legal::spell_targets(&g, P1, c).unwrap();
    assert_eq!(person, [sim_core::human::Target::Perm(titan)]);
    assert_eq!(sim_core::engine::removal::legal_targets(&g, P1, "exile", "p", false, Some(c)), [titan]);
}

// ------------------------------------------------------------------ 6. artifact lands and the Lattice

/// JD plays Mycosynth Lattice for removal: the AI casts it with Vandalblast or artifact removal to use on it, or with
/// Karn out, not for its own sake
#[test]
fn the_ai_values_the_lattice_for_the_removal_it_opens() {
    let mut g = game();
    lands(&mut g, P1, "Mountain", 8, false);
    let l = hand(&mut g, P1, &["Mycosynth Lattice"])[0];
    let alone = sim_core::ai::decks::deck_prio(&g, P1, l);
    hand(&mut g, P1, &["Vandalblast"]);
    let with = sim_core::ai::decks::deck_prio(&g, P1, l);
    assert!(alone == 0 && with >= 50, "alone {alone}, with Vandalblast {with}");
}

// ------------------------------------------------------------------ 11. the AI answers a channel ability

/// Otawara aimed at the AI's Grave Titan: weighed as a removal spell aimed at it, so Azorius Guildmage counters it
#[test]
fn an_ai_counters_a_channel_ability_aimed_at_its_threat() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    perm(&mut g, P0, "Azorius Guildmage");
    lands(&mut g, P0, "Tundra", 3, false);
    pool(&mut g, P1, &[('U', 4)]);
    hand(&mut g, P1, &["Otawara, Soaring City"]);
    main(&mut g, P1, vec![act(json!({"do":"cast","card":0})), by_text("Grave Titan")]);
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(titan).on_bf, "{}", logged(&g));
    assert!(logged(&g).contains("counters"), "{}", logged(&g));
}

/// "destroy target nonartifact, nonblack creature" must be done: with no opposing creature, one of its own
#[test]
fn an_ai_mandatory_enters_removal_takes_its_own_creature_when_there_is_no_other() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    lands(&mut g, P1, "Swamp", 4, false);
    let c = hand(&mut g, P1, &["Nekrataal"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Default::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(angel).on_bf, "{}", logged(&g));
}

// ------------------------------------------------------------------ 8. casts from exile and the library under a lock

/// Drannith Magistrate: opponents cast from their hands only. A plotted or foretold card is in exile, a suspended card
/// is cast from exile, and the top card of the library is not in the hand
#[test]
fn drannith_magistrate_stops_every_cast_that_is_not_from_the_hand() {
    let mut g = game();
    perm(&mut g, P0, "Drannith Magistrate");
    // plotted or foretold: held with the hand, marked
    let c = hand(&mut g, P1, &["Sol Ring"])[0];
    assert!(cast::castable(&g, P1, c, "hand"), "a card in hand");
    g.player_mut(P1).impulse_long.push((c, u32::MAX - 1));
    assert!(!cast::castable(&g, P1, c, "hand"), "an exiled card held with the hand");
    g.player_mut(P1).hand.clear();
    g.player_mut(P1).impulse_long.clear();
    // suspended
    let c = take(&mut g, P1, "Rift Bolt");
    g.player_mut(P1).exile.push(c);
    g.player_mut(P1).suspended.push((c, 1));
    sim_core::impls::legends::suspend_upkeep(&mut g, P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P1).exile.contains(&c), "{}", logged(&g));
    assert!(!logged(&g).contains("from suspend"), "{}", logged(&g));
    // the top of the library
    let c = take(&mut g, P1, "Sol Ring");
    g.player_mut(P1).library.push(c);
    assert!(!cast::castable(&g, P1, c, "lib"));
}

/// a creature card on its adventure is in exile: it is not in the hand (it cannot be discarded, and is cast from exile)
#[test]
fn a_card_on_an_adventure_is_not_in_the_hand() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Beanstalk Giant // Fertile Footsteps"])[0];
    g.player_mut(P1).adv_done.push(c);
    assert_eq!(sim_core::engine::values::hand_count(&g, P1), 0);
    lands(&mut g, P1, "Forest", 7, false);
    assert!(sim_core::ai::brain::do_cast(&mut g, P1, c, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(perms_named(&g, P1, "Beanstalk Giant // Fertile Footsteps").len(), 1, "{}", logged(&g));
    assert!(g.player(P1).adv_done.is_empty(), "the adventure is over");
}

// ------------------------------------------------------------------ 11. adventure halves

/// a person casts Fertile Footsteps: a land onto the battlefield, and the card goes on its adventure
#[test]
fn a_person_casts_fertile_footsteps() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Beanstalk Giant // Fertile Footsteps"])[0];
    pool(&mut g, P1, &[('G', 3)]);
    let lands_before = g.player(P1).lands.len();
    main(&mut g, P1, vec![act(json!({"do":"cast","card":0})), by_text("Fertile Footsteps"), pick(0)]);
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P1).lands.len(), lands_before + 1, "{}", logged(&g));
    assert!(g.player(P1).adv_done.contains(&c), "{}", logged(&g));
}

/// "noncreature spell": the adventure half is a sorcery, so Negate answers it, and it does not answer the Giant
#[test]
fn a_type_lock_and_a_counterspell_see_the_adventure_half() {
    let mut g = game();
    let c = g.db.id("Beanstalk Giant // Fertile Footsteps").unwrap();
    let negate = g.db.id("Negate").unwrap();
    let as_creature = stack::spell_item(&mut g, P1, c, Default::default(), 3.0);
    let ctx = sim_core::state::Ctx { adventure: true, ..Default::default() };
    let as_adventure = stack::spell_item(&mut g, P1, c, ctx, 3.0);
    assert!(!stack::counter_ok_item(&g, P0, negate, &as_creature));
    assert!(stack::counter_ok_item(&g, P0, negate, &as_adventure));
    let half = sim_core::impls::common::adventure_half(&g, c).unwrap();
    assert!(!g.db.get(half).creature && g.db.get(half).sorcery);
}

// ------------------------------------------------------------------ 10. Commandeer, and Rings on a moved ability

/// p answers the first spell or ability on the stack with `action`, choosing what holds `want`
fn answers(g: &mut Game, p: PlayerId, action: serde_json::Value, want: &'static str) {
    let mut done = false;
    watch(g, p, move |g, r| {
        if is_priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            Answer::Action(if go { action.clone() } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap_or(0))
        }
    });
}

/// Commandeer takes a spell of the ability language and gives it another target: only the new target is exiled
#[test]
fn a_commandeered_spell_acts_on_its_new_target() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Serra Angel");
    let theirs = perm(&mut g, P1, "Grave Titan");
    lands(&mut g, P1, "Plains", 1, false);
    let c = hand(&mut g, P1, &["Swords to Plowshares"])[0];
    hand(&mut g, P0, &["Commandeer"]);
    pool(&mut g, P0, &[('U', 7)]);
    answers(&mut g, P0, json!({"do":"cast","card":0}), "Grave Titan");
    let ctx = sim_core::state::Ctx { target: Some(mine), ..Default::default() };
    cast::cast_card(&mut g, P1, c, "hand", ctx).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(mine).on_bf, "{}", logged(&g));
    assert!(!g.perm(theirs).on_bf, "{}", logged(&g));
}

/// Rings copy the channel ability as it was announced; the original, moved with Spellskite, returns Spellskite
#[test]
fn a_rings_copy_keeps_the_target_the_original_was_moved_from() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    let skite = perm(&mut g, P0, "Spellskite");
    perm(&mut g, P1, "Rings of Brighthearth");
    pool(&mut g, P0, &[('U', 1)]);
    let i = g.player(P0).perms.iter().position(|&x| x == skite).unwrap();
    answers(&mut g, P0, json!({"do":"use","perm":i}), "Grave Titan");
    pool(&mut g, P1, &[('U', 6)]);
    hand(&mut g, P1, &["Otawara, Soaring City"]);
    let mut first = true;
    watch(&mut g, P1, move |_, r| {
        if is_priority(r) {
            let go = std::mem::take(&mut first);
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains("Grave Titan")).unwrap_or(0))
        }
    });
    sim_core::human::human::human_main(&mut g, P1, false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(titan).on_bf, "the copy: {}", logged(&g));
    assert!(!g.perm(skite).on_bf, "the original: {}", logged(&g));
}

/// a copy of a spell whose only target has left does nothing, like the spell (CR 608.2b): no card for Rapier Wit
#[test]
fn a_copy_of_a_spell_whose_target_left_does_nothing() {
    let mut g = game();
    let titan = perm(&mut g, P1, "Grave Titan");
    lands(&mut g, P1, "Island", 1, false);
    let c = g.db.id("Rapier Wit").unwrap();
    hand(&mut g, P1, &["Unsummon"]);
    pool(&mut g, P1, &[('U', 1)]);
    answers(&mut g, P1, json!({"do":"cast","card":0}), "Grave Titan");
    let held = g.player(P0).hand.len();
    let ctx = sim_core::state::Ctx { target: Some(titan), ..Default::default() };
    cast::copy_spell(&mut g, P0, c, Some(&ctx), false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(titan).on_bf, "{}", logged(&g));
    assert_eq!(g.player(P0).hand.len(), held, "{}", logged(&g));
}

/// CR 707.10: an AI's copy of a spell card code aims has the original's targets or new ones it chooses, never none
#[test]
fn an_ai_copy_of_a_card_code_spell_keeps_its_modes_and_targets() {
    let mut g = game();
    let elves = perm(&mut g, P0, "Llanowar Elves");
    let c = g.db.id("Kozilek's Command").unwrap();
    let ctx = sim_core::state::Ctx {
        x: 1,
        target: Some(elves),
        modes: Some(vec![2, 0]),
        slots: vec![(Some(elves), None), (None, Some(P1))],
        ..Default::default()
    };
    cast::copy_spell(&mut g, P1, c, Some(&ctx), false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(elves).on_bf, "{}", logged(&g));
    let spawn = g.player(P1).perms.iter().filter(|&&m| g.perm(m).ttypes.iter().any(|t| *t == "spawn")).count();
    assert_eq!(spawn, 1, "{}", logged(&g));
}

/// CR 115.7, 707.10c: an AI's copy of Abrade's destroy mode stays at an artifact
#[test]
fn an_ai_copy_of_abrade_keeps_its_mode() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    let titan = perm(&mut g, P0, "Grave Titan");
    let c = g.db.id("Abrade").unwrap();
    cast::copy_spell(&mut g, P1, c, Some(&at(ring)), false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(ring).on_bf, "{}", logged(&g));
    assert!(g.perm(titan).on_bf, "{}", logged(&g));
    assert!(!logged(&g).contains("Grave Titan"), "{}", logged(&g));
}

/// Abrade's other mode: a person may aim it at an artifact, and Spellskite (an artifact creature) may take it
#[test]
fn a_person_aims_abrade_at_an_artifact() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    let c = g.db.id("Abrade").unwrap();
    let t = sim_core::human::legal::spell_targets(&g, P1, c).unwrap();
    assert!(t.contains(&sim_core::human::Target::Perm(ring)), "{t:?}");
}

/// CR 115.7: a new target never changes the mode. Abrade's damage, moved, takes another creature and no artifact;
/// its destroy mode takes another artifact and no creature
#[test]
fn a_moved_abrade_keeps_its_mode() {
    for (aimed_at_creature, yes, no) in [(true, "Llanowar Elves", "Sol Ring"), (false, "Mana Vault", "Llanowar Elves")]
    {
        let mut g = game();
        let titan = perm(&mut g, P0, "Grave Titan");
        perm(&mut g, P0, "Llanowar Elves");
        let ring = perm(&mut g, P0, "Sol Ring");
        perm(&mut g, P0, "Mana Vault");
        let c = hand(&mut g, P1, &["Abrade"])[0];
        hand(&mut g, P0, &["Deflecting Swat"]);
        pool(&mut g, P0, &[('R', 3)]);
        let offered = Arc::new(Mutex::new(vec![]));
        let log = offered.clone();
        let mut cast = false;
        watch(&mut g, P0, move |g, r| {
            if is_priority(r) {
                let go = !cast && g.stack.last().is_some_and(|it| it.controller == P1);
                cast |= go;
                Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
            } else if r.prompt.contains("choose a new target") {
                log.lock().unwrap().extend(r.choices.clone());
                Answer::Decline
            } else {
                Answer::Pick(0)
            }
        });
        let ctx = at(if aimed_at_creature { titan } else { ring });
        cast::cast_card(&mut g, P1, c, "hand", ctx).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let offered = offered.lock().unwrap().join("; ");
        assert!(offered.contains(yes), "{offered}: {}", logged(&g));
        assert!(!offered.contains(no), "{offered}");
    }
}

/// an adventure half acts on the target it has as it resolves: moved to Spellskite, Petty Theft returns Spellskite
#[test]
fn a_moved_petty_theft_returns_the_new_target() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    let skite = perm(&mut g, P0, "Spellskite");
    pool(&mut g, P0, &[('U', 1)]);
    let i = g.player(P0).perms.iter().position(|&x| x == skite).unwrap();
    answers(&mut g, P0, json!({"do":"use","perm":i}), "Grave Titan");
    hand(&mut g, P1, &["Brazen Borrower // Petty Theft"]);
    pool(&mut g, P1, &[('U', 2)]);
    let mut first = true;
    watch(&mut g, P1, move |_, r| {
        if is_priority(r) {
            let go = std::mem::take(&mut first);
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            let want = ["Petty Theft", "Grave Titan"].iter().find_map(|w| r.choices.iter().position(|c| c.contains(w)));
            Answer::Pick(want.unwrap_or(0))
        }
    });
    sim_core::human::human::human_main(&mut g, P1, false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(titan).on_bf, "{}", logged(&g));
    assert!(!g.perm(skite).on_bf, "{}", logged(&g));
}

/// p casts the card in hand, answering each prompt with the first of `wants` it offers, then passes
fn casts_choosing(g: &mut Game, p: PlayerId, mut wants: Vec<&'static str>) {
    let mut first = true;
    watch(g, p, move |_, r| {
        if is_priority(r) {
            let go = std::mem::take(&mut first);
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else if let Some(i) = wants.first().and_then(|w| r.choices.iter().position(|c| c.contains(w))) {
            wants.remove(0);
            Answer::Pick(i)
        } else {
            Answer::Pick(0)
        }
    });
    sim_core::human::human::human_main(g, p, false).unwrap();
    stack::settle_stack(g).unwrap();
}

/// Kozilek's Command for a person: X, two modes and their targets as it is cast; moved with Spellskite (mana value 2,
/// within X), the exile takes Spellskite and not the creature named
#[test]
fn a_persons_kozileks_command_exiles_the_target_it_has_as_it_resolves() {
    let mut g = game();
    let elves = perm(&mut g, P0, "Llanowar Elves");
    let skite = perm(&mut g, P0, "Spellskite");
    pool(&mut g, P0, &[('U', 1)]);
    let i = g.player(P0).perms.iter().position(|&x| x == skite).unwrap();
    answers(&mut g, P0, json!({"do":"use","perm":i}), "Llanowar Elves");
    hand(&mut g, P1, &["Kozilek's Command"]);
    pool(&mut g, P1, &[('C', 4)]);
    let before = g.player(P1).hand.len();
    casts_choosing(&mut g, P1, vec!["X = 2", "scries", "(you)", "exile target creature", "Llanowar Elves"]);
    assert!(g.perm(elves).on_bf, "{}", logged(&g));
    assert!(!g.perm(skite).on_bf, "{}", logged(&g));
    assert_eq!(g.player(P1).hand.len(), before, "one card drawn for the one cast: {}", logged(&g));
}

/// Eldrazi Confluence for a person: +3/-3 twice on one creature and a Scion
#[test]
fn a_person_chooses_eldrazi_confluences_modes() {
    let mut g = game();
    let angel = perm(&mut g, P0, "Serra Angel");
    hand(&mut g, P1, &["Eldrazi Confluence"]);
    pool(&mut g, P1, &[('C', 4)]);
    let mine = g.player(P1).perms.len();
    casts_choosing(&mut g, P1, vec!["+3/-3", "Serra Angel", "+3/-3", "Serra Angel", "Scion"]);
    assert!(!g.perm(angel).on_bf, "{}", logged(&g));
    assert_eq!(g.player(P1).perms.len(), mine + 1, "{}", logged(&g));
}

/// a person's modal spell of the ability language names its modes, then their targets
#[test]
fn a_persons_rakdos_charm_targets_what_its_mode_says() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    hand(&mut g, P1, &["Rakdos Charm"]);
    pool(&mut g, P1, &[('B', 1), ('R', 1)]);
    casts_choosing(&mut g, P1, vec!["estroy", "Sol Ring"]);
    assert!(!g.perm(ring).on_bf, "{}", logged(&g));
}

/// a person's Crushing Canopy may destroy an enchantment
#[test]
fn a_persons_crushing_canopy_is_offered_an_enchantment() {
    let mut g = game();
    let arena = perm(&mut g, P0, "Phyrexian Arena");
    let elves = perm(&mut g, P0, "Llanowar Elves");
    let c = g.db.id("Crushing Canopy").unwrap();
    let t = sim_core::human::legal::spell_targets(&g, P1, c).unwrap();
    assert!(t.contains(&sim_core::human::Target::Perm(arena)), "{t:?}");
    assert!(!t.contains(&sim_core::human::Target::Perm(elves)), "no flying: {t:?}");
}

/// p's card code for `name`, resolving at `ctx`
fn resolves(g: &mut Game, p: PlayerId, name: &str, ctx: sim_core::state::Ctx) {
    let c = g.db.id(name).unwrap();
    let f = g.registry.get(c).and_then(|i| i.resolve).unwrap();
    f(g, p, c, &ctx).unwrap();
}

fn at(m: PermId) -> sim_core::state::Ctx {
    sim_core::state::Ctx { target: Some(m), ..Default::default() }
}

/// a Canopy whose creature has no flying any more (it was legal when announced) takes no other one
#[test]
fn a_canopy_whose_target_is_no_longer_legal_takes_no_other() {
    for name in ["Crushing Canopy", "Carnivorous Canopy"] {
        let mut g = game();
        let elves = perm(&mut g, P0, "Llanowar Elves");
        let angel = perm(&mut g, P0, "Serra Angel");
        resolves(&mut g, P1, name, at(elves));
        assert!(g.perm(angel).on_bf && g.perm(elves).on_bf, "{name}: {}", logged(&g));
    }
}

/// moved to its caster's own enchantment, Emerald Charm destroys that one
#[test]
fn a_moved_emerald_charm_destroys_the_enchantment_it_has() {
    let mut g = game();
    let theirs = perm(&mut g, P0, "Phyrexian Arena");
    let mine = perm(&mut g, P1, "Phyrexian Arena");
    resolves(&mut g, P1, "Emerald Charm", at(mine));
    assert!(!g.perm(mine).on_bf, "{}", logged(&g));
    assert!(g.perm(theirs).on_bf, "{}", logged(&g));
}

/// "target creature": moved to its caster's own, New Blood takes no other one
#[test]
fn a_moved_new_blood_takes_the_creature_it_has() {
    let mut g = game();
    let theirs = perm(&mut g, P0, "Grave Titan");
    let mine = perm(&mut g, P1, "Llanowar Elves");
    resolves(&mut g, P1, "New Blood", at(mine));
    assert!(g.player(P0).perms.contains(&theirs), "{}", logged(&g));
}

/// Abeyance moved onto its own caster locks its caster
#[test]
fn a_moved_abeyance_locks_the_player_it_has() {
    let mut g = game();
    hand(&mut g, P1, &[]);
    let c = g.db.id("Counterspell").unwrap();
    let ctx = sim_core::state::Ctx { face: Some(P1), ..Default::default() };
    resolves(&mut g, P1, "Abeyance", ctx);
    assert!(!sim_core::engine::cast::castable(&g, P1, c, "hand"), "{}", logged(&g));
}

// ------------------------------------------------------------------ 3. second targets, chosen as the spell is cast

/// Return to Dust in the main phase: both targets are chosen as it is cast, so Spellskite may take the second
#[test]
fn return_to_dusts_second_target_is_chosen_as_it_is_cast() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    let archive = perm(&mut g, P0, "Hedron Archive");
    let skite = perm(&mut g, P0, "Spellskite");
    pool(&mut g, P0, &[('U', 1)]);
    let i = g.player(P0).perms.iter().position(|&x| x == skite).unwrap();
    answers(&mut g, P0, json!({"do":"use","perm":i}), "Hedron Archive");
    hand(&mut g, P1, &["Return to Dust"]);
    pool(&mut g, P1, &[('W', 4)]);
    casts_choosing(&mut g, P1, vec!["Sol Ring", "Hedron Archive"]);
    assert!(g.perm(archive).on_bf, "{}", logged(&g));
    assert!(!g.perm(skite).on_bf && !g.perm(ring).on_bf, "{}", logged(&g));
}

/// a person fuses Wear // Tear only by saying so
#[test]
fn a_person_says_whether_wear_tear_fuses() {
    for (answer, gone) in [("don't fuse", false), ("Phyrexian Arena", true)] {
        let mut g = game();
        let ring = perm(&mut g, P0, "Sol Ring");
        let arena = perm(&mut g, P0, "Phyrexian Arena");
        hand(&mut g, P1, &["Wear // Tear"]);
        pool(&mut g, P1, &[('R', 2), ('W', 2)]);
        casts_choosing(&mut g, P1, vec!["Sol Ring", answer]);
        assert!(!g.perm(ring).on_bf, "{}", logged(&g));
        assert_eq!(!g.perm(arena).on_bf, gone, "{answer}: {}", logged(&g));
    }
}

/// Haywire Mite exiles a noncreature artifact or a noncreature enchantment: not a land, not a planeswalker
#[test]
fn haywire_mite_takes_only_an_artifact_or_an_enchantment() {
    let mut g = game();
    let c = g.db.id("Command Tower").unwrap();
    let tower = g.add_land(P0, c, false);
    let lili = perm(&mut g, P0, "Liliana of the Veil");
    let ring = perm(&mut g, P0, "Sol Ring");
    let mite = perm(&mut g, P1, "Haywire Mite");
    pool(&mut g, P1, &[('G', 1)]);
    let i = g.player(P1).perms.iter().position(|&x| x == mite).unwrap();
    let mut first = true;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let log = seen.clone();
    watch(&mut g, P1, move |_, r| {
        if is_priority(r) {
            let go = std::mem::take(&mut first);
            Answer::Action(if go { json!({"do":"use","perm":i}) } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            log.lock().unwrap().extend(r.choices.clone());
            Answer::Pick(0)
        }
    });
    sim_core::human::human::human_main(&mut g, P1, false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let offered = seen.lock().unwrap().join("; ");
    assert!(!offered.contains("Command Tower") && !offered.contains("Liliana"), "{offered}");
    assert!(!g.perm(ring).on_bf, "{}", logged(&g));
    assert!(g.perm(tower).on_bf && g.perm(lili).on_bf);
}

// ------------------------------------------------------------------ 2. card-code spells announce their target

/// a person's card-code spell is aimed as it is cast, and acts on the target it has as it resolves
#[test]
fn a_persons_card_code_spells_are_aimed_as_they_are_cast() {
    let mut g = game();
    let elves = perm(&mut g, P0, "Llanowar Elves");
    let skite = perm(&mut g, P0, "Spellskite");
    pool(&mut g, P0, &[('U', 1)]);
    let i = g.player(P0).perms.iter().position(|&x| x == skite).unwrap();
    answers(&mut g, P0, json!({"do":"use","perm":i}), "Llanowar Elves");
    hand(&mut g, P1, &["Rapier Wit"]);
    pool(&mut g, P1, &[('W', 2)]);
    casts_choosing(&mut g, P1, vec!["Llanowar Elves"]);
    assert!(!g.perm(elves).tapped, "{}", logged(&g));
    assert!(g.perm(skite).tapped, "{}", logged(&g));
}

/// the AI names the target of a card-code spell as it casts it, so the spell can be answered for it
#[test]
fn the_ai_announces_the_target_of_a_card_code_spell() {
    for name in ["Get Lost", "Damn", "Baleful Mastery", "Emerald Charm", "Rapier Wit", "Cornered by Black Mages"] {
        let mut g = game();
        perm(&mut g, P0, "Phyrexian Arena");
        perm(&mut g, P0, "Grave Titan");
        let c = hand(&mut g, P1, &[name])[0];
        for land in ["Plains", "Swamp", "Island", "Forest"] {
            lands(&mut g, P1, land, 2, false);
        }
        let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
        let log = seen.clone();
        watch(&mut g, P0, move |g, r| {
            if is_priority(r)
                && let Some(it) = g.stack.iter().find(|x| x.card == Some(c))
            {
                *log.lock().unwrap() = Some((it.ctx.target, it.ctx.face));
            }
            if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
        });
        assert!(sim_core::ai::brain::do_cast(&mut g, P1, c, None).unwrap(), "{name}");
        stack::settle_stack(&mut g).unwrap();
        let (target, face) = seen.lock().unwrap().unwrap_or_else(|| panic!("{name}: no window"));
        assert!(target.is_some() || face.is_some(), "{name}: {}", logged(&g));
    }
}

/// -2 takes one artifact or creature of each opponent: a moved target may not become a second one of the same player
#[test]
fn a_theorists_moved_target_stays_one_per_opponent() {
    let mut g = table(&["tymna_esior", "seph", "zirda"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    let jace = perm(&mut g, P1, "The Theorist, Jace Beleren");
    g.perm_mut(jace).loyalty = Some(5);
    let a = perm(&mut g, P0, "Grave Titan");
    let b = perm(&mut g, P2, "Grave Titan");
    let elves = perm(&mut g, P0, "Llanowar Elves");
    let _ = (a, b, elves);
    hand(&mut g, P0, &["Deflecting Swat"]);
    pool(&mut g, P0, &[('R', 3)]);
    let offered = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let log = offered.clone();
    let mut cast = false;
    watch(&mut g, P0, move |g, r| {
        if is_priority(r) {
            let go = !cast && g.stack.last().is_some_and(|it| it.controller == P1);
            cast |= go;
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.prompt.contains("choose a new target") {
            log.lock().unwrap().extend(r.choices.clone());
            Answer::Decline
        } else {
            Answer::Pick(0)
        }
    });
    let opts = sim_core::ai::brain::main_options(&mut g, P1, false).unwrap();
    let act = opts.into_iter().find_map(|o| o.act.filter(|_| o.label.contains("-2"))).unwrap();
    sim_core::ai::act::perform(&mut g, P1, &act).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let offered = offered.lock().unwrap().join("; ");
    assert!(offered.contains("Llanowar Elves"), "{offered}");
    assert!(!offered.contains("Zirda"), "{offered}");
}

// ------------------------------------------------------------------ 2. the walk: every card announces, moves, resolves

/// every spell and ability with a target in the card data that the AI or a person can be offered: cast or activated
/// once as announced and once with its target moved by Deflecting Swat; only the target it has as it resolves changes
mod walk {
    use super::*;
    use sim_core::human::{Target, legal};
    use sim_core::state::{DataKey, StackKind};
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    const SET: [&str; 9] = [
        "Llanowar Elves",
        "Grave Titan",
        "Baneslayer Angel",
        "Solemn Simulacrum",
        "Sol Ring",
        "Hedron Archive",
        "Phyrexian Arena",
        "Liliana of the Veil",
        "Command Tower",
    ];

    fn put(g: &mut Game, p: PlayerId, name: &str) -> PermId {
        if name == "Command Tower" {
            let c = take(g, p, name);
            g.add_land(p, c, false)
        } else {
            perm(g, p, name)
        }
    }

    fn setup() -> Game {
        let mut g = table(&["tymna_esior", "seph", "zirda"]);
        g.active = Some(P1);
        g.step = Step::Main1;
        for p in [P0, P1, P2] {
            g.player_mut(p).hand.clear();
        }
        for name in SET {
            put(&mut g, P0, name);
            put(&mut g, P2, name);
            put(&mut g, P1, name);
            if name != "Liliana of the Veil" {
                put(&mut g, P1, name); // (the legend rule)
            }
        }
        sim_core::engine::life::check_state(&mut g).unwrap();
        stack::settle_stack(&mut g).unwrap();
        hand(&mut g, P0, &["Deflecting Swat", "Llanowar Elves"]);
        hand(&mut g, P2, &["Llanowar Elves", "Grave Titan"]);
        pool(&mut g, P0, &[('R', 3)]);
        pool(&mut g, P1, &[('W', 8), ('U', 8), ('B', 8), ('R', 8), ('G', 8), ('C', 10)]);
        g.log = Some(vec![]);
        g
    }

    /// every permanent and player, as text
    #[derive(Clone, Default)]
    struct Snap {
        perms: BTreeMap<u32, (String, String)>,
        players: Vec<[i64; 5]>,
    }

    fn state_of(g: &Game, m: PermId) -> String {
        let x = g.perm(m);
        let mut s = format!(
            "on {} owner {} tap {} plus {} loy {:?} pt {}/{} phased {} marked {:?}",
            x.on_bf,
            x.owner.0,
            x.tapped,
            x.plus,
            x.loyalty,
            if x.on_bf { sim_core::engine::values::epow(g, m) } else { 0 },
            if x.on_bf { sim_core::engine::values::etgh(g, m) } else { 0 },
            x.phased,
            x.data.get(DataKey::Marked).is_some(),
        );
        if x.on_bf {
            for kw in
                ["hexproof", "indestructible", "deathtouch", "first strike", "double strike", "flying", "lifelink"]
            {
                if sim_core::dsl::has_kw(g, m, kw) {
                    s.push_str(" +");
                    s.push_str(kw);
                }
            }
        }
        s
    }

    fn snap(g: &Game) -> Snap {
        let mut s = Snap::default();
        for p in &g.players {
            for &m in p.perms.iter().chain(&p.lands) {
                s.perms.insert(m.0, (g.perm(m).name.to_string(), state_of(g, m)));
            }
            s.players.push([
                p.life as i64,
                p.hand.len() as i64,
                p.gy.len() as i64,
                p.exile.len() as i64,
                p.library.len() as i64,
            ]);
        }
        s
    }

    /// what changed from `a` to the game now: permanent id -> new state ("gone" when it left); new permanents; player deltas
    #[derive(Debug, Default, PartialEq, Clone)]
    struct Diff {
        perms: BTreeMap<u32, String>,
        born: Vec<String>,
        players: Vec<[i64; 5]>,
    }

    fn diff(a: &Snap, g: &Game) -> Diff {
        let b = snap(g);
        let mut d = Diff::default();
        for (&m, (_, before)) in &a.perms {
            let now = b.perms.get(&m).map_or("gone".to_string(), |x| x.1.clone());
            if *before != now {
                d.perms.insert(m, now);
            }
        }
        for (m, (name, st)) in &b.perms {
            if !a.perms.contains_key(m) {
                d.born.push(format!("{name}: {st}"));
            }
        }
        for x in &mut d.born {
            for land in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
                *x = x.replace(&format!("{land}:"), "a basic:");
            }
        }
        d.born.sort();
        d.players = a.players.iter().zip(&b.players).map(|(x, y)| std::array::from_fn(|i| y[i] - x[i])).collect();
        d
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Tg {
        Perm(PermId),
        Player(PlayerId),
    }

    #[derive(Default)]
    struct Rec {
        announced: Option<Tg>,
        moved: Option<Tg>,
        snap: Option<Snap>,
        swat_after_snap: bool,
        unannounced: bool,
        no_news: Option<String>,
        prompts: Vec<Vec<String>>,
        seen_item: bool,
        source: Option<PermId>,
        all: Vec<PermId>,
    }

    /// P0: snapshots the board under P1's item, and (`move_it`) moves its single target with Deflecting Swat
    fn redirector(g: &mut Game, rec: Arc<Mutex<Rec>>, move_it: bool) {
        let mut cast = false;
        let mut asked = 0;
        watch(g, P0, move |g, r| {
            asked += 1;
            assert!(asked < 200, "P0 asked too often: {}", r.prompt);
            let mut rec = rec.lock().unwrap();
            if is_priority(r) {
                let top = g.stack.last().filter(|it| it.controller == P1 && it.kind != StackKind::Trigger);
                let Some(it) = top else { return Answer::Action(json!({"do":"pass"})) };
                rec.seen_item = true;
                let target = match (it.ctx.target, it.ctx.face) {
                    (Some(m), _) => Some(Tg::Perm(m)),
                    (None, Some(q)) => Some(Tg::Player(q)),
                    _ => None,
                };
                let mut distinct: Vec<Tg> =
                    it.ctx.target.into_iter().chain(it.ctx.perms.iter().copied()).map(Tg::Perm).collect();
                let faces = it.ctx.face.into_iter().chain(it.ctx.faces.iter().copied()).map(Tg::Player);
                distinct.extend(faces);
                distinct.dedup();
                let multi =
                    distinct.len() > 1 || it.ctx.slots.iter().filter(|s| s.0.is_some() || s.1.is_some()).count() > 1;
                rec.snap = Some(snap(g));
                rec.source = it.ctx.source;
                let slots = it.ctx.slots.iter().filter_map(|s| s.0);
                rec.all = it.ctx.target.into_iter().chain(it.ctx.perms.iter().copied()).chain(slots).collect();
                rec.swat_after_snap = false;
                // (a mode that targets nothing: announced with none, or one the ability language gives no slot)
                let no_target_mode = it.ctx.modes.is_some()
                    && it.ctx.slots.is_empty()
                    && (it.ctx.announced
                        || it.card.is_some_and(|c| {
                            g.db.get(c).has_dsl()
                                && sim_core::dsl::spell_slots(g, c, it.ctx.modes.as_deref()).is_empty()
                        }));
                if target.is_none()
                    && it.ctx.perms.is_empty()
                    && it.ctx.faces.is_empty()
                    && it.ctx.cards.is_empty()
                    && it.ctx.counter.is_none()
                    && !no_target_mode
                {
                    rec.unannounced = true;
                }
                rec.announced = rec.announced.or(target);
                let Some(t) = target else { return Answer::Action(json!({"do":"pass"})) };
                if move_it && !cast && !multi {
                    cast = true;
                    rec.swat_after_snap = true;
                    return Answer::Action(json!({"do":"cast","card":0}));
                }
                let _ = t;
                return Answer::Action(json!({"do":"pass"}));
            }
            if r.prompt.contains("choose a new target for") {
                let Some(a) = rec.announced else { return Answer::Decline };
                let other = match a {
                    Tg::Perm(m) => {
                        let x = g.perm(m);
                        let want = x.name;
                        let from = x.owner;
                        let twin_owner = if from == P0 {
                            P2
                        } else if from == P2 {
                            P0
                        } else {
                            from
                        };
                        g.player(twin_owner)
                            .perms
                            .iter()
                            .chain(&g.player(twin_owner).lands)
                            .copied()
                            .find(|&n| n != m && g.perm(n).name == want)
                            .map(Tg::Perm)
                    }
                    Tg::Player(q) => Some(Tg::Player(if q == P0 { P2 } else { P0 })),
                };
                let Some(b) = other else { return Answer::Decline };
                let label = legal::describe_target(
                    g,
                    P0,
                    match b {
                        Tg::Perm(m) => Target::Perm(m),
                        Tg::Player(q) => Target::Player(q),
                    },
                );
                return match r.choices.iter().position(|c| *c == label) {
                    Some(i) => {
                        rec.moved = Some(b);
                        Answer::Pick(i)
                    }
                    None => {
                        rec.no_news = Some(format!("{label} not offered in {:?}", r.choices));
                        Answer::Decline
                    }
                };
            }
            // (P0 takes up no offer, "sacrifice a land to copy it?" and the like)
            if r.choices == ["yes", "no"] && r.prompt.contains("sacrifice") {
                Answer::Pick(1)
            } else if r.choices.is_empty() {
                Answer::Yes
            } else {
                Answer::Pick(0)
            }
        });
    }

    enum Act {
        PersonCast,
        PersonUse(usize),
        AiCast(usize),
        AiUse(usize),
    }

    struct Out {
        rec: Rec,
        diff: Option<Diff>,
        offered: bool,
        log: String,
        ai_opts: usize,
    }

    /// one run: `picks` are the answers of the person caster to its own prompts, in order (0 past the end)
    fn run(name: &str, act: &Act, picks: &[usize], move_it: bool) -> Out {
        let mut g = setup();
        let rec = Arc::new(Mutex::new(Rec::default()));
        let mut ai_opts = 0;
        let mut offered = true;
        match act {
            Act::PersonCast | Act::PersonUse(_) => {
                let action = if let Act::PersonUse(_) = act {
                    let m = put(&mut g, P1, name);
                    stack::settle_stack(&mut g).unwrap();
                    match g.player(P1).perms.iter().position(|&x| x == m) {
                        Some(i) => json!({"do":"use","perm":i}),
                        None => match g.player(P1).lands.iter().position(|&x| x == m) {
                            Some(i) => json!({"do":"use","land":i}),
                            None => {
                                return Out {
                                    rec: Rec::default(),
                                    diff: None,
                                    offered: false,
                                    log: String::new(),
                                    ai_opts: 0,
                                };
                            }
                        },
                    }
                } else {
                    hand(&mut g, P1, &[name]);
                    json!({"do":"cast","card":0})
                };
                redirector(&mut g, rec.clone(), move_it);
                let mut done = false;
                let mut n = 0;
                let picks = picks.to_vec();
                let first = match act {
                    Act::PersonUse(k) => Some(*k),
                    _ => None,
                };
                let r2 = rec.clone();
                let mut asked = 0;
                watch(&mut g, P1, move |_, r| {
                    asked += 1;
                    assert!(asked < 200, "P1 asked too often: {} {} {:?}", r.kind, r.prompt, r.choices);
                    if is_priority(r) {
                        let go = !done;
                        done = true;
                        return Answer::Action(if go { action.clone() } else { json!({"do":"pass"}) });
                    }
                    if r.choices.is_empty() {
                        return Answer::Yes;
                    }
                    if r.prompt.contains("(convoke)") {
                        return Answer::Decline;
                    }
                    if r.prompt.contains("which ability") {
                        let k = first.unwrap_or(0);
                        return if k < r.choices.len() {
                            r2.lock().unwrap().prompts.push(r.choices.clone());
                            Answer::Pick(k)
                        } else {
                            Answer::Decline
                        };
                    }
                    let k = picks.get(n).copied().unwrap_or(0).min(r.choices.len() - 1);
                    n += 1;
                    r2.lock().unwrap().prompts.push(r.choices.clone());
                    Answer::Pick(k)
                });
                let _ = sim_core::human::human::human_main(&mut g, P1, false);
            }
            Act::AiCast(_) | Act::AiUse(_) => {
                let (card, m) = if let Act::AiUse(_) = act {
                    let m = put(&mut g, P1, name);
                    stack::settle_stack(&mut g).unwrap();
                    (None, Some(m))
                } else {
                    (Some(hand(&mut g, P1, &[name])[0]), None)
                };
                // the AI pays from lands, not a pool
                g.player_mut(P1).pool = Default::default();
                for land in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
                    for _ in 0..3 {
                        if let Some(c) = g.db.id(land) {
                            g.add_land(P1, c, false);
                        }
                    }
                }
                redirector(&mut g, rec.clone(), move_it);
                let opts = sim_core::ai::brain::main_options(&mut g, P1, false).unwrap_or_default();
                let mine: Vec<_> = opts
                    .into_iter()
                    .filter_map(|o| {
                        let a = o.act?;
                        let s = format!("{a:?}");
                        let hit = match (card, m) {
                            (Some(c), _) => {
                                s.contains(&format!("card: CardId({})", c.0)) || s.contains(&format!("arg: {}", c.0))
                            }
                            (_, Some(m)) => {
                                s.contains(&format!("src: PermId({})", m.0))
                                    || s.contains(&format!("arg: {} ", m.0))
                                    || o.label.contains(name)
                            }
                            _ => false,
                        };
                        hit.then_some(a)
                    })
                    .collect();
                ai_opts = mine.len();
                let k = match act {
                    Act::AiUse(k) | Act::AiCast(k) => *k,
                    _ => 0,
                };
                match (mine.get(k), card) {
                    (Some(a), _) => {
                        let _ = sim_core::ai::act::perform(&mut g, P1, a);
                    }
                    _ => offered = false,
                }
            }
        }
        let _ = stack::settle_stack(&mut g);
        let rec = std::mem::take(&mut *rec.lock().unwrap());
        let mut diff = rec.snap.as_ref().map(|s| diff(s, &g));
        if let Some(d) = diff.as_mut()
            && matches!(act, Act::PersonCast | Act::AiCast(_))
            && !d.players.is_empty()
        {
            let c = g.db.id(name).unwrap();
            d.players[1][2] -= g.player(P1).gy.iter().filter(|&&x| x == c).count() as i64;
            d.players[1][3] -= g.player(P1).exile.iter().filter(|&&x| x == c).count() as i64;
        }
        let log = g.log.as_ref().map(|l| l.join("\n")).unwrap_or_default();
        Out { rec, diff, offered, log, ai_opts }
    }

    /// the control run's changes with the announced target and the new one swapped
    fn swapped(d: &Diff, a: Tg, b: Tg, owners: (u8, u8)) -> Diff {
        let mut s = d.clone();
        match (a, b) {
            (Tg::Perm(x), Tg::Perm(y)) => {
                let (vx, vy) = (d.perms.get(&x.0).cloned(), d.perms.get(&y.0).cloned());
                s.perms.remove(&x.0);
                s.perms.remove(&y.0);
                let o = |v: String, from: u8, to: u8| v.replace(&format!("owner {from}"), &format!("owner {to}"));
                let (ox, oy) = owners;
                if let Some(v) = vx {
                    s.perms.insert(y.0, o(v, ox, oy));
                }
                if let Some(v) = vy {
                    s.perms.insert(x.0, o(v, oy, ox));
                }
            }
            (Tg::Player(x), Tg::Player(y)) => s.players.swap(x.0 as usize, y.0 as usize),
            _ => {}
        }
        s
    }

    /// (owner P0 <-> P2) in a diff: the twins' owners differ
    fn twin_owners(mut d: Diff) -> Diff {
        d.players.swap(0, 2);
        let f = |s: &str| s.replace("owner 0", "owner X").replace("owner 2", "owner 0").replace("owner X", "owner 2");
        for v in d.perms.values_mut() {
            *v = f(v);
        }
        for v in &mut d.born {
            *v = f(v);
        }
        d.born.sort();
        d
    }

    fn check(name: &str, act: &Act, picks: &[usize], how: &str) -> (Option<String>, Vec<Vec<String>>, bool, usize) {
        let one = run(name, act, picks, false);
        let prompts = one.rec.prompts.clone();
        let tag = format!("{name} [{how} {picks:?}]");
        let n = one.ai_opts;
        let offered = one.offered && one.rec.seen_item;
        let Some(d1) = one.diff.clone() else { return (None, prompts, offered, n) };
        let Some(a) = one.rec.announced else {
            let targets = one.rec.unannounced && !d1.perms.is_empty();
            let names: Vec<String> = d1
                .perms
                .keys()
                .map(|m| one.rec.snap.as_ref().and_then(|s| s.perms.get(m)).map_or("?".into(), |x| x.0.clone()))
                .collect();
            return (targets.then(|| format!("UNANNOUNCED {tag}: {names:?}")), prompts, offered, n);
        };
        // unmoved: of the permanents, only the announced target (and the ability's own source) may have changed
        let others = matches!(a, Tg::Perm(_))
            && d1.perms.keys().any(|&m| !one.rec.all.contains(&PermId(m)) && one.rec.source != Some(PermId(m)));
        if others {
            let names: Vec<String> = d1
                .perms
                .keys()
                .filter(|&&m| !one.rec.all.contains(&PermId(m)))
                .map(|m| one.rec.snap.as_ref().and_then(|s| s.perms.get(m)).map_or("?".into(), |x| x.0.clone()))
                .collect();
            return (Some(format!("OTHERS {tag}: {names:?} {:?}", d1.players)), prompts, offered, n);
        }
        let two = run(name, act, picks, true);
        if let Some(e) = two.rec.no_news {
            return (Some(format!("NONEWS {tag}: announced {a:?}: {e}")), prompts, offered, n);
        }
        let (Some(b), Some(mut d2)) = (two.rec.moved, two.diff) else { return (None, prompts, offered, n) };
        if two.rec.swat_after_snap {
            // Swat left P0's hand for the graveyard after the snapshot
            d2.players[0][1] += 1;
            d2.players[0][2] -= 1;
        }
        // (an announced target that paid a cost is gone before anyone can move it; a player's own spell at themselves
        // cannot be compared by swapping the players)
        let base = two.rec.snap.clone().unwrap_or_default();
        let owner_of = |t: Tg| match t {
            Tg::Perm(m) => base.perms.get(&m.0).map(|x| {
                if x.1.contains("owner 0") {
                    0
                } else if x.1.contains("owner 2") {
                    2
                } else {
                    1
                }
            }),
            Tg::Player(q) => Some(q.0),
        };
        let (Some(oa), Some(ob)) = (owner_of(a), owner_of(b)) else { return (None, prompts, offered, n) };
        if a == Tg::Player(P1) {
            return (None, prompts, offered, n);
        }
        // a player: what is theirs (they choose what goes: a person and an AI need not choose alike)
        if let (Tg::Player(x), Tg::Player(y)) = (a, b) {
            let of = |d: &Diff, q: u8| {
                let row = d.players.get(q as usize).is_some_and(|r| r.iter().any(|&v| v != 0));
                let perm = d.perms.keys().any(|m| owner_of(Tg::Perm(PermId(*m))) == Some(q));
                row || perm || d.born.iter().any(|t| t.contains(&format!("owner {q}")))
            };
            let bad = of(&d1, x.0) && (of(&d2, x.0) || !of(&d2, y.0));
            let l: Vec<&str> = two.log.lines().rev().take(4).collect();
            return (bad.then(|| format!("MOVED {tag}: P{} -> P{}: {d2:?}\n   {l:?}", x.0, y.0)), prompts, offered, n);
        }
        let mut want = swapped(&d1, a, b, (oa, ob));
        let cross = matches!((a, b), (Tg::Perm(x), Tg::Perm(y)) if x != y);
        // what the target's owner is given (a search, a token) goes to the new target's owner
        let mut theirs = want.clone();
        if oa != ob && !theirs.players.is_empty() {
            theirs.players.swap(oa as usize, ob as usize);
            let (x, y) = (format!("owner {oa}"), format!("owner {ob}"));
            for v in &mut theirs.born {
                *v = v.replace(&x, "owner X").replace(&y, &x).replace("owner X", &y);
            }
            theirs.born.sort();
        }
        if d2 == theirs {
            want = theirs;
        }
        if d2 != want && cross {
            want = twin_owners(want);
        }
        if d2 != want {
            let l: Vec<&str> = two.log.lines().rev().take(4).collect();
            let base = &two.rec.snap;
            let nm =
                |m: u32| base.as_ref().and_then(|s| s.perms.get(&m)).map_or("?".into(), |x| format!("{}#{m}", x.0));
            let mut what = vec![];
            let keys: std::collections::BTreeSet<u32> = want.perms.keys().chain(d2.perms.keys()).copied().collect();
            for k in keys {
                if want.perms.get(&k) != d2.perms.get(&k) {
                    what.push(format!("{}: want {:?} got {:?}", nm(k), want.perms.get(&k), d2.perms.get(&k)));
                }
            }
            if want.born != d2.born {
                what.push(format!("born want {:?} got {:?}", want.born, d2.born));
            }
            if want.players != d2.players {
                what.push(format!("players want {:?} got {:?}", want.players, d2.players));
            }
            let t = |t: Tg| match t {
                Tg::Perm(m) => nm(m.0),
                Tg::Player(q) => format!("P{}", q.0),
            };
            return (Some(format!("MOVED {tag}: {} -> {}\n   {what:?}\n   {l:?}", t(a), t(b))), prompts, offered, n);
        }
        (None, prompts, offered, n)
    }

    fn variants(name: &str, act: &Act, how: &str, out: &mut Vec<String>, offered_any: &mut bool) -> usize {
        let (bad, prompts, offered, n) = check(name, act, &[], how);
        *offered_any |= offered;
        out.extend(bad);
        let mut seen = 0;
        let skip = usize::from(matches!(act, Act::PersonUse(_)));
        for (i, choices) in prompts.iter().skip(skip).take(3).enumerate() {
            let mut labels: Vec<&String> = vec![];
            for (k, c) in choices.iter().enumerate() {
                if labels.contains(&c) {
                    continue;
                }
                labels.push(c);
                if k == 0 || seen >= 24 {
                    continue;
                }
                seen += 1;
                let mut picks = vec![0; i];
                picks.push(k);
                let (bad, _, off, _) = check(name, act, &picks, how);
                *offered_any |= off;
                out.extend(bad);
            }
        }
        n
    }

    /// (finding, card, why it is not a fault)
    const EXCEPT: &[(&str, &str, &str)] = &[
        ("MOVED", "Baleful Mastery", "the opponent who draws was named with the cost, before the target moved"),
        ("MOVED", "Bribery", "the two libraries hold different creatures"),
        (
            "MOVED",
            "Ioreth of the Healing House",
            "the AI untaps a tapped land and the one it is moved to is untapped already (fix_counters10 moves it to a \
             tapped one)",
        ),
        ("MOVED", "Embercleave", "its enters trigger had it on the creature the equip is moved to"),
        ("MOVED", "Hammer of Nazahn", "its enters trigger had it on the creature the equip is moved to"),
        ("MOVED", "Magitek Scythe", "its enters trigger had it on the creature the equip is moved to"),
        ("MOVED", "Squire's Lightblade", "its enters trigger had it on the creature the equip is moved to"),
        ("NONEWS", "Pia Nalaar", "the walk's twin of the Thopter is a Zombie token, not an artifact creature"),
        ("NONEWS", "The Theorist, Jace Beleren", "one target of each opponent: the twin's owner has one already"),
        (
            "NONEWS",
            "Dismantling Wave",
            "each target is one player's (\"that player controls\"): another's is not offered",
        ),
        ("OTHERS", "Black Panther, Wakandan King", "lands are tapped for the cost"),
        ("OTHERS", "Blastfire Bolt", "destroys the Equipment on the creature too"),
        ("OTHERS", "Carnivorous Canopy", "proliferates"),
        ("OTHERS", "Chandra's Ignition", "the target deals damage to every other creature and each opponent"),
        ("OTHERS", "Chain of Vapor", "the controller may sacrifice a land to copy it"),
        ("OTHERS", "Crackle with Power", "lethal damage to a player: their permanents leave with them"),
        ("OTHERS", "Cryptic Command", "the other mode taps creatures"),
        ("OTHERS", "Drown in Ichor", "proliferates"),
        ("OTHERS", "Emiel the Blessed", "lands are tapped for the cost"),
        ("OTHERS", "Fiery Confluence", "the other modes damage creatures"),
        ("OTHERS", "Methods of the Mighty", "the other modes"),
        ("OTHERS", "Nibelheim Aflame", "the target deals damage to every other creature"),
        ("OTHERS", "Pyrokinesis", "damage divided among several creatures"),
        ("OTHERS", "Snap", "untaps two lands"),
        ("OTHERS", "Teferi, Who Slows the Sunset", "untaps and taps several permanents"),
        ("OTHERS", "The Theorist, Jace Beleren", "one target of each opponent"),
        ("OTHERS", "Twisted Fates", "counters on a player's creatures too"),
        ("OTHERS", "Wear // Tear", "a land is tapped for the fused half"),
        ("OTHERS", "Batterskull", "equip takes it off its Germ"),
        ("OTHERS", "Dragoon's Lance", "equip takes it off its token"),
        ("OTHERS", "Kaldra Compleat", "equip takes it off its Germ"),
        ("OTHERS", "Samurai's Katana", "equip takes it off its token"),
        ("OTHERS", "White Mage's Staff", "equip takes it off its token"),
        ("OTHERS", "Embercleave", "equip takes it off the creature that had it"),
        ("OTHERS", "Hammer of Nazahn", "equip takes it off the creature that had it"),
        ("OTHERS", "Magitek Scythe", "equip takes it off the creature that had it"),
        ("OTHERS", "Squire's Lightblade", "equip takes it off the creature that had it"),
        ("UNANNOUNCED", "Cyclonic Rift", "the overloaded cast, which has no target"),
        ("UNANNOUNCED", "Dismantling Wave", "cycled: \"destroy all artifacts and enchantments\", which has no target"),
        ("UNANNOUNCED", "Vandalblast", "the overloaded cast, which has no target"),
        ("UNANNOUNCED", "Winds of Abandon", "the overloaded cast, which has no target"),
    ];

    /// all the runs of one card
    fn card(name: &str, land: bool, perm_card: bool) -> Vec<String> {
        let mut out = vec![];
        let mut any = false;
        if !land {
            variants(name, &Act::PersonCast, "person cast", &mut out, &mut any);
            let n = variants(name, &Act::AiCast(0), "ai cast", &mut out, &mut any);
            for k in 1..n.min(6) {
                variants(name, &Act::AiCast(k), &format!("ai cast {k}"), &mut out, &mut any);
            }
        }
        if perm_card {
            for k in 0..5 {
                let before = out.len();
                let mut a = false;
                variants(name, &Act::PersonUse(k), &format!("person use {k}"), &mut out, &mut a);
                if !a && out.len() == before {
                    break;
                }
            }
            for k in 0..5 {
                let n = variants(name, &Act::AiUse(k), &format!("ai use {k}"), &mut out, &mut any);
                if k + 1 >= n {
                    break;
                }
            }
        }
        out
    }

    /// activations the walk finds with no target on their item: (card, who and which use, why). The first part targets
    /// nothing in that use; the second is known open, on the coordinator's list (Heliod, Sun-Crowned is in the pool's t5
    /// Zur deck). A fixed one leaves this list
    const UNANNOUNCED: &[(&str, &str, &str)] = &[
        ("Blightspeaker", "ai use 1", "the Rebel search"),
        ("Cankerbloom", "person use 0", "proliferate"),
        ("Contagion Engine", "ai use 0", "proliferate"),
        ("Contagion Engine", "person use 0", "proliferate"),
        ("Elspeth, Storm Slayer", "ai use 1", "a counter on each creature"),
        ("Ezuri, Renegade Leader", "person use 0", "Elves get +3/+3"),
        ("Gideon of the Trials", "ai use 1", "Gideon becomes a creature"),
        ("Gideon of the Trials", "person use 1", "Gideon becomes a creature"),
        ("Ichormoon Gauntlet", "ai use 0", "proliferate"),
        ("Ichormoon Gauntlet", "person use 0", "proliferate"),
        ("Inferno Titan", "ai use 0", "its own +1/+0"),
        ("Inferno Titan", "person use 0", "its own +1/+0"),
        ("Kaito, Bane of Nightmares", "ai use 0", "the Ninja emblem"),
        ("Kaito, Bane of Nightmares", "person use 0", "the Ninja emblem"),
        ("Kyodai, Soul of Kamigawa", "ai use 0", "its own +5/+5"),
        ("Kyodai, Soul of Kamigawa", "person use 0", "its own +5/+5"),
        ("Nicol Bolas, the Ravager", "ai use 0", "transforms itself"),
        ("Nicol Bolas, the Ravager", "person use 0", "transforms itself"),
        ("Oblivion Stone", "person use 1", "destroys every nonland permanent without a fate counter"),
        ("Paladin Class", "ai use 0", "gains a level"),
        ("Paladin Class", "person use 0", "gains a level"),
        ("Scourge of Valkas", "ai use 0", "its own +1/+0"),
        ("Scourge of Valkas", "person use 0", "its own +1/+0"),
        ("Staff of Compleation", "ai use 0", "proliferate"),
        ("Staff of Compleation", "person use 0", "proliferate"),
        ("Staff of Domination", "person use 0", "untaps itself"),
        ("Teferi, Hero of Dominaria", "ai use 0", "draw, lands untap later"),
        ("Teferi, Hero of Dominaria", "person use 0", "draw, lands untap later"),
        ("The Eternal Wanderer", "person use 2", "each player chooses a creature to keep"),
        ("Vito, Thorn of the Dusk Rose", "ai use 0", "your creatures gain lifelink"),
        ("Vito, Thorn of the Dusk Rose", "person use 0", "your creatures gain lifelink"),
        ("Vraska, Betrayal's Sting", "ai use 0", "proliferate"),
        ("Vraska, Betrayal's Sting", "person use 0", "proliferate"),
        ("Vraska, Golgari Queen", "ai use 0", "sacrifice and draw"),
        ("Vraska, Golgari Queen", "person use 0", "sacrifice and draw"),
        // known open
        ("Ajani, Sleeper Agent", "ai use 1", "open: the target is not on the item"),
        ("Ajani, Sleeper Agent", "person use 1", "open: the target is not on the item"),
        ("Calix, Destiny's Hand", "ai use 1", "open: the target is not on the item"),
        ("Calix, Destiny's Hand", "person use 1", "open: the target is not on the item"),
        ("Dakkon, Shadow Slayer", "ai use 1", "open: the target is not on the item"),
        ("Dakkon, Shadow Slayer", "person use 1", "open: the target is not on the item"),
        ("Freyalise, Llanowar's Fury", "ai use 1", "open: the target is not on the item"),
        ("Freyalise, Llanowar's Fury", "person use 1", "open: the target is not on the item"),
        ("Garruk Wildspeaker", "ai use 0", "open: the target is not on the item"),
        ("Garruk Wildspeaker", "person use 0", "open: the target is not on the item"),
        ("Grist, the Hunger Tide", "ai use 1", "open: the reflexive trigger is no item of its own"),
        ("Grist, the Hunger Tide", "person use 1", "open: the reflexive trigger is no item of its own"),
        ("Heliod, Sun-Crowned", "ai use 0", "open: the target is not on the item"),
        ("High Noon", "ai use 0", "open: the target is not on the item"),
        ("High Noon", "person use 0", "open: the target is not on the item"),
        ("Jace, the Mind Sculptor", "ai use 2", "open: the target is not on the item"),
        ("Jace, the Mind Sculptor", "person use 2", "open: the target is not on the item"),
        ("Kaito, Bane of Nightmares", "ai use 2", "open: the target is not on the item"),
        ("Kaito, Bane of Nightmares", "person use 2", "open: the target is not on the item"),
        ("Kaya, Geist Hunter", "ai use 0", "open: the target is not on the item"),
        ("Kaya, Geist Hunter", "person use 0", "open: the target is not on the item"),
        ("Nissa of Shadowed Boughs", "ai use 0", "open: the target is not on the item"),
        ("Nissa of Shadowed Boughs", "person use 0", "open: the target is not on the item"),
        ("Oko, Thief of Crowns", "ai use 1", "open: the target is not on the item"),
        ("Oko, Thief of Crowns", "person use 1", "open: the target is not on the item"),
        ("Tamiyo, Field Researcher", "ai use 1", "open: the target is not on the item"),
        ("Tamiyo, Field Researcher", "person use 1", "open: the target is not on the item"),
        ("Teferi, Hero of Dominaria", "ai use 1", "open: the target is not on the item"),
        ("Teferi, Hero of Dominaria", "person use 1", "open: the target is not on the item"),
        ("The Aetherspark", "ai use 0", "open: the target is not on the item"),
        ("The Aetherspark", "person use 0", "open: the target is not on the item"),
        ("The Wandering Emperor", "ai use 0", "open: the target is not on the item"),
        ("Tyvar Kell", "ai use 0", "open: the target is not on the item"),
        ("Tyvar Kell", "person use 0", "open: the target is not on the item"),
        ("Vraska, Golgari Queen", "ai use 1", "open: the target is not on the item"),
        ("Vraska, Golgari Queen", "person use 1", "open: the target is not on the item"),
        ("Wrenn and Six", "ai use 1", "open: the target is not on the item"),
    ];

    #[test]
    fn every_card_acts_on_the_target_it_has_as_it_resolves() {
        let db = sim_core::testkit::db();
        let read = |f: &str| -> Value {
            serde_json::from_str(&std::fs::read_to_string(sim_core::testkit::data_dir().join(f)).unwrap()).unwrap()
        };
        let all = read("cards.json");
        let oracle = read("scryfall_cache.json");
        let names: Vec<String> =
            all["cards"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap().to_string()).collect();
        let targets = |n: &str| {
            let n = n.to_lowercase();
            let e = &oracle[n.as_str()];
            e.to_string().to_lowercase().contains("target")
        };
        let mut bad = vec![];
        let mut unannounced = std::collections::BTreeSet::new();
        let mut walked = 0;
        for name in names.iter().filter(|n| !SET.contains(&n.as_str())) {
            let Some(id) = db.id(name) else { continue };
            let d = db.get(id);
            let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| card(name, d.land, d.perm)));
            walked += 1;
            let Ok(found) = found else {
                bad.push(format!("PANIC {name}"));
                continue;
            };
            for line in found {
                let kind = line.split(' ').next().unwrap_or_default();
                let spell = d.instant || d.sorcery;
                // a permanent spell's enters triggers choose their targets as they resolve: a branch of their own
                if !d.land && !spell && line.contains("cast ") && matches!(kind, "OTHERS" | "UNANNOUNCED") {
                    continue;
                }
                // a card that never says "target" has nothing to move (an ability or a spell: both are listed)
                if kind == "UNANNOUNCED" && !targets(name) {
                    continue;
                }
                let listed = UNANNOUNCED
                    .iter()
                    .find(|e| kind == "UNANNOUNCED" && e.0 == name && line.contains(&format!("[{} ", e.1)));
                if let Some(e) = listed {
                    unannounced.insert((e.0, e.1));
                } else if !EXCEPT.iter().any(|e| e.0 == kind && e.1 == name) {
                    bad.push(line);
                }
            }
        }
        assert!(walked > 3000, "{walked}");
        let stale = UNANNOUNCED.iter().filter(|e| !unannounced.contains(&(e.0, e.1)));
        bad.extend(stale.map(|e| format!("STALE {} [{}]: no longer found", e.0, e.1)));
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}

/// an item knows all its targets: the second target's controller is affected too, so may answer it
#[test]
fn every_targeted_players_share_of_a_spell_is_counted() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    let archive = perm(&mut g, P2, "Wurmcoil Engine");
    let vault = perm(&mut g, P2, "Solemn Simulacrum");
    let c = g.db.id("Return to Dust").unwrap();
    let two = sim_core::state::Ctx { target: Some(ring), perms: vec![archive], ..Default::default() };
    let aff = cast::spell_imp(&g, P1, c, &two).1;
    let players: Vec<PlayerId> = aff.iter().map(|x| x.0).collect();
    assert_eq!(players, [P0, P2], "{aff:?}");
    let same = sim_core::state::Ctx { target: Some(archive), perms: vec![archive, vault], ..Default::default() };
    let aff = cast::spell_imp(&g, P1, c, &same).1;
    let alone = cast::spell_imp(&g, P1, c, &at(archive)).1;
    assert_eq!(aff.len(), 1, "{aff:?}");
    assert!(aff[0].1 > alone[0].1, "two permanents of one player weigh more, each once: {aff:?} {alone:?}");
}

/// "destroy all artifacts": the artifact lands go too, under Nevinyrral's Disk, Pernicious Deed and Cleansing Nova, and
/// so does Urza's Saga, a land that is an enchantment
#[test]
fn a_mass_effect_that_names_artifacts_takes_the_artifact_lands() {
    let mut bad = vec![];
    for name in ["Nevinyrral's Disk", "Pernicious Deed", "Cleansing Nova"] {
        let mut g = game();
        lands(&mut g, P0, "Great Furnace", 1, false);
        lands(&mut g, P0, "Urza's Saga", 1, false);
        lands(&mut g, P0, "Mountain", 1, false);
        for n in ["Rhystic Study", "Grave Titan", "Wurmcoil Engine", "Blightsteel Colossus"] {
            perm(&mut g, P0, n);
        }
        match name {
            "Nevinyrral's Disk" => {
                sim_core::impls::karn_cards::run(&mut g, P1, sim_core::impls::karn_cards::Wipe::Disk, None).unwrap()
            }
            "Pernicious Deed" => {
                perm(&mut g, P1, name);
                lands(&mut g, P1, "Swamp", 8, false);
                let opts = sim_core::ai::brain::main_options(&mut g, P1, false).unwrap();
                let act = opts.into_iter().find_map(|o| o.act.filter(|_| o.label.contains(name))).unwrap();
                sim_core::ai::act::perform(&mut g, P1, &act).unwrap();
                stack::settle_stack(&mut g).unwrap();
            }
            _ => {
                lands(&mut g, P1, "Plains", 5, false);
                hand(&mut g, P1, &[name]);
                pool(&mut g, P1, &[('W', 5)]);
                casts_choosing(&mut g, P1, vec!["artifact"]);
                stack::settle_stack(&mut g).unwrap(); // (under Rhystic Study's trigger)
            }
        }
        let left: Vec<&str> = g.player(P0).lands.iter().map(|&l| g.perm(l).name).collect();
        let study = g.player(P0).perms.iter().any(|&m| g.perm(m).name == "Rhystic Study");
        if left != ["Mountain"] || study {
            bad.push(format!("{name}: {left:?} study {study} {}", logged(&g)));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// "destroy all other permanents except for lands and tokens": no land, no token, not Elspeth
#[test]
fn elspeth_tirels_ultimate_leaves_lands_and_tokens() {
    let mut g = game();
    let e = perm(&mut g, P0, "Elspeth Tirel");
    g.perm_mut(e).loyalty = Some(6);
    lands(&mut g, P1, "Seat of the Synod", 1, false);
    lands(&mut g, P1, "Urza's Saga", 1, false);
    lands(&mut g, P1, "Island", 1, false);
    for n in ["Grave Titan", "Sol Ring", "Rhystic Study"] {
        perm(&mut g, P1, n);
    }
    let tokens = g.player(P1).perms.iter().filter(|&&m| g.perm(m).token).count();
    let idx = g.db.get(g.perm(e).card()).abilities.len() - 1;
    assert!(sim_core::dsl::use_loyalty(&mut g, P0, e, idx as u16).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(e).on_bf, "other");
    assert_eq!(g.player(P1).lands.len(), 3, "lands: {}", logged(&g));
    assert!(tokens > 0 && g.player(P1).perms.len() == tokens, "{} {}", g.player(P1).perms.len(), logged(&g));
    assert!(g.player(P1).perms.iter().all(|&m| g.perm(m).token), "tokens only: {}", logged(&g));
}
