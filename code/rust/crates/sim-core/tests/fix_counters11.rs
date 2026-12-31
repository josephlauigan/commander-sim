//! Round 9 repairs of the counterspell branch: what the review of round 8 found, and three things round 8's own tests
//! did not catch (targets rechecked as an ability resolves, a state check after an AI action, a shield used once).
mod play_common;

use play_common::*;
use sim_core::engine::{cast, life, stack, zones};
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
/// P1 (a person) uses the ability of m with `rings` Rings of Brighthearth; each time a copy is asked for a new target
/// it answers `copy` (None: keep the original's)
fn copied_ability(
    g: &mut Game,
    m: PermId,
    word: &'static str,
    target: &'static str,
    ask: &'static str,
    rings: usize,
    copy: Option<&'static str>,
) {
    for _ in 0..rings {
        perm(g, P1, "Rings of Brighthearth");
    }
    pool(g, P1, &[('C', 2 * rings as u32)]);
    let i = g.player(P1).perms.iter().position(|&x| x == m).unwrap();
    let (mut done, mut aimed) = (false, false);
    watch(g, P1, move |_, r| {
        if priority(r) {
            let go = !done;
            done = true;
            return Answer::Action(if go { json!({"do":"use","perm":i}) } else { json!({"do":"pass"}) });
        }
        if r.prompt.contains(ask) {
            if aimed {
                return match copy {
                    Some(c) => choice(r, c).unwrap_or_else(|| panic!("{c}: {r:?}")),
                    None => Answer::Decline,
                };
            }
            aimed = true;
            return choice(r, target).unwrap_or_else(|| panic!("{target}: {r:?}"));
        }
        if r.choices.is_empty() { Answer::Yes } else { choice(r, word).unwrap_or(Answer::Pick(0)) }
    });
    sim_core::human::human::human_main(g, P1, false).unwrap();
}
fn in_lands(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.player(p).lands.contains(&m)
}
fn land(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let c = g.db.id(name).unwrap();
    g.add_land(p, c, false)
}
fn shielded(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    let turn = Val::Stamp(g.turn_stamp());
    g.perm_mut(m).data.set(DataKey::RegenShield, turn);
    m
}

// ------------------------------------------------------------------ 1. Faith & Grief with no target
#[test]
fn a_person_may_choose_no_card_for_faith_and_grief_with_cards_in_the_graveyard() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Ishgard, the Holy See // Faith & Grief"])[0];
    let ring = g.db.id("Sol Ring").unwrap();
    g.player_mut(P1).gy.push(ring);
    mana(&mut g, P1);
    person(&mut g, P1, &["no card"]);
    let why = sim_core::human::cards::cast_from_hand(&mut g, P1, c).unwrap();
    assert!(why.is_none(), "{why:?} {}", log(&g));
    assert!(g.player(P1).gy.contains(&ring), "none was chosen: {}", log(&g));
    // (the engine holds an adventurer's own card in hand, marked as done with its adventure)
    assert!(g.player(P1).adv_done.contains(&c) && !g.player(P1).gy.contains(&c), "on its adventure: {}", log(&g));
}

#[test]
fn faith_and_grief_can_still_be_cancelled() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Ishgard, the Holy See // Faith & Grief"])[0];
    let ring = g.db.id("Sol Ring").unwrap();
    g.player_mut(P1).gy.push(ring);
    mana(&mut g, P1);
    watch(&mut g, P1, move |_, r| {
        if priority(r) {
            return Answer::Action(json!({"do":"pass"}));
        }
        if r.prompt.contains("return which card") {
            return Answer::Decline;
        }
        choice(r, "Faith & Grief").unwrap_or(Answer::Pick(0))
    });
    let why = sim_core::human::cards::cast_from_hand(&mut g, P1, c).unwrap();
    assert!(why.is_none(), "{why:?} {}", log(&g));
    assert!(g.player(P1).hand.contains(&c), "cancelled: {}", log(&g));
}

// ------------------------------------------------------------------ 2. Armies and until-end-of-turn shrinks
#[test]
fn an_army_shrunk_to_nothing_until_end_of_turn_dies() {
    let mut g = game();
    zones::amass(&mut g, P0, 2).unwrap();
    let army = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).army).unwrap();
    g.perm_mut(army).eot_pt = (-1, -1);
    life::check_state(&mut g).unwrap();
    assert!(g.perm(army).on_bf, "a 2/2 Army with -1/-1 lives");
    g.perm_mut(army).eot_pt = (-3, -3);
    life::check_state(&mut g).unwrap();
    assert!(!g.perm(army).on_bf, "a 2/2 Army with -3/-3 dies: {}", log(&g));
}

