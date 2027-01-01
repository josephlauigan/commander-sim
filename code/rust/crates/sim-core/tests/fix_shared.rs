//! Engine audit fixes for the errors several of JD's decks share: Skullclamp, the token doublers, the life-drain loop,
//! Humans by printed type, mana sinks, combos that are not infinite, Isochron Scepter + Dramatic Reversal, and persist /
//! undying loops.

use sim_core::ai::act::perform;
use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::dsl::model::Ability;
use sim_core::engine::{cast, life, stack, turn, values, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const SCEPTER_LINE: &str = "Isochron Scepter + Dramatic Reversal";
const MONOLITH_LINE: &str = "Power Artifact / Rings of Brighthearth + Monolith";
const BOND_LINE: &str = "Sanguine Bond + Exquisite Blood";
const YAWG_LINE: &str = "Yawgmoth + undying loop + a death payoff";
const KIKI_LINE: &str = "Kiki-Jiki + Zealous Conscripts / Felidar / Resto";

fn loose(mut g: Game) -> Game {
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g
}

fn game() -> Game {
    loose(table(&["arzakon_retired", "kraum-tymna-blue-breach-midrange"]))
}

fn game_for(key: &str) -> Game {
    loose(table(&[key, "kraum-tymna-blue-breach-midrange"]))
}

fn four() -> Game {
    loose(table(&[
        "arzakon_retired",
        "kraum-tymna-blue-breach-midrange",
        "krenko-mono-red-goblins",
        "edgar-markov-mardu-vampires",
    ]))
}

/// A person who passes priority, says yes, and picks the first choice holding one of `want` (else the first); every
/// prompt and its choices are kept.
fn person(g: &mut Game, p: PlayerId, want: &'static [&'static str]) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        log.lock().unwrap().push(format!("{:?}", r.choices));
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        let hit = want.iter().find_map(|w| r.choices.iter().position(|c| c.contains(w)));
        Answer::Pick(hit.unwrap_or(0))
    }));
    g.humans.add(p, h);
    seen
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    for c in mana.chars() {
        g.player_mut(p).pool.add(c, 1);
    }
}

fn abilities(g: &mut Game, p: PlayerId, m: PermId) -> Vec<String> {
    human::abilities_of(g, p, m).unwrap().into_iter().map(|a| a.0).collect()
}

fn use_perm(g: &mut Game, p: PlayerId, m: PermId) -> Option<String> {
    let index = g.player(p).perms.iter().position(|&x| x == m).unwrap();
    human::apply(g, p, &serde_json::json!({"do":"use", "perm":index})).unwrap()
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).copied().filter(|&m| g.perm(m).name.contains(name)).collect()
}

fn tokens(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).token).collect()
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cards = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cards;
}

fn line_ready(g: &Game, p: PlayerId, line: &str) -> bool {
    let l = combos::all().iter().find(|c| c.name == line).unwrap();
    (l.ready)(g, p).0
}

fn go(g: &mut Game, p: PlayerId, line: &str) -> bool {
    let i = combos::all().iter().position(|c| c.name == line).unwrap();
    combos::attempt(g, p, i as i64).unwrap()
}

fn offered(g: &mut Game, p: PlayerId, label: &str) -> Option<sim_core::hooks::Opt> {
    brain::main_options(g, p, false).unwrap().into_iter().find(|o| o.label.contains(label))
}

// ================================================================== 1. Skullclamp
#[test]
fn ai_skullclamp_is_a_real_equip_and_the_clamp_stays() {
    let mut g = game_for("lurrus");
    lands(&mut g, P, "Plains", 1, false);
    let c = perm(&mut g, P, "Skullclamp");
    let t = token(&mut g, P, 1);
    let hand_n = g.player(P).hand.len();
    let o = offered(&mut g, P, "Skullclamp").expect("offered on an X/1");
    assert!(perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).on_bf, "2/0 dies");
    assert!(g.perm(c).on_bf && g.perm(c).attached.is_none(), "the clamp stays, unattached");
    assert_eq!(g.player(P).hand.len(), hand_n + 2);
}

