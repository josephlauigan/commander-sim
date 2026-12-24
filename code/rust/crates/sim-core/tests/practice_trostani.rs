//! Practice mode for the Trostani deck: what a person is offered and asked where the AI's code used to decide for them
//! (populate, Sterling Grove (a card the deck no longer plays; the test builds it from the db), Innkeeper's Talent, Emiel the Blessed, Treebeard, Gracious Host). Each test seats a person at
//! P0 (answering a priority with a pass), and the expected numbers come from the Oracle text. The AI's own path is
//! untouched: the tests in `cards_trostani_*.rs` cover it.

mod play_common;
use play_common::*;
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::life;
use sim_core::engine::zones::{Tokens, make_tokens};
use sim_core::hooks::{Action, Call, Event};
use sim_core::human::human;
use sim_core::state::Step;
use std::sync::Arc;

const T: &str = "Trostani, Selesnya's Voice";

fn tbl() -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

/// seats a person at P0: `pick` answers every question that is not a priority (None: the first choice, or yes)
fn seat_person(g: &mut Game, pick: impl Fn(&Request) -> Option<usize> + Send + Sync + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match pick(r) {
            Some(k) => Answer::Pick(k),
            None if r.choices.is_empty() => Answer::Yes,
            None => Answer::Pick(0),
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

/// the index of the first choice containing `word`
fn with(r: &Request, word: &str) -> Option<usize> {
    r.choices.iter().position(|c| c.contains(word))
}

fn asked(h: &ScriptHuman, text: &str) -> usize {
    h.asked().iter().filter(|r| r.prompt.contains(text)).count()
}

/// what the person can activate on m now
fn labels(g: &mut Game, m: PermId) -> Vec<String> {
    human::abilities_of(g, P0, m).unwrap().into_iter().map(|a| a.0).collect()
}

/// the person uses the card-code option whose label contains `word` (the same hook `abilities_of` lists)
fn use_option(g: &mut Game, m: PermId, post: Option<bool>, word: &str) -> bool {
    let f = g.registry.get(g.perm(m).cd.unwrap()).and_then(|i| i.options).expect("the card has options");
    let o = f(g, m, P0, post).unwrap().into_iter().find(|o| o.label.contains(word)).expect("the option is offered");
    match o.act.clone().unwrap() {
        Action::Ability { src, f, arg } => f(g, src, P0, arg).unwrap(),
        other => panic!("unexpected action {other:?}"),
    }
}

fn creature_tokens(g: &Game) -> Vec<PermId> {
    g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).token && g.is_creature(m)).collect()
}

// ------------------------------------------------------------------ Trostani: populate
/// "{1}{G}{W}, {T}: Populate." is an activated ability at instant speed: a person may use it in their own main phases and
/// on an opponent's turn alike (the AI keeps its mana for an opponent's end step)
#[test]
fn a_person_is_offered_populate_in_their_own_main_phase() {
    let mut g = tbl();
    let t = perm(&mut g, P0, T);
    make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap();
    seat_person(&mut g, |_| None);
    pool(&mut g, P0, &[('W', 1), ('G', 1), ('C', 1)]);
    for (active, step) in [(P0, Step::Main1), (P0, Step::Main2), (P1, Step::Main1)] {
        g.active = Some(active);
        g.step = step;
        assert!(labels(&mut g, t).iter().any(|l| l.contains("populate")), "populate is offered ({active:?}, {step:?})");
    }
}

/// "Populate: create a token that's a copy of a creature token you control": the person chooses which one
#[test]
fn populate_asks_a_person_which_token_to_copy() {
    let mut g = tbl();
    let t = perm(&mut g, P0, T);
    let soldier = make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap()[0];
    let beast = make_tokens(&mut g, P0, Tokens { types: vec!["beast"], tgh: Some(3), ..Tokens::new(1, 3) }).unwrap()[0];
    let h = seat_person(&mut g, |r| if r.prompt.contains("Populate") { Some(0) } else { None });
    pool(&mut g, P0, &[('W', 1), ('G', 1), ('C', 1)]);
    assert!(use_option(&mut g, t, Some(false), "populate"));
    assert_eq!(asked(&h, "Populate"), 1, "asked once which token to copy");
    let new: Vec<PermId> = creature_tokens(&g).into_iter().filter(|&m| m != soldier && m != beast).collect();
    assert_eq!(new.len(), 1);
    assert_eq!(g.perm(new[0]).pow, 1, "the person's Soldier, not the 3/3 the AI would copy");
    assert!(g.perm(t).tapped, "{{T}}");
}

