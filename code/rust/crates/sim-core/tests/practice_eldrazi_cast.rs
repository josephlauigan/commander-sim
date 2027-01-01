//! The Eldrazi cast and enters creatures played by a person (impls/eldrazi_cast.rs): every choice a card gives is the
//! person's. Thought-Knot Seer asks the opponent as the trigger goes on the stack and then the nonland card as it
//! resolves; Oblivion Sower asks the opponent, then any number of the lands that opponent owns in exile; Matter Reshaper
//! asks yes or no only when the card is eligible; Ulamog, the Ceaseless Hunger asks for two permanents, with no way to
//! stop at one.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, removal};
use sim_core::state::Ctx;
use std::sync::Arc;

const TKS: &str = "Thought-Knot Seer";
const SOWER: &str = "Oblivion Sower";
const RESHAPER: &str = "Matter Reshaper";
const HUNGER: &str = "Ulamog, the Ceaseless Hunger";

fn tbl() -> Game {
    let mut g = table(&["molecule_man", "tymna_esior", "seph", "kefka"]);
    g.log = Some(vec![]);
    g
}

fn duel() -> Game {
    let mut g = table(&["molecule_man", "tymna_esior"]);
    g.log = Some(vec![]);
    g
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

/// a person at `p` who answers each request by `f`
fn person(g: &mut Game, p: PlayerId, f: impl Fn(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| f(r)));
    g.humans.add(p, h.clone());
    h
}

fn set_hand(g: &mut Game, p: PlayerId, names: &[&str]) -> Vec<sim_core::ids::CardId> {
    g.player_mut(p).hand.clear();
    hand(g, p, names)
}

fn set_top(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs: Vec<_> = names.iter().map(|n| take(g, p, n)).collect();
    for &c in cs.iter().rev() {
        g.player_mut(p).library.push(c);
    }
}

