//! Independent Oracle-based audit regressions for JD's own cards. Open gaps assert the correct behavior, never the current bug.
//! Oracle inputs: /tmp/handoff/ea/mine1..mine8.cards.md. Helpers copied from engine_audit_cedh.rs.

use sim_core::ai::{self, brain};
use sim_core::cards::Colors;
use sim_core::control::Answer;
use sim_core::engine::{cast, combat, life, mana, removal, stack, turn, values, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::human::{alt, human, legal, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, DataKey, Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game() -> Game {
    game_for("arzakon")
}

fn game_for(key: &str) -> Game {
    let mut g = table(&[key, "kraum-tymna-blue-breach-midrange"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn yard(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

/// The library is exactly these cards, the last one on top.
fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cards = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cards;
}

// cast_card is the engine's already-paid cast entry; payment is tested separately where relevant.
fn resolve(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
    c
}

/// A person who passes priority, says yes, and picks the first choice holding one of `want` (else the first).
fn person_wants(g: &mut Game, p: PlayerId, want: &'static [&'static str]) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        let hit = want.iter().find_map(|w| r.choices.iter().position(|c| c.contains(w)));
        Answer::Pick(hit.unwrap_or(0))
    }));
    g.humans.add(p, h.clone());
    h
}

fn person(g: &mut Game, p: PlayerId) -> Arc<ScriptHuman> {
    person_wants(g, p, &[])
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    for c in mana.chars() {
        g.player_mut(p).pool.add(c, 1);
    }
}

fn rich(g: &mut Game, p: PlayerId) {
    for c in "WUBRGC".chars() {
        g.player_mut(p).pool.add(c, 12);
    }
}

fn use_perm(g: &mut Game, p: PlayerId, m: PermId) -> Option<String> {
    let index = g.player(p).perms.iter().position(|&x| x == m).unwrap();
    human::apply(g, p, &serde_json::json!({"do":"use", "perm":index})).unwrap()
}

fn abilities(g: &mut Game, p: PlayerId, m: PermId) -> Vec<String> {
    human::abilities_of(g, p, m).unwrap().into_iter().map(|a| a.0).collect()
}

fn controls(g: &Game, p: PlayerId, name: &str) -> bool {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).any(|&m| g.perm(m).name == name)
}

fn tokens(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).token).collect()
}

fn tok(g: &mut Game, p: PlayerId, pow: i32, tgh: i32, f: impl FnOnce(&mut zones::Tokens)) -> PermId {
    let mut t = zones::Tokens { sick: false, tgh: Some(tgh), ..zones::Tokens::new(1, pow) };
    f(&mut t);
    zones::make_tokens(g, p, t).unwrap()[0]
}

fn options(g: &mut Game) -> Vec<Opt> {
    let opts = brain::main_options(g, P, false).unwrap();
    println!("AI options: {:?}", opts.iter().map(|o| (&o.label, o.utility)).collect::<Vec<_>>());
    let candidates: Vec<_> = opts.iter().enumerate().map(|(i, o)| (o.utility, i)).collect();
    let temperature = ai::temp(g, P);
    let selected = ai::sample(&mut g.rng, &candidates, temperature).unwrap();
    println!("Adaptive sampled choice: {}", opts[selected].label);
    opts
}

fn offers(g: &mut Game, name: &str) -> bool {
    options(g).iter().any(|o| o.label.contains(name))
}

// ================================================================== positions the brief requires
#[test]
#[ignore = "engine audit: Zirda cost reduction, open"]
fn zirda_reduces_a_nonmana_ability_by_two() {
    // Oracle: abilities you activate that aren't mana abilities cost {2} less. Planar Portal {6} costs {4}.
    let mut g = game();
    perm(&mut g, P, "Zirda, the Dawnwaker");
    let portal = perm(&mut g, P, "Planar Portal");
    library(&mut g, P, &["Demonic Tutor"]);
    person(&mut g, P);
    pool(&mut g, P, "CCCC");
    let why = use_perm(&mut g, P, portal);
    assert_eq!(why, None, "Planar Portal costs four under Zirda");
    assert_eq!(g.player(P).hand.len(), 1);
}

#[test]
#[ignore = "engine audit: Zirda can't block ability, open"]
fn zirda_offers_cant_block() {
    // Oracle: {1}, {T}: Target creature can't block this turn.
    let mut g = game();
    let z = perm(&mut g, P, "Zirda, the Dawnwaker");
    token(&mut g, Q, 2);
    person(&mut g, P);
    pool(&mut g, P, "C");
    assert!(!abilities(&mut g, P, z).is_empty(), "Zirda has a {{1}}, {{T}} ability");
}

#[test]
#[ignore = "engine audit: Skullclamp stats, open"]
fn skullclamp_gives_plus_one_minus_one() {
    let mut g = game();
    let c = perm(&mut g, P, "Skullclamp");
    let t = token(&mut g, P, 3);
    g.perm_mut(c).attached = Some(t);
    assert_eq!((values::epow(&g, t), values::etgh(&g, t)), (4, 2), "equipped creature gets +1/-1");
}

#[test]
#[ignore = "engine audit: Skullclamp death draw, open"]
fn skullclamp_draws_two_when_the_equipped_creature_dies() {
    let mut g = game();
    let c = perm(&mut g, P, "Skullclamp");
    let t = token(&mut g, P, 3);
    g.perm_mut(c).attached = Some(t);
    let n = g.player(P).hand.len();
    zones::die(&mut g, t, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).hand.len(), n + 2, "the equipped creature died");
}

#[test]
#[ignore = "engine audit: Skullclamp equip for a person, open"]
fn skullclamp_can_be_equipped_by_a_person() {
    let mut g = game();
    let c = perm(&mut g, P, "Skullclamp");
    token(&mut g, P, 3);
    person(&mut g, P);
    pool(&mut g, P, "C");
    let a = abilities(&mut g, P, c);
    assert!(a.iter().any(|x| x.contains("Equip")), "Skullclamp has Equip {{1}}: {a:?}");
}

fn drain_pair(pair: [&str; 2]) -> i32 {
    let mut g = game();
    for n in pair {
        perm(&mut g, P, n);
    }
    person(&mut g, P);
    life::gain(&mut g, P, 1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    println!("{pair:?}: own life {}, opponent {}, alive {}", g.player(P).life, g.player(Q).life, g.player(Q).alive);
    if g.player(Q).alive { g.player(Q).life } else { 0 }
}

#[test]
#[ignore = "engine audit: Sanguine Bond and Exquisite Blood depth guard, open"]
fn person_sanguine_bond_and_exquisite_blood_drain_to_death() {
    // Each trigger causes the other; the loop ends only when no opponent is left.
    assert_eq!(drain_pair(["Sanguine Bond", "Exquisite Blood"]), 0, "one life gained kills the opponent");
}

#[test]
#[ignore = "engine audit: Sanguine Bond and Exquisite Blood depth guard, open"]
fn ai_seat_sanguine_bond_and_exquisite_blood_drain_to_death() {
    // The same loop without the combo shortcut, on a seat no person plays.
    let mut g = game();
    perm(&mut g, P, "Sanguine Bond");
    perm(&mut g, P, "Exquisite Blood");
    life::gain(&mut g, P, 1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    println!("AI seat: own life {}, opponent {}", g.player(P).life, g.player(Q).life);
    assert!(!g.player(Q).alive, "one life gained kills the opponent");
}

#[test]
#[ignore = "engine audit: Donate without code, open"]
fn donate_gives_the_chosen_permanent_to_the_chosen_player() {
    // Oracle: target player gains control of target permanent you control.
    let mut g = game();
    let ill = perm(&mut g, P, "Illusions of Grandeur");
    let h = person_wants(&mut g, P, &["Illusions of Grandeur"]);
    rich(&mut g, P);
    let c = hand(&mut g, P, &["Donate"])[0];
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    println!("asked: {:?}", h.asked().iter().filter(|r| r.kind != "priority").map(|r| &r.prompt).collect::<Vec<_>>());
    assert_eq!(g.perm(ill).owner, Q, "the opponent controls Illusions of Grandeur");
}

#[test]
#[ignore = "engine audit: Illusions of Grandeur cumulative upkeep, open"]
fn illusions_of_grandeur_is_sacrificed_when_its_upkeep_is_unpaid() {
    // Oracle: cumulative upkeep {2}.
    let mut g = game();
    let ill = perm(&mut g, P, "Illusions of Grandeur");
    assert_eq!(g.player(P).life, 60, "setup: the enter trigger works");
    turn::upkeep(&mut g, P).unwrap();
    assert!(!g.perm(ill).on_bf, "no mana: the first upkeep of {{2}} cannot be paid");
}

#[test]
#[ignore = "engine audit: Illusions of Grandeur leaves trigger, open"]
fn illusions_of_grandeur_costs_twenty_life_when_it_leaves() {
    let mut g = game();
    let ill = perm(&mut g, P, "Illusions of Grandeur");
    zones::die(&mut g, ill, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).life, 40, "its controller loses the 20 life again");
}

#[test]
#[ignore = "engine audit: Opalescence without code, open"]
fn opalescence_animates_other_enchantments() {
    let mut g = game();
    let study = perm(&mut g, P, "Rhystic Study");
    let op = perm(&mut g, P, "Opalescence");
    assert!(g.is_creature(study), "each other non-Aura enchantment is a creature");
    assert_eq!((values::epow(&g, study), values::etgh(&g, study)), (3, 3), "power and toughness equal mana value");
    assert!(!g.is_creature(op));
}

#[test]
#[ignore = "engine audit: Parallax Wave without code, open"]
fn parallax_wave_exiles_a_creature_until_it_leaves() {
    let mut g = game();
    let theirs = perm(&mut g, Q, "Solemn Simulacrum");
    let w = perm(&mut g, P, "Parallax Wave");
    person_wants(&mut g, P, &["Solemn Simulacrum"]);
    assert_eq!(use_perm(&mut g, P, w), None, "a fade counter can be removed");
    assert!(!g.perm(theirs).on_bf, "target creature is exiled");
    zones::die(&mut g, w, "destroy").unwrap();
    assert!(controls(&g, Q, "Solemn Simulacrum"), "the exiled card returns when Wave leaves");
}

#[test]
#[ignore = "engine audit: Mondrak doubling, open"]
fn mondrak_doubles_tokens() {
    let mut g = game();
    perm(&mut g, P, "Mondrak, Glory Dominus");
    token(&mut g, P, 1);
    assert_eq!(tokens(&g, P).len(), 2, "twice that many tokens");
}

#[test]
#[ignore = "engine audit: Ojer Taq tripling, open"]
fn ojer_taq_triples_creature_tokens() {
    let mut g = game();
    perm(&mut g, P, "Ojer Taq, Deepest Foundation // Temple of Civilization");
    token(&mut g, P, 1);
    assert_eq!(tokens(&g, P).len(), 3, "three times that many creature tokens");
}

#[test]
#[ignore = "engine audit: Ojer Taq return as a land, open"]
fn ojer_taq_returns_as_its_land_when_it_dies() {
    let mut g = game();
    let o = perm(&mut g, P, "Ojer Taq, Deepest Foundation // Temple of Civilization");
    zones::die(&mut g, o, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    let back = g.player(P).perms.iter().chain(&g.player(P).lands).any(|&m| {
        (g.perm(m).name.contains("Ojer Taq") || g.perm(m).name.contains("Temple of Civilization")) && g.perm(m).tapped
    });
    assert!(back, "it returns tapped and transformed");
}

#[test]
#[ignore = "engine audit: Enduring Innocence draw, open"]
fn enduring_innocence_draws_once_each_turn_for_a_small_creature() {
    let mut g = game();
    perm(&mut g, P, "Enduring Innocence");
    let n = g.player(P).hand.len();
    token(&mut g, P, 1);
    token(&mut g, P, 1);
    assert_eq!(g.player(P).hand.len(), n + 1, "one draw, only once each turn");
}

#[test]
#[ignore = "engine audit: Enduring Innocence return, open"]
fn enduring_innocence_returns_as_an_enchantment() {
    let mut g = game();
    let e = perm(&mut g, P, "Enduring Innocence");
    zones::die(&mut g, e, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(controls(&g, P, "Enduring Innocence"), "it returns, as only an enchantment");
}

#[test]
#[ignore = "engine audit: Academy Rector tutors on entering, open"]
fn academy_rector_does_not_tutor_when_it_enters() {
    let mut g = game();
    library(&mut g, P, &["Rhystic Study"]);
    perm(&mut g, P, "Academy Rector");
    assert_eq!(g.player(P).library.len(), 1, "Rector has no enter trigger");
}

#[test]
#[ignore = "engine audit: Academy Rector dies trigger, open"]
fn academy_rector_fetches_an_enchantment_onto_the_battlefield_when_it_dies() {
    let mut g = game();
    let r = perm(&mut g, P, "Academy Rector");
    library(&mut g, P, &["Rhystic Study"]);
    zones::die(&mut g, r, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(controls(&g, P, "Rhystic Study"), "the enchantment enters the battlefield");
}

#[test]
#[ignore = "engine audit: Bag of Holding discard trigger, open"]
fn bag_of_holding_exiles_discarded_cards() {
    let mut g = game();
    perm(&mut g, P, "Bag of Holding");
    let c = hand(&mut g, P, &["Demonic Tutor"])[0];
    zones::discard_cards(&mut g, P, &[c]).unwrap();
    assert!(!g.player(P).gy.contains(&c), "a discarded card is exiled from the graveyard");
}

#[test]
#[ignore = "engine audit: Bag of Holding bounces the table, open"]
fn bag_of_holding_does_not_bounce_the_table() {
    // Oracle: {4}, {T}, sacrifice: return all cards exiled with this artifact to their owner's hand.
    let mut g = game();
    let bag = perm(&mut g, P, "Bag of Holding");
    let mine = perm(&mut g, P, "Sol Ring");
    let theirs = perm(&mut g, Q, "Solemn Simulacrum");
    person_wants(&mut g, P, &["{4}"]);
    pool(&mut g, P, "CCCC");
    use_perm(&mut g, P, bag);
    assert!(g.perm(mine).on_bf && g.perm(theirs).on_bf, "nothing was exiled with the Bag: no permanent moves");
}

#[test]
#[ignore = "engine audit: Replenish refused for a person, open"]
fn person_replenish_returns_every_enchantment() {
    let mut g = game();
    yard(&mut g, P, "Rhystic Study");
    yard(&mut g, P, "Phyrexian Arena");
    person(&mut g, P);
    rich(&mut g, P);
    let c = hand(&mut g, P, &["Replenish"])[0];
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "card":0})).unwrap(), None);
    assert!(g.player(P).gy.contains(&c));
    assert!(controls(&g, P, "Rhystic Study") && controls(&g, P, "Phyrexian Arena"), "all enchantments return");
}