#[test]
fn populate_with_one_token_asks_a_person_nothing() {
    let mut g = tbl();
    make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap();
    let h = seat_person(&mut g, |_| None);
    sim_core::impls::zur::populate(&mut g, P0).unwrap();
    assert_eq!(creature_tokens(&g).len(), 2);
    assert_eq!(asked(&h, "Populate"), 0);
}

/// Rootborn Defenses: "Populate. Creatures you control gain indestructible until end of turn": the same choice
#[test]
fn rootborn_defenses_asks_a_person_which_token_to_copy() {
    let mut g = tbl();
    let soldier = make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap()[0];
    let beast = make_tokens(&mut g, P0, Tokens { types: vec!["beast"], tgh: Some(3), ..Tokens::new(1, 3) }).unwrap()[0];
    let h = seat_person(&mut g, |r| if r.prompt.contains("Populate") { Some(0) } else { None });
    sim_core::impls::zur::rootborn(&mut g, P0).unwrap();
    assert_eq!(asked(&h, "Populate"), 1);
    let new: Vec<PermId> = creature_tokens(&g).into_iter().filter(|&m| m != soldier && m != beast).collect();
    assert_eq!((new.len(), g.perm(new[0]).pow), (1, 1), "a copy of the first token, the Soldier");
}

// ------------------------------------------------------------------ Sterling Grove
/// "{1}, Sacrifice this enchantment: Search your library for an enchantment card, reveal it, then shuffle and put that
/// card on top." Instant speed; the person chooses the card
#[test]
fn a_person_uses_sterling_grove_at_any_time_and_picks_the_enchantment() {
    for want in ["Cathars' Crusade", "Doubling Season", "Branching Evolution"] {
        let mut g = tbl();
        let grove = perm(&mut g, P0, "Sterling Grove");
        let lib: Vec<_> = ["Cathars' Crusade", "Doubling Season", "Branching Evolution", "Forest"]
            .iter()
            .map(|n| card(&g, n))
            .collect();
        g.player_mut(P0).library = lib;
        let h = seat_person(&mut g, move |r| if r.prompt.contains("Sterling Grove") { with(r, want) } else { None });
        pool(&mut g, P0, &[('C', 1)]);
        g.active = Some(P1); // an opponent's turn: instant speed
        assert!(labels(&mut g, grove).iter().any(|l| l.contains("Sterling Grove")), "offered on an opponent's turn");
        g.active = Some(P0);
        g.step = Step::Main1;
        assert!(use_option(&mut g, grove, Some(false), "Sterling Grove"), "offered in the first main phase");
        assert_eq!(asked(&h, "Sterling Grove"), 1);
        assert!(!g.perm(grove).on_bf, "sacrificed");
        let top = *g.player(P0).library.last().unwrap();
        assert_eq!(&*g.db.get(top).name, want, "the person's choice is on top");
    }
}

// ------------------------------------------------------------------ Innkeeper's Talent
/// "{G}: Level 2" ... "{3}{G}: Level 3": a class's level-up is a sorcery-speed activation a person may use with nothing
/// else on the table (the AI waits for a permanent with counters)
#[test]
fn a_person_may_level_up_innkeepers_talent_with_no_counters_in_play() {
    let mut g = tbl();
    let talent = perm(&mut g, P0, "Innkeeper's Talent");
    seat_person(&mut g, |_| None);
    pool(&mut g, P0, &[('G', 1)]);
    assert!(labels(&mut g, talent).iter().any(|l| l.contains("level 2")), "level 2 is offered");
    assert!(use_option(&mut g, talent, Some(false), "level 2"));
    pool(&mut g, P0, &[('G', 1), ('C', 3)]);
    assert!(labels(&mut g, talent).iter().any(|l| l.contains("level 3")), "then level 3 ({{3}}{{G}})");
}

