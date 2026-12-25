//! Adversarial tests for the sixth round of the counterspell, redirect and priority-stop set.
mod play_common;

use play_common::*;
use sim_core::engine::zones;
use sim_core::engine::{cast, stack};
use sim_core::hooks::Action;
use sim_core::state::{Ctx, StackKind, Step};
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

fn top_ability(g: &Game) -> bool {
    g.stack.last().is_some_and(|x| x.kind == StackKind::Ability)
}

/// seat p: at its first priority with an ability on top it takes `action`; every choice takes the label holding `want`
fn responds(g: &mut Game, p: PlayerId, action: Value, want: &'static str) {
    let mut done = false;
    watch(g, p, move |g, r| {
        if is_priority(r) {
            let go = !done && top_ability(g);
            done |= go;
            Answer::Action(if go { action.clone() } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap_or(0))
        }
    });
}

/// p has a Spellskite and will take the first ability's target with it
fn skite(g: &mut Game, p: PlayerId, was: &'static str) -> PermId {
    let m = perm(g, p, "Spellskite");
    pool(g, p, &[('U', 1)]);
    let i = g.player(p).perms.iter().position(|&x| x == m).unwrap();
    responds(g, p, json!({"do":"use","perm":i}), was);
    m
}

/// p answers the first ability with the instant `name`, choosing what holds `want`
fn answers_with(g: &mut Game, p: PlayerId, name: &str, mana: &[(char, u32)], want: &'static str) {
    hand(g, p, &[name]);
    pool(g, p, mana);
    responds(g, p, json!({"do":"cast","card":0}), want);
}

fn options(g: &mut Game, p: PlayerId, m: PermId) -> Vec<sim_core::hooks::Opt> {
    let imp = g.registry.get(g.perm(m).card()).copied().unwrap();
    let f = imp.options.or(imp.land_options).expect("it has abilities");
    [Some(false), Some(true), None].into_iter().flat_map(|post| f(g, m, p, post).unwrap()).collect()
}

fn option_of(g: &mut Game, p: PlayerId, m: PermId, want: &str) -> Action {
    let all = options(g, p, m);
    let labels: Vec<String> = all.iter().map(|o| o.label.clone()).collect();
    all.into_iter().find(|o| o.label.contains(want)).unwrap_or_else(|| panic!("no {want:?}: {labels:?}")).act.unwrap()
}

fn perform(g: &mut Game, p: PlayerId, a: &Action) {
    sim_core::ai::act::perform(g, p, a).unwrap();
    stack::settle_stack(g).unwrap();
}

fn logged(g: &Game) -> String {
    g.log.clone().unwrap().join("\n")
}

// ------------------------------------------------------------------ a changed target, and what the effect then does

/// "Regenerate target artifact": Spellskite took the shield, so the artifact being destroyed is destroyed
#[test]
#[ignore = "advc8: Welding Jar saves its first target after Spellskite took the shield, open"]
fn a_redirected_welding_jar_does_not_save_the_artifact() {
    let mut g = game();
    let engine = perm(&mut g, P1, "Wurmcoil Engine");
    perm(&mut g, P1, "Welding Jar");
    skite(&mut g, P0, "Wurmcoil Engine");
    zones::die(&mut g, engine, "destroy").unwrap();
    assert!(logged(&g).contains("Spellskite regenerates"), "{}", logged(&g));
    assert!(!g.perm(engine).on_bf, "{}", logged(&g));
}

#[test]
#[ignore = "advc8: Goblin Chirurgeon saves its first target after Spellskite took the shield, open"]
fn a_redirected_goblin_chirurgeon_does_not_save_the_creature() {
    let mut g = game();
    let titan = perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, "Goblin Chirurgeon");
    perm(&mut g, P1, "Mogg Fanatic");
    skite(&mut g, P0, "Grave Titan");
    zones::die(&mut g, titan, "destroy").unwrap();
    assert!(logged(&g).contains("Spellskite regenerates"), "{}", logged(&g));
    assert!(!g.perm(titan).on_bf, "{}", logged(&g));
}

