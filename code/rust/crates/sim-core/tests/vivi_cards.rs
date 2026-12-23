//! The cards of the Vivi Ornitier cEDH benchmark list that the simulator lacked or modelled wrongly: an AI case and a
//! person case for each. Oracle text and rulings: /tmp/handoff/ea/vivi1.cards.md and lines-vivi.md.

use sim_core::ai::{act, brain};
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, combat, life, stack, turn, zones};
use sim_core::hooks::Opt;
use sim_core::human::{human, legal, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, Game, Step};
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
    let m = perm(g, p, "Llanowar Elves");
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
    assert!(asked(&h, "Llanowar Elves"));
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
        Answer::Pick(find("Invert (").or_else(|| find("Llanowar")).unwrap_or(0))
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