/// "At the beginning of combat on your turn, put a +1/+1 counter on target creature you control": the person chooses
#[test]
fn innkeepers_combat_trigger_asks_a_person_for_the_creature() {
    let mut g = tbl();
    perm(&mut g, P0, "Innkeeper's Talent");
    let a = token(&mut g, P0, 3); // the AI's pick: the most power
    let b = token(&mut g, P0, 1);
    let h = seat_person(&mut g, |r| if r.prompt.contains("Innkeeper") { Some(1) } else { None });
    fire_trigger(&mut g, Event::EachCombat, Call::Player { p: P0 }).unwrap();
    assert_eq!(asked(&h, "Innkeeper"), 1);
    assert_eq!((g.perm(a).plus, g.perm(b).plus), (0, 1), "the counter went on the creature the person picked");
}

// ------------------------------------------------------------------ Emiel the Blessed
/// "Whenever another creature you control enters, you may pay {G/W}. If you do, put a +1/+1 counter on it": a person is
/// asked, and a no keeps the mana
#[test]
fn emiel_asks_a_person_whether_to_pay() {
    for pay in [false, true] {
        let mut g = tbl();
        perm(&mut g, P0, "Emiel the Blessed");
        let h = seat_person(&mut g, move |r| {
            if r.prompt.contains("Emiel") { with(r, if pay { "yes" } else { "no" }) } else { None }
        });
        pool(&mut g, P0, &[('W', 1)]);
        let tok = make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap()[0];
        assert_eq!(asked(&h, "Emiel the Blessed: pay {G/W}"), 1, "asked once");
        assert_eq!(g.perm(tok).plus, pay as i32, "a counter only on a yes");
        assert_eq!(g.player(P0).pool.total(), if pay { 0 } else { 1 }, "the mana is spent only on a yes");
    }
}

// ------------------------------------------------------------------ Treebeard, Gracious Host
/// "Whenever you gain life, put that many +1/+1 counters on target Halfling or Treefolk": with two, the person picks
#[test]
fn treebeard_asks_a_person_which_halfling_or_treefolk_gets_the_counters() {
    let mut g = tbl();
    let treebeard = perm(&mut g, P0, "Treebeard, Gracious Host");
    let ent = token(&mut g, P0, 2);
    g.perm_mut(ent).ttypes.push("treefolk");
    let h = seat_person(&mut g, |r| if r.prompt.contains("Treebeard") { Some(1) } else { None });
    life::gain(&mut g, P0, 3).unwrap();
    assert_eq!(asked(&h, "Treebeard"), 1);
    assert_eq!((g.perm(treebeard).plus, g.perm(ent).plus), (0, 3), "the Treefolk the person picked, not Treebeard");
}

#[test]
fn treebeard_alone_asks_a_person_nothing_and_takes_the_counters_itself() {
    let mut g = tbl();
    let treebeard = perm(&mut g, P0, "Treebeard, Gracious Host");
    let h = seat_person(&mut g, |_| None);
    life::gain(&mut g, P0, 3).unwrap();
    assert_eq!(asked(&h, "Treebeard"), 0, "one legal target: no choice");
    assert_eq!(g.perm(treebeard).plus, 3);
}

// ------------------------------------------------------------------ Wildwood Scourge on the stack, as a person sees it
/// the Scourge's trigger shows as "Wildwood Scourge: a +1/+1 counter" (the stack adds the source's name itself)
#[test]
fn the_scourge_trigger_is_named_once_on_the_stack() {
    let mut g = tbl();
    perm(&mut g, P1, "Azorius Guildmage"); // someone who can respond: the trigger gets a priority window
    let scourge = {
        let c = take(&mut g, P0, "Wildwood Scourge");
        sim_core::engine::zones::enter(
            &mut g,
            P0,
            c,
            sim_core::engine::zones::Enter { x: 2, was_cast: true, sick: false, ..Default::default() },
        )
        .unwrap()
    };
    let bear = token(&mut g, P0, 2);
    let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Action(json!({"do": "pass"}))));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    sim_core::engine::repl::put_counters(&mut g, P0, bear, 1);
    sim_core::engine::stack::flush_triggers(&mut g).unwrap();
    assert_eq!(g.perm(scourge).plus, 3);
    let seen: Vec<String> = h.asked_kind("priority").into_iter().map(|r| r.prompt).collect();
    assert!(seen.iter().any(|p| p.contains("Wildwood Scourge: a +1/+1 counter")), "{seen:?}");
    assert!(seen.iter().all(|p| !p.contains("Wildwood Scourge: Wildwood Scourge")), "{seen:?}");
}