fn exile_names(g: &Game, p: PlayerId) -> Vec<String> {
    g.player(p).exile.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn prompts(h: &ScriptHuman) -> Vec<String> {
    h.asked().into_iter().map(|r| r.prompt).collect()
}

// ======================================================== Thought-Knot Seer
#[test]
fn person_tks_picks_opponent_then_card() {
    let mut g = tbl();
    let (n1, n2) = (g.player(P1).name, g.player(P2).name);
    set_hand(&mut g, P1, &["Lyra Dawnbringer", "Island"]);
    set_hand(&mut g, P2, &["Sol Ring", "Mind Stone", "Forest", "Arcane Signet"]);
    let want = n2;
    let h = person(&mut g, P0, move |r| {
        if r.prompt.starts_with("Thought-Knot Seer: which opponent") {
            let i = r.choices.iter().position(|c| c.contains(&want)).expect("the opponent is a choice");
            return Answer::Pick(i);
        }
        if r.prompt.starts_with("Thought-Knot Seer: exile which") {
            let i = r.choices.iter().position(|c| c.contains("Mind Stone")).expect("the card is a choice");
            return Answer::Pick(i);
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    perm(&mut g, P0, TKS);
    let asked = h.asked();
    let target =
        asked.iter().find(|r| r.prompt.starts_with("Thought-Knot Seer: which opponent reveals")).expect("asked");
    assert_eq!(target.choices.len(), 3, "all three opponents: {:?}", target.choices);
    assert!(target.choices.iter().any(|c| c.contains(&n1)) && target.choices.iter().any(|c| c.contains(&n2)));
    let card =
        asked.iter().find(|r| r.prompt.starts_with("Thought-Knot Seer: exile which")).expect("the card was asked");
    assert!(card.prompt.contains(&n2), "the prompt names the opponent: {}", card.prompt);
    assert_eq!(
        card.choices.len(),
        3,
        "exactly P2's three nonland cards, not its land and not P1's: {:?}",
        card.choices
    );
    assert!(card.choices.iter().all(|c| !c.contains("Forest") && !c.contains("Lyra") && !c.contains("Island")));
    let first = asked.iter().position(|r| r.prompt.starts_with("Thought-Knot Seer: which opponent")).unwrap();
    let second = asked.iter().position(|r| r.prompt.starts_with("Thought-Knot Seer: exile which")).unwrap();
    assert!(first < second, "the opponent is chosen first");
    assert_eq!(exile_names(&g, P2), vec!["Mind Stone".to_string()], "the person's choice, not the AI's: {:?}", g.log);
    assert!(exile_names(&g, P1).is_empty() && exile_names(&g, P0).is_empty());
}

#[test]
fn person_tks_leaves_picks_who_draws() {
    let mut g = tbl();
    let t = perm(&mut g, P0, TKS);
    let n3 = g.player(PlayerId(3)).name;
    let h = person(&mut g, P0, move |r| {
        if r.prompt.starts_with("Thought-Knot Seer: which opponent draws") {
            return Answer::Pick(r.choices.iter().position(|c| c.contains(&n3)).expect("an opponent"));
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    let before: Vec<usize> = (0..4).map(|i| g.player(PlayerId(i)).hand.len()).collect();
    removal::apply_removal(&mut g, Some(P1), t, "bounce", None).unwrap();
    let after: Vec<usize> = (0..4).map(|i| g.player(PlayerId(i)).hand.len()).collect();
    assert!(prompts(&h).iter().any(|p| p.starts_with("Thought-Knot Seer: which opponent draws")), "{:?}", prompts(&h));
    assert_eq!(after[3], before[3] + 1, "the person's choice draws: {:?}", g.log);
    assert_eq!((after[1], after[2]), (before[1], before[2]));
}

// ======================================================== Oblivion Sower
#[test]
fn person_sower_picks_any_number_of_lands() {
    let mut g = tbl();
    set_top(&mut g, P1, &["Forest", "Sol Ring", "Island", "Swamp"]);
    let c = take(&mut g, P1, "Plains");
    g.player_mut(P1).exile.push(c); // an earlier exile of P1's own
    let other = take(&mut g, P2, "Mountain");
    g.player_mut(P2).exile.push(other); // another opponent's exiled land is never offered (MUTATION: scanning every exile)
    let n1 = g.player(P1).name;
    let h = person(&mut g, P0, move |r| {
        if r.prompt.starts_with("Oblivion Sower: which opponent") {
            return Answer::Pick(r.choices.iter().position(|c| c.contains(&n1)).expect("an opponent"));
        }
        if r.prompt.starts_with("Oblivion Sower: put which land") {
            // one land (the Island), then done
            return match r.choices.iter().position(|c| c.contains("Island")) {
                Some(i) => Answer::Pick(i),
                None => Answer::Decline,
            };
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    let s = hand(&mut g, P0, &[SOWER])[0];
    let _ = cast::cast_card(&mut g, P0, s, "hand", Ctx::default()).unwrap();
    let asked = h.asked();
    let lands: Vec<_> = asked.iter().filter(|r| r.prompt.starts_with("Oblivion Sower: put which land")).collect();
    assert_eq!(lands.len(), 2, "asked until the person says done: {:?}", prompts(&h));
    // the lands are the choices, and "done" is the way out
    assert_eq!(
        lands[0].choices.len(),
        5,
        "the Forest, Island and Swamp just exiled, the earlier Plains and done (not P2's Mountain): {:?}",
        lands[0].choices
    );
    assert_eq!(lands[0].choices.last().map(String::as_str), Some("done"));
    assert_eq!(lands[1].choices.len(), 4, "what was taken is not offered again: {:?}", lands[1].choices);
    let mut ex = exile_names(&g, P1);
    ex.sort();
    assert_eq!(
        ex,
        vec!["Forest", "Plains", "Sol Ring", "Swamp"],
        "one land entered and the rest stay in exile: {:?}",
        g.log
    );
    assert_eq!(
        g.player(P0).lands.iter().filter(|&&l| g.perm(l).cd.is_some_and(|c| &*g.db.get(c).name == "Island")).count(),
        1
    );
}

#[test]
fn person_sower_shock_land_asks_life() {
    let mut g = tbl();
    set_top(&mut g, P1, &["Hallowed Fountain", "Sol Ring", "Mind Stone", "Arcane Signet"]);
    let n1 = g.player(P1).name;
    let life = g.player(P0).life;
    let h = person(&mut g, P0, move |r| {
        if r.prompt.starts_with("Oblivion Sower: which opponent") {
            return Answer::Pick(r.choices.iter().position(|c| c.contains(&n1)).expect("an opponent"));
        }
        if r.prompt.contains("pay 2 life so it enters untapped?") {
            return Answer::Yes;
        }
        if r.prompt.starts_with("Oblivion Sower: put which land") {
            return if r.choices.iter().any(|c| c.contains("Hallowed")) { Answer::Pick(0) } else { Answer::Decline };
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    let s = hand(&mut g, P0, &[SOWER])[0];
    let _ = cast::cast_card(&mut g, P0, s, "hand", Ctx::default()).unwrap();
    assert!(prompts(&h).iter().any(|p| p.contains("pay 2 life so it enters untapped?")), "{:?}", prompts(&h));
    assert_eq!(g.player(P0).life, life - 2);
    let l = *g.player(P0).lands.last().unwrap();
    assert!(!g.perm(l).tapped, "paid: it enters untapped");
}

// ======================================================== Matter Reshaper
#[test]
fn person_reshaper_yes_no_and_not_asked_when_ineligible() {
    // eligible: asked; yes puts it onto the battlefield, no puts it into the hand
    for (answer, onto) in [(Answer::Pick(0), true), (Answer::Pick(1), false)] {
        let mut g = tbl();
        let m = perm(&mut g, P0, RESHAPER);
        set_top(&mut g, P0, &["Ghostly Prison"]);
        let a = answer.clone();
        let h = person(&mut g, P0, move |r| {
            if r.prompt.starts_with("Matter Reshaper:") {
                a.clone()
            } else if &*r.kind == "priority" {
                Answer::Action(json!({"do": "pass"}))
            } else {
                Answer::Pick(0)
            }
        });
        removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
        let q: Vec<String> = prompts(&h).into_iter().filter(|p| p.starts_with("Matter Reshaper:")).collect();
        assert_eq!(q.len(), 1, "{:?}", prompts(&h));
        assert!(q[0].contains("Ghostly Prison") && q[0].contains("into your hand"), "{}", q[0]);
        let in_play =
            g.player(P0).perms.iter().any(|&x| g.perm(x).cd.is_some_and(|c| &*g.db.get(c).name == "Ghostly Prison"));
        assert_eq!(in_play, onto, "{:?}", g.log);
        assert_eq!(g.player(P0).hand.contains(&card(&g, "Ghostly Prison")), !onto);
    }
    // not eligible (mana value 4): no question, the card goes to the hand
    let mut g = tbl();
    let m = perm(&mut g, P0, RESHAPER);
    set_top(&mut g, P0, &["Hero of Bladehold"]);
    let h = person(&mut g, P0, |r| {
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
    assert!(prompts(&h).iter().all(|p| !p.starts_with("Matter Reshaper:")), "{:?}", prompts(&h));
    assert!(g.player(P0).hand.contains(&card(&g, "Hero of Bladehold")));
}

// ======================================================== Ulamog, the Ceaseless Hunger
#[test]
fn person_hunger_two_targets() {
    let mut g = tbl();
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let ring = perm(&mut g, P2, "Sol Ring");
    let mine = perm(&mut g, P0, "Llanowar Elves");
    let h = person(&mut g, P0, |r| {
        if r.prompt.starts_with("Ulamog, the Ceaseless Hunger: exile which two permanents?") {
            // the Elves first, then the Ring: both are offered, the caster's own too
            let w = if r.prompt.ends_with("(1 of up to 2)") { "Llanowar" } else { "Sol Ring" };
            return Answer::Pick(r.choices.iter().position(|c| c.contains(w)).expect("offered"));
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    let u = hand(&mut g, P0, &[HUNGER])[0];
    let _ = cast::cast_card(&mut g, P0, u, "hand", Ctx::default()).unwrap();
    let asked: Vec<_> =
        h.asked().into_iter().filter(|r| r.prompt.starts_with("Ulamog, the Ceaseless Hunger:")).collect();
    assert_eq!(
        asked.len(),
        2,
        "two prompts, one for each target: {:?}",
        asked.iter().map(|r| &r.prompt).collect::<Vec<_>>()
    );
    assert!(asked[0].prompt.ends_with("(1 of up to 2)") && asked[1].prompt.ends_with("(2 of up to 2)"));
    assert!(asked[1].choices.iter().all(|c| !c.contains("Llanowar")), "the first target is not offered again");
    assert!(!on(&g, mine) && !on(&g, ring), "both chosen permanents are exiled: {:?}", g.log);
    assert!(on(&g, lyra), "the AI's best target was not taken: the person chose");
}

#[test]
fn person_owner_decides_whether_an_exiled_commander_goes_to_the_command_zone() {
    // MUTATION: the person branch of `exile_or_command_zone` hard-coded to the command zone (or to exile)
    for (answer, to_zone) in [(0usize, true), (1usize, false)] {
        let mut g = duel();
        let c = g.player(P1).cmd;
        g.player_mut(P1).set_cmd_zone(c, false);
        g.player_mut(P1).library.retain(|&x| x != c);
        g.player_mut(P1).library.push(c);
        let h = person(&mut g, P1, move |r| {
            if r.prompt.contains("put it into the command zone instead of exile?") {
                return Answer::Pick(answer);
            }
            if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
        });
        let s = hand(&mut g, P0, &[SOWER])[0];
        let _ = cast::cast_card(&mut g, P0, s, "hand", Ctx::default()).unwrap();
        let asked = h.asked().iter().filter(|r| r.prompt.contains("command zone instead of exile")).count();
        assert_eq!(asked, 1, "the owner is asked once: {:?}", prompts(&h));
        assert_eq!(g.player(P1).cmd_zone_of(c), to_zone, "{:?}", g.log);
        assert_eq!(g.player(P1).exile.contains(&c), !to_zone, "{:?}", g.log);
    }
}

#[test]
fn person_hunger_with_one_legal_target_is_not_asked() {
    // MUTATION: a slot of one target (the trigger would then exist with a single target)
    let mut g = tbl();
    for q in [P0, P1, P2, PlayerId(3)] {
        g.player_mut(q).perms.clear();
        g.player_mut(q).lands.clear();
    }
    let ring = perm(&mut g, P1, "Sol Ring");
    let h = person(&mut g, P0, |r| {
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    let u = hand(&mut g, P0, &[HUNGER])[0];
    let _ = cast::cast_card(&mut g, P0, u, "hand", Ctx::default()).unwrap();
    assert!(
        h.asked().iter().all(|r| !r.prompt.starts_with("Ulamog, the Ceaseless Hunger:")),
        "one legal target is not enough for exactly two: {:?}",
        prompts(&h)
    );
    assert!(on(&g, ring), "{:?}", g.log);
}

#[test]
fn person_hunger_has_no_way_to_stop_at_one_target() {
    // neither prompt offers a way out ("no (more) targets", "done", "cancel"): an answer that tries to leave is not taken, and
    // the person is left with two targets
    let mut g = tbl();
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let ring = perm(&mut g, P2, "Sol Ring");
    let h = person(&mut g, P0, |r| {
        if r.prompt.starts_with("Ulamog, the Ceaseless Hunger: exile which two permanents?") {
            return Answer::Decline;
        }
        if &*r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    });
    let u = hand(&mut g, P0, &[HUNGER])[0];
    let _ = cast::cast_card(&mut g, P0, u, "hand", Ctx::default()).unwrap();
    let asked: Vec<_> =
        h.asked().into_iter().filter(|r| r.prompt.starts_with("Ulamog, the Ceaseless Hunger:")).collect();
    assert!(asked.len() >= 2);
    for r in &asked {
        assert!(
            r.choices.iter().all(|c| !c.contains("no (more) targets") && c != "done" && c != "cancel"),
            "no way out: {:?}",
            r.choices
        );
    }
    assert!(!on(&g, lyra) && !on(&g, ring), "both targets are exiled whatever the person tried: {:?}", g.log);
}
