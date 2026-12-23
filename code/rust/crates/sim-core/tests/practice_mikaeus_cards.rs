//! The Mikaeus deck's non-combat cards played by a person (practice mode): Volrath's Stronghold's activation, Dread
//! Presence's mode and target questions, and tapping Priest of Yawgmoth for mana. Every choice the Oracle text gives the
//! person is asked, and a cancelled question costs nothing. The AI's side is in `cards_mikaeus_cards.rs`.

mod play_common;
use play_common::*;
use sim_core::engine::{stack, turn, zones};
use sim_core::human::{abilities, mana};
use sim_core::ids::CardId;
use sim_core::state::Step;

const STRONGHOLD: &str = "Volrath's Stronghold";
const DREAD: &str = "Dread Presence";
const PRIEST: &str = "Priest of Yawgmoth";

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

fn play_land(g: &mut Game, p: PlayerId, name: &str) {
    let c = take(g, p, name);
    turn::play_land_card(g, p, c, "plays").unwrap();
    stack::settle_stack(g).unwrap();
}

/// the person's use of the Stronghold: Some(why) when it can't be done (or None when it was done or cancelled)
fn use_stronghold(g: &mut Game, l: PermId) -> Option<String> {
    let ab = abilities::land_abilities(g, P0, l);
    let a = ab.iter().find(|a| a.label.contains("top of your library")).expect("the Stronghold's ability is listed");
    (a.act)(g, P0, l).unwrap()
}

/// a person who picks the target whose text contains `want` (a creature card of the graveyard), passes priority and
/// declines everything else
fn picker(g: &mut Game, want: &'static str) -> std::sync::Arc<ScriptHuman> {
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| match &*r.kind {
        "priority" => Answer::Action(json!({"do": "pass"})),
        "target" => match r.choices.iter().position(|c| c.contains(want)) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        },
        _ => Answer::Decline,
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    h
}

// ================================================================== Volrath's Stronghold
fn stronghold_board() -> (Game, PermId, CardId, CardId) {
    let mut g = tbl();
    let l = lands(&mut g, P0, STRONGHOLD, 1, false)[0];
    let a = to_gy(&mut g, P0, "Sheoldred, the Apocalypse");
    let b = to_gy(&mut g, P0, "Llanowar Elves");
    to_gy(&mut g, P0, "Dark Ritual");
    pool(&mut g, P0, &[('B', 1), ('C', 1)]);
    (g, l, a, b)
}

#[test]
fn the_person_chooses_the_creature_card_pays_and_it_goes_on_top() {
    let (mut g, l, _a, b) = stronghold_board();
    let h = picker(&mut g, "Llanowar");
    assert_eq!(use_stronghold(&mut g, l), None);
    let asked: Vec<_> = h.asked().into_iter().filter(|r| &*r.kind == "target").collect();
    assert_eq!(asked.len(), 1, "one question: which creature card");
    assert_eq!(asked[0].choices.len(), 3, "the two creature cards and the way out (Dark Ritual is no creature card)");
    assert!(asked[0].choices.iter().all(|c| !c.contains("Dark Ritual")));
    assert_eq!(g.player(P0).library.last(), Some(&b), "the chosen card is on top of the library");
    assert!(!g.player(P0).gy.contains(&b));
    assert!(g.perm(l).tapped, "{{T}}");
    assert_eq!(pool_total(&g, P0), 0, "{{1}}{{B}} was paid from the pool");
}

#[test]
fn cancelling_the_question_pays_nothing_and_taps_nothing() {
    let (mut g, l, _a, _b) = stronghold_board();
    let top = g.player(P0).library.last().copied();
    picker(&mut g, "no such card");
    assert_eq!(use_stronghold(&mut g, l), None);
    assert!(!g.perm(l).tapped);
    assert_eq!(pool_total(&g, P0), 2, "nothing was paid");
    assert_eq!(g.player(P0).library.last().copied(), top);
}

