//! The cards of the Vivi Ornitier cEDH benchmark list that the simulator lacked or modelled wrongly: an AI case and a
//! person case for each. Oracle text and rulings: /tmp/handoff/ea/vivi1.cards.md and lines-vivi.md.

use sim_core::ai::{act, brain};
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, combat, life, mana, stack, turn, zones};
use sim_core::hooks::Opt;
use sim_core::human::{alt, human, legal, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

/// P's turn, first main phase, three seats, each library with plenty of cards
fn game() -> Game {
    let mut g = table(&["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange", "yshtola"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

fn hand_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).hand.len()
}

/// a person at seat p who answers with `f`; priority is passed
fn person_with(g: &mut Game, p: PlayerId, mut f: impl FnMut(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { f(r) }
    }));
    g.humans.add(p, h.clone());
    h
}

/// yes to every yes/no; a damage trigger's target is the opponent Q; else the first choice that names one of `want` (in
/// order), else the first
fn answering(g: &mut Game, p: PlayerId, yes: bool, want: &[&str]) -> Arc<ScriptHuman> {
    let want: Vec<String> = want.iter().map(|w| w.to_string()).collect();
    let q = g.player(Q).name.to_string();
    person_with(g, p, move |r| {
        if r.choices == ["yes", "no"] {
            return Answer::Pick(if yes { 0 } else { 1 });
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        let find = |w: &str| r.choices.iter().position(|c| c.contains(w));
        let face = if r.prompt.contains("damage to which target") { find(&q) } else { None };
        Answer::Pick(face.or_else(|| want.iter().find_map(|w| find(w))).unwrap_or(0))
    })
}

fn person(g: &mut Game, p: PlayerId) -> Arc<ScriptHuman> {
    answering(g, p, true, &[])
}

fn choosing(g: &mut Game, p: PlayerId, want: &[&str]) -> Arc<ScriptHuman> {
    answering(g, p, true, want)
}

/// "no" to every yes/no
fn saying_no(g: &mut Game, p: PlayerId) -> Arc<ScriptHuman> {
    answering(g, p, false, &[])
}

/// the AI's Orcish Bowmasters come with an Army token: take it away, so the Bowmasters is the only creature
fn without_tokens(g: &mut Game) {
    for m in g.player(P).perms.clone() {
        if g.perm(m).token {
            sim_core::engine::removal::apply_removal(g, Some(P), m, "exile", None).unwrap();
        }
    }
}

fn asked(h: &ScriptHuman, what: &str) -> bool {
    h.asked().iter().any(|r| r.prompt.contains(what) || r.choices.iter().any(|c| c.contains(what)))
}

fn attach(g: &mut Game, aura: &str, host: PermId) -> PermId {
    g.attach_to = Some(host);
    let a = perm(g, P, aura);
    g.attach_to = None;
    assert_eq!(g.perm(a).attached, Some(host), "{aura} on its host");
    a
}

/// P deals 3 noncombat damage to Q's face with Lightning Bolt
fn bolt(g: &mut Game) {
    let c = hand(g, P, &["Lightning Bolt"])[0];
    cast::cast_card(g, P, c, "hand", Ctx { face: Some(Q), ..Ctx::default() }).unwrap();
}

/// Orcish Bowmasters on p's side pings p's first opponent in seat order when that opponent draws
fn bowmasters_ping(g: &mut Game, victim: PlayerId) {
    zones::draw(g, victim, 1, false).unwrap();
    life::check_state(g).unwrap();
}

/// a unblocked attack by P's creature a on d, through combat damage
fn attack(g: &mut Game, a: PermId, d: PlayerId) {
    combat::resolve_combat(g, P, &[a], d, &[a]).unwrap();
}

fn options(g: &mut Game, p: PlayerId) -> Vec<Opt> {
    brain::main_options(g, p, false).unwrap()
}

/// the AI casts `name` from its hand (the generic cast, as its main phase does)
fn ai_cast(g: &mut Game, name: &str) -> (CardId, bool) {
    let c = hand(g, P, &[name])[0];
    let ok = brain::do_cast(g, P, c, None).unwrap();
    (c, ok)
}

fn ai_act(g: &mut Game, label: &str) -> bool {
    let opts = options(g, P);
    let Some(o) = opts.iter().find(|o| o.label.contains(label)) else {
        panic!("no AI option {label:?} in {:?}", opts.iter().map(|o| &o.label).collect::<Vec<_>>());
    };
    let a = o.act.clone().unwrap();
    act::perform(g, P, &a).unwrap()
}

// ================================================================== item 1-2: damage to an opponent
#[test]
fn curiosity_draws_on_noncombat_damage_for_the_ai() {
    let mut g = game();
    let bm = perm(&mut g, P, "Orcish Bowmasters");
    attach(&mut g, "Curiosity", bm);
    let n = hand_len(&g, P);
    bowmasters_ping(&mut g, Q);
    assert_eq!(hand_len(&g, P), n + 1);
}

#[test]
fn curiosity_may_draw_is_the_persons_choice_on_noncombat_damage() {
    let mut g = game();
    let bm = perm(&mut g, P, "Orcish Bowmasters");
    attach(&mut g, "Curiosity", bm);
    let h = saying_no(&mut g, P);
    let n = hand_len(&g, P);
    bowmasters_ping(&mut g, Q);
    assert!(asked(&h, "Curiosity"), "asked: {:?}", h.asked().iter().map(|r| r.prompt.clone()).collect::<Vec<_>>());
    assert_eq!(hand_len(&g, P), n, "declined: no card");
}

#[test]
fn curiosity_ignores_life_loss_and_damage_to_its_controller() {
    let mut g = game();
    let bm = perm(&mut g, Q, "Orcish Bowmasters"); // Q's creature pings P or R when they draw
    attach(&mut g, "Curiosity", bm);
    let n = hand_len(&g, P);
    life::lose_life(&mut g, Q, 2, Some(P), "drain", None).unwrap();
    assert_eq!(hand_len(&g, P), n, "life loss is not damage");
    bowmasters_ping(&mut g, P); // the host damages Curiosity's controller, not an opponent of theirs
    assert_eq!(hand_len(&g, P), n + 1, "only the card drawn");
}

#[test]
fn curiosity_is_aimed_at_vivi_by_the_ai_and_fizzles_without_its_target() {
    let mut g = game();
    perm(&mut g, P, "Blightsteel Colossus");
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    lands(&mut g, P, "Island", 1, false);
    let (c, ok) = ai_cast(&mut g, "Curiosity");
    assert!(ok);
    let a = g.player(P).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).expect("Curiosity on the battlefield");
    assert_eq!(g.perm(a).attached, Some(vivi));
}

#[test]
fn a_person_targets_curiosity_as_they_cast_it() {
    let mut g = game();
    let other = perm(&mut g, P, "Orcish Bowmasters");
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let h = choosing(&mut g, P, &["Vivi"]);
    g.player_mut(P).pool.add('U', 1);
    let c = hand(&mut g, P, &["Curiosity"])[0];
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    let a = g.player(P).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).unwrap();
    assert_eq!(g.perm(a).attached, Some(vivi));
    assert_ne!(Some(other), g.perm(a).attached);
    assert!(h.asked().iter().filter(|r| r.kind == "target").count() == 1, "one target question, at cast");
}

#[test]
fn ophidian_eye_draws_on_combat_and_noncombat_damage_for_the_ai() {
    let mut g = game();
    let bm = perm(&mut g, P, "Orcish Bowmasters");
    without_tokens(&mut g);
    lands(&mut g, P, "Island", 3, false);
    let (c, ok) = ai_cast(&mut g, "Ophidian Eye");
    assert!(ok, "the AI casts Ophidian Eye");
    let a = g.player(P).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).unwrap();
    assert_eq!(g.perm(a).attached, Some(bm));
    let n = hand_len(&g, P);
    bowmasters_ping(&mut g, Q);
    assert_eq!(hand_len(&g, P), n + 1);
    attack(&mut g, bm, Q);
    assert_eq!(hand_len(&g, P), n + 2, "combat damage too");
}