#[test]
fn person_skullclamp_kills_an_x1_and_draws_two() {
    let mut g = game();
    let c = perm(&mut g, P, "Skullclamp");
    let t = token(&mut g, P, 1);
    person(&mut g, P, &[]);
    pool(&mut g, P, "C");
    let hand_n = g.player(P).hand.len();
    assert_eq!(use_perm(&mut g, P, c), None);
    assert!(!g.perm(t).on_bf, "2/0 dies");
    assert_eq!(g.player(P).hand.len(), hand_n + 2);
}

#[test]
fn skullclamp_draws_nothing_when_the_creature_is_exiled() {
    let mut g = game();
    let c = perm(&mut g, P, "Skullclamp");
    let t = token(&mut g, P, 3);
    g.perm_mut(c).attached = Some(t);
    let hand_n = g.player(P).hand.len();
    zones::exile_perm(&mut g, t).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).hand.len(), hand_n);
}

// ================================================================== 2. token doublers
#[test]
fn mondrak_doubles_treasures_ojer_taq_does_not_triple_them() {
    let mut g = game();
    perm(&mut g, P, "Ojer Taq, Deepest Foundation // Temple of Civilization");
    zones::add_treasure(&mut g, P, 1).unwrap();
    assert_eq!(g.player(P).treasures, 1, "a Treasure is no creature token");
    perm(&mut g, P, "Mondrak, Glory Dominus");
    zones::add_treasure(&mut g, P, 1).unwrap();
    assert_eq!(g.player(P).treasures, 3);
}

#[test]
fn mondrak_and_ojer_taq_make_six() {
    let mut g = game();
    perm(&mut g, P, "Ojer Taq, Deepest Foundation // Temple of Civilization");
    perm(&mut g, P, "Mondrak, Glory Dominus");
    token(&mut g, P, 1);
    assert_eq!(tokens(&g, P).len(), 6);
}

#[test]
fn elspeth_storm_slayer_doubles_tokens() {
    let mut g = game();
    perm(&mut g, P, "Elspeth, Storm Slayer");
    token(&mut g, P, 1);
    assert_eq!(tokens(&g, P).len(), 2);
}

#[test]
fn person_mondrak_gets_an_indestructible_counter() {
    let mut g = game();
    let m = perm(&mut g, P, "Mondrak, Glory Dominus");
    let a = perm(&mut g, P, "Sol Ring");
    let b = perm(&mut g, P, "Mind Stone");
    person(&mut g, P, &[]);
    pool(&mut g, P, "CWW");
    assert!(abilities(&mut g, P, m).iter().any(|x| x.contains("indestructible")));
    let life = g.player(P).life;
    assert_eq!(use_perm(&mut g, P, m), None);
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf, "two other artifacts were sacrificed");
    assert!(values::indestructible(&g, m));
    assert_eq!(g.player(P).life, life, "the {{W}} symbols were paid with mana");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.perm(m).on_bf);
}