// ------------------------------------------------------------------ 3. targets rechecked as an ability resolves
/// P1's The Wandering Emperor +1 ("put a +1/+1 counter on up to one target creature. It gains first strike") on
/// P0's Serra Angel, and P0 answers it (`answer`) or not
fn emperor_at_an_angel(answer: bool) -> (Game, PermId) {
    let mut g = game();
    let emperor = perm(&mut g, P1, "The Wandering Emperor");
    let angel = perm(&mut g, P0, "Serra Angel");
    if answer {
        hand(&mut g, P0, &["Heroic Intervention"]);
        pool(&mut g, P0, &[('G', 2)]);
        let mut done = false;
        watch(&mut g, P0, move |g, r| {
            if priority(r) {
                let go = !done && !g.stack.is_empty();
                done |= go;
                return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
            }
            Answer::Pick(0)
        });
    }
    let i = g.player(P1).perms.iter().position(|&x| x == emperor).unwrap();
    let mut done = false;
    watch(&mut g, P1, move |_, r| {
        if priority(r) {
            let go = !done;
            done = true;
            return Answer::Action(if go { json!({"do":"use","perm":i}) } else { json!({"do":"pass"}) });
        }
        choice(r, "Serra Angel").or_else(|| choice(r, "+1")).unwrap_or(Answer::Pick(0))
    });
    sim_core::human::human::human_main(&mut g, P1, false).unwrap();
    (g, angel)
}

#[test]
fn an_abilitys_target_is_checked_again_as_it_resolves() {
    let (g, angel) = emperor_at_an_angel(false);
    assert_eq!(g.perm(angel).plus, 1, "{}", log(&g));
    let (g, angel) = emperor_at_an_angel(true);
    assert!(log(&g).contains("Heroic Intervention"), "{}", log(&g));
    assert_eq!(g.perm(angel).plus, 0, "hexproof by then: {}", log(&g));
}

#[test]
fn a_copy_with_no_target_left_does_nothing() {
    // Teferi, Time Raveler -3: "return up to one target ... Draw a card." With its one target gone, a copy or the
    // ability itself does not resolve, so it draws nothing
    let mut g = game();
    let teferi = perm(&mut g, P1, "Teferi, Time Raveler");
    perm(&mut g, P0, "Sol Ring");
    let ring = g.db.id("Sol Ring").unwrap();
    copied_ability(&mut g, teferi, "-3", "Sol Ring", "return which artifact", 2, None);
    assert!(g.player(P0).hand.contains(&ring), "{}", log(&g));
    assert_eq!(g.player(P1).hand.len(), 1, "one card drawn, by the one copy that had its target: {}", log(&g));
}

#[test]
fn a_copy_that_chooses_a_new_target_acts_on_it() {
    let mut g = game();
    let teferi = perm(&mut g, P1, "Teferi, Time Raveler");
    let a = perm(&mut g, P0, "Sol Ring");
    let b = perm(&mut g, P0, "Mana Vault");
    copied_ability(&mut g, teferi, "-3", "Sol Ring", "return which artifact", 1, Some("Mana Vault"));
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf, "{}", log(&g));
    assert_eq!(g.player(P1).hand.len(), 2, "{}", log(&g));
}

// ------------------------------------------------------------------ a state check after an AI action
fn lose_all(g: &mut Game, _: PlayerId, _: i64) -> sim_core::flow::Res<bool> {
    g.player_mut(P0).life = 0;
    Ok(true)
}

#[test]
fn state_based_actions_follow_an_ai_action() {
    let mut g = game();
    sim_core::ai::act::perform(&mut g, P1, &Action::Plan { f: lose_all, arg: 0 }).unwrap();
    assert!(!g.player(P0).alive, "a player with no life has lost before anything more is done");
}