/// "Exile another target creature, then return it to the battlefield tapped"
#[test]
#[ignore = "advc8: a redirected Eldrazi Displacer exiles Spellskite for good, open"]
fn a_redirected_displacer_returns_the_card() {
    let mut g = game();
    let d = perm(&mut g, P1, "Eldrazi Displacer");
    g.perm_mut(d).sick = false;
    lands(&mut g, P1, "Wastes", 3, false);
    let t = perm(&mut g, P0, "Grave Titan");
    g.perm_mut(t).token = true;
    skite(&mut g, P0, "Grave Titan");
    let a = option_of(&mut g, P1, d, "Displacer");
    perform(&mut g, P1, &a);
    assert!(g.perm(t).on_bf);
    let s = perms_named(&g, P0, "Spellskite");
    assert!(s.len() == 1 && g.perm(s[0]).tapped, "{}", logged(&g));
}

/// 1 damage does not kill a 0/4
#[test]
#[ignore = "advc8: 1, 2 or 3 damage moved to Spellskite kills the 0/4, open"]
fn one_damage_moved_to_spellskite_does_not_kill_it() {
    let mut bad = vec![];
    for (name, land) in [
        ("Hawkeye, Avenging Archer", "Plains"),
        ("Mogg Fanatic", "Mountain"),
        ("Goblin Cratermaker", "Mountain"),
        ("Ugin, the Spirit Dragon", "Plains"),
    ] {
        let mut g = game();
        if g.db.id(name).is_none() {
            bad.push(format!("{name} not in data"));
            continue;
        }
        let m = perm(&mut g, P1, name);
        g.perm_mut(m).sick = false;
        lands(&mut g, P1, land, 4, false);
        perm(&mut g, P0, "Dark Confidant");
        let s = skite(&mut g, P0, "Dark Confidant");
        let os = options(&mut g, P1, m);
        let labels: Vec<String> = os.iter().map(|o| o.label.clone()).collect();
        let Some(a) = os.into_iter().find_map(|o| o.act) else {
            bad.push(format!("{name}: no option"));
            continue;
        };
        perform(&mut g, P1, &a);
        if !g.perm(s).on_bf {
            bad.push(format!("{name} {labels:?}: {}", logged(&g)));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ------------------------------------------------------------------ one of several targets is lost

/// CR 608.2b: only the illegal target is unaffected
#[test]
#[ignore = "advc8: one lost target of several cancels the whole ability, open"]
fn teferi_acts_on_the_targets_that_are_left() {
    let mut g = game();
    let w = perm(&mut g, P1, "Teferi, Who Slows the Sunset");
    g.perm_mut(w).loyalty = Some(4);
    perm(&mut g, P0, "Gilded Lotus");
    perm(&mut g, P2, "Grave Titan");
    g.player_mut(P1).life = 20;
    answers_with(&mut g, P0, "Heroic Intervention", &[('G', 2)], "");
    let a = option_of(&mut g, P1, w, "+1");
    perform(&mut g, P1, &a);
    assert!(g.player(P0).hand.is_empty(), "the response was cast");
    let titan = perms_named(&g, P2, "Grave Titan")[0];
    assert!(g.perm(titan).tapped && g.player(P1).life == 22, "life {} {}", g.player(P1).life, logged(&g));
}

#[test]
#[ignore = "advc8: one lost target of several cancels the whole ability, open"]
fn the_theorist_bounces_the_target_that_is_left() {
    let mut g = game();
    let w = perm(&mut g, P1, "The Theorist, Jace Beleren");
    g.perm_mut(w).loyalty = Some(5);
    perm(&mut g, P0, "Grave Titan");
    perm(&mut g, P2, "Sun Titan");
    let ts = sim_core::impls::common::theorist_cands(&g, P1, w, P0);
    assert!(!ts.is_empty());
    // (each opponent in turn order: the first target is P0's)
    answers_with(&mut g, P0, "Heroic Intervention", &[('G', 2)], "");
    let a = option_of(&mut g, P1, w, "-2");
    perform(&mut g, P1, &a);
    assert!(g.player(P0).hand.is_empty(), "the response was cast");
    assert!(has_perm(&g, P0, "Grave Titan"));
    assert!(!has_perm(&g, P2, "Sun Titan"), "{}", logged(&g));
}

/// Garth's ability has no target: the copy is made, and its target chosen as it is cast
#[test]
#[ignore = "advc8: Garth's untargeted ability is cancelled by its later target, open"]
fn garths_copy_is_cast_at_what_can_be_targeted_when_it_is_made() {
    let mut g = game();
    let garth = perm(&mut g, P1, "Garth One-Eye");
    g.perm_mut(garth).sick = false;
    lands(&mut g, P1, "Badlands", 4, false);
    perm(&mut g, P0, "Sun Titan");
    let other = perm(&mut g, P2, "Serra Angel");
    answers_with(&mut g, P0, "Heroic Intervention", &[('G', 2)], "");
    let a = option_of(&mut g, P1, garth, "Terror (Sun Titan)");
    perform(&mut g, P1, &a);
    assert!(g.player(P0).hand.is_empty(), "the response was cast");
    assert!(!g.perm(other).on_bf, "{}", logged(&g));
}

/// the copy is of the permanent the ability targets as it resolves
#[test]
#[ignore = "advc8: a redirected Mirage Mirror copies its first target, open"]
fn a_redirected_mirage_mirror_copies_spellskite() {
    let mut g = game();
    let m = perm(&mut g, P1, "Mirage Mirror");
    lands(&mut g, P1, "Plains", 2, false);
    perm(&mut g, P0, "Grave Titan");
    skite(&mut g, P0, "Grave Titan");
    let a = option_of(&mut g, P1, m, "copy Grave Titan");
    perform(&mut g, P1, &a);
    assert!(logged(&g).contains("becomes a copy of Spellskite"), "{}", logged(&g));
    assert_eq!(&*g.perm(m).name, "Spellskite", "{}", logged(&g));
}

/// CR 115.7a: a target that can't be changed to a legal one stays: Spellskite is an artifact, so Terror still kills
#[test]
#[ignore = "advc8: Spellskite takes and so counters Terror, open"]
fn spellskite_does_not_counter_a_spell_it_may_not_be_the_target_of() {
    let mut bad = vec![];
    for (name, prey) in
        [("Terror", "Serra Angel"), ("Go for the Throat", "Serra Angel"), ("Red Elemental Blast", "Rhystic Study")]
    {
        let mut g = game();
        let t = perm(&mut g, P0, prey);
        let m = perm(&mut g, P0, "Spellskite");
        pool(&mut g, P0, &[('U', 1)]);
        let i = g.player(P0).perms.iter().position(|&x| x == m).unwrap();
        let mut done = false;
        watch(&mut g, P0, move |g, r| {
            if is_priority(r) {
                let go = !done && g.stack.last().is_some_and(|x| x.kind == StackKind::Spell);
                done |= go;
                Answer::Action(if go { json!({"do":"use","perm":i}) } else { json!({"do":"pass"}) })
            } else if r.choices.is_empty() {
                Answer::Yes
            } else {
                Answer::Pick(0)
            }
        });
        let c = hand(&mut g, P1, &[name])[0];
        cast::cast_card(&mut g, P1, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
        if g.perm(t).on_bf {
            bad.push(format!("{name}: {}", logged(&g)));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// a card on an adventure is in exile, not in hand
#[test]
#[ignore = "advc8: a creature on an adventure is read as a card in hand (older), open"]
fn drannith_magistrate_stops_a_creature_on_an_adventure() {
    let mut bad = vec![];
    for name in ["Brazen Borrower // Petty Theft", "Beanstalk Giant // Fertile Footsteps"] {
        let mut g = game();
        let Some(c) = g.db.id(name) else {
            bad.push(format!("{name}: not in the data"));
            continue;
        };
        perm(&mut g, P0, "Drannith Magistrate");
        g.player_mut(P1).hand.push(c);
        g.player_mut(P1).adv_done.push(c);
        if cast::castable(&g, P1, c, "hand") {
            bad.push(format!("{name}: castable"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

fn who_may(g: &mut Game, p: PlayerId, card: &str) -> Vec<String> {
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    watch(g, p, move |_, r| {
        s.lock().unwrap().push(format!("{} | {:?}", r.prompt, r.choices));
        if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    });
    let c = take(g, p, card);
    zones::enter(g, p, c, Default::default()).unwrap();
    stack::settle_stack(g).unwrap();
    let v = seen.lock().unwrap().clone();
    v
}

/// "if it was kicked": the trigger does not exist without the kicker
#[test]
#[ignore = "advc8: an unkicked Kor Sanctifiers must destroy something, open"]
fn unkicked_kor_sanctifiers_destroy_nothing() {
    let mut g = game();
    perm(&mut g, P0, "Sol Ring");
    let v = who_may(&mut g, P0, "Kor Sanctifiers");
    assert!(has_perm(&g, P0, "Sol Ring"), "{v:?}");
}

/// "up to one target nonland, nontoken permanent you don't control with mana value 4 or less"
#[test]
#[ignore = "advc8: Skyclave Apparition is offered own permanents and tokens (older), open"]
fn skyclave_apparition_is_offered_its_targets_only() {
    let mut g = game();
    perm(&mut g, P0, "Mind Stone");
    perm(&mut g, P1, "Sol Ring");
    perm(&mut g, P1, "Grave Titan");
    let v = who_may(&mut g, P0, "Skyclave Apparition");
    let q = v.iter().find(|x| x.contains("Sol Ring")).expect("asked");
    assert!(!q.contains("Mind Stone") && !q.contains("Grave Titan") && !q.contains("Token"), "{q}");
}

/// "Untap target creature", "Target 1/1 creature gets +1/+2", "Target creature gets +X/+X": any player's
#[test]
#[ignore = "advc8: the Elixir's and Pendelhaven's target rules are too narrow, open"]
fn a_target_creature_ability_may_be_moved_to_any_creature() {
    use sim_core::engine::stack::ability_new_targets;
    let mut bad = vec![];
    for (src, mine) in [("Thousand-Year Elixir", "Krenko, Mob Boss"), ("Pendelhaven", "Elvish Mystic")] {
        let mut g = game();
        let t = perm(&mut g, P1, mine);
        g.perm_mut(t).tapped = src != "Pendelhaven";
        lands(&mut g, P1, "Forest", 2, false);
        let m = if src == "Pendelhaven" { lands(&mut g, P1, src, 1, false)[0] } else { perm(&mut g, P1, src) };
        let theirs = perm(&mut g, P0, "Llanowar Elves");
        let seen = Arc::new(Mutex::new(None));
        let s = seen.clone();
        watch(&mut g, P0, move |g, r| {
            if is_priority(r) && top_ability(g) {
                *s.lock().unwrap() = Some(ability_new_targets(g, g.stack.last().unwrap()));
            }
            if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
        });
        let os = options(&mut g, P1, m);
        let Some(a) = os.into_iter().find_map(|o| o.act) else {
            bad.push(format!("{src}: no option"));
            continue;
        };
        perform(&mut g, P1, &a);
        let got = seen.lock().unwrap().clone();
        if !got.as_ref().is_some_and(|v| v.contains(&theirs)) {
            bad.push(format!("{src}: {got:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// CR 707.10: the copy has the spell's X, not the mana paid for {X}{X}
#[test]
#[ignore = "advc8: the copy of an AI's Walking Ballista has twice its X, open"]
fn jin_gitaxias_copy_of_an_ais_walking_ballista_has_its_x() {
    let mut g = game();
    perm(&mut g, P1, "Jin-Gitaxias, Progress Tyrant");
    lands(&mut g, P1, "Island", 8, false);
    let c = hand(&mut g, P1, &["Walking Ballista"])[0];
    assert!(sim_core::ai::brain::do_cast(&mut g, P1, c, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    let v: Vec<i32> = perms_named(&g, P1, "Walking Ballista").iter().map(|&m| g.perm(m).plus).collect();
    assert_eq!(v, [4, 4], "eight lands: X is 4 for the spell and for its copy");
}

/// "return that card to the battlefield under your control": a borrowed creature is kept for good
#[test]
#[ignore = "advc8: a blink \"under your control\" gives a stolen creature back (older), open"]
fn conjurers_closet_keeps_a_stolen_creature() {
    let mut bad = vec![];
    for person in [false, true] {
        let mut g = game();
        if person {
            watch(&mut g, P1, |_, r| {
                if is_priority(r) {
                    Answer::Action(json!({"do":"pass"}))
                } else if r.choices.is_empty() {
                    Answer::Yes
                } else {
                    Answer::Pick(r.choices.iter().position(|c| c.contains("Mulldrifter")).unwrap_or(0))
                }
            });
        }
        perm(&mut g, P1, "Conjurer's Closet");
        let m = perm(&mut g, P0, "Mulldrifter");
        sim_core::impls::marchesa::steal(&mut g, P1, m, false).unwrap();
        g.step = Step::End;
        let closet = perms_named(&g, P1, "Conjurer's Closet")[0];
        sim_core::impls::t2::end_step_flicker(&mut g, closet, P1, false, false).unwrap();
        stack::settle_stack(&mut g).unwrap();
        if !logged(&g).contains("Mulldrifter is blinked") || !has_perm(&g, P1, "Mulldrifter") {
            bad.push(format!("person {person}: {}", logged(&g)));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Vandalblast overloaded: "Destroy each artifact you don't control": artifact lands, and every land under the Lattice
#[test]
#[ignore = "advc8: wipes miss artifact lands and Treasures (older), open"]
fn an_overloaded_vandalblast_destroys_the_lands_that_are_artifacts() {
    let mut bad = vec![];
    for (lattice, left) in [(false, 2), (true, 0)] {
        let mut g = game();
        if lattice {
            perm(&mut g, P1, "Mycosynth Lattice");
        }
        lands(&mut g, P0, "Island", 2, false);
        lands(&mut g, P0, "Seat of the Synod", 1, false);
        g.player_mut(P0).treasures = 2;
        sim_core::engine::removal::apply_wipe(&mut g, P1, "vandal", None, &Ctx::default()).unwrap();
        let p = g.player(P0);
        if p.lands.len() != left || p.treasures != 0 {
            bad.push(format!("Lattice {lattice}: {} lands and {} Treasures are left", p.lands.len(), p.treasures));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// "gain control of all artifacts that player controls"
#[test]
#[ignore = "advc8: Hellkite Tyrant leaves artifact creatures and lands (older), open"]
fn hellkite_tyrant_takes_artifact_creatures_and_artifact_lands() {
    let mut bad = vec![];
    for lattice in [false, true] {
        let mut g = game();
        g.step = Step::Combat;
        if lattice {
            perm(&mut g, P1, "Mycosynth Lattice");
        }
        let t = perm(&mut g, P1, "Hellkite Tyrant");
        lands(&mut g, P0, "Island", 1, false);
        lands(&mut g, P0, "Seat of the Synod", 1, false);
        let w = perm(&mut g, P0, "Wurmcoil Engine");
        g.perm_mut(w).tapped = true;
        sim_core::engine::combat::resolve_combat(&mut g, P1, &[t], P0, &[t]).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let kept = g.player(P0).lands.len();
        if g.perm(w).owner != P1 || kept != usize::from(!lattice) {
            bad.push(format!("Lattice {lattice}: Wurmcoil Engine is {:?}'s, P0 keeps {kept} lands", g.perm(w).owner));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

fn face_down_angel(g: &mut Game, p: PlayerId) -> PermId {
    let c = take(g, p, "Exalted Angel");
    sim_core::impls::galadriel::enter_face_down(g, p, c).unwrap()
}

/// "Untap target creature an opponent controls and gain control of it until end of turn"
#[test]
#[ignore = "advc8: a person's Ray of Command does nothing (older), open"]
fn a_persons_ray_of_command_takes_the_creature() {
    let mut g = game();
    let e = perm(&mut g, P1, "Shadowspear");
    let m = perm(&mut g, P1, "Serra Angel");
    lands(&mut g, P1, "Plains", 2, false);
    answers_with(&mut g, P0, "Ray of Command", &[('U', 4)], "Serra Angel");
    stack::equip_to(&mut g, P1, e, m, 2).unwrap();
    assert!(g.player(P0).hand.is_empty(), "it was cast");
    assert_eq!(g.perm(m).owner, P0, "{}", logged(&g));
}

// ------------------------------------------------------------------ attacks that held

/// a face-down creature taken by another player stays face down; blinked, it comes back face up to its owner
#[test]
fn a_stolen_face_down_creature_is_blinked_back_face_up() {
    let mut g = game();
    let m = face_down_angel(&mut g, P0);
    sim_core::impls::marchesa::steal(&mut g, P1, m, false).unwrap();
    assert!(sim_core::impls::galadriel::face_down(g.perm(m)) && g.perm(m).owner == P1);
    let n = sim_core::impls::t2::blink(&mut g, P1, m).unwrap().unwrap();
    assert!(!sim_core::impls::galadriel::face_down(g.perm(n)) && g.perm(n).owner == P0);
    assert_eq!(sim_core::engine::values::epow(&g, n), 4);
}

/// the single target of an ability gained hexproof in response: nothing happens to it
#[test]
fn an_ability_does_nothing_to_a_target_that_gained_hexproof() {
    for (name, land) in [("Mogg Fanatic", "Mountain"), ("Goblin Cratermaker", "Mountain")] {
        let mut g = game();
        let m = perm(&mut g, P1, name);
        g.perm_mut(m).sick = false;
        lands(&mut g, P1, land, 4, false);
        let t = perm(&mut g, P0, "Dark Confidant");
        answers_with(&mut g, P0, "Heroic Intervention", &[('G', 2)], "");
        let a = options(&mut g, P1, m).into_iter().find_map(|o| o.act).unwrap();
        perform(&mut g, P1, &a);
        assert!(g.player(P0).hand.is_empty() && g.perm(t).on_bf, "{name}: {}", logged(&g));
    }
}

/// Drannith Magistrate stops a card that is held but lies in exile (an impulse draw), and not one from the hand
#[test]
fn drannith_magistrate_stops_an_impulse_card_and_no_card_from_hand() {
    let mut g = game();
    perm(&mut g, P0, "Drannith Magistrate");
    lands(&mut g, P1, "Mountain", 3, false);
    let c = hand(&mut g, P1, &["Lightning Bolt"])[0];
    assert!(cast::castable(&g, P1, c, "hand"));
    let turn = g.player(P1).turns;
    g.player_mut(P1).impulse_long.push((c, turn + 1));
    assert!(!cast::castable(&g, P1, c, "hand"));
}

/// thirty removal triggers at once: each takes its own target
#[test]
fn many_waiting_removal_triggers_spread_over_the_table() {
    let mut g = game();
    for _ in 0..30 {
        perm(&mut g, P0, "Serra Angel");
    }
    let cs: Vec<_> = (0..30).map(|_| g.db.id("Ravenous Chupacabra").unwrap()).collect();
    g.resolving += 1; // (they enter together: every trigger waits for the last)
    for c in cs {
        zones::enter(&mut g, P1, c, Default::default()).unwrap();
    }
    g.resolving -= 1;
    stack::flush_triggers(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(perms_named(&g, P0, "Serra Angel").len(), 0);
}