#[test]
fn a_person_flashes_ophidian_eye_in_on_an_opponents_turn() {
    let mut g = game();
    g.active = Some(Q);
    let bm = perm(&mut g, P, "Orcish Bowmasters");
    without_tokens(&mut g);
    let h = person(&mut g, P);
    g.player_mut(P).pool.add('U', 3);
    let c = hand(&mut g, P, &["Ophidian Eye"])[0];
    assert_eq!(legal::check_cast(&mut g, P, c, "hand"), None, "flash");
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    let a = g.player(P).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).unwrap();
    assert_eq!(g.perm(a).attached, Some(bm));
    let n = hand_len(&g, P);
    bowmasters_ping(&mut g, Q);
    assert_eq!(hand_len(&g, P), n + 1);
    assert!(asked(&h, "Ophidian Eye"), "may draw");
}

#[test]
fn tandem_lookout_pairs_with_vivi_for_the_ai_and_the_pair_draws() {
    let mut g = game();
    let big = perm(&mut g, P, "Blightsteel Colossus");
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let tl = perm(&mut g, P, "Tandem Lookout");
    stack::flush_triggers(&mut g).unwrap();
    assert_eq!(sim_core::impls::bulk_white::soulbond_partner(&g, tl), Some(vivi), "not {big:?}");
    let n = hand_len(&g, P);
    attack(&mut g, tl, Q);
    assert_eq!(hand_len(&g, P), n + 1, "Lookout's own damage draws");
}

#[test]
fn tandem_lookout_draw_is_mandatory_for_a_person_and_the_partner_is_their_choice() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let bm = perm(&mut g, P, "Orcish Bowmasters");
    let h = choosing(&mut g, P, &["Orcish Bowmasters"]);
    let tl = perm(&mut g, P, "Tandem Lookout");
    stack::flush_triggers(&mut g).unwrap();
    assert!(asked(&h, "Vivi"), "the choice lists Vivi");
    assert_eq!(sim_core::impls::bulk_white::soulbond_partner(&g, tl), Some(bm), "not {vivi:?}");
    let before = h.asked().len();
    let n = hand_len(&g, P);
    bowmasters_ping(&mut g, Q);
    assert_eq!(hand_len(&g, P), n + 1, "the partner has the ability");
    assert!(h.asked()[before..].iter().all(|r| !r.prompt.contains("draw")), "not a may");
}

#[test]
fn a_person_may_decline_soulbond() {
    let mut g = game();
    perm(&mut g, P, "Orcish Bowmasters");
    person_with(&mut g, P, |r| Answer::Pick(r.choices.len().saturating_sub(1)));
    let tl = perm(&mut g, P, "Tandem Lookout");
    stack::flush_triggers(&mut g).unwrap();
    assert_eq!(sim_core::impls::bulk_white::soulbond_partner(&g, tl), None);
}

#[test]
fn niv_mizzet_visionary_draws_that_many_and_keeps_every_card() {
    let mut g = game();
    let niv = perm(&mut g, P, "Niv-Mizzet, Visionary");
    assert!(g.perm(niv).fly, "flying");
    let n = hand_len(&g, P);
    bolt(&mut g);
    assert_eq!(hand_len(&g, P), n + 3);
    life::lose_life(&mut g, Q, 2, Some(P), "drain", None).unwrap();
    assert_eq!(hand_len(&g, P), n + 3, "life loss is not damage");
    while hand_len(&g, P) < 12 {
        zones::draw(&mut g, P, 1, false).unwrap();
    }
    turn::end_step(&mut g, P).unwrap();
    assert_eq!(hand_len(&g, P), 12, "no maximum hand size");
}

#[test]
fn niv_mizzet_visionary_gives_a_person_no_ping_and_a_mandatory_draw() {
    let mut g = game();
    let niv = perm(&mut g, P, "Niv-Mizzet, Visionary");
    let h = person(&mut g, P);
    let abil = human::abilities_of(&mut g, P, niv).unwrap();
    assert!(abil.is_empty(), "no ability: {:?}", abil.iter().map(|a| a.0.clone()).collect::<Vec<_>>());
    let n = hand_len(&g, P);
    g.player_mut(P).pool.add('R', 1);
    let c = hand(&mut g, P, &["Lightning Bolt"])[0];
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(!asked(&h, "draw"), "the draw is not a choice");
    assert!(hand_len(&g, P) >= n, "drawn when the bolt hit a face: {}", hand_len(&g, P));
}

#[test]
fn thor_exiles_that_many_for_the_ai_and_they_are_playable_this_turn() {
    let mut g = game();
    let thor = perm(&mut g, P, "Thor, Guardian of Midgard");
    assert!(g.perm(thor).fly);
    let (h, lib) = (hand_len(&g, P), g.player(P).library.len());
    bolt(&mut g);
    assert_eq!(g.player(P).library.len(), lib - 3);
    assert_eq!(g.player(P).impulse.len(), 3, "playable this turn");
    assert_eq!(hand_len(&g, P), h + 3);
    turn::end_step(&mut g, P).unwrap();
    assert_eq!(hand_len(&g, P), h, "gone at end of turn");
}

#[test]
fn thor_exile_is_a_may_for_a_person() {
    let mut g = game();
    perm(&mut g, P, "Thor, Guardian of Midgard");
    let h = saying_no(&mut g, P);
    let lib = g.player(P).library.len();
    bowmasters_free_damage(&mut g, 2);
    assert!(asked(&h, "Thor"));
    assert_eq!(g.player(P).library.len(), lib);
}

/// n noncombat damage from a source of P's to Q (no permanent as the source)
fn bowmasters_free_damage(g: &mut Game, n: i32) {
    life::lose_life(g, Q, n, Some(P), "burn", None).unwrap();
}

#[test]
fn virtue_of_courage_exiles_for_the_ai_and_embereth_blaze_leads_to_it() {
    let mut g = game();
    lands(&mut g, P, "Mountain", 7, false);
    g.player_mut(Q).life = 2;
    g.log = Some(vec![]);
    let c = hand(&mut g, P, &["Virtue of Courage // Embereth Blaze"])[0];
    assert!(ai_act(&mut g, "Blaze: 2"), "lethal Blaze");
    life::check_state(&mut g).unwrap();
    assert!(!g.player(Q).alive, "2 damage: {} {:?}", g.player(Q).life, g.log);
    assert!(g.player(P).hand.contains(&c), "castable later from exile");
    assert!(ai_cast_again(&mut g, c), "the enchantment from exile");
    let lib = g.player(P).library.len();
    life::lose_life(&mut g, R, 2, Some(P), "burn", None).unwrap();
    assert_eq!(g.player(P).library.len(), lib - 2);
}

fn ai_cast_again(g: &mut Game, c: CardId) -> bool {
    lands(g, P, "Mountain", 5, false);
    brain::do_cast(g, P, c, None).unwrap()
}