// ------------------------------------------------------------------ 5. a land is a permanent
#[test]
fn removal_that_takes_a_land_away_takes_it_off_the_battlefield() {
    // destroy, exile, bounce, tuck
    for name in ["Vindicate", "Assassin's Trophy", "Consign to Dream", "Chaos Warp"] {
        let mut g = game();
        let m = land(&mut g, P0, "Command Tower");
        let c = hand(&mut g, P1, &[name])[0];
        cast::cast_card(&mut g, P1, c, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(!in_lands(&g, P0, m) && !g.perm(m).on_bf, "{name}: {}", log(&g));
    }
}

#[test]
fn an_exiled_land_returns_once() {
    // Venser +2: "exile target permanent you own", back at the next end step
    let mut g = game();
    let venser = perm(&mut g, P1, "Venser, the Sojourner");
    let m = land(&mut g, P1, "Command Tower");
    let i = g.player(P1).perms.iter().position(|&x| x == venser).unwrap();
    let mut done = false;
    watch(&mut g, P1, move |_, r| {
        if priority(r) {
            let go = !done;
            done = true;
            return Answer::Action(if go { json!({"do":"use","perm":i}) } else { json!({"do":"pass"}) });
        }
        choice(r, "Command Tower").or_else(|| choice(r, "+2")).unwrap_or(Answer::Pick(0))
    });
    sim_core::human::human::human_main(&mut g, P1, false).unwrap();
    assert!(!in_lands(&g, P1, m), "exiled, not still among the lands: {}", log(&g));
}

#[test]
fn an_ai_never_aims_at_a_basic_land_while_a_nonland_permanent_is_legal() {
    for seed in 0..40 {
        let mut g = game();
        g.rng = sim_core::rng::Rng::from_u64(seed);
        let basic = land(&mut g, P0, "Forest");
        let weak = perm(&mut g, P2, "Welding Jar");
        lands(&mut g, P1, "Command Tower", 4, false);
        let c = hand(&mut g, P1, &["Vindicate"])[0];
        let tg = sim_core::engine::removal::legal_targets(&g, P1, "destroy", "p", false, Some(c));
        assert!(tg.contains(&basic) && tg.contains(&weak));
        sim_core::ai::brain::cast_removal(&mut g, P1, c, &tg, 0, None).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(g.perm(basic).on_bf, "seed {seed}: {}", log(&g));
    }
}

#[test]
fn an_ai_aims_at_a_land_only_when_it_is_worth_about_the_best_target() {
    for seed in 0..40 {
        let mut g = game();
        g.rng = sim_core::rng::Rng::from_u64(seed);
        let poor = land(&mut g, P0, "Command Tower");
        let big = perm(&mut g, P2, "Serra Angel");
        lands(&mut g, P1, "Command Tower", 4, false);
        let c = hand(&mut g, P1, &["Vindicate"])[0];
        sim_core::ai::brain::cast_removal(&mut g, P1, c, &[poor, big], 0, None).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(g.perm(poor).on_bf, "seed {seed}: {}", log(&g));
    }
}

#[test]
fn an_ai_prefers_a_nonland_permanent_to_an_equal_basic_land() {
    let mut g = game();
    let basic = land(&mut g, P0, "Forest");
    let other = perm(&mut g, P2, "Welding Jar");
    assert_eq!(sim_core::engine::values::pval(&g, basic), sim_core::engine::values::pval(&g, other), "equal values");
    let tg = sim_core::engine::removal::legal_targets(&g, P1, "destroy", "p", false, None);
    let best = zones::max_by(&tg, |m| sim_core::engine::values::pval(&g, m));
    assert_eq!(best, Some(other));
}

#[test]
fn a_person_may_aim_a_compiled_ability_at_a_land() {
    // Angel of Despair: "When Angel of Despair enters, destroy target permanent."
    let mut g = game();
    let m = land(&mut g, P0, "Command Tower");
    perm(&mut g, P0, "Sol Ring");
    person(&mut g, P1, &["Command Tower"]);
    let c = g.db.id("Angel of Despair").unwrap();
    zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!in_lands(&g, P0, m), "{}", log(&g));
}

#[test]
fn a_person_may_destroy_a_land_with_unstable_obelisk_and_karmic_justice() {
    let mut g = game();
    let obelisk = perm(&mut g, P1, "Unstable Obelisk");
    let m = land(&mut g, P0, "Command Tower");
    perm(&mut g, P0, "Sol Ring");
    pool(&mut g, P1, &[('C', 7)]);
    let i = g.player(P1).perms.iter().position(|&x| x == obelisk).unwrap();
    let mut done = false;
    watch(&mut g, P1, move |_, r| {
        if priority(r) {
            let go = !done;
            done = true;
            return Answer::Action(if go { json!({"do":"use","perm":i}) } else { json!({"do":"pass"}) });
        }
        choice(r, "Command Tower").or_else(|| choice(r, "destroy target")).unwrap_or(Answer::Pick(0))
    });
    sim_core::human::human::human_main(&mut g, P1, false).unwrap();
    assert!(!in_lands(&g, P0, m), "Obelisk: {}", log(&g));

    let mut g = game();
    perm(&mut g, P1, "Karmic Justice");
    let arena = perm(&mut g, P1, "Phyrexian Arena");
    let m = land(&mut g, P0, "Command Tower");
    perm(&mut g, P0, "Sol Ring");
    person(&mut g, P1, &["Command Tower"]);
    g.active = Some(P0);
    let c = hand(&mut g, P0, &["Vindicate"])[0];
    cast::cast_card(&mut g, P0, c, "hand", Ctx { target: Some(arena), ..Ctx::default() }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!in_lands(&g, P0, m), "Karmic Justice: {}", log(&g));
}