#[test]
fn the_person_is_told_why_it_cannot_be_done() {
    // tapped
    let (mut g, l, _a, _b) = stronghold_board();
    g.perm_mut(l).tapped = true;
    assert!(use_stronghold(&mut g, l).unwrap().contains("tapped"));
    // no creature card
    let mut g = tbl();
    let l = lands(&mut g, P0, STRONGHOLD, 1, false)[0];
    to_gy(&mut g, P0, "Dark Ritual");
    pool(&mut g, P0, &[('B', 1), ('C', 1)]);
    assert!(use_stronghold(&mut g, l).unwrap().contains("creature card"));
    // no {B}
    let (mut g, l, _a, _b) = stronghold_board();
    g.player_mut(P0).pool.empty();
    pool(&mut g, P0, &[('C', 2)]);
    assert!(use_stronghold(&mut g, l).unwrap().contains("Can't activate"));
    assert!(!g.perm(l).tapped);
}

#[test]
fn a_rings_of_brighthearth_copy_chooses_a_new_card_and_both_go_on_top() {
    let (mut g, l, a, b) = stronghold_board();
    perm(&mut g, P0, "Rings of Brighthearth");
    pool(&mut g, P0, &[('C', 2)]);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.prompt.starts_with("Rings of Brighthearth: pay") {
            return Answer::Pick(0); // yes, pay {2} to copy it
        }
        if r.kind == "target" {
            // the original's target is Sheoldred; the copy's is Llanowar Elves
            let want = if r.prompt.contains("(copy)") { "Llanowar" } else { "Sheoldred" };
            return Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap());
        }
        Answer::Decline
    }));
    g.humans.add(P0, h.clone());
    assert_eq!(use_stronghold(&mut g, l), None);
    assert!(h.asked().iter().any(|r| r.prompt.contains("(copy)")), "the copy asked for a new target");
    let lib = &g.player(P0).library;
    assert_eq!(lib[lib.len() - 1], a, "the original resolves last: Sheoldred is on top");
    assert_eq!(lib[lib.len() - 2], b, "the copy's card is under it");
}

#[test]
fn the_rings_question_counts_untapped_swamps_for_the_two_mana_of_the_copy() {
    // the pool holds exactly {1}{B}; the {2} for the copy can only come from two untapped Swamps
    let (mut g, l, a, b) = stronghold_board();
    perm(&mut g, P0, "Rings of Brighthearth");
    let swamps = lands(&mut g, P0, "Swamp", 2, false);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.prompt.starts_with("Rings of Brighthearth: pay") {
            return Answer::Pick(0);
        }
        if r.kind == "target" {
            let want = if r.prompt.contains("(copy)") { "Llanowar" } else { "Sheoldred" };
            return Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap());
        }
        Answer::Decline
    }));
    g.humans.add(P0, h.clone());
    assert_eq!(use_stronghold(&mut g, l), None);
    assert!(h.asked().iter().any(|r| r.prompt.starts_with("Rings of Brighthearth: pay")), "Rings was offered");
    assert!(swamps.iter().all(|&s| g.perm(s).tapped), "the two Swamps paid for the copy");
    let lib = &g.player(P0).library;
    assert_eq!((lib[lib.len() - 1], lib[lib.len() - 2]), (a, b), "both resolved");
}

#[test]
fn the_rings_question_is_not_asked_when_the_copy_cannot_be_paid() {
    let (mut g, l, _a, _b) = stronghold_board();
    perm(&mut g, P0, "Rings of Brighthearth");
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.kind == "target" {
            return Answer::Pick(0);
        }
        Answer::Decline
    }));
    g.humans.add(P0, h.clone());
    assert_eq!(use_stronghold(&mut g, l), None);
    assert!(h.asked().iter().all(|r| !r.prompt.starts_with("Rings of Brighthearth")), "nothing to pay it with");
}