#[test]
fn a_person_picks_which_half_of_virtue_of_courage_to_cast() {
    let mut g = game();
    let victim = token(&mut g, Q, 2);
    let h = choosing(&mut g, P, &["Embereth Blaze", "2/2"]);
    g.player_mut(P).pool.add('R', 2);
    let c = hand(&mut g, P, &["Virtue of Courage // Embereth Blaze"])[0];
    let idx = g.player(P).hand.iter().position(|&x| x == c).unwrap();
    let why = human::apply(&mut g, P, &serde_json::json!({"do":"cast","zone":"hand","card":idx})).unwrap();
    assert_eq!(why, None);
    assert!(asked(&h, "Embereth Blaze"));
    assert!(!g.perm(victim).on_bf, "2 damage to the chosen creature");
    assert!(g.player(P).hand.contains(&c), "castable from exile");
    // later, the enchantment from exile
    for _ in 0..5 {
        g.player_mut(P).pool.add('R', 1);
    }
    let idx = g.player(P).hand.iter().position(|&x| x == c).unwrap();
    let why = human::apply(&mut g, P, &serde_json::json!({"do":"cast","zone":"hand","card":idx})).unwrap();
    assert_eq!(why, None);
    assert!(g.player(P).perms.iter().any(|&m| g.perm(m).cd == Some(c)), "on the battlefield");
}

// ================================================================== item 3: switching power and toughness
fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cards = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cards;
}

use sim_core::engine::values::{epow, etgh};

/// a creature of p's with printed power `pow` and toughness `tgh`
fn creature(g: &mut Game, p: PlayerId, pow: i32, tgh: i32) -> PermId {
    let m = perm(g, p, "Armored Warhorse"); // a vanilla creature
    g.perm_mut(m).pow = pow;
    g.perm_mut(m).tgh = tgh;
    m
}

fn pt(g: &Game, m: PermId) -> (i32, i32) {
    (epow(g, m), etgh(g, m))
}

/// a person at P casts `name` with `pool` floating
fn person_casts(g: &mut Game, name: &str, pool: &[(char, u32)]) -> CardId {
    for &(c, n) in pool {
        g.player_mut(P).pool.add(c, n);
    }
    let c = hand(g, P, &[name])[0];
    let idx = g.player(P).hand.iter().position(|&x| x == c).unwrap();
    let act = serde_json::json!({"do":"cast","zone":"hand","card":idx});
    assert_eq!(human::apply(g, P, &act).unwrap(), None);
    c
}

#[test]
fn switching_applies_after_counters_and_pumps_cancels_and_ends_with_the_turn() {
    let mut g = game();
    let m = creature(&mut g, P, 1, 3);
    g.perm_mut(m).plus = 1;
    sim_core::impls::vivi_cards::switch_pt(&mut g, m);
    assert_eq!(pt(&g, m), (4, 2), "2/4 switched");
    g.perm_mut(m).eot_pt.0 += 2; // +2/+0 after the switch still changes power before it (layer 7c, then 7d)
    assert_eq!(pt(&g, m), (4, 4));
    sim_core::impls::vivi_cards::switch_pt(&mut g, m);
    assert_eq!(pt(&g, m), (4, 4), "two switches cancel: 4/4");
    sim_core::impls::vivi_cards::switch_pt(&mut g, m);
    g.perm_mut(m).eot_pt.0 += 1;
    assert_eq!(pt(&g, m), (4, 5));
    turn::step_start(&mut g, Q).unwrap();
    assert_eq!(pt(&g, m), (2, 4), "until end of turn");
}

#[test]
fn twisted_image_kills_a_creature_with_no_power_for_the_ai_and_draws() {
    let mut g = game();
    let wall = creature(&mut g, Q, 0, 4);
    lands(&mut g, P, "Island", 1, false);
    let c = hand(&mut g, P, &["Twisted Image"])[0];
    let n = hand_len(&g, P);
    assert!(ai_act(&mut g, "Twisted Image"));
    life::check_state(&mut g).unwrap();
    assert!(!g.perm(wall).on_bf, "4/0 dies");
    assert!(g.player(P).gy.contains(&c));
    assert_eq!(hand_len(&g, P), n, "cast one, drew one");
}

#[test]
fn a_person_targets_twisted_image_and_draws() {
    let mut g = game();
    let a = creature(&mut g, P, 1, 3);
    let b = creature(&mut g, Q, 2, 5);
    let h = choosing(&mut g, P, &["2/5"]);
    let n = hand_len(&g, P);
    person_casts(&mut g, "Twisted Image", &[('U', 1)]);
    assert!(asked(&h, "Armored Warhorse"));
    let switched = [a, b].into_iter().filter(|&m| g.perm(m).eot_switch).count();
    assert_eq!(switched, 1);
    assert_eq!(hand_len(&g, P), n + 1);
}

#[test]
fn invert_switches_two_creatures_for_the_ai() {
    let mut g = game();
    let a = creature(&mut g, Q, 0, 3);
    let b = creature(&mut g, R, 0, 2);
    lands(&mut g, P, "Island", 1, false);
    hand(&mut g, P, &["Invert // Invent"]);
    assert!(ai_act(&mut g, "Invert"));
    life::check_state(&mut g).unwrap();
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf);
}

#[test]
fn a_person_picks_inverts_targets() {
    let mut g = game();
    let a = creature(&mut g, P, 1, 3);
    let b = creature(&mut g, Q, 2, 5);
    let h = person_with(&mut g, P, |r| {
        let find = |w: &str| r.choices.iter().position(|c| c.contains(w));
        Answer::Pick(find("Invert (").or_else(|| find("Warhorse")).unwrap_or(0))
    });
    person_casts(&mut g, "Invert // Invent", &[('U', 1)]);
    assert!(asked(&h, "up to two"));
    assert!(g.perm(a).eot_switch && g.perm(b).eot_switch, "both targets");
}

#[test]
fn invent_finds_an_instant_and_a_sorcery_for_the_ai() {
    let mut g = game();
    library(&mut g, P, &["Lightning Bolt", "Ponder", "Llanowar Elves", "Forest"]);
    lands(&mut g, P, "Island", 5, false);
    lands(&mut g, P, "Mountain", 1, false);
    let c = hand(&mut g, P, &["Invert // Invent"])[0];
    assert!(ai_act(&mut g, "Invent"));
    let names: Vec<&str> = g.player(P).hand.iter().map(|&c| &*g.db.get(c).name).collect();
    assert!(names.contains(&"Lightning Bolt") && names.contains(&"Ponder"), "{names:?}");
    assert!(g.player(P).gy.contains(&c));
    assert_eq!(g.db.get(c).cmc, 7, "a split card's mana value outside the stack is both halves'");
}

#[test]
fn a_person_chooses_what_invent_finds_and_may_take_nothing() {
    let mut g = game();
    library(&mut g, P, &["Lightning Bolt", "Gut Shot", "Ponder", "Forest"]);
    person_with(&mut g, P, |r| {
        let find = |w: &str| r.choices.iter().position(|c| c.contains(w));
        if r.prompt.contains("which sorcery") {
            return Answer::Pick(r.choices.len() - 1); // find nothing
        }
        Answer::Pick(find("Invent (").or_else(|| find("Gut Shot")).unwrap_or(0))
    });
    let n = hand_len(&g, P);
    person_casts(&mut g, "Invert // Invent", &[('U', 1), ('R', 1), ('C', 4)]);
    let names: Vec<&str> = g.player(P).hand.iter().map(|&c| &*g.db.get(c).name).collect();
    assert!(names.contains(&"Gut Shot") && !names.contains(&"Ponder"), "{names:?}");
    assert_eq!(hand_len(&g, P), n + 1);
}

// ================================================================== item 4: Vivi's cast trigger
#[test]
fn vivi_grows_and_pings_each_opponent_on_a_noncreature_spell() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let (q, r) = (g.player(Q).life, g.player(R).life);
    bolt(&mut g);
    assert_eq!(g.perm(vivi).plus, 1);
    assert_eq!((g.player(Q).life, g.player(R).life), (q - 4, r - 1), "1 each, and the Bolt");
    let elf = hand(&mut g, P, &["Llanowar Elves"])[0];
    cast::cast_card(&mut g, P, elf, "hand", Ctx::default()).unwrap();
    assert_eq!(g.perm(vivi).plus, 1, "a creature spell is no trigger");
    assert_eq!(g.player(R).life, r - 1);
}