#[test]
#[ignore = "engine audit: Replenish reanimates a creature for a person, open"]
fn person_replenish_does_not_reanimate_a_creature() {
    let mut g = game();
    yard(&mut g, P, "Solemn Simulacrum");
    yard(&mut g, P, "Rhystic Study");
    person(&mut g, P);
    rich(&mut g, P);
    hand(&mut g, P, &["Replenish"]);
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "card":0})).unwrap(), None);
    assert!(controls(&g, P, "Rhystic Study") && !controls(&g, P, "Solemn Simulacrum"), "enchantments only");
}

#[test]
fn seat_without_a_person_replenish_returns_every_enchantment() {
    // Control for the two tests above: the paid cast path itself.
    let mut g = game();
    yard(&mut g, P, "Rhystic Study");
    yard(&mut g, P, "Phyrexian Arena");
    resolve(&mut g, P, "Replenish");
    assert!(controls(&g, P, "Rhystic Study") && controls(&g, P, "Phyrexian Arena"));
}

#[test]
#[ignore = "engine audit: empty mana cost read as {0}, open"]
fn cards_without_a_mana_cost_cannot_be_cast_from_hand() {
    // CR 202.1b: a nonexistent mana cost cannot be paid. The graveyard holds a creature, so no other check refuses.
    let mut castable = vec![];
    for name in ["Profane Tutor", "Resurgent Belief"] {
        let mut g = game();
        yard(&mut g, P, "Solemn Simulacrum");
        yard(&mut g, P, "Rhystic Study");
        person(&mut g, P);
        let c = hand(&mut g, P, &[name])[0];
        if legal::check_cast(&mut g, P, c, "hand").is_none() {
            castable.push(name);
        }
    }
    assert!(castable.is_empty(), "castable from hand for nothing: {castable:?}");
}

#[test]
#[ignore = "engine audit: Profane Tutor free for a person, open"]
fn person_profane_tutor_is_not_a_free_tutor() {
    // The whole person path with an empty pool: no card may be found.
    let mut g = game();
    library(&mut g, P, &["Sol Ring"]);
    person(&mut g, P);
    hand(&mut g, P, &["Profane Tutor"]);
    let why = human::apply(&mut g, P, &serde_json::json!({"do":"cast", "card":0})).unwrap();
    println!("Profane Tutor with no mana: {why:?}, hand {}", g.player(P).hand.len());
    assert_eq!(g.player(P).library.len(), 1, "nothing was paid, so nothing is found");
}

#[test]
#[ignore = "engine audit: suspend behind the AI condition (Resurgent Belief), open"]
fn person_can_suspend_resurgent_belief_with_an_empty_graveyard() {
    // Oracle: Suspend 2—{1}{W}, with no condition on the graveyard.
    let mut g = game();
    person(&mut g, P);
    pool(&mut g, P, "WW");
    let c = hand(&mut g, P, &["Resurgent Belief"])[0];
    let a = alt::hand_alts(&mut g, P, c).unwrap();
    assert!(a.iter().any(|x| x.0.to_lowercase().contains("suspend")), "suspend is always legal with {{1}}{{W}}");
}

#[test]
fn suspended_resurgent_belief_returns_enchantments() {
    let mut g = game();
    yard(&mut g, P, "Rhystic Study");
    let c = take(&mut g, P, "Resurgent Belief");
    g.player_mut(P).exile.push(c);
    g.player_mut(P).suspended.push((c, 1));
    turn::upkeep(&mut g, P).unwrap();
    assert!(controls(&g, P, "Rhystic Study"), "the last counter came off: every enchantment returns");
}

fn cast_at(g: &mut Game, name: &str, want: &'static [&'static str]) -> Option<String> {
    person_wants(g, P, want);
    rich(g, P);
    let c = hand(g, P, &[name])[0];
    human::cast(g, P, c, "hand").unwrap()
}

#[test]
#[ignore = "engine audit: dmgN removal without a toughness check (Abrade), open"]
fn abrade_does_not_kill_a_toughness_five_creature() {
    let mut g = game();
    let m = token(&mut g, Q, 5);
    assert_eq!(cast_at(&mut g, "Abrade", &["damage"]), None);
    assert!(g.perm(m).on_bf, "3 damage does not kill a 5/5");
}

#[test]
#[ignore = "engine audit: Abrade artifact mode for a person, open"]
fn abrade_can_destroy_a_noncreature_artifact_for_a_person() {
    let mut g = game();
    let m = perm(&mut g, Q, "Sol Ring");
    let why = cast_at(&mut g, "Abrade", &["Sol Ring"]);
    assert_eq!(why, None);
    assert!(!g.perm(m).on_bf);
}

#[test]
#[ignore = "engine audit: Cut Down limit, open"]
fn cut_down_only_targets_total_five_or_less() {
    let mut g = game();
    let small = tok(&mut g, Q, 2, 3, |_| {});
    let big = tok(&mut g, Q, 3, 3, |_| {});
    let c = card(&g, "Cut Down");
    let person: Vec<PermId> = legal::spell_targets(&g, P, c)
        .unwrap()
        .into_iter()
        .filter_map(|t| if let sim_core::human::Target::Perm(m) = t { Some(m) } else { None })
        .collect();
    let bot = removal::legal_targets(&g, P, "destroy", "c", false, Some(c));
    assert!(person.contains(&small) && bot.contains(&small), "2/3 is legal");
    assert!(!person.contains(&big) && !bot.contains(&big), "3/3 is not: person {person:?}, AI {bot:?}");
}

#[test]
#[ignore = "engine audit: compiled loyalty abilities missing for a person, open"]
fn person_is_offered_compiled_loyalty_abilities() {
    // Shared cause: dsl::human_abilities lists only Activated abilities.
    let mut missing = vec![];
    for name in ["Elspeth, Storm Slayer", "Elspeth Tirel"] {
        let mut g = game();
        let w = perm(&mut g, P, name);
        person(&mut g, P);
        if abilities(&mut g, P, w).is_empty() {
            missing.push(name);
        }
    }
    assert!(missing.is_empty(), "planeswalkers a person cannot use: {missing:?}");
}