// ================================================================== Dread Presence
/// a person who answers the mode question with the mode whose text contains `mode` and the target question with the
/// choice whose text contains `target`
fn dread_person(g: &mut Game, mode: &'static str, target: &'static str) -> std::sync::Arc<ScriptHuman> {
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| match &*r.kind {
        "priority" => Answer::Action(json!({"do": "pass"})),
        "mode" => Answer::Pick(r.choices.iter().position(|c| c.contains(mode)).expect("the mode")),
        "target" => Answer::Pick(r.choices.iter().position(|c| c.contains(target)).expect("the target")),
        _ => Answer::Decline,
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    h
}

#[test]
fn the_person_chooses_to_draw_and_lose_a_life() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let h = dread_person(&mut g, "draw a card", "-");
    let (hand, life) = (g.player(P0).hand.len(), g.player(P0).life);
    play_land(&mut g, P0, "Swamp");
    let asked = h.asked();
    assert!(asked.iter().any(|r| &*r.kind == "mode"), "asked which mode");
    assert!(asked.iter().all(|r| &*r.kind != "target"), "the draw mode has no target");
    assert_eq!(g.player(P0).hand.len(), hand + 1);
    assert_eq!(g.player(P0).life, life - 1);
}

#[test]
fn the_person_chooses_two_damage_to_a_creature_and_gains_two() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let elves = perm(&mut g, P1, "Llanowar Elves");
    let h = dread_person(&mut g, "2 damage", "Llanowar");
    let life = g.player(P0).life;
    play_land(&mut g, P0, "Swamp");
    assert!(h.asked().iter().any(|r| &*r.kind == "target"), "asked for the target");
    assert!(!g.perm(elves).on_bf, "2 damage killed the 1/1");
    assert_eq!(g.player(P0).life, life + 2, "gained 2");
}

#[test]
fn the_person_may_aim_the_damage_at_a_player_and_at_themselves() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let target = g.player(P1).name.to_string();
    let target: &'static str = Box::leak(target.into_boxed_str());
    dread_person(&mut g, "2 damage", target);
    let (life, opp) = (g.player(P0).life, g.player(P1).life);
    play_land(&mut g, P0, "Swamp");
    assert_eq!(g.player(P1).life, opp - 2);
    assert_eq!(g.player(P0).life, life + 2);
}

#[test]
fn a_gone_target_means_the_whole_mode_does_nothing_and_no_life_is_gained() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let elves = perm(&mut g, P1, "Llanowar Elves");
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &["Swords to Plowshares"]);
    pool(&mut g, P1, &[('W', 1)]);
    let life = g.player(P0).life;
    // the person aims the damage at the Elves; with the trigger on the stack its opponent exiles them in response
    let h = Arc::new(ScriptHuman::from_fn(move |r| match &*r.kind {
        "priority" => Answer::Action(json!({"do": "pass"})),
        "mode" => Answer::Pick(r.choices.iter().position(|c| c.contains("2 damage")).unwrap()),
        "target" => Answer::Pick(r.choices.iter().position(|c| c.contains("Llanowar")).unwrap()),
        _ => Answer::Decline,
    }));
    g.humans.add(P0, h.clone());
    let responded = Arc::new(AtomicBool::new(false));
    let flag = responded.clone();
    let opponent = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if r.prompt.contains("Dread Presence") && !flag.swap(true, Ordering::SeqCst) {
                return Answer::Action(json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.kind == "target" {
            return Answer::Pick(r.choices.iter().position(|c| c.contains("Llanowar")).unwrap());
        }
        Answer::Decline
    }));
    g.humans.add(P1, opponent);
    play_land(&mut g, P0, "Swamp");
    assert!(responded.load(Ordering::SeqCst), "the opponent had priority with the trigger on the stack");
    assert!(!g.perm(elves).on_bf, "the response removed the target");
    assert_eq!(g.player(P0).life, life, "no damage was dealt and no life was gained");
}

// ================================================================== Priest of Yawgmoth
fn priest_board() -> (Game, PermId, PermId, PermId) {
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRIEST);
    let cheap = perm(&mut g, P0, "Lightning Greaves"); // mana value 2
    let dear = perm(&mut g, P0, "Sword of Feast and Famine"); // mana value 3
    (g, pr, cheap, dear)
}