#[test]
fn vivi_resolves_before_the_spell() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    person_casts_free(&mut g, "Twisted Image", Ctx { target: Some(vivi), ..Ctx::default() });
    assert!(g.perm(vivi).on_bf, "1/4 when switched, not 0/3");
    assert_eq!(pt(&g, vivi), (4, 1));
}

/// an already-paid cast
fn person_casts_free(g: &mut Game, name: &str, ctx: Ctx) {
    let c = hand(g, P, &[name])[0];
    cast::cast_card(g, P, c, "hand", ctx).unwrap();
}

#[test]
fn vivi_triggers_though_the_spell_is_countered() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    perm(&mut g, Q, "Jin-Gitaxias, Progress Tyrant"); // counters the first instant or sorcery an opponent casts
    let q = g.player(Q).life;
    bolt(&mut g);
    assert_eq!(g.player(Q).life, q - 1, "countered: only Vivi's damage");
    assert_eq!(g.perm(vivi).plus, 1);
}

#[test]
fn vivis_trigger_is_mandatory_for_a_person_and_ignores_opponents_spells() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let h = person(&mut g, P);
    let r = g.player(R).life;
    person_casts(&mut g, "Lightning Bolt", &[('R', 1)]);
    assert_eq!(g.perm(vivi).plus, 1);
    assert_eq!(g.player(R).life, r - 1);
    assert!(!asked(&h, "Vivi Ornitier: "), "no question about the trigger");
    let c = hand(&mut g, Q, &["Lightning Bolt"])[0];
    cast::cast_card(&mut g, Q, c, "hand", Ctx { face: Some(R), ..Ctx::default() }).unwrap();
    assert_eq!(g.perm(vivi).plus, 1, "only your own spells");
}

#[test]
fn each_vivi_trigger_is_a_damage_event_per_opponent_for_every_engine() {
    let mut g =
        table(&["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange", "yshtola", "sisay-legends-toolbox"]);
    g.active = Some(P);
    g.step = Step::Main1;
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    attach(&mut g, "Curiosity", vivi);
    perm(&mut g, P, "Niv-Mizzet, Visionary");
    let n = hand_len(&g, P);
    person_casts_free(&mut g, "Gitaxian Probe", Ctx::default());
    // Probe draws 1; three opponents each dealt 1: Curiosity 3, Niv 3
    assert_eq!(hand_len(&g, P), n + 1 + 3 + 3);
}

// ================================================================== item 5: pumps and cheap spells
fn act_cast(g: &mut Game, c: CardId, zone: &str) -> Option<String> {
    let list = if zone == "gy" { &g.player(P).gy } else { &g.player(P).hand };
    let idx = list.iter().position(|&x| x == c).expect("the card is there");
    human::apply(g, P, &serde_json::json!({"do":"cast","zone":zone,"card":idx})).unwrap()
}

fn names(g: &Game, cards: &[CardId]) -> Vec<String> {
    cards.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

/// the AI's main-phase options' labels
fn labels(g: &mut Game) -> Vec<String> {
    options(g, P).iter().map(|o| o.label.clone()).collect()
}

fn in_gy(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).gy.contains(&c)
}

#[test]
fn a_person_pitches_a_card_to_blazing_shoal_or_pays_x() {
    let mut g = game();
    let m = creature(&mut g, P, 1, 1);
    let virtue = hand(&mut g, P, &["Virtue of Courage // Embereth Blaze"])[0];
    let h = choosing(&mut g, P, &["exile", "Virtue"]);
    let c = hand(&mut g, P, &["Blazing Shoal"])[0];
    assert_eq!(act_cast(&mut g, c, "hand"), None);
    assert!(asked(&h, "X = 5"), "the card's mana value is X");
    assert!(g.player(P).exile.contains(&virtue));
    assert_eq!(pt(&g, m), (6, 1), "+5/+0");
    // and for mana: X = 2
    let h = choosing(&mut g, P, &["pay {X}", "X = 2"]);
    g.player_mut(P).pool.add('R', 4);
    let c = hand(&mut g, P, &["Blazing Shoal"])[0];
    assert_eq!(act_cast(&mut g, c, "hand"), None);
    assert!(asked(&h, "choose X"));
    assert_eq!(pt(&g, m), (8, 1));
}

#[test]
fn the_ai_finishes_a_player_with_blazing_shoal() {
    let mut g = game();
    let m = creature(&mut g, P, 1, 1);
    g.player_mut(Q).life = 6;
    let hand_cards = hand(&mut g, P, &["Virtue of Courage // Embereth Blaze", "Blazing Shoal"]);
    attack(&mut g, m, Q);
    assert!(!g.player(Q).alive, "1 + 5 = 6");
    assert!(g.player(P).exile.contains(&hand_cards[0]), "pitched");
}

#[test]
fn wild_ride_pumps_and_hastes_and_is_harmonized_by_a_person() {
    let mut g = game();
    let m = creature(&mut g, P, 2, 2);
    g.perm_mut(m).sick = true;
    let other = creature(&mut g, P, 3, 3);
    choosing(&mut g, P, &["2/2", "power 3"]);
    let c = person_casts(&mut g, "Wild Ride", &[('R', 1)]);
    assert_eq!(pt(&g, m), (5, 2));
    assert!(combat::has_haste(&g, m));
    assert!(in_gy(&g, P, c));
    // harmonize {4}{R}: tapping the 3-power creature leaves {1}{R}
    let h = choosing(&mut g, P, &["2/2", "power 3"]);
    g.player_mut(P).pool.add('R', 2);
    assert_eq!(act_cast(&mut g, c, "gy"), None);
    assert!(asked(&h, "reduce the cost"));
    assert!(g.perm(other).tapped);
    assert_eq!(pt(&g, m), (8, 2));
    assert!(g.player(P).exile.contains(&c), "exiled after a harmonize cast");
}

#[test]
fn the_ai_gives_a_new_creature_haste_with_wild_ride_and_harmonizes_it() {
    let mut g = game();
    let m = creature(&mut g, P, 2, 2);
    g.perm_mut(m).sick = true;
    lands(&mut g, P, "Mountain", 1, false);
    let c = hand(&mut g, P, &["Wild Ride"])[0];
    assert!(ai_act(&mut g, "Wild Ride"));
    assert_eq!(pt(&g, m), (5, 2));
    assert!(in_gy(&g, P, c));
    lands(&mut g, P, "Mountain", 5, false);
    let n = creature(&mut g, P, 1, 1);
    g.perm_mut(n).sick = true;
    assert!(ai_act(&mut g, "harmonize"));
    assert!(g.player(P).exile.contains(&c));
}

#[test]
fn a_person_convokes_crowds_favor_with_a_red_creature_only_for_red() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let green = creature(&mut g, P, 2, 2);
    let h = choosing(&mut g, P, &["2/2", "tap Vivi"]);
    let c = hand(&mut g, P, &["Crowd's Favor"])[0];
    assert_eq!(act_cast(&mut g, c, "hand"), None);
    assert!(g.perm(vivi).tapped && !g.perm(green).tapped, "a green creature can't pay {{R}}");
    assert!(!h.asked().iter().any(|r| r.prompt.contains("convoke") && r.choices.iter().any(|c| c.contains("2/2"))));
    assert_eq!(pt(&g, green).0, 3);
    assert!(g.perm(green).eot_kw.contains(&"first strike"));
}