// ------------------------------------------------------------------ the four "from among the top cards" spells and Genesis Hydra
/// the cards of the P0 library's top, the last name on top
fn on_top(g: &mut Game, names: &[&str]) {
    for n in names {
        let c = take(g, P0, n);
        g.player_mut(P0).library.push(c);
    }
}

fn sorted_names(g: &Game, cards: &[sim_core::ids::CardId]) -> Vec<String> {
    let mut v: Vec<String> = cards.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    v.sort();
    v
}

fn hand_names(g: &Game) -> Vec<String> {
    sorted_names(g, &g.player(P0).hand)
}

fn gy_names(g: &Game) -> Vec<String> {
    sorted_names(g, &g.player(P0).gy)
}

/// the person's answer: the choice naming `want` (None: the way out, "none", the last choice)
fn answer_card(prompt: &'static str, want: Option<&'static str>) -> impl Fn(&Request) -> Option<usize> + Send + Sync {
    move |r| {
        if !r.prompt.contains(prompt) {
            return None;
        }
        match want {
            Some(w) => with(r, w),
            None => Some(r.choices.len() - 1),
        }
    }
}

fn cast_from_hand(g: &mut Game, name: &str) {
    let c = hand(g, P0, &[name])[0];
    let _ = sim_core::engine::cast::cast_card(g, P0, c, "hand", sim_core::state::Ctx::default()).unwrap();
}

/// the choices of the first question whose prompt contains `text`
fn choices_of(h: &ScriptHuman, text: &str) -> Vec<String> {
    h.asked().iter().find(|r| r.prompt.contains(text)).map(|r| r.choices.clone()).unwrap_or_default()
}

const FOUR: [&str; 4] = ["Austere Command", "Forest", "Serra Angel", "Cultivate"]; // Cultivate on top

/// Follow the Lumarets: "Look at the top four cards of your library. You may reveal a creature or land card from among
/// them and put it into your hand. ... Put the rest on the bottom of your library in a random order." The person
/// chooses which of the creature and land cards (here the Forest, not the Angel the AI would take)
#[test]
fn follow_the_lumarets_asks_a_person_which_creature_or_land_card() {
    let mut g = tbl();
    on_top(&mut g, &FOUR);
    let h = seat_person(&mut g, answer_card("Follow the Lumarets", Some("Forest")));
    let n = g.player(P0).library.len() - 1; // (the spell itself leaves the library for the hand)
    cast_from_hand(&mut g, "Follow the Lumarets");
    assert_eq!(asked(&h, "Follow the Lumarets"), 1, "one card without a life gain: asked once");
    let c = choices_of(&h, "Follow the Lumarets");
    assert_eq!(c.len(), 3, "the Forest, the Angel and no card: not the two spells {c:?}");
    assert!(c.iter().all(|x| !x.contains("Cultivate") && !x.contains("Austere")), "{c:?}");
    assert_eq!(hand_names(&g), ["Forest"], "the person's pick");
    assert_eq!(g.player(P0).library.len(), n - 1);
    assert_eq!(
        sorted_names(&g, &g.player(P0).library[..3]),
        ["Austere Command", "Cultivate", "Serra Angel"],
        "the rest on the bottom"
    );
}

/// "you may": the person may reveal no card, and all four go to the bottom
#[test]
fn follow_the_lumarets_lets_a_person_take_no_card() {
    let mut g = tbl();
    on_top(&mut g, &FOUR);
    let h = seat_person(&mut g, answer_card("Follow the Lumarets", None));
    let n = g.player(P0).library.len() - 1; // (the spell itself leaves the library for the hand)
    cast_from_hand(&mut g, "Follow the Lumarets");
    assert_eq!(asked(&h, "Follow the Lumarets"), 1);
    assert!(hand_names(&g).is_empty(), "no card taken");
    assert_eq!(g.player(P0).library.len(), n);
    assert_eq!(sorted_names(&g, &g.player(P0).library[..4]), ["Austere Command", "Cultivate", "Forest", "Serra Angel"]);
}