#[test]
fn ai_mondrak_uses_spare_tokens_for_indestructible() {
    let mut g = game_for("lurrus");
    lands(&mut g, P, "Plains", 3, false);
    let m = perm(&mut g, P, "Mondrak, Glory Dominus");
    token(&mut g, P, 1); // two tokens with the doubling
    let o = offered(&mut g, P, "Mondrak").expect("the ability is offered");
    assert!(perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(values::indestructible(&g, m));
    assert!(tokens(&g, P).is_empty());
}

fn temple(g: &mut Game) -> PermId {
    let o = perm(g, P, "Ojer Taq, Deepest Foundation // Temple of Civilization");
    zones::die(g, o, "destroy").unwrap();
    stack::settle_stack(g).unwrap();
    let t = named(g, P, "Ojer Taq")[0];
    g.perm_mut(t).tapped = false;
    t
}

#[test]
fn temple_of_civilization_is_a_land_and_triples_nothing() {
    let mut g = game();
    let t = temple(&mut g);
    assert!(g.player(P).lands.contains(&t) && !g.is_creature(t));
    token(&mut g, P, 1);
    assert_eq!(tokens(&g, P).len(), 1, "the land face has no tripling");
}

#[test]
fn temple_of_civilization_transforms_after_three_attackers() {
    let mut g = game();
    let t = temple(&mut g);
    lands(&mut g, P, "Plains", 3, false);
    assert!(offered(&mut g, P, "Temple of Civilization").is_none(), "no attack this turn");
    let st = g.turn_stamp();
    g.player_mut(P).atk_count = (Some(st), 3);
    let o = offered(&mut g, P, "Temple of Civilization").expect("attacked with three creatures");
    assert!(perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(g.is_creature(t) && !g.player(P).lands.contains(&t), "Ojer Taq again");
    token(&mut g, P, 1);
    assert_eq!(tokens(&g, P).len(), 3);
}

#[test]
fn a_person_transforms_the_temple_of_civilization() {
    let mut g = game();
    let t = temple(&mut g);
    person(&mut g, P, &["Temple of Civilization", "transform"]);
    pool(&mut g, P, "WCC");
    let st = g.turn_stamp();
    g.player_mut(P).atk_count = (Some(st), 3);
    assert_eq!(sim_core::human::human::use_land(&mut g, P, t).unwrap(), None);
    stack::settle_stack(&mut g).unwrap();
    assert!(g.is_creature(t) && !g.player(P).lands.contains(&t), "Ojer Taq again");
}

// ================================================================== 3. the drain loop
#[test]
fn conqueror_and_vito_drain_every_opponent() {
    let mut g = four();
    perm(&mut g, P, "Bloodthirsty Conqueror");
    perm(&mut g, P, "Vito, Thorn of the Dusk Rose");
    life::lose_life(&mut g, Q, 1, Some(P), "drain", None).unwrap();
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.opps(P).next().is_none(), "all three are dead");
}

#[test]
fn the_loop_kills_through_a_huge_life_total() {
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    g.player_mut(Q).life = 1_000_000;
    life::gain(&mut g, P, 1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.player(Q).alive);
}

#[test]
fn the_loop_ends_when_the_opponent_cannot_lose() {
    // a Q whose life can't change ends the loop; a Q who loses life but not the game keeps it going for ever, and a
    // mandatory loop nobody can stop is a draw (CR 104.4b, 732.4)
    for (card, draw) in [("Herald of Eternal Dawn", true), ("life locked", false)] {
        let mut g = game();
        perm(&mut g, P, "Sanguine Bond");
        perm(&mut g, P, "Exquisite Blood");
        if card == "life locked" {
            g.player_mut(Q).life_locked = true;
        } else {
            perm(&mut g, Q, card);
        }
        life::gain(&mut g, P, 1).unwrap();
        stack::settle_stack(&mut g).unwrap();
        life::check_state(&mut g).unwrap();
        assert!(g.player(Q).alive && g.over == draw && g.winner.is_none(), "{card}");
    }
}

/// every card that turns a life gain into an opponent's life loss is one of the loop's drains: a new one missing from
/// the list would loop with Exquisite Blood without the loop's bounds
#[test]
fn every_drain_on_life_gain_is_known_to_the_loop() {
    // life-gain triggers that drain nobody
    const OTHERS: &[&str] = &[
        "Exemplar of Light",
        "Heliod, Sun-Crowned",
        "Leech Collector // Bloodletting",
        "Light of Promise",
        "Treebeard, Gracious Host",
        "Vanguard Seraph",
        "Well of Lost Dreams",
    ];
    let g = game();
    let mut unknown = vec![];
    for d in g.db.iter() {
        let compiled = d.abilities.iter().any(|a| {
            matches!(a, Ability::Triggered { event, effects, .. }
                if event == "gain_life" && format!("{effects:?}").to_lowercase().contains("lose"))
        });
        let coded = g.registry.get(d.id).is_some_and(|i| i.gain_life.is_some());
        let n: &str = &d.name;
        let other = OTHERS.contains(&n) || n == "Cleric Class";
        if (compiled || coded && !other) && !sim_core::impls::t4::DRAINERS.contains(&n) {
            unknown.push(n.to_string());
        }
    }
    assert!(unknown.is_empty(), "drains on life gain the loop does not know: {unknown:?}");
}

#[test]
fn south_wind_avatar_and_exquisite_blood_stop_when_the_opponent_cannot_lose() {
    let mut g = game();
    perm(&mut g, P, "South Wind Avatar");
    perm(&mut g, P, "Exquisite Blood");
    g.player_mut(Q).life_locked = true;
    life::gain(&mut g, P, 1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    g.player_mut(Q).life_locked = false;
    life::lose_life(&mut g, Q, 1, Some(P), "drain", None).unwrap();
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.player(Q).alive, "and it runs until the opponent is dead once they can lose");
}

#[test]
fn person_is_not_asked_the_loop_target_a_hundred_times() {
    let mut g = four();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    let seen = person(&mut g, P, &[]);
    life::gain(&mut g, P, 1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.opps(P).next().is_none());
    assert!(seen.lock().unwrap().len() <= 3, "{:?}", seen.lock().unwrap().len());
}

#[test]
fn the_bond_line_needs_a_real_starter_and_performs_it() {
    let mut g = game_for("yawgmoth-mono-black-aristocrats");
    lands(&mut g, P, "Swamp", 5, false);
    perm(&mut g, P, "Sanguine Bond");
    hand(&mut g, P, &["Exquisite Blood"]);
    assert!(!line_ready(&g, P, BOND_LINE), "nothing gains life or drains");
    perm(&mut g, P, "Blood Artist");
    assert!(!line_ready(&g, P, BOND_LINE), "no way to make a creature die");
    perm(&mut g, P, "Viscera Seer");
    assert!(line_ready(&g, P, BOND_LINE));
    assert!(go(&mut g, P, BOND_LINE));
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.player(Q).alive);
}