#[test]
fn the_ai_wins_a_fight_with_crowds_favor() {
    let mut g = game();
    let mine = creature(&mut g, P, 2, 2);
    let theirs = creature(&mut g, Q, 3, 3);
    lands(&mut g, P, "Mountain", 1, false);
    let c = hand(&mut g, P, &["Crowd's Favor"])[0];
    person_with(&mut g, R, |_| Answer::Cancel);
    let mut assign = vec![(mine, theirs)];
    let mut atk = vec![mine];
    sim_core::cardcode::defend_hooks(&mut g, P, &mut atk, Q, &mut assign).unwrap();
    assert!(in_gy(&g, P, c), "cast");
    assert_eq!(pt(&g, mine), (3, 2));
}

#[test]
fn a_person_chooses_either_half_of_secret_identity() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let theirs = creature(&mut g, Q, 2, 2);
    let h = choosing(&mut g, P, &["Reveal:"]);
    g.player_mut(P).pool.add('U', 2);
    let c = hand(&mut g, P, &["Secret Identity"])[0];
    assert_eq!(act_cast(&mut g, c, "hand"), None);
    assert_eq!(pt(&g, vivi), (4, 5), "3/4 base and Vivi's own counter");
    assert!(g.perm(vivi).eot_kw.contains(&"flying") && g.perm(vivi).eot_kw.contains(&"vigilance"));
    assert!(!h.asked().iter().any(|r| r.prompt.contains("of yours") && r.choices.len() > 2), "your own only");
    assert_eq!(pt(&g, theirs), (2, 2));
    choosing(&mut g, P, &["Conceal:"]);
    let c = hand(&mut g, P, &["Secret Identity"])[0];
    assert_eq!(act_cast(&mut g, c, "hand"), None);
    assert_eq!(pt(&g, vivi), (3, 3), "1/1 base and two counters");
    assert!(g.perm(vivi).eot_kw.contains(&"hexproof"));
    turn::step_start(&mut g, Q).unwrap();
    assert_eq!(pt(&g, vivi), (2, 5));
}

#[test]
fn the_ai_reveals_an_unblocked_attacker_for_the_last_points() {
    let mut g = game();
    let m = creature(&mut g, P, 1, 1);
    g.player_mut(Q).life = 3;
    lands(&mut g, P, "Island", 1, false);
    hand(&mut g, P, &["Secret Identity"]);
    attack(&mut g, m, Q);
    assert!(!g.player(Q).alive);
}

#[test]
fn a_person_boomerangs_any_nonland_permanent_and_draws_only_for_their_own() {
    let mut g = game();
    let mine = perm(&mut g, P, "Sol Ring");
    let theirs = perm(&mut g, Q, "Sol Ring");
    choosing(&mut g, P, &["yours", "Sol Ring"]);
    let h = person_with(&mut g, P, |r| {
        let k = r.choices.iter().position(|c| c.contains("Sol Ring") && !c.contains("Kraum"));
        Answer::Pick(k.unwrap_or(0))
    });
    let n = hand_len(&g, P);
    person_casts(&mut g, "Boomerang Basics", &[('U', 1)]);
    assert!(asked(&h, "Sol Ring"));
    let back = [mine, theirs].into_iter().filter(|&m| !g.perm(m).on_bf).count();
    assert_eq!(back, 1);
    let own = !g.perm(mine).on_bf;
    // the card itself left the hand; its own permanent came back, plus one drawn when it was theirs to control
    assert_eq!(hand_len(&g, P), if own { n + 2 } else { n });
}

#[test]
fn boomerang_on_an_opponents_permanent_draws_nothing_and_the_ai_uses_it() {
    let mut g = game();
    let big = perm(&mut g, Q, "Blightsteel Colossus");
    lands(&mut g, P, "Island", 1, false);
    let c = hand(&mut g, P, &["Boomerang Basics"])[0];
    let n = hand_len(&g, P);
    assert!(ai_act(&mut g, "Boomerang Basics"));
    assert!(!g.perm(big).on_bf);
    assert!(in_gy(&g, P, c));
    assert_eq!(hand_len(&g, P), n - 1, "no draw");
}

#[test]
fn gut_shot_hits_any_target_for_a_person_and_the_ai() {
    let mut g = game();
    let walker = perm(&mut g, Q, "Jace, the Mind Sculptor");
    let loyalty = g.perm(walker).loyalty.unwrap();
    let h = choosing(&mut g, P, &["Jace"]);
    person_casts(&mut g, "Gut Shot", &[('R', 1)]);
    assert!(asked(&h, "Jace"), "a planeswalker is a target");
    assert!(g.perm(walker).on_bf);
    assert_eq!(g.perm(walker).loyalty, Some(loyalty - 1), "damage takes loyalty");
    let mut g = game();
    let bird = perm(&mut g, Q, "Birds of Paradise");
    lands(&mut g, P, "Mountain", 1, false);
    hand(&mut g, P, &["Gut Shot"]);
    assert!(ai_act(&mut g, "Gut Shot"));
    assert!(!g.perm(bird).on_bf);
}

#[test]
fn strike_it_rich_makes_a_treasure_and_flashes_back() {
    let mut g = game();
    let treasures = g.player(P).treasures;
    person(&mut g, P);
    let c = person_casts(&mut g, "Strike It Rich", &[('R', 1)]);
    assert_eq!(g.player(P).treasures, treasures + 1);
    g.player_mut(P).pool.add('R', 3);
    assert_eq!(act_cast(&mut g, c, "gy"), None);
    assert_eq!(g.player(P).treasures, treasures + 2);
    assert!(g.player(P).exile.contains(&c));
    let mut g = game();
    lands(&mut g, P, "Mountain", 1, false);
    let (_, ok) = ai_cast(&mut g, "Strike It Rich");
    assert!(ok);
    assert_eq!(g.player(P).treasures, 1);
}

#[test]
fn a_person_casts_cave_in_free_exiling_a_red_card_of_their_choice() {
    let mut g = game();
    let small = creature(&mut g, Q, 2, 2);
    let big = creature(&mut g, P, 3, 3);
    let life: Vec<i32> = [P, Q, R].iter().map(|&p| g.player(p).life).collect();
    let cards = hand(&mut g, P, &["Lightning Bolt", "Gut Shot"]);
    let h = choosing(&mut g, P, &["Gut Shot"]);
    let c = person_casts(&mut g, "Cave-In", &[]);
    assert!(asked(&h, "which red card"));
    assert!(g.player(P).exile.contains(&cards[1]) && g.player(P).hand.contains(&cards[0]));
    assert!(in_gy(&g, P, c));
    assert!(!g.perm(small).on_bf && g.perm(big).on_bf);
    let after: Vec<i32> = [P, Q, R].iter().map(|&p| g.player(p).life).collect();
    assert_eq!(after, life.iter().map(|l| l - 2).collect::<Vec<_>>());
}

#[test]
fn the_ai_finishes_the_table_with_cave_in() {
    let mut g = game();
    g.player_mut(Q).life = 2;
    g.player_mut(R).life = 1;
    let red = hand(&mut g, P, &["Lightning Bolt"])[0];
    hand(&mut g, P, &["Cave-In"]);
    assert!(ai_act(&mut g, "Cave-In"));
    assert!(!g.player(Q).alive && !g.player(R).alive);
    assert!(g.player(P).exile.contains(&red), "cast for the alternative cost");
}