/// Infusion: "If you gained life this turn, you may instead reveal two creature and/or land cards": two questions, the
/// second without the first card; declining the second keeps one card
#[test]
fn follow_the_lumarets_asks_a_person_twice_after_a_life_gain() {
    let mut g = tbl();
    on_top(&mut g, &FOUR);
    life::gain(&mut g, P0, 2).unwrap();
    let h = seat_person(&mut g, |r| {
        if !r.prompt.contains("Follow the Lumarets") {
            return None;
        }
        if r.prompt.contains("second") { with(r, "Serra") } else { with(r, "Forest") }
    });
    let n = g.player(P0).library.len() - 1; // (the spell itself leaves the library for the hand)
    cast_from_hand(&mut g, "Follow the Lumarets");
    assert_eq!(asked(&h, "Follow the Lumarets"), 2, "two cards: asked twice");
    let second = h.asked().iter().filter(|r| r.prompt.contains("Follow the Lumarets")).nth(1).unwrap().choices.clone();
    assert_eq!(second.len(), 2, "the Angel and no card; the Forest is already taken: {second:?}");
    assert_eq!(hand_names(&g), ["Forest", "Serra Angel"]);
    assert_eq!(g.player(P0).library.len(), n - 2);
    assert_eq!(sorted_names(&g, &g.player(P0).library[..2]), ["Austere Command", "Cultivate"]);
    // declining the second card keeps one
    let mut g = tbl();
    on_top(&mut g, &FOUR);
    life::gain(&mut g, P0, 2).unwrap();
    let h = seat_person(&mut g, |r| {
        if !r.prompt.contains("Follow the Lumarets") {
            return None;
        }
        if r.prompt.contains("second") { Some(r.choices.len() - 1) } else { with(r, "Forest") }
    });
    cast_from_hand(&mut g, "Follow the Lumarets");
    assert_eq!(asked(&h, "Follow the Lumarets"), 2);
    assert_eq!(hand_names(&g), ["Forest"]);
}

/// Malevolent Rumble: "Reveal the top four cards of your library. You may put a permanent card from among them into your
/// hand. Put the rest into your graveyard. Create a 0/1 colorless Eldrazi Spawn creature token"
#[test]
fn malevolent_rumble_asks_a_person_which_permanent_card() {
    let mut g = tbl();
    on_top(&mut g, &FOUR);
    let h = seat_person(&mut g, answer_card("Malevolent Rumble", Some("Forest")));
    cast_from_hand(&mut g, "Malevolent Rumble");
    assert_eq!(asked(&h, "Malevolent Rumble"), 1);
    let c = choices_of(&h, "Malevolent Rumble");
    assert_eq!(c.len(), 3, "the Forest, the Angel and no card: spells are not permanent cards {c:?}");
    assert_eq!(hand_names(&g), ["Forest"], "the person's pick, not the Angel the AI would take");
    assert_eq!(
        gy_names(&g),
        ["Austere Command", "Cultivate", "Malevolent Rumble", "Serra Angel"],
        "the rest into the graveyard"
    );
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).token && g.perm(m).ttypes.contains(&"spawn")), "the Spawn");
}

#[test]
fn malevolent_rumble_lets_a_person_take_no_card_and_still_makes_the_spawn() {
    let mut g = tbl();
    on_top(&mut g, &FOUR);
    let h = seat_person(&mut g, answer_card("Malevolent Rumble", None));
    cast_from_hand(&mut g, "Malevolent Rumble");
    assert_eq!(asked(&h, "Malevolent Rumble"), 1);
    assert!(hand_names(&g).is_empty());
    assert_eq!(gy_names(&g), ["Austere Command", "Cultivate", "Forest", "Malevolent Rumble", "Serra Angel"]);
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).token && g.perm(m).ttypes.contains(&"spawn")), "the Spawn");
}

/// Something Worth Saving: "Mill four cards. You may put a permanent card from among them into your hand. You gain 1 life."
#[test]
fn something_worth_saving_asks_a_person_which_permanent_card() {
    for want in [Some("Forest"), None] {
        let mut g = tbl();
        on_top(&mut g, &FOUR);
        let h = seat_person(&mut g, answer_card("Something Worth Saving", want));
        let life0 = g.player(P0).life;
        cast_from_hand(&mut g, "Something Worth Saving");
        assert_eq!(asked(&h, "Something Worth Saving"), 1);
        assert_eq!(g.player(P0).life, life0 + 1, "the life is gained either way");
        match want {
            Some(_) => {
                assert_eq!(hand_names(&g), ["Forest"]);
                assert_eq!(gy_names(&g), ["Austere Command", "Cultivate", "Serra Angel", "Something Worth Saving"]);
            }
            None => {
                assert!(hand_names(&g).is_empty());
                assert_eq!(
                    gy_names(&g),
                    ["Austere Command", "Cultivate", "Forest", "Serra Angel", "Something Worth Saving"]
                );
            }
        }
    }
}