// ================================================================== 4. Humans
#[test]
fn mikaeus_pumps_a_non_human_and_no_untagged_human() {
    let mut g = game();
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    let priest = perm(&mut g, P, "Priest of Gix");
    let elves = perm(&mut g, P, "Llanowar Elves");
    let t = token(&mut g, P, 1);
    assert_eq!(values::epow(&g, priest), 2);
    assert_eq!(values::epow(&g, elves), 2);
    assert_eq!(values::epow(&g, t), 2);
    zones::die(&mut g, priest, "sac").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(named(&g, P, "Priest of Gix").is_empty());
}

// ================================================================== 5. mana sinks
fn monolith(g: &mut Game) {
    perm(g, P, "Rings of Brighthearth");
    perm(g, P, "Basalt Monolith");
    lands(g, P, "Island", 4, false);
}

#[test]
fn rocket_launcher_is_a_sink_only_since_your_last_turn_began() {
    let mut g = game_for("jin_gitaxias_retired");
    monolith(&mut g);
    library(&mut g, P, &["Island"; 10]);
    let r = perm(&mut g, P, "Rocket Launcher");
    g.perm_mut(r).sick = true; // it came in this turn
    assert!(!line_ready(&g, P, MONOLITH_LINE));
    g.perm_mut(r).sick = false;
    assert!(line_ready(&g, P, MONOLITH_LINE));
    assert!(go(&mut g, P, MONOLITH_LINE));
    assert_eq!(g.winner, Some(P));
}

#[test]
fn staff_of_domination_is_a_sink_when_it_can_draw_into_a_finisher() {
    let mut g = game_for("jin_gitaxias_retired");
    monolith(&mut g);
    perm(&mut g, P, "Staff of Domination");
    library(&mut g, P, &["Island"; 10]);
    assert!(!line_ready(&g, P, MONOLITH_LINE), "nothing to draw into");
    library(&mut g, P, &["Walking Ballista", "Island", "Island"]);
    assert!(line_ready(&g, P, MONOLITH_LINE));
    assert!(go(&mut g, P, MONOLITH_LINE));
    assert_eq!(g.winner, Some(P));
}

#[test]
fn stroke_of_genius_cannot_kill_three_players_alone() {
    let mut g = loose(table(&[
        "jin_gitaxias_retired",
        "kraum-tymna-blue-breach-midrange",
        "krenko-mono-red-goblins",
        "edgar-markov-mardu-vampires",
    ]));
    monolith(&mut g);
    library(&mut g, P, &["Island"; 10]);
    hand(&mut g, P, &["Stroke of Genius"]);
    assert!(!line_ready(&g, P, MONOLITH_LINE), "three opponents, no Ballista");
    library(&mut g, P, &["Walking Ballista", "Island"]);
    assert!(line_ready(&g, P, MONOLITH_LINE), "it draws into the Ballista");

    let mut g = game_for("jin_gitaxias_retired");
    monolith(&mut g);
    library(&mut g, P, &["Island"; 10]);
    hand(&mut g, P, &["Stroke of Genius"]);
    assert!(line_ready(&g, P, MONOLITH_LINE), "the only opponent can be made to draw out");
}