#[test]
fn mogg_salvage_and_submerge_are_free_with_the_right_lands() {
    for (card_name, theirs, mine, target) in [
        ("Mogg Salvage", "Island", "Mountain", "Bolas's Citadel"),
        ("Submerge", "Forest", "Island", "Blightsteel Colossus"),
    ] {
        // a person
        let mut g = game();
        lands(&mut g, Q, theirs, 1, false);
        let t = perm(&mut g, Q, target);
        person(&mut g, P);
        let c = hand(&mut g, P, &[card_name])[0];
        assert!(legal::check_cast(&mut g, P, c, "hand").is_some(), "{card_name}: no {mine} yet");
        let own = lands(&mut g, P, mine, 1, false)[0];
        g.perm_mut(own).tapped = true;
        assert_eq!(act_cast(&mut g, c, "hand"), None, "{card_name}");
        assert!(!g.perm(t).on_bf && in_gy(&g, P, c), "{card_name}");
        // the AI
        let mut g = game();
        lands(&mut g, Q, theirs, 1, false);
        let t = perm(&mut g, Q, target);
        let own = lands(&mut g, P, mine, 1, false)[0];
        g.perm_mut(own).tapped = true;
        let c = hand(&mut g, P, &[card_name])[0];
        assert!(ai_act(&mut g, card_name), "{card_name}");
        assert!(!g.perm(t).on_bf && in_gy(&g, P, c), "{card_name}");
        if card_name == "Submerge" {
            let top = *g.player(Q).library.last().unwrap();
            assert_eq!(&*g.db.get(top).name, target, "on top of the library");
        }
    }
}

#[test]
fn thunderclap_may_sacrifice_a_mountain() {
    let mut g = game();
    let mountains = lands(&mut g, P, "Mountain", 2, true);
    let victim = creature(&mut g, Q, 3, 3);
    let h = choosing(&mut g, P, &["3/3"]);
    let c = person_casts(&mut g, "Thunderclap", &[]);
    assert!(asked(&h, "which Mountain"));
    assert_eq!(g.player(P).lands.len(), mountains.len() - 1);
    assert!(!g.perm(victim).on_bf && in_gy(&g, P, c));
    let mut g = game();
    lands(&mut g, P, "Mountain", 1, true);
    let victim = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    hand(&mut g, P, &["Thunderclap"]);
    assert!(ai_act(&mut g, "Thunderclap"), "{:?}", labels(&mut g));
    assert!(g.player(P).lands.is_empty());
    assert!(!g.perm(victim).on_bf);
}

#[test]
fn a_person_chooses_pyrokinesis_pitch_targets_and_split() {
    let mut g = game();
    let mine = creature(&mut g, P, 1, 1);
    let theirs = creature(&mut g, Q, 4, 4);
    let cards = hand(&mut g, P, &["Lightning Bolt", "Gut Shot"]);
    let n = std::sync::atomic::AtomicUsize::new(0);
    person_with(&mut g, P, move |r| {
        let find = |w: &str| r.choices.iter().position(|c| c.contains(w));
        if r.prompt.contains("of 4") {
            // one point on my 1/1, three on their 4/4
            let k = n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return Answer::Pick(find(if k == 0 { "1/1" } else { "4/4" }).unwrap_or(0));
        }
        Answer::Pick(find("Gut Shot").or_else(|| find("exile a red card")).unwrap_or(0))
    });
    let c = hand(&mut g, P, &["Pyrokinesis"])[0];
    assert_eq!(act_cast(&mut g, c, "hand"), None);
    assert!(g.player(P).exile.contains(&cards[1]) && g.player(P).hand.contains(&cards[0]));
    assert!(!g.perm(mine).on_bf, "one damage kills my 1/1");
    assert!(g.perm(theirs).on_bf, "three damage does not kill a 4/4");
}

#[test]
fn merchant_scroll_finds_only_a_blue_instant() {
    let deck = ["Lightning Bolt", "Ponder", "Force of Will", "Forest"];
    let mut g = game();
    library(&mut g, P, &deck);
    let h = person(&mut g, P);
    person_casts(&mut g, "Merchant Scroll", &[('U', 2)]);
    let search = h.asked().into_iter().find(|r| r.kind == "search").expect("a search");
    assert!(search.choices.iter().any(|c| c.contains("Force of Will")));
    assert!(!search.choices.iter().any(|c| c.contains("Bolt") || c.contains("Ponder")), "{:?}", search.choices);
    let mut g = game();
    library(&mut g, P, &deck);
    lands(&mut g, P, "Island", 2, false);
    let (_, ok) = ai_cast(&mut g, "Merchant Scroll");
    assert!(ok);
    let have = names(&g, &g.player(P).hand);
    assert!(have.contains(&"Force of Will".to_string()) && !have.contains(&"Lightning Bolt".to_string()), "{have:?}");
}

#[test]
fn warriors_oath_takes_a_turn_and_loses_the_game_at_its_end() {
    let mut g = game();
    person(&mut g, P);
    let c = person_casts(&mut g, "Warrior's Oath", &[('R', 2)]);
    assert!(in_gy(&g, P, c));
    assert_eq!(g.extra_turns.len(), 1);
    let mut g = game();
    creature(&mut g, P, 2, 2);
    lands(&mut g, P, "Mountain", 2, false);
    let c = hand(&mut g, P, &["Warrior's Oath"])[0];
    assert!(!labels(&mut g).iter().any(|l| l.contains("Warrior's Oath")), "nothing to finish with yet");
    for q in [Q, R] {
        g.player_mut(q).life = 2;
    }
    assert!(ai_act(&mut g, "Warrior's Oath"));
    assert!(in_gy(&g, P, c));
    assert_eq!(g.extra_turns.len(), 1);
}

#[test]
fn twisted_image_after_a_blazing_shoal_swaps_the_pumped_power() {
    let mut g = game();
    let m = creature(&mut g, P, 0, 3);
    hand(&mut g, P, &["Virtue of Courage // Embereth Blaze"]);
    choosing(&mut g, P, &["exile", "Virtue", "0/3"]);
    let c = hand(&mut g, P, &["Blazing Shoal"])[0];
    assert_eq!(act_cast(&mut g, c, "hand"), None);
    assert_eq!(pt(&g, m), (5, 3));
    choosing(&mut g, P, &["5/3"]);
    person_casts(&mut g, "Twisted Image", &[('U', 1)]);
    assert_eq!(pt(&g, m), (3, 5));
}

// ================================================================== item 6: lands and double-faced cards
fn land_menu(g: &mut Game, c: CardId) -> Vec<String> {
    alt::hand_alts(g, P, c).unwrap().into_iter().map(|x| x.0).collect()
}

fn on_bf_land(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).lands.iter().copied().find(|&l| &*g.db.get(g.perm(l).card()).name == name)
}

#[test]
fn fiery_islet_costs_life_and_a_person_may_always_draw_from_it() {
    let mut g = game();
    person(&mut g, P);
    let l = lands(&mut g, P, "Fiery Islet", 1, false)[0];
    lands(&mut g, P, "Island", 1, false);
    g.player_mut(P).pool.add('U', 1); // practice mode pays from the pool
    let menu: Vec<String> = alt::land_alts(&mut g, P, l).unwrap().into_iter().map(|x| x.0).collect();
    assert!(menu.iter().any(|m| m.contains("draw")), "{menu:?}");
    g.player_mut(P).pool = Default::default();
    let mut g = game();
    lands(&mut g, P, "Fiery Islet", 1, false);
    let life = g.player(P).life;
    assert!(mana::pay(&mut g, P, 0, "R", false).unwrap().ok(), "blue or red");
    assert_eq!(g.player(P).life, life - 1);
    // the AI cycles it when flooded
    let mut g = game();
    lands(&mut g, P, "Fiery Islet", 1, false);
    lands(&mut g, P, "Island", 6, false);
    let n = hand_len(&g, P);
    let opts = sim_core::cardcode::land_options(&mut g, P, Some(true)).unwrap();
    let Some(sim_core::hooks::Action::Plan { f, arg }) = opts.into_iter().next().and_then(|o| o.act) else {
        panic!("a draw option")
    };
    assert!(f(&mut g, P, arg).unwrap());
    assert_eq!(hand_len(&g, P), n + 1);
}