/// Satyr Wayfinder: "When this creature enters, reveal the top four cards of your library. You may put a land card from
/// among them into your hand. Put the rest into your graveyard."
#[test]
fn satyr_wayfinder_asks_a_person_which_land_card() {
    for want in [Some("Plains"), None] {
        let mut g = tbl();
        on_top(&mut g, &["Plains", "Serra Angel", "Forest", "Cultivate"]);
        let h = seat_person(&mut g, answer_card("Satyr Wayfinder", want));
        let c = take(&mut g, P0, "Satyr Wayfinder");
        sim_core::engine::zones::enter(&mut g, P0, c, Default::default()).unwrap();
        assert_eq!(asked(&h, "Satyr Wayfinder"), 1);
        let choices = choices_of(&h, "Satyr Wayfinder");
        assert_eq!(choices.len(), 3, "the two lands and no card {choices:?}");
        match want {
            Some(_) => {
                assert_eq!(hand_names(&g), ["Plains"], "the person's pick, not the first land the AI would take");
                assert_eq!(gy_names(&g), ["Cultivate", "Forest", "Serra Angel"]);
            }
            None => {
                assert!(hand_names(&g).is_empty());
                assert_eq!(gy_names(&g), ["Cultivate", "Forest", "Plains", "Serra Angel"]);
            }
        }
    }
}

/// Genesis Hydra: "When you cast this spell, reveal the top X cards of your library. You may put a nonland permanent
/// card with mana value X or less from among them onto the battlefield. Then shuffle the rest into your library."
#[test]
fn genesis_hydra_asks_a_person_which_permanent_card() {
    for want in [Some("Birds"), None] {
        let mut g = tbl();
        // X = 3: the top three are Serra Angel (mana value 4: too big), Birds of Paradise and Wall of Omens (the AI's pick)
        on_top(&mut g, &["Serra Angel", "Birds of Paradise", "Wall of Omens"]);
        let h = seat_person(&mut g, answer_card("Genesis Hydra", want));
        let n = g.player(P0).library.len() - 1; // (the Hydra itself is taken out of the library)
        g.last_x = 3;
        let c = take(&mut g, P0, "Genesis Hydra");
        let hydra = sim_core::engine::zones::enter(
            &mut g,
            P0,
            c,
            sim_core::engine::zones::Enter { was_cast: true, ..Default::default() },
        )
        .unwrap();
        assert_eq!(asked(&h, "Genesis Hydra"), 1);
        let choices = choices_of(&h, "Genesis Hydra");
        assert_eq!(choices.len(), 3, "Birds, Wall and no card; not the 4-drop {choices:?}");
        assert_eq!(g.perm(hydra).plus, 3, "X counters");
        let on_bf = |name: &str| g.player(P0).perms.iter().any(|&m| g.perm(m).on_bf && &*g.perm(m).name == name);
        match want {
            Some(_) => {
                assert!(on_bf("Birds of Paradise") && !on_bf("Wall of Omens"), "the person's pick");
                assert_eq!(g.player(P0).library.len(), n - 1, "the rest shuffled back");
            }
            None => {
                assert!(!on_bf("Birds of Paradise") && !on_bf("Wall of Omens"));
                assert_eq!(g.player(P0).library.len(), n, "all three shuffled back");
            }
        }
    }
}

#[test]
fn genesis_hydra_asks_a_person_nothing_when_no_card_fits() {
    let mut g = tbl();
    on_top(&mut g, &["Forest", "Serra Angel"]); // X = 2: a land and a 4-drop
    let h = seat_person(&mut g, |_| None);
    g.last_x = 2;
    let c = take(&mut g, P0, "Genesis Hydra");
    sim_core::engine::zones::enter(
        &mut g,
        P0,
        c,
        sim_core::engine::zones::Enter { was_cast: true, ..Default::default() },
    )
    .unwrap();
    assert_eq!(asked(&h, "Genesis Hydra"), 0);
}