fn priest_sources(g: &Game) -> Vec<mana::SourceInfo> {
    mana::sources(g, P0).into_iter().filter(|s| s.sacrifice).collect()
}

#[test]
fn the_person_is_offered_one_entry_for_each_artifact_they_could_sacrifice() {
    let (g, pr, _cheap, _dear) = priest_board();
    let s = priest_sources(&g);
    assert_eq!(s.len(), 2, "one entry per artifact");
    let mut names: Vec<_> = s.iter().map(|x| x.name.clone()).collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "Priest of Yawgmoth (sacrifice Lightning Greaves)",
            "Priest of Yawgmoth (sacrifice Sword of Feast and Famine)"
        ]
    );
    assert!(s.iter().all(|x| x.colours == "B"));
    let mut amounts: Vec<_> = s.iter().map(|x| x.amount).collect();
    amounts.sort();
    assert_eq!(amounts, vec![2, 3], "black mana equal to the artifact's mana value");
    assert_eq!(g.player(P0).perms.iter().position(|&m| m == pr), s[0].perm);
}

#[test]
fn tapping_an_entry_taps_the_priest_sacrifices_that_artifact_and_adds_black_mana() {
    let (mut g, pr, cheap, dear) = priest_board();
    let id = priest_sources(&g).into_iter().find(|s| s.amount == 3).unwrap().id;
    assert_eq!(mana::tap(&mut g, P0, id as i64, None).unwrap(), None);
    assert!(g.perm(pr).tapped, "{{T}}");
    assert!(!g.perm(dear).on_bf, "the artifact tapped for is sacrificed");
    assert!(g.perm(cheap).on_bf, "the other is kept");
    assert_eq!(g.player(P0).pool.text(), "{B}{B}{B}", "{{B}} equal to the mana value 3");
    assert!(priest_sources(&g).is_empty(), "tapped: the other entry is gone with it");
}

#[test]
fn the_automatic_payment_never_sacrifices_for_the_person() {
    let (mut g, pr, cheap, dear) = priest_board();
    seat(&mut g, P0, vec![pick(1)]); // the person says no to the sacrifice
    assert!(mana::can_tap_to_pay(&g, P0, 0, "B"), "payable: the sacrifice is asked at payment");
    assert!(!mana::tap_to_pay(&mut g, P0, 0, "B").unwrap());
    assert!(!g.perm(pr).tapped && g.perm(cheap).on_bf && g.perm(dear).on_bf);
    // with a Swamp it pays with the Swamp, as before
    let sw = lands(&mut g, P0, "Swamp", 1, false)[0];
    assert!(mana::tap_to_pay(&mut g, P0, 0, "B").unwrap());
    assert!(g.perm(sw).tapped);
    assert!(!g.perm(pr).tapped && g.perm(cheap).on_bf && g.perm(dear).on_bf);
}

#[test]
fn available_mana_counts_the_priest_once() {
    let (g, _pr, _cheap, _dear) = priest_board();
    assert_eq!(mana::available(&g, P0), 3, "one tap, for the larger artifact: not 2 + 3");
}

#[test]
fn a_summoning_sick_priest_is_not_offered() {
    let mut g = tbl();
    let c = take(&mut g, P0, PRIEST);
    zones::enter(&mut g, P0, c, zones::Enter { sick: true, ..Default::default() }).unwrap();
    perm(&mut g, P0, "Lightning Greaves");
    assert!(priest_sources(&g).is_empty());
}

#[test]
fn an_artifact_token_may_be_sacrificed_for_no_mana() {
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRIEST);
    let mut data = sim_core::state::PermData::default();
    data.set(sim_core::state::DataKey::Artifact, sim_core::state::Val::Bool(true));
    let spec = zones::Tokens { sick: false, types: vec!["servo"], data, ..zones::Tokens::new(1, 1) };
    let t = zones::make_tokens(&mut g, P0, spec).unwrap()[0];
    let s = priest_sources(&g);
    assert_eq!(s.len(), 1, "a Servo token is an artifact the person may sacrifice");
    assert_eq!(s[0].amount, 0, "its mana value is 0");
    assert_eq!(mana::tap(&mut g, P0, s[0].id as i64, None).unwrap(), None);
    assert!(g.perm(pr).tapped);
    assert!(!g.perm(t).on_bf, "the token was sacrificed (a sacrifice trigger would see it)");
    assert_eq!(pool_total(&g, P0), 0, "and no mana");
}