#[test]
#[ignore = "engine audit: Academy Ruins for a person, open"]
fn person_academy_ruins_offers_its_ability() {
    let mut g = game();
    let l = lands(&mut g, P, "Academy Ruins", 1, false)[0];
    let ring = yard(&mut g, P, "Sol Ring");
    person_wants(&mut g, P, &["Sol Ring"]);
    pool(&mut g, P, "UC");
    assert_eq!(human::use_land(&mut g, P, l).unwrap(), None);
    assert_eq!(g.player(P).library.last(), Some(&ring), "the artifact goes on top of the library");
}

#[test]
#[ignore = "engine audit: Dark Depths for a person, open"]
fn person_dark_depths_removes_an_ice_counter() {
    let mut g = game();
    let l = lands(&mut g, P, "Dark Depths", 1, false)[0];
    person(&mut g, P);
    pool(&mut g, P, "CCC");
    assert_eq!(human::use_land(&mut g, P, l).unwrap(), None, "{{3}}: remove an ice counter");
}

#[test]
#[ignore = "engine audit: Mikaeus reads Tag::Human (Priest of Gix), open"]
fn mikaeus_does_not_affect_priest_of_gix() {
    // Oracle: other non-Human creatures; Priest of Gix is a Phyrexian Human Cleric Minion.
    let mut g = game();
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    let m = perm(&mut g, P, "Priest of Gix");
    assert_eq!(values::epow(&g, m), 2, "no +1/+1 for a Human");
    zones::die(&mut g, m, "sac").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!controls(&g, P, "Priest of Gix"), "no undying for a Human");
}

#[test]
#[ignore = "engine audit: Ultima without code, open"]
fn ultima_destroys_artifacts_and_creatures() {
    let mut g = game();
    let a = perm(&mut g, Q, "Sol Ring");
    let b = token(&mut g, Q, 5);
    let keep = perm(&mut g, Q, "Rhystic Study");
    resolve(&mut g, P, "Ultima");
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf && g.perm(keep).on_bf, "all artifacts and creatures are destroyed");
}

#[test]
#[ignore = "engine audit: Final Parting without code, open"]
fn final_parting_finds_two_cards() {
    let mut g = game();
    library(&mut g, P, &["Sol Ring", "Solemn Simulacrum"]);
    resolve(&mut g, P, "Final Parting");
    assert_eq!(g.player(P).library.len(), 0, "two cards leave the library");
    assert_eq!((g.player(P).hand.len(), g.player(P).gy.len()), (1, 2), "one to hand, one (and Parting) in the yard");
}

#[test]
#[ignore = "engine audit: spell count spans turns (Trouble in Pairs), open"]
fn trouble_in_pairs_counts_spells_within_one_turn() {
    let mut g = game();
    perm(&mut g, P, "Trouble in Pairs");
    g.active = Some(Q);
    turn::step_start(&mut g, Q).unwrap();
    resolve(&mut g, Q, "Lotus Petal"); // the opponent's own turn: first spell
    g.active = Some(P);
    turn::step_start(&mut g, P).unwrap(); // a new turn begins
    let n = g.player(P).hand.len();
    resolve(&mut g, Q, "Dark Ritual"); // the first spell of this turn
    assert_eq!(g.player(P).hand.len(), n, "one spell on each of two turns is no pair");
    resolve(&mut g, Q, "Dark Ritual");
    assert_eq!(g.player(P).hand.len(), n + 1, "the second spell of this turn draws");
}

// ================================================================== other high-impact findings, one test for each shared cause
#[test]
#[ignore = "engine audit: cards with unparsed text and no code, open"]
fn cards_with_no_code_do_what_their_text_says() {
    // Shared cause: unparsed Oracle text with no card code registers a vanilla permanent or an empty spell.
    let mut silent: Vec<&str> = vec![];
    {
        let mut g = game();
        perm(&mut g, P, "Spawnbed Protector");
        turn::end_step(&mut g, P).unwrap();
        if tokens(&g, P).is_empty() {
            silent.push("Spawnbed Protector: end-step Scions");
        }
    }
    {
        let mut g = game();
        hand(&mut g, Q, &["Demonic Tutor"]);
        perm(&mut g, P, "Kitesail Freebooter");
        if g.player(Q).hand.len() == 1 {
            silent.push("Kitesail Freebooter: enters trigger");
        }
    }
    {
        let mut g = game();
        perm(&mut g, P, "Glaring Fleshraker");
        resolve(&mut g, P, "Sol Ring");
        if tokens(&g, P).is_empty() {
            silent.push("Glaring Fleshraker: colourless cast trigger");
        }
    }
    {
        let mut g = game();
        perm(&mut g, P, "Pactdoll Terror");
        perm(&mut g, P, "Sol Ring");
        if g.player(Q).life == 40 {
            silent.push("Pactdoll Terror: drain");
        }
    }
    {
        let mut g = game();
        let m = perm(&mut g, P, "Purphoros, Bronze-Blooded");
        if g.is_creature(m) {
            silent.push("Purphoros, Bronze-Blooded: devotion");
        }
    }
    {
        let mut g = game();
        let m = perm(&mut g, P, "Dragon's Rage Channeler");
        for n in ["Forest", "Sol Ring", "Demonic Tutor", "Brainstorm", "Rhystic Study"] {
            yard(&mut g, P, n);
        }
        if values::epow(&g, m) != 3 {
            silent.push("Dragon's Rage Channeler: delirium");
        }
    }
    {
        let mut g = game();
        perm(&mut g, P, "Court of Cunning");
        if g.monarch != Some(P) {
            silent.push("Court of Cunning: monarch");
        }
    }
    {
        let mut g = game();
        let t = perm(&mut g, Q, "Thran Dynamo");
        resolve(&mut g, P, "Elspeth Conquers Death");
        if g.perm(t).on_bf {
            silent.push("Elspeth Conquers Death: chapter I");
        }
    }
    {
        let mut g = game();
        resolve(&mut g, P, "Three Blind Mice");
        assert_eq!(tokens(&g, P).len(), 1, "setup: chapter I");
        turn::continue_turn(&mut g, P, Step::Start).unwrap();
        if tokens(&g, P).len() < 2 {
            silent.push("Three Blind Mice: chapter II");
        }
    }
    {
        let mut g = game();
        yard(&mut g, P, "Solemn Simulacrum");
        resolve(&mut g, P, "Corpse Dance");
        if !controls(&g, P, "Solemn Simulacrum") {
            silent.push("Corpse Dance: returns the top creature card");
        }
    }
    {
        let mut g = game();
        let w = perm(&mut g, P, "Ichor Wellspring");
        let n = g.player(P).hand.len();
        zones::die(&mut g, w, "destroy").unwrap();
        stack::settle_stack(&mut g).unwrap();
        if g.player(P).hand.len() == n {
            silent.push("Ichor Wellspring: draw on leaving");
        }
    }
    assert!(silent.is_empty(), "missing: {silent:#?}");
}

#[test]
#[ignore = "engine audit: power and toughness missing from card data, open"]
fn printed_power_and_toughness_match_the_card() {
    // Shared cause: a record without a cached P/T becomes 1/1, and toughness defaults to power.
    let g = game();
    let mut wrong = vec![];
    for (name, p, t) in [
        ("Bygone Colossus", 9, 9),
        ("Samut, Tyrant of Naktamun", 2, 1),
        ("Stiltzkin, Moogle Merchant", 1, 2),
        ("Restoration Angel", 3, 4),
        ("Solitude", 3, 2),
    ] {
        let d = g.db.get(card(&g, name));
        if (d.pow, d.tgh) != (p, t) {
            wrong.push(format!("{name}: {}/{} for {p}/{t}", d.pow, d.tgh));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "engine audit: Beast of Burden size, open"]
fn beast_of_burden_counts_creatures() {
    let mut g = game();
    let b = perm(&mut g, P, "Beast of Burden");
    assert_eq!((values::epow(&g, b), values::etgh(&g, b)), (1, 1), "the only creature on the battlefield is itself");
}

#[test]
#[ignore = "engine audit: tag tut read as an enters search (Conduit of Ruin), open"]
fn enters_tutors_do_not_replace_other_triggers() {
    // Shared cause: tag tut= is read as an enters search to hand. Conduit of Ruin searches on cast, to the library's top.
    let mut g = game();
    library(&mut g, P, &["Llanowar Elves"]);
    perm(&mut g, P, "Conduit of Ruin");
    assert!(g.player(P).hand.is_empty(), "Conduit of Ruin has no enters trigger, and Elves are not colourless");
}

#[test]
#[ignore = "engine audit: search filters (Trinket Mage, Wood Elves), open"]
fn compiled_search_filters_keep_their_limits() {
    let mut wrong = vec![];
    let mut g = game();
    library(&mut g, P, &["Thran Dynamo"]);
    perm(&mut g, P, "Trinket Mage");
    if !g.player(P).hand.is_empty() {
        wrong.push("Trinket Mage took a four-mana artifact");
    }
    let mut g = game();
    library(&mut g, P, &["Island"]);
    perm(&mut g, P, "Wood Elves");
    if !g.player(P).lands.is_empty() {
        wrong.push("Wood Elves took an Island");
    }
    let mut g = game();
    library(&mut g, P, &["Overgrown Tomb"]);
    perm(&mut g, P, "Wood Elves");
    if g.player(P).lands.is_empty() {
        wrong.push("Wood Elves missed a nonbasic Forest");
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "engine audit: Gravecrawler only with a sacrifice outlet, open"]
fn gravecrawler_needs_only_a_zombie() {
    let mut g = game();
    let c = yard(&mut g, P, "Gravecrawler");
    perm(&mut g, P, "Mikaeus, the Unhallowed"); // a Zombie, no sacrifice outlet
    person(&mut g, P);
    pool(&mut g, P, "B");
    let index = g.player(P).gy.iter().position(|&x| x == c).unwrap();
    let why = human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"gy", "card":index})).unwrap();
    assert_eq!(why, None);
    assert!(controls(&g, P, "Gravecrawler"));
}

#[test]
#[ignore = "engine audit: win ignores Platinum Angel, open"]
fn platinum_angel_stops_an_alternate_win() {
    let mut g = game();
    perm(&mut g, Q, "Platinum Angel");
    ai::win(&mut g, P, "oracle", Some(false)).unwrap();
    assert!(!g.over && g.player(Q).alive, "its controller can't lose and opponents can't win");
}

#[test]
#[ignore = "engine audit: Coalition Relic charge mana lost, open"]
fn coalition_relic_charge_reaches_the_main_phase() {
    let mut g = game();
    let r = perm(&mut g, P, "Coalition Relic");
    g.perm_mut(r).data.set(DataKey::Charge, sim_core::state::Val::Int(1));
    turn::step_start(&mut g, P).unwrap();
    turn::end_step_pools(&mut g);
    g.step = Step::Main1;
    assert_eq!(mana::total_mana(&g, P, false), 2, "the Relic's tap and the mana of the charge counter");
}