#[test]
fn person_rocket_launcher_pings_and_is_destroyed_at_the_end_step() {
    let mut g = game();
    let r = perm(&mut g, P, "Rocket Launcher");
    person(&mut g, P, &["kraum", "Kraum", "Tymna"]);
    pool(&mut g, P, "CCCC");
    g.perm_mut(r).sick = true;
    assert!(abilities(&mut g, P, r).is_empty(), "not controlled since the turn began");
    g.perm_mut(r).sick = false;
    let life = g.player(Q).life + g.player(P).life;
    assert_eq!(use_perm(&mut g, P, r), None);
    assert_eq!(g.player(Q).life + g.player(P).life, life - 1);
    assert!(g.perm(r).on_bf, "destroyed only at the next end step");
    assert_eq!(use_perm(&mut g, P, r), None, "it can be activated again before then");
    turn::end_step(&mut g, P).unwrap();
    assert!(!g.perm(r).on_bf);
}

#[test]
fn ai_rocket_launcher_finishes_a_low_opponent() {
    let mut g = game_for("jin_gitaxias_retired");
    perm(&mut g, P, "Rocket Launcher");
    lands(&mut g, P, "Island", 4, false);
    assert!(offered(&mut g, P, "Rocket Launcher").is_none(), "1 damage is not worth the card at 40 life");
    g.player_mut(Q).life = 2;
    let o = offered(&mut g, P, "Rocket Launcher").expect("two activations kill");
    assert!(perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    life::check_state(&mut g).unwrap();
    assert!(!g.player(Q).alive);
}

// ================================================================== 6. wins that are not there
#[test]
fn reflection_of_kiki_jiki_is_not_infinite() {
    let mut g = game();
    let f = perm(&mut g, P, "Fable of the Mirror-Breaker // Reflection of Kiki-Jiki");
    lands(&mut g, P, "Mountain", 10, false);
    hand(&mut g, P, &["Zealous Conscripts"]);
    // the Reflection side, on the battlefield since an earlier turn
    g.perm_mut(f).data.set(DataKey::Reflection, Val::Bool(true));
    g.perm_mut(f).data.set(DataKey::Flipped, Val::Int(1));
    g.player_mut(P).turns = 3;
    assert!(!line_ready(&g, P, KIKI_LINE));
    perm(&mut g, P, "Kiki-Jiki, Mirror Breaker");
    assert!(line_ready(&g, P, KIKI_LINE), "the real Kiki-Jiki still is");
}

#[test]
fn yawgmoth_with_only_blood_artist_runs_out_of_cards() {
    let mut g = four();
    perm(&mut g, P, "Yawgmoth, Thran Physician");
    perm(&mut g, P, "Butcher Ghoul");
    perm(&mut g, P, "Young Wolf");
    perm(&mut g, P, "Blood Artist");
    // 120 life, 60 cards, one drain a card: enough for one of the three, so the loop takes that one and no more
    library(&mut g, P, &["Swamp"; 60]);
    let mut one = g.clone();
    assert!(go(&mut one, P, YAWG_LINE));
    assert_eq!((one.opps(P).count(), one.over), (2, false));
    library(&mut g, P, &["Swamp"; 130]);
    assert!(line_ready(&g, P, YAWG_LINE));
    library(&mut g, P, &["Swamp"; 60]);
    perm(&mut g, P, "Zulaport Cutthroat");
    assert!(line_ready(&g, P, YAWG_LINE), "Zulaport hits every opponent");
}

// ================================================================== 7. Isochron Scepter + Dramatic Reversal
fn scepter_with(g: &mut Game, imprint: &str) -> PermId {
    let s = perm(g, P, "Isochron Scepter");
    let c = take(g, P, imprint);
    g.player_mut(P).exile.push(c);
    g.perm_mut(s).data.set(DataKey::Imprint, Val::Card(c));
    s
}

#[test]
fn the_scepter_loop_needs_no_blue_mana() {
    let mut g = game_for("jin_gitaxias_retired");
    let s = scepter_with(&mut g, "Dramatic Reversal");
    perm(&mut g, P, "Sol Ring");
    perm(&mut g, P, "Mind Stone");
    hand(&mut g, P, &["Walking Ballista"]);
    assert!(line_ready(&g, P, SCEPTER_LINE));
    g.perm_mut(s).tapped = true;
    assert!(!line_ready(&g, P, SCEPTER_LINE), "a tapped Scepter cannot start it");
}

#[test]
fn a_person_chooses_the_imprint() {
    let mut g = game();
    person(&mut g, P, &["Swords to Plowshares"]);
    hand(&mut g, P, &["Dramatic Reversal", "Swords to Plowshares"]);
    let s = perm(&mut g, P, "Isochron Scepter");
    stack::settle_stack(&mut g).unwrap();
    let want = card(&g, "Swords to Plowshares");
    assert_eq!(g.perm(s).data.get(DataKey::Imprint), Some(&Val::Card(want)));
}

#[test]
fn a_person_may_imprint_a_counterspell_or_nothing() {
    for want in ["Counterspell", "imprint nothing"] {
        let mut g = game();
        let w: &'static [&'static str] = if want == "Counterspell" { &["Counterspell"] } else { &["imprint nothing"] };
        person(&mut g, P, w);
        hand(&mut g, P, &["Dramatic Reversal", "Counterspell"]);
        let s = perm(&mut g, P, "Isochron Scepter");
        stack::settle_stack(&mut g).unwrap();
        let got = g.perm(s).data.get(DataKey::Imprint).cloned();
        let c = card(&g, "Counterspell");
        assert_eq!(got, (want == "Counterspell").then_some(Val::Card(c)), "{want}");
    }
}