#[test]
fn a_treasure_food_or_clue_is_sacrificed_for_no_mana_and_leaves_the_count() {
    for kind in ["Treasure", "Food", "Clue"] {
        let mut g = tbl();
        let pr = perm(&mut g, P0, PRIEST);
        zones::make_artifact_tokens(&mut g, P0, kind, 2).unwrap();
        let count = |g: &Game| match kind {
            "Treasure" => g.player(P0).treasures,
            "Food" => g.player(P0).foods,
            _ => g.player(P0).clues,
        };
        assert_eq!(count(&g), 2);
        let s = priest_sources(&g);
        assert_eq!(s.len(), 1, "one entry for the kind, however many there are: {kind}");
        assert_eq!(s[0].amount, 0, "mana value 0");
        assert_eq!(mana::tap(&mut g, P0, s[0].id as i64, None).unwrap(), None);
        assert!(g.perm(pr).tapped);
        assert_eq!(count(&g), 1, "one {kind} was sacrificed");
        assert_eq!(pool_total(&g, P0), 0);
    }
}

#[test]
fn an_artifact_land_goes_to_the_graveyard_when_sacrificed() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    let l = lands(&mut g, P0, "Darksteel Citadel", 1, false)[0];
    let s = priest_sources(&g);
    assert_eq!(s.len(), 1);
    assert!(s[0].name.contains("Darksteel Citadel"));
    assert_eq!(mana::tap(&mut g, P0, s[0].id as i64, None).unwrap(), None);
    assert!(!g.perm(l).on_bf && !g.player(P0).lands.contains(&l));
    assert!(g.player(P0).gy.iter().any(|&c| &*g.db.get(c).name == "Darksteel Citadel"));
}

#[test]
fn two_priests_offer_two_different_artifacts_and_the_total_is_their_sum() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Lightning Greaves");
    perm(&mut g, P0, "Sword of Feast and Famine");
    assert_eq!(mana::available(&g, P0), 5, "2 + 3: each artifact once, one for each Priest");
    // tapping the first Priest for the Sword leaves the second one only the Greaves
    let id = priest_sources(&g).into_iter().find(|s| s.amount == 3).unwrap().id;
    assert_eq!(mana::tap(&mut g, P0, id as i64, None).unwrap(), None);
    let left = priest_sources(&g);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].amount, 2);
}

#[test]
fn paying_a_ward_the_person_may_decline_the_sacrifice() {
    use sim_core::engine::ward;
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRIEST);
    let a = perm(&mut g, P0, "Lightning Greaves");
    let target = perm(&mut g, P1, "Roaming Throne");
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(json!({"do": "pass"}))
        } else if r.prompt.contains("Sacrifice an artifact for mana") {
            Answer::Decline
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h.clone());
    assert!(!ward::pay_ward(&mut g, P0, target).unwrap(), "the person said no: the ward counters");
    assert!(!g.perm(pr).tapped && g.perm(a).on_bf, "nothing was sacrificed");
    assert!(h.asked().iter().any(|r| r.prompt.contains("Sacrifice an artifact for mana")), "the person was asked");
}

#[test]
fn a_ward_the_lands_pay_never_asks_about_the_priest() {
    use sim_core::engine::ward;
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Lightning Greaves");
    lands(&mut g, P0, "Swamp", 2, false);
    let target = perm(&mut g, P1, "Roaming Throne");
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    assert!(ward::pay_ward(&mut g, P0, target).unwrap());
    assert!(!g.perm(pr).tapped, "the Swamps paid");
    assert!(h.asked().iter().all(|r| !r.prompt.contains("Sacrifice an artifact for mana")));
}