#[test]
#[ignore = "engine audit: Elspeth Tirel -5, open"]
fn elspeth_tirel_destroys_other_nonland_permanents() {
    let mut g = game();
    let e = perm(&mut g, P, "Elspeth Tirel");
    g.perm_mut(e).loyalty = Some(5);
    let t = perm(&mut g, Q, "Sol Ring");
    let cd = g.perm(e).card();
    let idx = g.db.get(cd).abilities.len() - 1;
    assert!(sim_core::dsl::use_loyalty(&mut g, P, e, idx as u16).unwrap());
    assert!(!g.perm(t).on_bf, "-5 destroys all other nonland permanents except tokens");
}

#[test]
#[ignore = "engine audit: Whispersilk Cloak unblockable, open"]
fn whispersilk_cloak_makes_its_creature_unblockable() {
    let mut g = game();
    let c = perm(&mut g, P, "Whispersilk Cloak");
    let a = token(&mut g, P, 3);
    let b = token(&mut g, Q, 3);
    assert!(combat::can_block(&g, b, a), "setup: blockable without the Cloak");
    g.perm_mut(c).attached = Some(a);
    assert!(!combat::can_block(&g, b, a) || !combat::blockable(&g, Q, a), "equipped creature can't be blocked");
}

#[test]
#[ignore = "engine audit: control Auras without code, open"]
fn control_auras_change_control() {
    let mut nothing = vec![];
    for name in ["Control Magic", "Treachery"] {
        let mut g = game();
        let t = perm(&mut g, Q, "Wurmcoil Engine");
        resolve(&mut g, P, name);
        if g.perm(t).owner != P {
            nothing.push(name);
        }
    }
    assert!(nothing.is_empty(), "you control enchanted creature: {nothing:?}");
}

#[test]
#[ignore = "engine audit: Myr Battlesphere tokens are not artifacts, open"]
fn myr_battlesphere_makes_artifact_tokens() {
    let mut g = game();
    perm(&mut g, P, "Myr Battlesphere");
    let t = tokens(&g, P);
    assert_eq!(t.len(), 4);
    assert!(t.iter().all(|&m| values::is_artifact_perm(&g, m)), "Myr artifact creature tokens");
}

#[test]
#[ignore = "engine audit: Skyclave Apparition exiles tokens, open"]
fn skyclave_apparition_cannot_exile_a_token() {
    let mut g = game();
    let t = token(&mut g, Q, 20);
    perm(&mut g, P, "Skyclave Apparition");
    let ai = !g.perm(t).on_bf;
    let mut g = game();
    let t = token(&mut g, Q, 20);
    person(&mut g, P);
    perm(&mut g, P, "Skyclave Apparition");
    let person = !g.perm(t).on_bf;
    let mut g = game();
    let c = perm(&mut g, Q, "Archangel of Thune");
    let s = perm(&mut g, Q, "Solemn Simulacrum");
    perm(&mut g, P, "Skyclave Apparition");
    assert!(g.perm(c).on_bf && !g.perm(s).on_bf, "control: it exiles the nontoken of mana value 4 or less");
    assert!(!ai && !person, "the target is a nontoken permanent: AI exiled it {ai}, person {person}");
}

#[test]
#[ignore = "engine audit: Martyr's Cry, open"]
fn martyrs_cry_exiles_only_white_creatures() {
    let mut g = game();
    let w = tok(&mut g, Q, 2, 2, |t| t.color = Some(Colors::from_letters("W")));
    let b = tok(&mut g, Q, 2, 2, |t| t.color = Some(Colors::from_letters("B")));
    let n = g.player(Q).hand.len();
    resolve(&mut g, P, "Martyr's Cry");
    assert!(!g.perm(w).on_bf && g.perm(b).on_bf, "only white creatures are exiled");
    assert_eq!(g.player(Q).hand.len(), n + 1, "its controller draws for each");
}

#[test]
#[ignore = "engine audit: choices made for a person, open"]
fn person_makes_the_choices_the_engine_makes_for_them() {
    // Shared cause: no is_human branch in the card's own code.
    let mut silent: Vec<&str> = vec![];
    for (name, theirs) in [
        ("Duress", "Demonic Tutor"),
        ("Kozilek's Command", "Solemn Simulacrum"),
        ("Seize the Day", "Solemn Simulacrum"),
        ("Lim-Dûl's Vault", ""),
        ("Zealous Conscripts", "Solemn Simulacrum"),
        ("Reshape", "Sol Ring"),
        ("Isochron Scepter", "Counterspell"),
    ] {
        let mut g = game();
        hand(&mut g, Q, &["Demonic Tutor", "Rhystic Study"]);
        perm(&mut g, Q, "Solemn Simulacrum");
        perm(&mut g, Q, "Sol Ring");
        perm(&mut g, P, "Sol Ring");
        perm(&mut g, P, "Mind Stone");
        perm(&mut g, P, "Solemn Simulacrum");
        yard(&mut g, P, "Solemn Simulacrum");
        yard(&mut g, Q, "Solemn Simulacrum");
        rich(&mut g, P);
        let h = Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" {
                return Answer::Action(serde_json::json!({"do":"pass"}));
            }
            if r.choices.is_empty() {
                return Answer::Yes;
            }
            Answer::Pick(r.choices.iter().position(|x| x == "X = 2").unwrap_or(0))
        }));
        g.humans.add(P, h.clone());
        let c = hand(&mut g, P, &[name, "Counterspell", "Swords to Plowshares"])[0];
        let why = human::cast(&mut g, P, c, "hand").unwrap();
        let shown: Vec<_> = h
            .asked()
            .into_iter()
            .filter(|r| r.kind != "priority" && !r.prompt.contains("choose X"))
            .map(|r| (r.prompt.clone(), r.choices.clone()))
            .collect();
        println!("{name}: {why:?} {shown:?}");
        if why.is_none() && !shown.iter().any(|(_, c)| c.iter().any(|x| x.contains(theirs))) {
            silent.push(name);
        }
    }
    assert!(silent.is_empty(), "choices made for the person: {silent:?}");
}

#[test]
#[ignore = "engine audit: The Eldest Reborn chapter III choice, open"]
fn person_picks_the_card_the_eldest_reborn_returns() {
    let mut g = game();
    yard(&mut g, P, "Solemn Simulacrum");
    yard(&mut g, Q, "Wurmcoil Engine");
    resolve(&mut g, P, "The Eldest Reborn");
    let h = person_wants(&mut g, P, &["Solemn"]);
    for _ in 0..2 {
        turn::continue_turn(&mut g, P, Step::Start).unwrap();
    }
    println!(
        "Eldest Reborn: {:?}",
        h.asked().iter().filter(|r| r.kind != "priority").map(|r| &r.prompt).collect::<Vec<_>>()
    );
    assert!(
        controls(&g, P, "Solemn Simulacrum") || controls(&g, P, "Wurmcoil Engine"),
        "setup: chapter III returned a creature"
    );
    assert!(controls(&g, P, "Solemn Simulacrum"), "the person wanted the Solemn");
}

#[test]
#[ignore = "engine audit: activated abilities missing for a person, open"]
fn person_has_every_activated_ability() {
    // Shared cause: abilities that live only in an AI hook, or nowhere.
    let mut missing = vec![];
    for name in [
        "Cartel Aristocrat",
        "Yawgmoth, Thran Physician",
        "Varragoth, Bloodsky Sire",
        "Belbe's Portal",
        "Attunement",
        "Scroll Rack",
        "Sensei's Divining Top",
        "The Mind Stone",
        "Tezzeret the Seeker",
    ] {
        let mut g = game();
        token(&mut g, P, 1);
        token(&mut g, Q, 1);
        hand(&mut g, P, &["Demonic Tutor", "Solemn Simulacrum"]);
        let m = perm(&mut g, P, name);
        person(&mut g, P);
        if name.starts_with("Varragoth") {
            combat::attack_triggers(&mut g, P, &[m], Q).unwrap(); // boast needs an attack this turn
            g.step = Step::Main2;
        }
        rich(&mut g, P);
        let a = abilities(&mut g, P, m);
        println!("{name}: {a:?}");
        let ok = match name {
            "Yawgmoth, Thran Physician" => a.iter().any(|x| x.to_lowercase().contains("proliferate")),
            "Tezzeret the Seeker" => a.len() >= 2,
            _ => !a.is_empty(),
        };
        if !ok {
            missing.push(name);
        }
    }
    assert!(missing.is_empty(), "abilities a person cannot use: {missing:?}");
}

#[test]
#[ignore = "engine audit: Heroic Intervention for a person, open"]
fn person_heroic_intervention_protects() {
    let mut g = game();
    let m = token(&mut g, P, 2);
    assert_eq!(cast_at(&mut g, "Heroic Intervention", &[]), None);
    assert!(values::indestructible(&g, m), "permanents you control gain hexproof and indestructible");
}

#[test]
#[ignore = "engine audit: Glorybringer exert does not keep it tapped, open"]
fn glorybringer_stays_tapped_after_exerting() {
    let mut g = game();
    let m = perm(&mut g, P, "Glorybringer");
    let t = perm(&mut g, Q, "Archangel of Thune");
    combat::attack_triggers(&mut g, P, &[m], Q).unwrap();
    assert!(!g.perm(t).on_bf, "setup: it exerted and dealt 4 damage");
    g.perm_mut(m).tapped = true;
    turn::step_start(&mut g, P).unwrap();
    assert!(g.perm(m).tapped, "an exerted creature won't untap during your next untap step");
}

#[test]
#[ignore = "engine audit: Jin-Gitaxias against a counterspell, open"]
fn jin_gitaxias_counters_an_opposing_counterspell() {
    let mut g = game();
    perm(&mut g, P, "Jin-Gitaxias, Progress Tyrant");
    hand(&mut g, Q, &["Counterspell"]);
    g.player_mut(Q).pool.add('U', 2);
    let mut first = true;
    g.humans.add(
        Q,
        Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                if std::mem::take(&mut first) {
                    Answer::Action(serde_json::json!({"do":"cast", "card":0}))
                } else {
                    Answer::Action(serde_json::json!({"do":"pass"}))
                }
            } else {
                Answer::Pick(0)
            }
        })),
    );
    resolve(&mut g, P, "Rhystic Study");
    assert!(g.player(Q).gy.contains(&card(&g, "Counterspell")), "setup: Counterspell was cast");
    assert!(controls(&g, P, "Rhystic Study"), "Jin-Gitaxias counters the first instant an opponent casts each turn");
}