#[test]
fn thundering_falls_surveils_for_an_ai_fetch_and_a_persons_land_drop() {
    let mut g = game();
    library(&mut g, P, &["Sol Ring", "Thundering Falls"]);
    let tarn = lands(&mut g, P, "Scalding Tarn", 1, false)[0];
    turn::crack_fetch(&mut g, P, tarn).unwrap();
    life::check_state(&mut g).unwrap();
    let l = on_bf_land(&g, P, "Thundering Falls").expect("fetched");
    assert!(g.perm(l).tapped, "enters tapped");
    assert!(g.player(P).scry_turn.is_some(), "surveil 1");
    // a person
    let mut g = game();
    library(&mut g, P, &["Sol Ring"]);
    let h = choosing(&mut g, P, &["graveyard"]);
    let c = hand(&mut g, P, &["Thundering Falls"])[0];
    turn::play_land_card(&mut g, P, c, "plays").unwrap();
    life::check_state(&mut g).unwrap();
    assert!(h.asked().iter().any(|r| r.prompt.to_lowercase().contains("surveil")), "{:?}", h.asked());
}

#[test]
fn depletion_lands_give_two_mana_twice_and_are_sacrificed() {
    for (name, pips) in [("Sandstone Needle", "RR"), ("Saprazzan Skerry", "UU")] {
        // a person taps it, the AI pays with it
        let mut g = game();
        person(&mut g, P);
        let c = hand(&mut g, P, &[name])[0];
        turn::play_land_card(&mut g, P, c, "plays").unwrap();
        let l = on_bf_land(&g, P, name).unwrap();
        assert!(g.perm(l).tapped, "{name} enters tapped");
        for i in 0..2 {
            assert!(g.perm(l).on_bf, "{name} is still there before use {i}");
            g.perm_mut(l).tapped = false;
            let source = sim_core::human::mana::sources(&g, P)[0].id as i64;
            assert_eq!(sim_core::human::mana::tap(&mut g, P, source, pips.chars().next()).unwrap(), None);
            assert_eq!(g.player(P).pool.total(), 2, "{name}: two mana");
            g.player_mut(P).pool = Default::default();
        }
        assert!(on_bf_land(&g, P, name).is_none(), "{name} is sacrificed after its second use");
        assert!(in_gy(&g, P, c));
        let mut g = game();
        let l = lands(&mut g, P, name, 1, false)[0];
        for _ in 0..2 {
            g.perm_mut(l).tapped = false;
            assert!(mana::pay(&mut g, P, 0, pips, false).unwrap().ok(), "{name}: the AI");
        }
        assert!(!g.perm(l).on_bf);
    }
}

#[test]
fn a_person_may_play_any_modal_land_face_whenever_a_land_drop_is_legal() {
    for name in [
        "Sea Gate Restoration // Sea Gate, Reborn",
        "Shatterskull Smashing // Shatterskull, the Hammer Pass",
        "Pinnacle Monk // Mystic Peak",
        "Hydroelectric Specimen // Hydroelectric Laboratory",
    ] {
        let mut g = game();
        g.active = Some(P);
        choosing(&mut g, P, &["yes"]);
        let c = hand(&mut g, P, &[name, "Island"])[0];
        lands(&mut g, P, "Island", 5, false);
        let menu = land_menu(&mut g, c);
        assert!(menu.iter().any(|m| m.contains("land")), "{name}: {menu:?}");
        let life = g.player(P).life;
        let o = alt::hand_alts(&mut g, P, c).unwrap().into_iter().find(|x| x.0.contains("land")).unwrap();
        alt::run(&mut g, P, c, &o.1).unwrap();
        let l = on_bf_land(&g, P, name).unwrap_or_else(|| panic!("{name} played"));
        assert!(!g.perm(l).tapped, "{name}: 3 life paid");
        assert_eq!(g.player(P).life, life - 3);
        assert!(!g.is_creature(l), "{name}: the land face only");
        // not a second land that turn
        let other = hand(&mut g, P, &[name]);
        assert!(!land_menu(&mut g, other[0]).iter().any(|m| m.contains("land")), "{name}");
    }
}

#[test]
fn pinnacle_monk_returns_the_instant_or_sorcery_a_person_chooses_and_has_prowess() {
    let mut g = game();
    let gy = hand(&mut g, P, &["Warrior's Oath", "Lightning Bolt"]);
    for &c in &gy {
        g.player_mut(P).hand.retain(|&x| x != c);
        g.player_mut(P).gy.push(c);
    }
    choosing(&mut g, P, &["Bolt"]);
    person_casts(&mut g, "Pinnacle Monk // Mystic Peak", &[('R', 5)]);
    assert!(g.player(P).hand.contains(&gy[1]) && g.player(P).gy.contains(&gy[0]));
    let monk = *g.player(P).perms.last().unwrap();
    person(&mut g, P);
    person_casts(&mut g, "Strike It Rich", &[('R', 1)]);
    assert_eq!(pt(&g, monk), (3, 3), "prowess");
    // the AI returns its best one
    let mut g = game();
    let c = hand(&mut g, P, &["Lightning Bolt"])[0];
    g.player_mut(P).hand.retain(|&x| x != c);
    g.player_mut(P).gy.push(c);
    lands(&mut g, P, "Mountain", 5, false);
    let (_, ok) = ai_cast(&mut g, "Pinnacle Monk // Mystic Peak");
    assert!(ok);
    assert!(g.player(P).hand.contains(&c));
}

#[test]
fn a_person_flashes_in_hydroelectric_specimen_to_take_a_spell() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    let spec = "Hydroelectric Specimen // Hydroelectric Laboratory";
    let c = hand(&mut g, P, &[spec])[0];
    lands(&mut g, P, "Island", 3, false);
    let cast = std::sync::atomic::AtomicBool::new(false);
    g.player_mut(P).pool.add('U', 3); // practice mode pays from the pool
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !cast.swap(true, std::sync::atomic::Ordering::SeqCst) {
                return Answer::Action(serde_json::json!({"do":"cast","zone":"hand","card":0}));
            }
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        let k = r.choices.iter().position(|c| c.contains("Swords"));
        Answer::Pick(k.unwrap_or(0))
    }));
    g.humans.add(P, h.clone());
    person_with(&mut g, R, |_| Answer::Cancel);
    let s = hand(&mut g, Q, &["Swords to Plowshares"])[0];
    lands(&mut g, Q, "Plains", 1, false);
    g.log = Some(vec![]);
    cast::cast_card(&mut g, Q, s, "hand", Ctx { target: Some(vivi), ..Ctx::default() }).unwrap();
    assert!(!g.player(P).hand.contains(&c), "{:?} {:?} {}", h.asked(), g.log, g.stack_pushes);
    assert!(g.perm(vivi).on_bf, "Swords went to the Specimen: {:?}", g.log);
    assert!(on_bf_land(&g, P, spec).is_none());
    assert!(g.player(P).exile.contains(&c), "the Specimen was exiled");
}

#[test]
fn the_ai_answers_removal_with_the_specimen_on_the_stack() {
    let mut g = game();
    let vivi = perm(&mut g, P, "Vivi Ornitier");
    g.perm_mut(vivi).is_cmd = true;
    g.log = Some(vec![]);
    let c = hand(&mut g, P, &["Hydroelectric Specimen // Hydroelectric Laboratory"])[0];
    lands(&mut g, P, "Island", 3, false);
    let s = hand(&mut g, Q, &["Swords to Plowshares"])[0];
    lands(&mut g, Q, "Plains", 1, false);
    cast::cast_card(&mut g, Q, s, "hand", Ctx { target: Some(vivi), ..Ctx::default() }).unwrap();
    assert!(g.perm(vivi).on_bf, "{:?}", g.log);
    assert!(g.player(P).exile.contains(&c));
}