// ------------------------------------------------------------------ 6. regeneration replaces destruction only
#[test]
fn a_regeneration_shield_is_used_once() {
    let mut g = game();
    let m = shielded(&mut g, P0, "Serra Angel");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.perm(m).on_bf && !g.perm(m).data.truthy(DataKey::RegenShield), "used up");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!g.perm(m).on_bf);
}

#[test]
fn toxic_deluge_kills_past_welding_jar_and_indestructible() {
    let mut g = game();
    perm(&mut g, P0, "Welding Jar");
    let golem = perm(&mut g, P0, "Solemn Simulacrum");
    let god = perm(&mut g, P0, "Serra Angel");
    g.perm_mut(god).data.set(DataKey::Indestr, Val::Bool(true));
    let c = hand(&mut g, P1, &["Toxic Deluge"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx { deluge_x: Some(4), ..Ctx::default() }).unwrap();
    assert!(!g.perm(golem).on_bf, "Welding Jar is no help at toughness 0: {}", log(&g));
    assert!(!g.perm(god).on_bf, "indestructible does not stop toughness 0: {}", log(&g));
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).name == "Welding Jar"), "and the Jar is not spent");
}

#[test]
fn venser_takes_a_land_for_the_ai_and_a_person() {
    // "return target spell or permanent": a land is one, also while there is a nonland target
    for who in ["ai", "person"] {
        let mut g = game();
        let m = land(&mut g, P0, "Command Tower");
        perm(&mut g, P2, "Welding Jar");
        let venser = perm(&mut g, P1, "Venser, Shaper Savant");
        let cd = g.db.id("Venser, Shaper Savant").unwrap();
        if who == "person" {
            person(&mut g, P1, &[]);
        }
        let tg = sim_core::engine::removal::etb_removal_cands(&g, P1, venser, cd);
        assert!(tg.contains(&m), "{who}: {tg:?}");
    }
}

fn gy(g: &mut Game, p: PlayerId, name: &str) {
    let c = g.db.id(name).unwrap();
    g.player_mut(p).gy.push(c);
}

#[test]
fn a_spell_with_a_mandatory_target_is_not_cast_with_none() {
    // (CR 601.2c) an empty board, empty graveyards and an empty stack, from every entrance that asks
    let mut cast_anyway = vec![];
    for name in [
        "Act of Treason",
        "Skulduggery",
        "Dread Return",
        "Reanimate",
        "Victimize",
        "Flicker",
        "Commandeer",
        "Twincast",
        "Deflecting Swat",
        "Counterspell",
        "Pyroblast",
        "Untimely Malfunction",
        "Emerald Charm",
        "Awaken the Inferno",
        "Gideon's Reproach",
        "Flashback",
        "Noxious Revival",
        "Glorious Decay",
    ] {
        for person_at_p1 in [false, true] {
            let mut g = game();
            if person_at_p1 {
                person(&mut g, P1, &[]);
            }
            let c = g.db.id(name).unwrap();
            if cast::will_cast(&mut g, P1, c, "lib", "lib", &mut Ctx::default()).unwrap() {
                cast_anyway.push(name);
            }
            cast::cast_spell_copy(&mut g, P1, c, None).unwrap().then(|| cast_anyway.push(name));
        }
    }
    assert!(cast_anyway.is_empty(), "no target exists: {cast_anyway:?}");
}

#[test]
fn a_spell_whose_target_exists_is_still_cast() {
    let ask = |g: &mut Game, name: &str| {
        let c = g.db.id(name).unwrap();
        cast::will_cast(g, P1, c, "lib", "lib", &mut Ctx::default()).unwrap()
    };
    // a creature of its caster's own
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    for name in ["Act of Treason", "Ephemerate", "Flicker", "Emerald Charm", "Untimely Malfunction"] {
        assert!(ask(&mut g, name), "{name}");
    }
    assert!(!ask(&mut g, "Skulduggery") && !ask(&mut g, "Ray of Command"), "no opposing creature");
    perm(&mut g, P0, "Serra Angel");
    assert!(ask(&mut g, "Skulduggery") && ask(&mut g, "Ray of Command"));
    // a land is a permanent
    let mut g = game();
    land(&mut g, P0, "Command Tower");
    assert!(ask(&mut g, "Emerald Charm") && ask(&mut g, "Flicker"));
    // graveyards
    let mut g = game();
    gy(&mut g, P0, "Serra Angel");
    assert!(ask(&mut g, "Reanimate") && !ask(&mut g, "Zombify"), "another's graveyard");
    gy(&mut g, P1, "Serra Angel");
    assert!(ask(&mut g, "Zombify") && !ask(&mut g, "Victimize"), "two cards");
    gy(&mut g, P1, "Serra Angel");
    assert!(ask(&mut g, "Victimize"));
}