#[test]
#[ignore = "engine audit: Song of the Dryads removes the permanent, open"]
fn song_of_the_dryads_ends_when_it_leaves() {
    let mut g = game();
    perm(&mut g, Q, "Wurmcoil Engine");
    let s = perm(&mut g, P, "Song of the Dryads");
    assert!(!controls(&g, Q, "Wurmcoil Engine"), "setup: it is a Forest");
    let on = g.perm(s).on_bf;
    if on {
        zones::die(&mut g, s, "destroy").unwrap();
    }
    assert!(on && controls(&g, Q, "Wurmcoil Engine"), "the Aura is gone, so the creature is itself again");
}

#[test]
#[ignore = "engine audit: Big Score and Unexpected Windfall discard cost, open"]
fn big_score_discard_is_an_additional_cost() {
    // Shared by Unexpected Windfall: the discard is paid while casting, not after the draw.
    let mut free = vec![];
    for name in ["Big Score", "Unexpected Windfall"] {
        let mut g = game();
        person(&mut g, P);
        rich(&mut g, P);
        let c = hand(&mut g, P, &[name])[0];
        if legal::check_cast(&mut g, P, c, "hand").is_none() {
            free.push(name);
        }
    }
    assert!(free.is_empty(), "castable with nothing to discard: {free:?}");
}

#[test]
#[ignore = "engine audit: Planar Collapse upkeep wipe, open"]
fn planar_collapse_wipes_at_upkeep() {
    let mut g = game();
    let pc = perm(&mut g, P, "Planar Collapse");
    let ts: Vec<_> = (0..4).map(|_| token(&mut g, Q, 3)).collect();
    turn::upkeep(&mut g, P).unwrap();
    assert!(!g.perm(pc).on_bf && ts.iter().all(|&t| !g.perm(t).on_bf), "four creatures: sacrifice it and wipe");
}

#[test]
#[ignore = "engine audit: Ulamog, the Defiler cast trigger, open"]
fn ulamog_the_defiler_exiles_half_a_library_on_cast() {
    let mut g = game();
    let n = g.player(Q).library.len();
    resolve(&mut g, P, "Ulamog, the Defiler");
    assert_eq!(g.player(Q).library.len(), n - n.div_ceil(2), "cast trigger: half the library, rounded up");
}

#[test]
#[ignore = "engine audit: Thespian's Stage for a person, open"]
fn thespians_stage_can_copy_any_land() {
    let mut g = game();
    let l = lands(&mut g, P, "Thespian's Stage", 1, false)[0];
    lands(&mut g, P, "Ancient Tomb", 1, false);
    person_wants(&mut g, P, &["Ancient Tomb"]);
    pool(&mut g, P, "CC");
    assert_eq!(human::use_land(&mut g, P, l).unwrap(), None);
    assert_eq!(g.perm(l).name, "Ancient Tomb");
}

// ================================================================== AI findings: position, menu and sampled choice
#[test]
#[ignore = "engine audit: AI casts Resurgent Belief for free, open"]
fn ai_does_not_cast_resurgent_belief_for_free() {
    let mut free = vec![];
    for creature in ["Archangel of Thune", "Wurmcoil Engine", "Archon of Cruelty"] {
        let mut g = game_for("tymna_esior");
        yard(&mut g, P, creature);
        hand(&mut g, P, &["Resurgent Belief"]);
        if offers(&mut g, "Resurgent Belief") {
            free.push(creature);
        }
    }
    assert!(free.is_empty(), "no lands, no mana, yet it is cast to return {free:?}");
}

#[test]
fn ai_does_not_cast_profane_tutor_for_free() {
    let mut g = game_for("mikaeus");
    hand(&mut g, P, &["Profane Tutor"]);
    assert!(!offers(&mut g, "Profane Tutor"), "no mana: neither cast nor suspend is legal");
}

#[test]
#[ignore = "engine audit: AI casts Replenish for nothing, open"]
fn ai_does_not_cast_replenish_with_an_empty_graveyard() {
    let mut g = game_for("tymna_esior");
    lands(&mut g, P, "Plains", 4, false);
    hand(&mut g, P, &["Replenish"]);
    assert!(!offers(&mut g, "Replenish"), "nothing to return");
}

#[test]
fn ai_offers_replenish_with_a_full_graveyard() {
    let mut g = game_for("tymna_esior");
    lands(&mut g, P, "Plains", 4, false);
    for n in ["Rhystic Study", "Phyrexian Arena", "Court of Grace", "Opalescence"] {
        yard(&mut g, P, n);
    }
    hand(&mut g, P, &["Replenish"]);
    assert!(offers(&mut g, "Replenish"), "four enchantments return for four mana");
}

#[test]
#[ignore = "engine audit: AI fires Bag of Holding as a bounce, open"]
fn ai_bag_of_holding_is_not_a_board_bounce() {
    let mut g = game_for("mikaeus");
    lands(&mut g, P, "Swamp", 4, false);
    perm(&mut g, P, "Bag of Holding");
    for n in ["Wurmcoil Engine", "Archangel of Thune", "Platinum Angel"] {
        perm(&mut g, Q, n);
    }
    let opts = options(&mut g);
    let bounce = opts.iter().any(|o| matches!(o.act, Some(Action::Dsl { idx: 1, .. })) && o.utility > 0.0);
    assert!(!bounce, "nothing is exiled with the Bag, so its sacrifice ability is worth nothing");
}

#[test]
#[ignore = "engine audit: AI never offers spells without tags, open"]
fn ai_offers_wipes_and_tutors_with_no_code() {
    // Shared cause: a spell with no tags has no priority. Each is offered with a board or hand that plainly wants it.
    let mut never = vec![];
    for (key, name) in [
        ("captain_sisay", "Ultima"),
        ("lurrus", "Final Parting"),
        ("tymna_esior", "Opalescence"),
        ("tymna_esior", "Parallax Wave"),
    ] {
        let mut g = game_for(key);
        for n in ["Plains", "Swamp"] {
            lands(&mut g, P, n, 4, false);
        }
        perm(&mut g, P, "Rhystic Study");
        perm(&mut g, P, "Phyrexian Arena");
        for n in ["Wurmcoil Engine", "Archangel of Thune", "Platinum Angel"] {
            perm(&mut g, Q, n);
        }
        hand(&mut g, P, &[name]);
        if !offers(&mut g, name) {
            never.push(name);
        }
    }
    assert!(never.is_empty(), "never offered: {never:?}");
}

#[test]
#[ignore = "engine audit: AI Cut Down limit, open"]
fn ai_cut_down_does_not_aim_at_a_large_creature() {
    let mut g = game_for("mikaeus");
    lands(&mut g, P, "Swamp", 1, false);
    perm(&mut g, Q, "Archangel of Thune");
    hand(&mut g, P, &["Cut Down"]);
    assert!(!offers(&mut g, "Cut Down"), "a 3/4 is outside the limit");
}

#[test]
#[ignore = "engine audit: AI Skullclamp only on toughness 1, open"]
fn ai_equips_skullclamp_to_a_larger_creature() {
    let mut g = game_for("lurrus");
    lands(&mut g, P, "Plains", 1, false);
    perm(&mut g, P, "Skullclamp");
    let small = token(&mut g, P, 1);
    assert!(offers(&mut g, "Skullclamp"), "control: a toughness-1 creature is offered");
    zones::die(&mut g, small, "sac").unwrap();
    token(&mut g, P, 2);
    assert!(offers(&mut g, "Skullclamp"), "equipping a 2/2 is legal and costs one mana");
}

// ================================================================== cards marked clean by all three verdicts: attacks
#[test]
fn clean_vivid_meadow_has_two_charges() {
    let mut g = game();
    let l = lands(&mut g, P, "Vivid Meadow", 1, false)[0];
    for _ in 0..2 {
        g.perm_mut(l).tapped = false;
        assert!(mana::pay(&mut g, P, 0, "U", false).unwrap());
    }
    g.perm_mut(l).tapped = false;
    assert!(!mana::can_pay(&g, P, 0, "U", false) && mana::can_pay(&g, P, 0, "W", false), "only {{W}} is left");
}

#[test]
fn clean_captain_sisay_finds_a_legendary_land() {
    let mut g = game();
    let s = perm(&mut g, P, "Captain Sisay");
    library(&mut g, P, &["Forest", "Boseiju, Who Endures"]);
    person_wants(&mut g, P, &["Boseiju"]);
    assert_eq!(use_perm(&mut g, P, s), None);
    assert!(g.player(P).hand.contains(&card(&g, "Boseiju, Who Endures")), "a legendary card of any type");
}

#[test]
fn clean_captain_lannery_storm_grows_with_a_treasure_spent_on_mana() {
    let mut g = game();
    let m = perm(&mut g, P, "Captain Lannery Storm");
    zones::add_treasure(&mut g, P, 1).unwrap();
    assert!(mana::pay(&mut g, P, 0, "U", false).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(values::epow(&g, m), 3, "a Treasure was sacrificed");
}

#[test]
fn clean_conclave_mentor_counts_its_counters_when_it_dies() {
    let mut g = game();
    let m = perm(&mut g, P, "Conclave Mentor");
    g.perm_mut(m).plus = 3;
    zones::die(&mut g, m, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).life, 45, "life equal to its last known power");
}

#[test]
fn clean_dark_matter_manipulator_scales_twice() {
    let mut g = game();
    let m = perm(&mut g, P, "Dark Matter Manipulator");
    g.player_mut(P).gy.clear();
    for _ in 0..14 {
        yard(&mut g, P, "Forest");
    }
    assert_eq!((values::epow(&g, m), values::etgh(&g, m)), (5, 2));
}

#[test]
fn clean_dockside_counts_artifact_lands_and_tokens() {
    let mut g = game();
    lands(&mut g, Q, "Seat of the Synod", 1, false);
    zones::add_treasure(&mut g, Q, 1).unwrap();
    perm(&mut g, Q, "Rhystic Study");
    perm(&mut g, P, "Dockside Extortionist");
    assert_eq!(g.player(P).treasures, 3, "artifact land, Treasure token and enchantment");
}

#[test]
fn clean_doomwake_giant_misses_creatures_that_enter_later() {
    let mut g = game();
    perm(&mut g, P, "Doomwake Giant");
    let a = token(&mut g, Q, 1);
    perm(&mut g, P, "Rhystic Study");
    let b = token(&mut g, Q, 1);
    assert!(!g.perm(a).on_bf && g.perm(b).on_bf, "only creatures there as it resolves get -1/-1");
}