#[test]
fn a_person_casts_shatterskull_smashing_with_x_targets_and_split() {
    let mut g = game();
    let mine = creature(&mut g, P, 1, 1);
    let theirs = creature(&mut g, Q, 4, 4);
    let h = choosing(&mut g, P, &["X = 4", "1/1", "4/4", "1 to"]);
    let c = person_casts(&mut g, "Shatterskull Smashing // Shatterskull, the Hammer Pass", &[('R', 6)]);
    assert!(asked(&h, "choose X"));
    assert!(in_gy(&g, P, c));
    assert!(!g.perm(mine).on_bf, "one damage on my own 1/1");
    assert!(g.perm(theirs).on_bf, "three damage does not kill a 4/4: {:?}", g.log);
    // the AI
    let mut g = game();
    let big = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    lands(&mut g, P, "Mountain", 6, false);
    hand(&mut g, P, &["Shatterskull Smashing // Shatterskull, the Hammer Pass"]);
    assert!(ai_act(&mut g, "Shatterskull Smashing (X"));
    assert!(!g.perm(big).on_bf);
}

#[test]
fn a_person_draws_with_sea_gate_restoration() {
    let mut g = game();
    person(&mut g, P);
    hand(&mut g, P, &["Island", "Forest"]);
    library(&mut g, P, &["Sol Ring", "Sol Ring", "Sol Ring", "Sol Ring"]);
    let c = person_casts(&mut g, "Sea Gate Restoration // Sea Gate, Reborn", &[('U', 7)]);
    assert!(in_gy(&g, P, c));
    assert_eq!(hand_len(&g, P), 5, "two cards in hand: draw three");
}

// ================================================================== item 7: Recruiter, Amulet, Baubles
/// the person's menu for permanent m, as labels, and run one of them
fn use_ability(g: &mut Game, m: PermId, label: &str) -> bool {
    let list = human::abilities_of(g, P, m).unwrap();
    if !list.iter().any(|a| a.0.to_lowercase().contains(label)) {
        return false;
    }
    let i = g.player(P).perms.iter().position(|&x| x == m).unwrap();
    assert_eq!(human::apply(g, P, &serde_json::json!({"do":"use","perm": i})).unwrap(), None);
    true
}

/// the AI's ability option of permanent m
fn hook_option(g: &mut Game, m: PermId, post: Option<bool>) -> (sim_core::hooks::AbilityFn, PermId, i64) {
    let f = g.registry.get(g.perm(m).card()).and_then(|i| i.options).expect("an options hook");
    match f(g, m, P, post).unwrap().into_iter().next().and_then(|o| o.act) {
        Some(sim_core::hooks::Action::Ability { f, src, arg }) => (f, src, arg),
        _ => panic!("an ability option"),
    }
}

#[test]
fn imperial_recruiter_finds_a_small_creature_of_the_persons_choice() {
    let deck = ["Tandem Lookout", "Thor, Guardian of Midgard", "Orcish Bowmasters", "Sol Ring"];
    let mut g = game();
    library(&mut g, P, &deck);
    let h = choosing(&mut g, P, &["Tandem Lookout"]);
    person_casts(&mut g, "Imperial Recruiter", &[('R', 3)]);
    let search = h.asked().into_iter().find(|r| r.kind == "search").expect("a search");
    assert!(!search.choices.iter().any(|c| c.contains("Thor") || c.contains("Sol Ring")), "{:?}", search.choices);
    assert!(names(&g, &g.player(P).hand).contains(&"Tandem Lookout".to_string()));
    let mut g = game();
    library(&mut g, P, &deck);
    lands(&mut g, P, "Mountain", 3, false);
    let (_, ok) = ai_cast(&mut g, "Imperial Recruiter");
    assert!(ok);
    assert_eq!(hand_len(&g, P), 1);
}

#[test]
fn a_person_chooses_the_mana_jeweled_amulet_notes_in_their_first_main_phase() {
    let mut g = game();
    g.active = Some(P);
    let h = choosing(&mut g, P, &["red"]);
    let a = perm(&mut g, P, "Jeweled Amulet");
    g.player_mut(P).pool.add('U', 1);
    g.player_mut(P).pool.add('R', 1);
    assert!(use_ability(&mut g, a, "charge"));
    assert!(asked(&h, "which mana"), "{:?}", h.asked());
    assert_eq!(g.player(P).pool.m[1], 1, "the blue mana is still there");
    assert_eq!(g.player(P).pool.m[3], 0, "the red one was spent");
    assert_eq!(g.perm(a).data.get(DataKey::Charge), Some(&Val::Str("R")));
}

#[test]
fn the_ai_notes_the_colour_its_hand_needs_on_jeweled_amulet() {
    let mut g = game();
    let a = perm(&mut g, P, "Jeweled Amulet");
    lands(&mut g, P, "Steam Vents", 1, false);
    hand(&mut g, P, &["Lightning Bolt"]);
    let (f, src, arg) = hook_option(&mut g, a, Some(true));
    assert!(f(&mut g, src, P, arg).unwrap());
    assert_eq!(g.perm(a).data.get(DataKey::Charge), Some(&Val::Str("R")), "Steam Vents spent as red");
}

#[test]
fn the_baubles_target_a_player_for_a_person_and_the_ai() {
    for card_name in ["Mishra's Bauble", "Urza's Bauble"] {
        let mut g = game();
        hand(&mut g, Q, &["Sol Ring"]);
        let b = perm(&mut g, P, card_name);
        let h = person(&mut g, P);
        assert!(use_ability(&mut g, b, "sacrifice"), "{card_name}");
        assert!(h.asked().iter().any(|r| r.prompt.to_lowercase().contains("player")), "{:?}", h.asked());
        assert!(!g.perm(b).on_bf);
        assert_eq!(g.player(P).delayed_draws, 1);
        // the AI names a player too
        let mut g = game();
        g.log = Some(vec![]);
        hand(&mut g, Q, &["Sol Ring"]);
        library(&mut g, P, &["Sol Ring"]);
        let b = perm(&mut g, P, card_name);
        let (f, src, arg) = hook_option(&mut g, b, None);
        assert!(f(&mut g, src, P, arg).unwrap());
        let looked = if card_name == "Mishra's Bauble" { "library" } else { "hand" };
        assert!(g.log.iter().flatten().any(|s| s.contains("looks at") && s.contains(looked)), "{:?}", g.log);
        assert_eq!(g.player(P).delayed_draws, 1);
    }
}

#[test]
fn infect_damage_still_counts_and_prevented_damage_does_not() {
    let mut g = game();
    let bm = perm(&mut g, P, "Orcish Bowmasters");
    attach(&mut g, "Curiosity", bm);
    g.perm_mut(bm).eot_kw.push("infect");
    let (life, poison, n) = (g.player(Q).life, g.player(Q).poison, hand_len(&g, P));
    bowmasters_ping(&mut g, Q);
    assert_eq!((g.player(Q).life, g.player(Q).poison), (life, poison + 1), "poison, not life");
    assert_eq!(hand_len(&g, P), n + 1, "infect damage is damage");
    // protection from everything prevents it: nothing was dealt. It stops the targeting too (CR 702.16b), so every
    // opponent has it here, or the ping goes to another one
    for q in g.opps(P).collect::<Vec<_>>() {
        g.player_mut(q).ring_prot = true;
    }
    let n = hand_len(&g, P);
    bowmasters_ping(&mut g, Q);
    assert_eq!(g.player(Q).poison, poison + 1);
    assert_eq!(hand_len(&g, P), n, "prevented damage draws nothing");
}