#[test]
fn a_person_runs_the_reversal_loop_by_hand() {
    let mut g = game();
    person(&mut g, P, &[]);
    let s = scepter_with(&mut g, "Dramatic Reversal");
    let ring = perm(&mut g, P, "Sol Ring");
    pool(&mut g, P, "CCCC");
    for _ in 0..2 {
        g.perm_mut(ring).tapped = true;
        assert_eq!(use_perm(&mut g, P, s), None);
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.perm(ring).tapped && !g.perm(s).tapped, "Dramatic Reversal untapped them");
    }
    let c = card(&g, "Dramatic Reversal");
    assert!(g.player(P).exile.contains(&c), "the card stays imprinted");
    assert!(!g.player(P).gy.contains(&c), "the copy ceased to exist");
}

#[test]
fn dramatic_reversal_cast_from_hand_untaps_nonlands() {
    let mut g = game();
    let ring = perm(&mut g, P, "Sol Ring");
    let land = lands(&mut g, P, "Island", 1, true)[0];
    g.perm_mut(ring).tapped = true;
    let c = hand(&mut g, P, &["Dramatic Reversal"])[0];
    let _ = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    assert!(!g.perm(ring).tapped && g.perm(land).tapped);
    assert!(g.player(P).gy.contains(&c));
}

// ================================================================== 8. persist / undying
#[test]
fn a_real_persist_loop_is_not_stopped_at_ten() {
    let mut g = game();
    perm(&mut g, P, "Melira, Sylvok Outcast");
    perm(&mut g, P, "Kitchen Finks");
    for i in 0..30 {
        let f = named(&g, P, "Kitchen Finks");
        assert_eq!(f.len(), 1, "return {i}");
        zones::die(&mut g, f[0], "sac").unwrap();
        stack::settle_stack(&mut g).unwrap();
        life::check_state(&mut g).unwrap();
    }
    assert_eq!(named(&g, P, "Kitchen Finks").len(), 1);
}

#[test]
fn an_ai_creature_undies_again_once_its_counter_is_gone() {
    let mut g = game_for("mikaeus_retired");
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    perm(&mut g, P, "Triskelion");
    for i in 0..3 {
        let t = named(&g, P, "Triskelion")[0];
        g.perm_mut(t).plus = 0; // pinged away
        zones::die(&mut g, t, "sac").unwrap();
        stack::settle_stack(&mut g).unwrap();
        let back = named(&g, P, "Triskelion");
        assert_eq!(back.len(), 1, "return {i}");
        assert_eq!(g.perm(back[0]).plus, 4, "its three counters and undying's one");
    }
}

#[test]
fn an_endless_return_with_no_result_still_stops() {
    let mut g = game();
    perm(&mut g, P, "Solemnity"); // persist puts no counter on it
    perm(&mut g, Q, "Elesh Norn, Grand Cenobite"); // and it returns with no toughness
    perm(&mut g, P, "Kitchen Finks");
    life::check_state(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(named(&g, P, "Kitchen Finks").is_empty());
}