#[test]
fn clean_dragonlord_dromoka_silences_opponents_on_your_turn_only() {
    let mut g = game();
    perm(&mut g, P, "Dragonlord Dromoka");
    person(&mut g, Q);
    pool(&mut g, Q, "U");
    let c = hand(&mut g, Q, &["Brainstorm"])[0];
    assert!(legal::check_cast(&mut g, Q, c, "hand").is_some(), "your turn");
    g.active = Some(Q);
    assert_eq!(legal::check_cast(&mut g, Q, c, "hand"), None, "their turn");
}

#[test]
fn clean_elas_sees_creatures_that_die_with_her() {
    // CR 603.10a: leaves-the-battlefield triggers look back.
    let mut g = game();
    perm(&mut g, P, "Elas il-Kor, Sadistic Pilgrim");
    token(&mut g, P, 2);
    token(&mut g, P, 2);
    resolve(&mut g, Q, "Damnation");
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(Q).life, 38, "two other creatures died at the same time");
}

#[test]
fn clean_elesh_norn_doubles_yours_and_stops_theirs() {
    let mut g = game();
    perm(&mut g, P, "Elesh Norn, Mother of Machines");
    perm(&mut g, Q, "Tireless Tracker");
    let (a, b) = (g.player(P).hand.len(), g.player(Q).hand.len());
    perm(&mut g, P, "Spirited Companion");
    perm(&mut g, Q, "Spirited Companion");
    assert_eq!((g.player(P).hand.len(), g.player(Q).hand.len()), (a + 2, b));
    let l = take(&mut g, Q, "Island");
    turn::play_land_card(&mut g, Q, l, "plays").unwrap();
    assert_eq!(g.player(Q).clues, 0, "a land entering doesn't trigger an opponent's landfall");
}

#[test]
fn clean_elvish_archdruid_counts_token_elves() {
    let mut g = game();
    let a = perm(&mut g, P, "Elvish Archdruid");
    let e = tok(&mut g, P, 1, 1, |t| t.types = vec!["elf"]);
    assert_eq!((values::epow(&g, a), values::epow(&g, e)), (2, 2), "other Elves only");
    assert_eq!(mana::total_mana(&g, P, false), 2, "itself and the token");
}

#[test]
fn clean_artifact_reducers_stack_and_spare_coloured_mana() {
    let mut g = game();
    perm(&mut g, P, "Etherium Sculptor");
    perm(&mut g, P, "Foundry Inspector");
    assert_eq!(legal::base_cost(&g, P, card(&g, "Thran Dynamo")).0, 2);
    assert_eq!(legal::base_cost(&g, P, card(&g, "Sol Ring")).0, 0);
    let strix = legal::base_cost(&g, P, card(&g, "Baleful Strix"));
    assert_eq!((strix.0, strix.1.len()), (0, 2), "coloured symbols stay");
    assert_eq!(legal::base_cost(&g, P, card(&g, "Rhystic Study")).0, 2, "not an artifact");
}

#[test]
fn clean_faeburrow_elder_makes_one_of_each_colour() {
    let mut g = game();
    let f = perm(&mut g, P, "Faeburrow Elder");
    assert_eq!(values::epow(&g, f), 2, "green and white");
    assert!(mana::can_pay(&g, P, 0, "GW", false) && !mana::can_pay(&g, P, 0, "GG", false));
    perm(&mut g, P, "Rhystic Study");
    assert_eq!(values::epow(&g, f), 3);
    assert!(mana::can_pay(&g, P, 0, "GWU", false));
}

#[test]
fn clean_hypnotic_specter_discards_on_combat_damage() {
    let mut g = game();
    let s = perm(&mut g, P, "Hypnotic Specter");
    hand(&mut g, Q, &["Forest", "Island"]);
    combat::resolve_combat(&mut g, P, &[s], Q, &[s]).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(Q).hand.len(), 1);
}

#[test]
fn clean_icetill_explorer_plays_a_second_land_from_the_graveyard() {
    let mut g = game();
    perm(&mut g, P, "Icetill Explorer");
    person(&mut g, P);
    yard(&mut g, P, "Forest");
    hand(&mut g, P, &["Island"]);
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"land", "card":0})).unwrap(), None);
    let i = g.player(P).gy.iter().position(|&c| c == card(&g, "Forest")).unwrap();
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"land", "zone":"gy", "card":i})).unwrap(), None);
    assert_eq!((g.player(P).lands.len(), g.player(P).gy.len()), (2, 2), "two landfall mills");
}

#[test]
fn clean_karn_legacy_reforged_counts_artifact_lands_and_tokens() {
    let mut g = game();
    let k = perm(&mut g, P, "Karn, Legacy Reforged");
    lands(&mut g, P, "Seat of the Synod", 1, false);
    zones::add_treasure(&mut g, P, 1).unwrap();
    assert_eq!(values::epow(&g, k), 5, "his own mana value");
    turn::upkeep(&mut g, P).unwrap();
    assert_eq!(g.player(P).mana.art(), 3, "Karn, the artifact land and the Treasure");
}

#[test]
fn clean_lathliss_ignores_token_dragons() {
    let mut g = game();
    perm(&mut g, P, "Lathliss, Dragon Queen");
    perm(&mut g, P, "Thundermaw Hellkite");
    assert_eq!(tokens(&g, P).len(), 1);
    tok(&mut g, P, 4, 4, |t| t.types = vec!["dragon"]);
    assert_eq!(tokens(&g, P).len(), 2, "a token Dragon makes no other");
}

#[test]
fn clean_marauding_blight_priest_triggers_once_per_gain() {
    let mut g = game();
    perm(&mut g, P, "Marauding Blight-Priest");
    life::gain(&mut g, P, 5).unwrap();
    assert_eq!(g.player(Q).life, 39);
    life::gain(&mut g, Q, 5).unwrap();
    assert_eq!(g.player(Q).life, 44, "an opponent's gain is not yours");
}

#[test]
fn clean_metalworker_reveals_artifact_lands() {
    let mut g = game();
    perm(&mut g, P, "Metalworker");
    hand(&mut g, P, &["Seat of the Synod", "Sol Ring", "Forest"]);
    assert_eq!(mana::total_mana(&g, P, false), 4, "an artifact land is an artifact card");
}

#[test]
fn clean_mycosynth_golem_affinity_counts_artifact_lands_and_tokens() {
    let mut g = game();
    lands(&mut g, P, "Seat of the Synod", 1, false);
    zones::add_treasure(&mut g, P, 2).unwrap();
    perm(&mut g, P, "Sol Ring");
    assert_eq!(legal::base_cost(&g, P, card(&g, "Mycosynth Golem")).0, 7);
    perm(&mut g, P, "Mycosynth Golem");
    assert_eq!(legal::base_cost(&g, P, card(&g, "Wurmcoil Engine")).0, 1, "artifact creature spells gain affinity");
    assert_eq!(legal::base_cost(&g, P, card(&g, "Thran Dynamo")).0, 4, "a noncreature artifact doesn't");
}

#[test]
fn clean_noctis_casts_an_artifact_once_with_finality() {
    let mut g = game();
    perm(&mut g, P, "Noctis, Prince of Lucis");
    person(&mut g, P);
    let ring = yard(&mut g, P, "Sol Ring");
    pool(&mut g, P, "C");
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"cast", "zone":"gy", "card":0})).unwrap(), None);
    assert_eq!(g.player(P).life, 37);
    let m = *g.player(P).perms.last().unwrap();
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.player(P).exile.contains(&ring), "the finality counter exiles it");
}

#[test]
fn clean_ophiomancer_triggers_on_an_opponents_upkeep() {
    let mut g = game();
    perm(&mut g, P, "Ophiomancer");
    g.active = Some(Q);
    turn::upkeep(&mut g, Q).unwrap();
    turn::upkeep(&mut g, Q).unwrap();
    assert_eq!(tokens(&g, P).len(), 1, "each upkeep, only with no Snake");
}

fn aims_at(g: &Game, p: PlayerId, spell: &str, m: PermId) -> bool {
    legal::spell_targets(g, p, card(g, spell)).unwrap().contains(&sim_core::human::Target::Perm(m))
}

#[test]
fn clean_paradise_druid_hexproof_only_while_untapped_and_only_against_opponents() {
    let mut g = game();
    let d = perm(&mut g, P, "Paradise Druid");
    assert!(!aims_at(&g, Q, "Swords to Plowshares", d), "untapped: hexproof");
    g.perm_mut(d).tapped = true;
    assert!(aims_at(&g, Q, "Swords to Plowshares", d), "tapped: not");
}

#[test]
#[ignore = "engine audit: hexproof stops its own controller, open"]
fn clean_hexproof_does_not_stop_its_controller() {
    // CR 702.11b: hexproof stops only opponents. Paradise Druid and Privileged Position.
    let mut g = game();
    let d = perm(&mut g, P, "Paradise Druid");
    assert!(aims_at(&g, P, "Swords to Plowshares", d), "a person may target their own hexproof creature");
}

#[test]
fn clean_privileged_position_protects_others_not_itself() {
    let mut g = game();
    let pp = perm(&mut g, P, "Privileged Position");
    let ring = perm(&mut g, P, "Sol Ring");
    assert!(values::untargetable(&g, ring) && !values::untargetable(&g, pp));
}

#[test]
fn clean_priest_of_titania_counts_every_elf() {
    let mut g = game();
    perm(&mut g, P, "Priest of Titania");
    perm(&mut g, Q, "Llanowar Elves");
    assert_eq!(mana::total_mana(&g, P, false), 2);
}

#[test]
fn clean_scion_of_draco_domain_and_keywords() {
    let mut g = game();
    lands(&mut g, P, "Overgrown Tomb", 1, false);
    lands(&mut g, P, "Island", 1, false);
    assert_eq!(legal::base_cost(&g, P, card(&g, "Scion of Draco")).0, 6, "three basic land types");
    let s = perm(&mut g, P, "Baleful Strix");
    assert!(!values::untargetable(&g, s));
    perm(&mut g, P, "Scion of Draco");
    assert!(values::untargetable(&g, s), "a blue creature gains hexproof");
}

#[test]
fn clean_scourge_of_valkas_counts_dragons_as_it_resolves() {
    let mut g = game();
    person_wants(&mut g, P, &["Kraum", "player", "face"]);
    perm(&mut g, P, "Scourge of Valkas");
    println!("life {}", g.player(Q).life);
    assert_eq!(g.player(Q).life, 39);
    perm(&mut g, P, "Lathliss, Dragon Queen");
    assert_eq!(g.player(Q).life, 37, "two Dragons");
}

