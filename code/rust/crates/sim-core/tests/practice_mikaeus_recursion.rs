//! The Mikaeus deck's two recursion cards played by a person (practice mode): Recurring Nightmare's activation (the target
//! first, then the sacrifice) and Feign Death's target and commander questions. Every choice the Oracle text gives the
//! person is asked, and a cancelled question costs nothing. The AI's side is in `cards_mikaeus_recursion.rs`.
//!
//! - Recurring Nightmare {2}{B} enchantment: "Sacrifice a creature, Return this enchantment to its owner's hand: Return
//!   target creature card from your graveyard to the battlefield. Activate only as a sorcery."
//! - Feign Death {B} instant: "Until end of turn, target creature gains 'When this creature dies, return it to the
//!   battlefield tapped under its owner's control with a +1/+1 counter on it.'"

mod play_common;
use play_common::*;
use sim_core::engine::zones;
use sim_core::human::{abilities, human};
use sim_core::ids::CardId;
use sim_core::state::Step;
use std::sync::Arc;

const NM: &str = "Recurring Nightmare";
const FEIGN: &str = "Feign Death";
const PRIEST: &str = "Priest of Gix";
const PAWN: &str = "Pawn of Ulamog";
const ALTAR: &str = "Ashnod's Altar";
const MIKAEUS: &str = "Mikaeus, the Unhallowed";