#[test]
fn clean_smaug_the_magnificent_damage_equals_treasures() {
    let mut g = game();
    let s = perm(&mut g, P, "Smaug the Magnificent");
    zones::add_treasure(&mut g, P, 3).unwrap();
    combat::attack_triggers(&mut g, P, &[s], Q).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(Q).life, 37);
}

#[test]
fn clean_solemn_simulacrum_finds_only_basics_and_draws() {
    let mut g = game();
    library(&mut g, P, &["Command Tower", "Island"]);
    let s = perm(&mut g, P, "Solemn Simulacrum");
    assert_eq!(g.player(P).lands.len(), 1, "one basic land");
    assert!(g.perm(g.player(P).lands[0]).tapped);
    zones::die(&mut g, s, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).hand.len(), 1);
}

#[test]
fn clean_steel_hellkite_x_zero_hits_only_the_damaged_player() {
    let mut g = game();
    let h = perm(&mut g, P, "Steel Hellkite");
    let mine = token(&mut g, P, 1);
    let theirs = token(&mut g, Q, 1);
    let ring = perm(&mut g, Q, "Sol Ring");
    combat::resolve_combat(&mut g, P, &[h], Q, &[h]).unwrap();
    g.step = Step::Main2;
    person_wants(&mut g, P, &["X = 0", "{X}"]);
    pool(&mut g, P, "CC");
    let a = abilities(&mut g, P, h);
    assert_eq!(use_perm(&mut g, P, h), None, "{a:?}");
    assert!(g.perm(mine).on_bf && !g.perm(theirs).on_bf && g.perm(ring).on_bf, "mana value 0 only, theirs only: {a:?}");
}

#[test]
fn clean_thundermaw_hits_only_opposing_flyers() {
    let mut g = game();
    let mine = tok(&mut g, P, 1, 1, |t| t.fly = true);
    let small = tok(&mut g, Q, 1, 1, |t| t.fly = true);
    let big = tok(&mut g, Q, 2, 2, |t| t.fly = true);
    let ground = token(&mut g, Q, 1);
    perm(&mut g, P, "Thundermaw Hellkite");
    assert!(g.perm(mine).on_bf && !g.perm(small).on_bf && g.perm(ground).on_bf);
    assert!(g.perm(big).tapped && !g.perm(ground).tapped);
}

#[test]
fn clean_tribute_mage_requires_exactly_two() {
    let mut g = game();
    library(&mut g, P, &["Sol Ring", "Mind Stone", "Coalition Relic"]);
    perm(&mut g, P, "Tribute Mage");
    assert_eq!(g.player(P).hand, vec![card(&g, "Mind Stone")]);
}

#[test]
fn clean_wurmcoil_engine_dies_but_is_not_exiled() {
    let mut g = game();
    let w = perm(&mut g, P, "Wurmcoil Engine");
    zones::exile_perm(&mut g, w).unwrap();
    assert!(tokens(&g, P).is_empty());
    let w = perm(&mut g, P, "Wurmcoil Engine");
    zones::die(&mut g, w, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    let t = tokens(&g, P);
    assert_eq!(t.len(), 2);
    assert!(t.iter().all(|&m| values::is_artifact_perm(&g, m) && values::epow(&g, m) == 3));
    assert_eq!(t.iter().filter(|&&m| g.perm(m).dt).count(), 1);
    assert_eq!(t.iter().filter(|&&m| g.perm(m).lifelink).count(), 1);
}

#[test]
fn clean_doubling_season_doubles_entering_loyalty_not_the_cost() {
    let mut g = game();
    perm(&mut g, P, "Doubling Season");
    let l = perm(&mut g, P, "Elspeth Tirel");
    assert_eq!(g.perm(l).loyalty, Some(8), "it enters with twice the loyalty counters");
    assert!(sim_core::dsl::use_loyalty(&mut g, P, l, 0).unwrap());
    assert_eq!(g.perm(l).loyalty, Some(10), "+2 is a cost, not an effect");
}

#[test]
fn clean_doubling_season_spares_nothing_but_effects_on_plus_counters() {
    let mut g = game();
    perm(&mut g, P, "Doubling Season");
    let a = perm(&mut g, P, "Archangel of Thune");
    life::gain(&mut g, P, 1).unwrap();
    assert_eq!(g.perm(a).plus, 2);
}

#[test]
fn clean_dragon_tempest_haste_and_damage() {
    let mut g = game();
    perm(&mut g, P, "Dragon Tempest");
    let t = tok(&mut g, P, 1, 1, |t| {
        t.fly = true;
        t.sick = true;
    });
    assert!(!g.perm(t).sick || combat::has_haste(&g, t), "a flyer gains haste");
    perm(&mut g, P, "Lathliss, Dragon Queen");
    assert_eq!(g.player(Q).life, 39, "one Dragon");
}

#[test]
fn clean_endless_atlas_needs_three_lands_of_one_name() {
    let mut g = game();
    let a = perm(&mut g, P, "Endless Atlas");
    lands(&mut g, P, "Wastes", 2, false);
    lands(&mut g, P, "Island", 1, false);
    person(&mut g, P);
    pool(&mut g, P, "CC");
    let n = g.player(P).hand.len();
    use_perm(&mut g, P, a);
    assert_eq!(g.player(P).hand.len(), n, "two of one name");
    lands(&mut g, P, "Wastes", 1, false);
    assert_eq!(use_perm(&mut g, P, a), None);
    assert_eq!(g.player(P).hand.len(), n + 1);
}

#[test]
fn clean_guardian_project_checks_names_in_the_graveyard() {
    let mut g = game();
    perm(&mut g, P, "Guardian Project");
    yard(&mut g, P, "Llanowar Elves");
    perm(&mut g, P, "Llanowar Elves");
    assert_eq!(g.player(P).hand.len(), 0, "same name in the graveyard");
    perm(&mut g, P, "Solemn Simulacrum");
    assert_eq!(g.player(P).hand.len(), 1);
    token(&mut g, P, 1);
    assert_eq!(g.player(P).hand.len(), 1, "nontoken only");
}

#[test]
fn clean_parallel_lives_doubles_clues_and_treasures() {
    let mut g = game();
    perm(&mut g, P, "Parallel Lives");
    perm(&mut g, P, "Tireless Tracker");
    let l = take(&mut g, P, "Forest");
    turn::play_land_card(&mut g, P, l, "plays").unwrap();
    assert_eq!(g.player(P).clues, 2);
    zones::add_treasure(&mut g, P, 1).unwrap();
    assert_eq!(g.player(P).treasures, 2);
}

#[test]
#[ignore = "engine audit: AI tutor pick leaves out lands, open"]
fn clean_unrestricted_searches_can_find_a_land() {
    // The cause already seen on Gamble (engine_audit_cedh.rs): the generic picks leave lands out.
    let mut missed = vec![];
    for (name, land) in [("Diabolic Tutor", "Forest"), ("Fabricate", "Seat of the Synod")] {
        let mut g = game();
        library(&mut g, P, &[land]);
        resolve(&mut g, P, name);
        if !g.player(P).library.is_empty() {
            missed.push(name);
        }
    }
    for (name, idx) in [("Planar Portal", 0)] {
        let mut g = game();
        let m = perm(&mut g, P, name);
        lands(&mut g, P, "Wastes", 8, false);
        library(&mut g, P, &["Forest"]);
        assert!(sim_core::dsl::activate(&mut g, P, m, idx).unwrap(), "setup: {name} is activated");
        if !g.player(P).library.is_empty() {
            missed.push(name);
        }
    }
    assert!(missed.is_empty(), "the only card in the library is legal: {missed:?}");
}

#[test]
fn clean_planar_bridge_can_put_a_land_onto_the_battlefield() {
    let mut g = game();
    let b = perm(&mut g, P, "Planar Bridge");
    library(&mut g, P, &["Island"]);
    person(&mut g, P);
    pool(&mut g, P, "CCCCCCCC");
    assert_eq!(use_perm(&mut g, P, b), None);
    assert_eq!(g.player(P).lands.len(), 1, "a land is a permanent card");
}

#[test]
fn clean_test_of_endurance_threshold() {
    let mut g = game();
    perm(&mut g, P, "Test of Endurance");
    g.player_mut(P).life = 49;
    turn::upkeep(&mut g, P).unwrap();
    assert!(!g.over);
    g.player_mut(P).life = 50;
    turn::upkeep(&mut g, P).unwrap();
    assert_eq!((g.over, g.winner), (true, Some(P)));
}

#[test]
fn clean_ugin_the_ineffable_discounts_only_colourless_spells() {
    let mut g = game();
    perm(&mut g, P, "Ugin, the Ineffable");
    assert_eq!(legal::base_cost(&g, P, card(&g, "Thran Dynamo")).0, 2);
    assert_eq!(legal::base_cost(&g, P, card(&g, "Rhystic Study")).0, 2);
}

#[test]
fn clean_unwinding_clock_untaps_artifact_lands() {
    let mut g = game();
    perm(&mut g, P, "Unwinding Clock");
    let l = lands(&mut g, P, "Seat of the Synod", 1, true)[0];
    let ring = perm(&mut g, P, "Sol Ring");
    let elf = perm(&mut g, P, "Llanowar Elves");
    g.perm_mut(ring).tapped = true;
    g.perm_mut(elf).tapped = true;
    g.active = Some(Q);
    turn::step_start(&mut g, Q).unwrap();
    assert!(!g.perm(ring).tapped && g.perm(elf).tapped);
    assert!(!g.perm(l).tapped, "an artifact land is an artifact");
}

#[test]
fn clean_worn_powerstone_enters_tapped_from_any_zone() {
    let mut g = game();
    let w = perm(&mut g, P, "Worn Powerstone");
    assert!(g.perm(w).tapped);
}

#[test]
fn clean_all_is_dust_takes_coloured_tokens_and_walkers() {
    let mut g = game();
    let white = tok(&mut g, Q, 1, 1, |t| t.color = Some(Colors::from_letters("W")));
    let walker = perm(&mut g, Q, "Elspeth Tirel");
    let ring = perm(&mut g, Q, "Sol Ring");
    let shard = perm(&mut g, Q, "Platinum Angel");
    g.perm_mut(shard).token = false;
    resolve(&mut g, P, "All Is Dust");
    assert!(!g.perm(white).on_bf && !g.perm(walker).on_bf, "coloured permanents are sacrificed");
    assert!(g.perm(ring).on_bf && g.perm(shard).on_bf, "colourless ones stay");
}

#[test]
fn clean_dovins_veto_noncreature_only() {
    let g = game();
    let v = card(&g, "Dovin's Veto");
    assert!(!stack::counter_ok(&g, v, card(&g, "Solemn Simulacrum")));
    assert!(stack::counter_ok(&g, v, card(&g, "Elspeth Tirel")));
}

#[test]
fn clean_overkill_kills_an_indestructible_creature() {
    let mut g = game();
    let m = perm(&mut g, Q, "Darksteel Colossus");
    assert_eq!(cast_at(&mut g, "Overkill", &["Darksteel Colossus"]), None);
    assert!(!g.perm(m).on_bf);
}

#[test]
fn clean_fact_or_fiction_with_a_two_card_library() {
    let mut g = game();
    library(&mut g, P, &["Sol Ring", "Forest"]);
    resolve(&mut g, P, "Fact or Fiction");
    assert!(g.player(P).library.is_empty() && g.player(P).alive);
    assert_eq!(g.player(P).hand.len() + g.player(P).gy.len(), 3, "both cards and the spell");
}

#[test]
fn clean_impulse_with_a_three_card_library() {
    let mut g = game();
    library(&mut g, P, &["Sol Ring", "Forest", "Island"]);
    resolve(&mut g, P, "Impulse");
    assert_eq!((g.player(P).hand.len(), g.player(P).library.len()), (1, 2));
}

#[test]
fn clean_ponder_draws_with_an_empty_look() {
    let mut g = game();
    library(&mut g, P, &["Sol Ring"]);
    resolve(&mut g, P, "Ponder");
    assert_eq!(g.player(P).hand.len(), 1);
}

#[test]
fn clean_read_the_bones_loses_life() {
    let mut g = game();
    resolve(&mut g, P, "Read the Bones");
    assert_eq!((g.player(P).hand.len(), g.player(P).life), (2, 38));
}

#[test]
fn clean_talismans_hurt_only_for_colour() {
    for (name, colour) in [
        ("Talisman of Conviction", "R"),
        ("Talisman of Hierarchy", "B"),
        ("Talisman of Progress", "U"),
        ("Talisman of Unity", "G"),
    ] {
        let mut g = game();
        let t = perm(&mut g, P, name);
        assert!(mana::pay(&mut g, P, 1, "", false).unwrap());
        assert_eq!(g.player(P).life, 40, "{name}: colourless is free");
        g.perm_mut(t).tapped = false;
        assert!(mana::pay(&mut g, P, 0, colour, false).unwrap());
        assert_eq!(g.player(P).life, 39, "{name}: a colour costs one");
    }
}

#[test]
fn clean_war_room_costs_life_for_each_commander_colour() {
    let mut g = game_for("jin_gitaxias");
    let l = lands(&mut g, P, "War Room", 1, false)[0];
    person(&mut g, P);
    pool(&mut g, P, "CCC");
    assert_eq!(human::use_land(&mut g, P, l).unwrap(), None);
    assert_eq!((g.player(P).life, g.player(P).hand.len()), (39, 1));
}

#[test]
fn clean_command_beacon_avoids_the_tax() {
    let mut g = game();
    g.player_mut(P).tax = 4;
    let l = lands(&mut g, P, "Command Beacon", 1, false)[0];
    person(&mut g, P);
    assert_eq!(human::use_land(&mut g, P, l).unwrap(), None);
    let cmd = g.player(P).cmd;
    assert!(g.player(P).hand.contains(&cmd) && !g.player(P).lands.contains(&l));
}

#[test]
fn clean_alpharael_accepts_an_artifact_land() {
    let mut g = game();
    hand(&mut g, P, &["Seat of the Synod", "Forest"]);
    let h = person_wants(&mut g, P, &["Seat of the Synod"]);
    perm(&mut g, P, "Alpharael, Dreaming Acolyte");
    println!("{:?}", h.asked().iter().map(|r| (&r.prompt, &r.choices)).collect::<Vec<_>>());
    assert_eq!(g.player(P).hand.len(), 3, "one artifact card is enough");
}

#[test]
fn clean_court_of_grace_makes_an_angel_for_the_monarch() {
    let mut g = game();
    perm(&mut g, P, "Court of Grace");
    assert_eq!(g.monarch, Some(P));
    turn::upkeep(&mut g, P).unwrap();
    g.monarch = Some(Q);
    turn::upkeep(&mut g, P).unwrap();
    let t: Vec<_> = tokens(&g, P).iter().map(|&m| (values::epow(&g, m), g.perm(m).fly)).collect();
    assert_eq!(t, vec![(4, true), (1, true)]);
}

#[test]
fn clean_bloodthirsty_conqueror_sees_life_paid() {
    let mut g = game();
    perm(&mut g, P, "Bloodthirsty Conqueror");
    let f = lands(&mut g, Q, "Scalding Tarn", 1, false)[0];
    turn::crack_fetch(&mut g, Q, f).unwrap();
    let lost = 40 - g.player(Q).life;
    assert!(lost >= 1);
    assert_eq!(g.player(P).life, 40 + lost, "paying life is losing life");
}

#[test]
fn clean_liliana_the_last_hope_returns_a_milled_creature() {
    let mut g = game();
    let l = perm(&mut g, P, "Liliana, the Last Hope");
    library(&mut g, P, &["Forest", "Solemn Simulacrum", "Forest"]);
    person_wants(&mut g, P, &["Solemn", "mill two"]);
    let a = abilities(&mut g, P, l);
    assert_eq!(use_perm(&mut g, P, l), None, "{a:?}");
    assert!(g.player(P).hand.contains(&card(&g, "Solemn Simulacrum")), "{a:?}");
}

#[test]
fn clean_thought_vessel_no_maximum_hand_size() {
    let mut g = game();
    assert!(!turn::no_max_hand(&g, P));
    perm(&mut g, P, "Thought Vessel");
    assert!(turn::no_max_hand(&g, P));
}

#[test]
fn clean_dragon_cost_reducers_leave_coloured_mana() {
    let mut g = game();
    perm(&mut g, P, "Dragonspeaker Shaman");
    perm(&mut g, P, "Dragonlord's Servant");
    let (n, pips) = legal::base_cost(&g, P, card(&g, "Thundermaw Hellkite"));
    assert_eq!((n, &*pips), (0, "RR"));
    assert_eq!(legal::base_cost(&g, P, card(&g, "Solemn Simulacrum")).0, 4);
}

#[test]
#[ignore = "engine audit: compiled artifact tokens are not artifacts (Urza's Factory), open"]
fn clean_urzas_factory_makes_an_artifact_creature_for_a_person() {
    let mut g = game();
    let l = lands(&mut g, P, "Urza's Factory", 1, false)[0];
    person(&mut g, P);
    pool(&mut g, P, "CCCCCCC");
    assert_eq!(human::use_land(&mut g, P, l).unwrap(), None, "{{7}}, {{T}} is a legal activation");
    let t = tokens(&g, P);
    assert_eq!(t.len(), 1);
    assert!(values::is_artifact_perm(&g, t[0]), "a 2/2 Assembly-Worker artifact creature token");
}

// ================================================================== medium findings from the sample that a position can settle
#[test]
#[ignore = "engine audit: Cruel Celebrant own death, open"]
fn medium_cruel_celebrant_sees_its_own_death() {
    let mut g = game();
    let c = perm(&mut g, P, "Cruel Celebrant");
    zones::die(&mut g, c, "sac").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!((g.player(P).life, g.player(Q).life), (41, 39), "this creature or another creature dies");
}

#[test]
#[ignore = "engine audit: keywords missing from card data, open"]
fn medium_printed_evasion_keywords_exist() {
    let mut g = game();
    let mut missing = vec![];
    for (name, kw) in [("Mikaeus, the Unhallowed", "intimidate"), ("Noxious Gearhulk", "menace")] {
        let m = perm(&mut g, P, name);
        if !sim_core::engine::chars::has_keyword(&g, m, kw) {
            missing.push((name, kw));
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
#[ignore = "engine audit: Grave Titan token types, open"]
fn medium_grave_titan_makes_zombies() {
    let mut g = game();
    perm(&mut g, P, "Grave Titan");
    let t = tokens(&g, P);
    assert_eq!(t.len(), 2);
    assert!(t.iter().all(|&m| values::has_type(&g, m, "zombie")), "two 2/2 black Zombies");
}

#[test]
#[ignore = "engine audit: Bontu attack and block limit, open"]
fn medium_bontu_cannot_block_without_a_death() {
    let mut g = game();
    let b = perm(&mut g, P, "Bontu the Glorified");
    let a = token(&mut g, Q, 3);
    assert!(!combat::can_block(&g, b, a), "no creature died under its controller's control this turn");
}

#[test]
#[ignore = "engine audit: Master Chef counters, open"]
fn medium_master_chef_gives_counters() {
    let mut g = game();
    let m = perm(&mut g, P, "Master Chef");
    g.perm_mut(m).is_cmd = true;
    let e = perm(&mut g, P, "Llanowar Elves");
    assert_eq!(g.perm(e).plus, 0, "control: Master Chef itself is not this seat's commander card");
    let mut g = game_for("captain_sisay");
    perm(&mut g, P, "Master Chef");
    let c = card(&g, "Captain Sisay");
    let s = zones::enter(&mut g, P, c, zones::Enter { was_cast: true, ..Default::default() }).unwrap();
    assert_eq!(g.perm(s).plus, 1, "a commander creature enters with an additional counter");
}

#[test]
#[ignore = "engine audit: Dark Depths scored as a mana land, open"]
fn medium_ai_plays_a_real_mana_land_before_dark_depths() {
    let mut g = game_for("lurrus");
    hand(&mut g, P, &["Dark Depths", "Wastes"]);
    let scores: Vec<_> = turn::land_reasons(&g, P).iter().map(|w| format!("{w:?}")).collect();
    println!("{scores:#?}");
    turn::play_land(&mut g, P).unwrap();
    assert!(!controls(&g, P, "Dark Depths"), "Dark Depths makes no mana");
}

#[test]
fn clean_karn_legacy_reforged_mana_reaches_a_person() {
    // Follow-up to the Karn attack above: the engine pool's artifact-only mana pays for a person's artifact spell.
    let mut g = game();
    perm(&mut g, P, "Karn, Legacy Reforged");
    lands(&mut g, P, "Seat of the Synod", 1, true);
    person(&mut g, P);
    turn::upkeep(&mut g, P).unwrap();
    let c = hand(&mut g, P, &["Mind Stone"])[0];
    assert_eq!(legal::check_cast(&mut g, P, c, "hand"), None);
}