fn tbl() -> Game {
    let mut g = table(&["seph", "yshtola"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn to_gy(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

fn in_hand(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).hand.iter().any(|&c| &*g.db.get(c).name == name)
}

/// the person's use of the Nightmare: Some(why) when it can't be done (None when it was done or cancelled)
fn use_nightmare(g: &mut Game, m: PermId) -> Option<String> {
    let ab = abilities::permanent_abilities(g, P0, m);
    let a = ab.iter().find(|a| a.label.contains("Recurring Nightmare")).expect("the Nightmare's ability is listed");
    (a.act)(g, P0, m).unwrap()
}

/// a person who answers the target question with the card whose text contains `target`, the sacrifice question with the
/// creature whose text contains `sac`, says yes to everything else it is asked and passes priority
fn person(g: &mut Game, target: &'static str, sac: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| match &*r.kind {
        "priority" => Answer::Action(json!({"do": "pass"})),
        "target" => match r.choices.iter().position(|c| c.contains(target)) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        },
        _ if r.prompt.contains("sacrifice which creature") => match r.choices.iter().position(|c| c.contains(sac)) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        },
        _ => Answer::Pick(0),
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    h
}

fn board() -> (Game, PermId, PermId, CardId) {
    let mut g = tbl();
    let nm = perm(&mut g, P0, NM);
    let fodder = perm(&mut g, P0, "Llanowar Elves");
    let target = to_gy(&mut g, P0, "Grave Titan");
    to_gy(&mut g, P0, "Dark Ritual"); // not a creature card
    (g, nm, fodder, target)
}

// ================================================================== Recurring Nightmare
#[test]
fn p1_the_nightmare_is_listed_with_and_without_a_target_and_says_why_it_cannot_be_done() {
    let (mut g, nm, _f, _t) = board();
    person(&mut g, "Grave Titan", "Llanowar");
    let listed = |g: &mut Game| {
        let all = human::abilities_of(g, P0, nm).unwrap();
        all.iter().filter(|a| a.0.contains("Recurring Nightmare")).count()
    };
    assert_eq!(listed(&mut g), 1);
    // no creature card in the graveyard
    g.player_mut(P0).gy.clear();
    assert_eq!(listed(&mut g), 1, "listed with no legal target too");
    let why = use_nightmare(&mut g, nm).expect("a reason");
    assert!(why.contains("no creature card in your graveyard"), "{why}");
    assert!(g.perm(nm).on_bf && !in_gy(&g, P0, "Llanowar Elves"), "nothing changed");
    // no creature to sacrifice
    let (mut g, nm, f, _t) = board();
    person(&mut g, "Grave Titan", "Llanowar");
    zones::die(&mut g, f, "sba").unwrap();
    let elves = card(&g, "Llanowar Elves");
    g.player_mut(P0).gy.retain(|&c| c != elves);
    let why = use_nightmare(&mut g, nm).expect("a reason");
    assert!(why.contains("no creature to sacrifice"), "{why}");
    assert!(g.perm(nm).on_bf);
}

#[test]
fn p2_the_target_is_asked_first_then_the_sacrifice_and_the_sacrificed_creature_is_not_a_target() {
    let (mut g, nm, fodder, titan) = board();
    perm(&mut g, P0, "Dark Confidant");
    let h = person(&mut g, "Grave Titan", "Llanowar");
    assert_eq!(use_nightmare(&mut g, nm), None);
    let asked = h.asked();
    let qs: Vec<_> = asked.iter().filter(|r| r.kind == "target" || r.prompt.contains("sacrifice which")).collect();
    assert_eq!(qs.len(), 2, "two questions");
    assert_eq!(qs[0].kind, "target", "the target first");
    assert!(qs[1].prompt.contains("sacrifice which creature"), "then the sacrifice");
    assert!(qs[0].choices.iter().any(|c| c.contains("Grave Titan")));
    assert!(qs[0].choices.iter().all(|c| !c.contains("Llanowar") && !c.contains("Dark Ritual")), "{:?}", qs[0].choices);
    assert!(qs[1].choices.iter().any(|c| c.contains("Llanowar")));
    assert!(!g.perm(fodder).on_bf, "sacrificed");
    assert!(in_gy(&g, P0, "Llanowar Elves"));
    assert!(in_hand(&g, P0, NM), "the Nightmare went to its owner's hand");
    assert!(has_perm(&g, P0, "Grave Titan"), "the target returned");
    assert!(!g.player(P0).gy.contains(&titan));
}

#[test]
fn p3_cancelling_at_either_question_changes_nothing() {
    // at the target
    let (mut g, nm, fodder, titan) = board();
    person(&mut g, "no such card", "Llanowar");
    assert_eq!(use_nightmare(&mut g, nm), None);
    assert!(g.perm(nm).on_bf && g.perm(fodder).on_bf && g.player(P0).gy.contains(&titan));
    // at the sacrifice
    let (mut g, nm, fodder, titan) = board();
    person(&mut g, "Grave Titan", "no such creature");
    assert_eq!(use_nightmare(&mut g, nm), None);
    assert!(g.perm(nm).on_bf, "the Nightmare is still out");
    assert!(g.perm(fodder).on_bf, "nothing was sacrificed");
    assert!(g.player(P0).gy.contains(&titan));
    assert!(!in_hand(&g, P0, NM));
}

#[test]
fn p4_only_at_sorcery_speed() {
    for (what, step, active, responding) in [
        ("an opponent's turn", Step::Main1, P1, 0),
        ("combat", Step::Combat, P0, 0),
        ("in response", Step::Main1, P0, 1),
    ] {
        let (mut g, nm, fodder, titan) = board();
        person(&mut g, "Grave Titan", "Llanowar");
        g.step = step;
        g.active = Some(active);
        g.responding = responding;
        let why = use_nightmare(&mut g, nm).unwrap_or_else(|| panic!("{what}: a reason"));
        assert!(!why.is_empty(), "{what}");
        assert!(
            g.perm(nm).on_bf && g.perm(fodder).on_bf && g.player(P0).gy.contains(&titan),
            "{what}: nothing changed"
        );
    }
}

#[test]
fn p5_the_ais_option_is_inert_for_a_person() {
    let (mut g, nm, _f, _t) = board();
    person(&mut g, "Grave Titan", "Llanowar");
    let all = human::abilities_of(&mut g, P0, nm).unwrap();
    let nightmares: Vec<_> = all.iter().filter(|a| a.0.contains("Nightmare")).collect();
    assert_eq!(nightmares.len(), 1, "one entry, no second one from the AI's option hook");
    assert!(
        nightmares.iter().all(|a| !matches!(a.1, human::AbilityKind::Hook(_))),
        "the person chooses for themselves (D6)"
    );
    let f = g.registry.get(g.perm(nm).card()).unwrap().options.unwrap();
    assert!(f(&mut g, nm, P0, Some(false)).unwrap().is_empty());
}

#[test]
fn p6_a_person_casts_feign_death_is_asked_for_the_creature_and_it_returns_when_it_dies() {
    let mut g = tbl();
    let mine = perm(&mut g, P0, "Gray Merchant of Asphodel");
    let theirs = perm(&mut g, P1, "Llanowar Elves");
    hand(&mut g, P0, &[FEIGN]);
    pool(&mut g, P0, &[('B', 1)]);
    let h = Arc::new(ScriptHuman::from_fn(|r| match &*r.kind {
        "priority" => Answer::Action(json!({"do": "pass"})),
        "target" => Answer::Pick(r.choices.iter().position(|c| c.contains("Gray Merchant")).unwrap()),
        _ => Answer::Pick(0),
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    assert_eq!(human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap(), None);
    let q = h.asked().into_iter().find(|r| r.kind == "target").expect("asked for a creature");
    assert!(q.prompt.contains("Feign Death"), "{}", q.prompt);
    assert!(
        q.choices.iter().any(|c| c.contains("Llanowar")),
        "an opposing creature is a legal target: {:?}",
        q.choices
    );
    assert!(g.perm(mine).eot_kw.contains(&"ret_dies_feign"));
    assert!(!g.perm(theirs).eot_kw.contains(&"ret_dies_feign"));
    zones::die(&mut g, mine, "destroy").unwrap();
    let back = perms_named(&g, P0, "Gray Merchant of Asphodel");
    assert_eq!(back.len(), 1, "it returned");
    assert!(g.perm(back[0]).tapped);
    assert_eq!(g.perm(back[0]).plus, 1);
}

#[test]
fn p7_a_commander_with_feign_death_asks_the_owner_where_it_goes() {
    for stay in [true, false] {
        let mut g = tbl();
        let cmd = g.player(P0).cmd;
        let m = zones::enter(&mut g, P0, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
        g.perm_mut(m).is_cmd = true;
        sim_core::impls::sheoldred::grant_eot(&mut g, m, "ret_dies_feign");
        let h = Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                return Answer::Action(json!({"do": "pass"}));
            }
            if r.prompt.contains("Feign Death: leave") {
                return Answer::Pick(if stay { 0 } else { 1 });
            }
            Answer::Pick(0)
        }));
        g.humans.add(P0, h.clone());
        h.set_autopass("all");
        zones::die(&mut g, m, "destroy").unwrap();
        assert!(h.asked().iter().any(|r| r.prompt.contains("Feign Death: leave")), "the owner is asked");
        let back = perms_named(&g, P0, &g.db.get(cmd).name.to_string());
        if stay {
            assert_eq!(back.len(), 1, "answering yes, it returns");
            assert!(g.perm(back[0]).tapped && g.perm(back[0]).is_cmd);
            assert_eq!(g.perm(back[0]).plus, 1);
        } else {
            assert!(back.is_empty(), "answering no, it goes to the command zone");
            assert!(!in_gy(&g, P0, &g.db.get(cmd).name.to_string()));
        }
    }
}

#[test]
fn p8_loop_three_by_hand_leaves_the_pool_one_mana_larger() {
    // Recurring Nightmare, Pawn of Ulamog, Ashnod's Altar and Dark Confidant out, Priest of Gix in the graveyard
    let mut g = tbl();
    let nm = perm(&mut g, P0, NM);
    perm(&mut g, P0, PAWN);
    let altar = perm(&mut g, P0, ALTAR);
    perm(&mut g, P0, "Dark Confidant");
    to_gy(&mut g, P0, PRIEST);
    let h = Arc::new(ScriptHuman::from_fn(|r| match &*r.kind {
        "priority" => Answer::Action(json!({"do": "pass"})),
        "target" => match r.choices.iter().position(|c| c.contains("Priest of Gix") || c.contains("Dark Confidant")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        },
        _ if r.prompt.contains("sacrifice which creature") => {
            // the creature that is not Pawn and not a Spawn: Dark Confidant first, then Priest of Gix; the Altar takes a Spawn
            let want: &[&str] = if r.prompt.starts_with("Ashnod") {
                &["Eldrazi Spawn", "Spawn"]
            } else {
                &["Dark Confidant", "Priest of Gix"]
            };
            Answer::Pick(r.choices.iter().position(|c| want.iter().any(|w| c.contains(w))).unwrap_or(0))
        }
        _ => Answer::Pick(0),
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    let before = pool_total(&g, P0);
    let use_altar = |g: &mut Game| {
        let i = g.player(P0).perms.iter().position(|&x| x == altar).unwrap();
        assert_eq!(human::apply(g, P0, &json!({"do": "use", "perm": i})).unwrap(), None);
    };
    let recast = |g: &mut Game| {
        let i = g.player(P0).hand.iter().position(|&c| &*g.db.get(c).name == NM).expect("the Nightmare is in the hand");
        assert_eq!(human::apply(g, P0, &json!({"do": "cast", "card": i})).unwrap(), None);
    };
    // pair, half one: sacrifice Dark Confidant, return Priest (BBB)
    let nm1 = nm;
    assert_eq!(use_nightmare(&mut g, nm1), None);
    assert!(has_perm(&g, P0, PRIEST));
    use_altar(&mut g); // a Spawn: {C}{C}
    recast(&mut g);
    let nm2 = perms_named(&g, P0, NM)[0];
    // half two: sacrifice Priest, return Dark Confidant
    assert_eq!(use_nightmare(&mut g, nm2), None);
    assert!(has_perm(&g, P0, "Dark Confidant"));
    use_altar(&mut g);
    recast(&mut g);
    assert!(has_perm(&g, P0, NM), "the Nightmare is out again");
    assert_eq!(pool_total(&g, P0), before + 1, "3 + 2 + 2 made, 3 + 3 spent: one ahead ({})", pool_text(&g, P0));
}

#[test]
fn p9_under_mikaeus_a_non_human_sacrifice_returns_by_undying_in_a_persons_activation() {
    let mut g = tbl();
    perm(&mut g, P0, MIKAEUS);
    let nm = perm(&mut g, P0, NM);
    perm(&mut g, P0, "Gray Merchant of Asphodel");
    to_gy(&mut g, P0, "Grave Titan");
    person(&mut g, "Grave Titan", "Gray Merchant");
    assert_eq!(use_nightmare(&mut g, nm), None);
    assert!(has_perm(&g, P0, "Grave Titan"));
    let back = perms_named(&g, P0, "Gray Merchant of Asphodel");
    assert_eq!(back.len(), 1, "undying returned it");
    assert_eq!(g.perm(back[0]).plus, 1);
}
