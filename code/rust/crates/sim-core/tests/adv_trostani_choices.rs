//! Independent adversarial coverage of 06295667. Expectations use the KB Oracle text;
//! AI reference choices are the rules in 06295667^, without a second checkout.
mod play_common;
use play_common::*;
use sim_core::control::LogSink;
use sim_core::engine::{cast, life, zones};
use sim_core::ids::CardId;
use sim_core::state::Ctx;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const WAY: &str = "Satyr Wayfinder";
const HYDRA: &str = "Genesis Hydra";
const SAVE: &str = "Something Worth Saving";
const RUMBLE: &str = "Malevolent Rumble";
const SCOUT: &str = "Scout the City";
const FOLLOW: &str = "Follow the Lumarets";
const FOUR: [&str; 4] = ["Cultivate", "Plains", "Forest", "Serra Angel"];

fn fixture(effect: &str, library: &[&str]) -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    // The resolving card is already out of the library. Replacing the library
    // deliberately permits two instances sharing a CardId (ids identify definitions).
    let c = card(&g, effect);
    g.player_mut(P0).hand = vec![c];
    g.player_mut(P0).library = library.iter().map(|n| card(&g, n)).collect();
    g
}

fn seat_person(g: &mut Game, pick: impl Fn(&Request) -> usize + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            Answer::Action(json!({"do": "pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(pick(r))
        }
    }));
    // Exercise the browser's live request path as well as ScriptHuman.
    g.humans.add(P0, Arc::new(Live(h.clone())));
    h
}

fn requests(h: &ScriptHuman, effect: &str) -> Vec<Request> {
    h.asked().into_iter().filter(|r| r.prompt.starts_with(&format!("{effect}:"))).collect()
}

fn run(g: &mut Game, effect: &str, x: i32) {
    let c = card(g, effect);
    let i = g.player(P0).hand.iter().position(|&v| v == c).expect("effect in hand");
    g.player_mut(P0).hand.remove(i);
    if effect == WAY || effect == HYDRA {
        g.last_x = x;
        zones::enter(g, P0, c, zones::Enter { was_cast: true, ..Default::default() }).unwrap();
    } else {
        cast::resolve(g, P0, c, &Ctx::default(), "hand").unwrap();
    }
}

fn inventory(g: &Game) -> BTreeMap<CardId, usize> {
    let mut counts = BTreeMap::new();
    for p in &g.players {
        for &c in p.library.iter().chain(&p.hand).chain(&p.gy).chain(&p.exile) {
            *counts.entry(c).or_default() += 1;
        }
        for &m in p.perms.iter().chain(&p.lands) {
            let m = g.perm(m);
            if m.on_bf
                && !m.token
                && let Some(c) = m.cd
            {
                *counts.entry(c).or_default() += 1;
            }
        }
    }
    counts
}

fn sorted(mut cs: Vec<CardId>) -> Vec<CardId> {
    cs.sort();
    cs
}

fn names(g: &Game, cs: &[CardId]) -> Vec<String> {
    let mut ns: Vec<_> = cs.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    ns.sort();
    ns
}

fn bf(g: &Game) -> Vec<(Option<CardId>, bool, String)> {
    let mut cs: Vec<_> = g
        .player(P0)
        .perms
        .iter()
        .chain(&g.player(P0).lands)
        .filter_map(|&m| {
            let m = g.perm(m);
            m.on_bf.then(|| (m.cd, m.token, m.name.to_string()))
        })
        .collect();
    cs.sort();
    cs
}

fn short_library(effect: &str) {
    for n in 0..=2 {
        for decline in [false, true] {
            let mut g = fixture(effect, &["Plains", "Forest"][..n]);
            let h = seat_person(&mut g, move |r| if decline { r.choices.len() - 1 } else { 0 });
            let before = inventory(&g);
            let life0 = g.player(P0).life;
            run(&mut g, effect, 20);
            assert_eq!(inventory(&g), before, "{effect}, n={n}, decline={decline}");
            let can_take = n > 0 && effect != HYDRA;
            let taken = usize::from(can_take && !decline);
            assert_eq!(g.player(P0).hand.len(), taken, "{effect}, n={n}");
            assert_eq!(requests(&h, effect).len(), usize::from(can_take));
            let retained = effect == FOLLOW || effect == HYDRA;
            assert_eq!(g.player(P0).library.len(), if retained { n - taken } else { 0 });
            let spell_in_gy = effect != WAY && effect != HYDRA;
            assert_eq!(g.player(P0).gy.len(), usize::from(spell_in_gy) + if retained { 0 } else { n - taken });
            assert_eq!(
                g.player(P0).life,
                life0
                    + match effect {
                        SAVE => 1,
                        SCOUT => 3,
                        _ => 0,
                    }
            );
            if effect == RUMBLE {
                assert_eq!(bf(&g).iter().filter(|(_, token, _)| *token).count(), 1);
            }
        }
    }
}

fn no_candidate(effect: &str) {
    let mut g = fixture(effect, &["Cultivate", "Austere Command"]);
    let old = card(&g, "Forest");
    g.player_mut(P0).gy.push(old); // An eligible OLD graveyard card must not be offered.
    let h = seat_person(&mut g, |_| panic!("no eligible card: no choice expected"));
    let before = inventory(&g);
    run(&mut g, effect, 20);
    assert_eq!(inventory(&g), before);
    assert!(g.player(P0).hand.is_empty());
    assert!(requests(&h, effect).is_empty());
    assert!(g.player(P0).gy.contains(&old));
}

fn decline(effect: &str) {
    let mut lib = vec!["Evolving Wilds", "Cultivate"];
    lib.extend(FOUR);
    if effect == HYDRA {
        *lib.last_mut().unwrap() = "Sol Ring"; // mana value 1: an eligible decline at X=4
    }
    let mut g = fixture(effect, &lib);
    let h = seat_person(&mut g, |r| r.choices.len() - 1);
    let before = inventory(&g);
    let lib0 = g.player(P0).library.clone();
    run(&mut g, effect, 4);
    assert_eq!(inventory(&g), before);
    assert!(g.player(P0).hand.is_empty());
    assert_eq!(requests(&h, effect).len(), 1);
    if effect == FOLLOW {
        assert_eq!(&g.player(P0).library[4..], &lib0[..2], "untouched cards stay ABOVE the bottomed cards");
        assert_eq!(sorted(g.player(P0).library[..4].to_vec()), sorted(lib0[2..].to_vec()));
    } else if effect == HYDRA {
        assert_eq!(sorted(g.player(P0).library.clone()), sorted(lib0));
    } else {
        let n = if effect == SCOUT { 3 } else { 4 };
        assert_eq!(g.player(P0).library, lib0[..lib0.len() - n]);
        let mut expected: Vec<_> = lib0[lib0.len() - n..].iter().rev().copied().collect();
        if effect != WAY {
            expected.push(card(&g, effect));
        }
        assert_eq!(g.player(P0).gy, expected);
    }
}

fn repeated_name(effect: &str) {
    let repeated = if effect == HYDRA { "Serra Angel" } else { "Forest" };
    let mut g = fixture(effect, &["Cultivate", repeated, repeated]);
    let h = seat_person(&mut g, |r| 1.min(r.choices.len() - 2)); // select the SECOND identical label
    let old = card(&g, repeated);
    g.player_mut(P0).gy.push(old);
    let before = inventory(&g);
    run(&mut g, effect, 20);
    assert_eq!(inventory(&g), before);
    let rs = requests(&h, effect);
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].choices.len(), 3);
    assert_eq!(rs[0].choices[0], rs[0].choices[1]);
    assert!(g.player(P0).seen.contains(&old) || effect == HYDRA);
    if effect == HYDRA {
        assert_eq!(g.player(P0).library.iter().filter(|&&c| c == old).count(), 1);
        assert_eq!(bf(&g).iter().filter(|(c, _, _)| *c == Some(old)).count(), 1);
        assert_eq!(g.player(P0).gy.iter().filter(|&&c| c == old).count(), 1);
    } else {
        assert_eq!(g.player(P0).hand, [old]);
        let left = if effect == FOLLOW { &g.player(P0).library } else { &g.player(P0).gy };
        assert_eq!(left.iter().filter(|&&c| c == old).count(), if effect == FOLLOW { 1 } else { 2 });
    }
}

// Reproduce the parent choice and bottom/shuffle rules independently. The fixture
// has no live hooks; ordinary life/token side effects use the shared engine.
fn parent_reference(g: &mut Game, effect: &str, infusion: bool) {
    let c = card(g, effect);
    g.player_mut(P0).hand.retain(|&v| v != c);
    let n = if effect == SCOUT { 3 } else { 4 }.min(g.player(P0).library.len());
    let mut top: Vec<_> = (0..n).map(|_| g.player_mut(P0).library.pop().unwrap()).collect();
    if effect == HYDRA {
        top.reverse(); // parent take_top uses split_off: bottom first, top LAST
    }
    let mut picks = vec![];
    if effect == WAY {
        if let Some(i) = top.iter().position(|&v| g.db.get(v).land) {
            picks.push(top.remove(i));
        }
    } else if effect == HYDRA {
        // Parent first_max: highest mana value, then card_worth, FIRST on ties.
        let mut best = None;
        for &v in &top {
            let d = g.db.get(v);
            if d.land || !(d.perm || d.creature) || d.cmc > 4 {
                continue;
            }
            let key = (d.cmc, sim_core::engine::tutors::card_worth(g, P0, v, false));
            if best.is_none_or(|(_, prev)| key > prev) {
                best = Some((v, key));
            }
        }
        if let Some((v, _)) = best {
            picks.push(v);
        }
    } else if effect == FOLLOW {
        picks = top.iter().copied().filter(|&v| g.db.get(v).land || g.db.get(v).creature).collect();
        picks.sort_by(|&a, &b| {
            sim_core::engine::tutors::card_worth(g, P0, b, false)
                .partial_cmp(&sim_core::engine::tutors::card_worth(g, P0, a, false))
                .unwrap()
        });
        picks.truncate(if infusion { 2 } else { 1 });
    } else {
        // Parent found_score: nonfetch lands with <2 lands in hand score 4;
        // permanent spells score 1 + 0.6 * min(mv,6) + 0.5 for a creature.
        let mut best = None;
        for &v in &top {
            let d = g.db.get(v);
            let score = if d.land {
                4.0
            } else if d.perm {
                1.0 + 0.6 * f64::from(d.cmc).min(6.0) + if d.creature { 0.5 } else { 0.0 }
            } else {
                -9.0
            };
            if score > 0.0 && best.is_none_or(|(_, prev)| score > prev) {
                best = Some((v, score));
            }
        }
        if let Some((v, _)) = best {
            picks.push(v);
        }
    }
    for &v in &picks {
        // Wayfinder already removed its pick; other parent paths remove one instance.
        if effect != WAY {
            let i = top.iter().position(|&x| x == v).unwrap();
            top.remove(i);
        }
    }
    if effect == HYDRA {
        let hydra = raw(g, HYDRA);
        g.perm_mut(hydra).plus = 4;
        for v in picks {
            zones::enter(g, P0, v, zones::Enter::default()).unwrap();
        }
        g.player_mut(P0).library.extend(top);
        let mut lib = std::mem::take(&mut g.player_mut(P0).library);
        g.rng.shuffle(&mut lib);
        g.player_mut(P0).library = lib;
    } else {
        g.player_mut(P0).hand.extend(picks);
        if effect == FOLLOW {
            g.rng.shuffle(&mut top);
            g.player_mut(P0).library.splice(0..0, top);
        } else {
            g.player_mut(P0).gy.extend(top);
        }
        if effect == WAY {
            raw(g, WAY);
        } else {
            g.player_mut(P0).gy.push(c);
        }
        if effect == RUMBLE {
            zones::make_tokens(
                g,
                P0,
                zones::Tokens {
                    color: Some(sim_core::cards::Colors::NONE),
                    types: vec!["eldrazi", "spawn"],
                    tgh: Some(1),
                    ..zones::Tokens::new(1, 0)
                },
            )
            .unwrap();
        }
        if effect == SAVE || effect == SCOUT {
            life::gain(g, P0, if effect == SAVE { 1 } else { 3 }).unwrap();
        }
    }
}

fn ai_matches_parent(effect: &str) {
    for seed in [1, 7, 9123] {
        for infusion in [false, true] {
            let mut g =
                fixture(effect, &["Evolving Wilds", "Cultivate", "Sol Ring", "Plains", "Forest", "Serra Angel"]);
            g.rng = sim_core::rng::Rng::from_u64(seed);
            if infusion {
                life::gain(&mut g, P0, 1).unwrap();
            }
            let mut expected = g.clone();
            parent_reference(&mut expected, effect, infusion);
            run(&mut g, effect, 4);
            assert_eq!(g.player(P0).library, expected.player(P0).library, "{effect}, seed {seed}: library order");
            assert_eq!(g.player(P0).hand, expected.player(P0).hand, "{effect}, seed {seed}: old choice");
            assert_eq!(g.player(P0).gy, expected.player(P0).gy, "{effect}, seed {seed}: graveyard");
            assert_eq!(g.player(P0).exile, expected.player(P0).exile);
            assert_eq!(bf(&g), bf(&expected), "{effect}: battlefield");
            assert_eq!(g.rng, expected.rng, "{effect}, seed {seed}: RNG consumption changed");
        }
    }
}

macro_rules! effect_tests {
    ($module:ident, $effect:expr) => {
        mod $module {
            use super::*;
            #[test]
            fn library_zero_one_two() {
                short_library($effect);
            }
            #[test]
            fn no_eligible_card() {
                no_candidate($effect);
            }
            #[test]
            fn decline_conserves_zones() {
                decline($effect);
            }
            #[test]
            fn repeated_name_second_index() {
                repeated_name($effect);
            }
            #[test]
            fn ai_zones_and_rng_match_parent() {
                ai_matches_parent($effect);
            }
        }
    };
}
effect_tests!(wayfinder, WAY);
effect_tests!(hydra, HYDRA);
effect_tests!(saving, SAVE);
effect_tests!(rumble, RUMBLE);
effect_tests!(scout, SCOUT);
effect_tests!(lumarets, FOLLOW);

fn raw(g: &mut Game, name: &str) -> PermId {
    let c = card(g, name);
    let m = g.new_perm(P0, Some(c), "", 0, 0);
    g.perm_mut(m).on_bf = true;
    g.player_mut(P0).perms.push(m);
    if g.registry.get(c).is_some_and(|i| i.live()) {
        g.hooks.push(m);
    }
    m
}

#[test]
fn wayfinder_own_doublers_each_ask_and_take_distinct_instances() {
    for doubler in ["Panharmonicon", "Elesh Norn, Mother of Machines"] {
        let mut g = fixture(
            WAY,
            &["Plains", "Cultivate", "Cultivate", "Cultivate", "Forest", "Cultivate", "Cultivate", "Cultivate"],
        );
        raw(&mut g, doubler);
        let h = seat_person(&mut g, |_| 0);
        let before = inventory(&g);
        run(&mut g, WAY, 0);
        assert_eq!(requests(&h, WAY).len(), 2, "{doubler}");
        assert_eq!(names(&g, &g.player(P0).hand), ["Forest", "Plains"]);
        assert_eq!(g.player(P0).gy.len(), 6);
        assert!(g.player(P0).library.is_empty());
        assert_eq!(inventory(&g), before);
    }
}

#[test]
fn wayfinder_doubled_with_only_one_candidate_does_not_reoffer_it() {
    let mut g = fixture(WAY, &["Forest"]);
    raw(&mut g, "Panharmonicon");
    let h = seat_person(&mut g, |_| 0);
    let before = inventory(&g);
    run(&mut g, WAY, 0);
    assert_eq!(requests(&h, WAY).len(), 1);
    assert_eq!(names(&g, &g.player(P0).hand), ["Forest"]);
    assert_eq!(inventory(&g), before);
}

#[test]
fn wayfinder_titania_ai_keeps_fetch_but_person_can_take_it() {
    for person in [false, true] {
        for only_fetch in [false, true] {
            let lib = if only_fetch { vec!["Cultivate", "Evolving Wilds"] } else { vec!["Forest", "Evolving Wilds"] };
            let mut g = fixture(WAY, &lib);
            g.player_mut(P0).key = "titania".into();
            if person {
                seat_person(&mut g, |_| 0);
            }
            let rng0 = g.rng.clone();
            let before = inventory(&g);
            run(&mut g, WAY, 0);
            assert_eq!(inventory(&g), before);
            assert_eq!(g.rng, rng0);
            let expected = if person {
                vec!["Evolving Wilds"]
            } else if only_fetch {
                vec![]
            } else {
                vec!["Forest"]
            };
            assert_eq!(names(&g, &g.player(P0).hand), expected);
            assert_eq!(g.player(P0).gy.contains(&card(&g, "Evolving Wilds")), !person);
        }
    }
}

#[test]
fn infusion_second_pick_decline_and_candidate_exhaustion() {
    for eligible in 0..=2 {
        for decline_second in [false, true] {
            let mut lib = vec!["Evolving Wilds", "Cultivate"];
            lib.extend(match eligible {
                0 => ["Cultivate", "Austere Command", "Cultivate", "Austere Command"],
                1 => ["Forest", "Austere Command", "Cultivate", "Austere Command"],
                _ => ["Forest", "Plains", "Cultivate", "Austere Command"],
            });
            let mut g = fixture(FOLLOW, &lib);
            life::gain(&mut g, P0, 1).unwrap();
            let h = seat_person(&mut g, move |r| {
                if decline_second && r.prompt.contains("second") { r.choices.len() - 1 } else { 0 }
            });
            let before = inventory(&g);
            let lib0 = g.player(P0).library.clone();
            run(&mut g, FOLLOW, 0);
            let taken = if decline_second { eligible.min(1) } else { eligible };
            assert_eq!(g.player(P0).hand.len(), taken);
            assert_eq!(requests(&h, FOLLOW).len(), eligible);
            assert_eq!(g.player(P0).library.len(), lib0.len() - taken);
            assert_eq!(&g.player(P0).library[4 - taken..], &lib0[..2], "rest must go to BOTTOM");
            assert_eq!(inventory(&g), before);
        }
    }
}

#[test]
fn infusion_two_identical_candidates_can_both_be_taken() {
    let mut g = fixture(FOLLOW, &["Cultivate", "Forest", "Forest"]);
    life::gain(&mut g, P0, 1).unwrap();
    let h = seat_person(&mut g, |_| 0);
    let before = inventory(&g);
    run(&mut g, FOLLOW, 0);
    assert_eq!(requests(&h, FOLLOW).len(), 2);
    assert_eq!(requests(&h, FOLLOW)[1].choices.len(), 2);
    assert_eq!(names(&g, &g.player(P0).hand), ["Forest", "Forest"]);
    assert_eq!(inventory(&g), before);
}

#[test]
fn hydra_large_x_and_mana_value_filter_exclude_lands() {
    for x in [1, 1_000_000] {
        let mut g = fixture(HYDRA, &["Cultivate", "Forest", "Serra Angel", "Sol Ring"]);
        let h = seat_person(&mut g, |_| 0);
        let before = inventory(&g);
        run(&mut g, HYDRA, x);
        assert_eq!(inventory(&g), before);
        let rs = requests(&h, HYDRA);
        assert_eq!(rs.len(), 1);
        assert!(rs[0].choices.iter().all(|s| !s.contains("Forest") && !s.contains("Cultivate")));
        assert_eq!(rs[0].choices.len(), if x == 1 { 2 } else { 3 });
        let hydra = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).cd == Some(card(&g, HYDRA))).unwrap();
        assert_eq!(g.perm(hydra).plus, x);
    }
}

#[test]
#[ignore = "data/cards.json has Genesis Hydra at 0/1 (override tags lack tgh=0); fixing it needs a cardgen export, waiting on JD's OK"]
fn hydra_x_zero_dies_as_a_zero_zero() {
    let mut g = fixture(HYDRA, &["Cultivate", "Forest", "Serra Angel", "Sol Ring"]);
    let h = seat_person(&mut g, |_| panic!("X=0 must not offer a card"));
    let before = inventory(&g);
    let rng0 = g.rng.clone();
    run(&mut g, HYDRA, 0);
    life::check_state(&mut g).unwrap();
    assert!(requests(&h, HYDRA).is_empty());
    assert_eq!(g.player(P0).library.len(), 4);
    assert_eq!(inventory(&g), before);
    assert_eq!(g.rng, rng0);
    assert!(
        g.player(P0).gy.contains(&card(&g, HYDRA)),
        "Oracle base P/T is 0/0: X=0 must die; battlefield={:?}, exported base toughness={}",
        bf(&g),
        g.db.get(card(&g, HYDRA)).tgh
    );
}

#[test]
fn hydra_existing_token_is_not_a_library_candidate() {
    let mut g = fixture(HYDRA, &["Cultivate", "Forest", "Sol Ring"]);
    let t = zones::make_tokens(&mut g, P0, zones::Tokens::new(1, 4)).unwrap()[0];
    let h = seat_person(&mut g, |_| 0);
    let before = inventory(&g);
    run(&mut g, HYDRA, 20);
    assert!(g.perm(t).on_bf);
    assert_eq!(requests(&h, HYDRA)[0].choices.len(), 2);
    assert!(requests(&h, HYDRA)[0].choices[0].starts_with("Sol Ring"));
    assert_eq!(inventory(&g), before);
}

#[test]
fn hydra_legendary_duplicate_is_offered_then_legend_rule_keeps_one() {
    let mut g = fixture(HYDRA, &["Cultivate", "Yoshimaru, Ever Faithful"]);
    raw(&mut g, "Yoshimaru, Ever Faithful");
    let h = seat_person(&mut g, |_| 0);
    let before = inventory(&g);
    run(&mut g, HYDRA, 20);
    life::check_state(&mut g).unwrap();
    assert!(requests(&h, HYDRA)[0].choices[0].contains("Yoshimaru"));
    let c = card(&g, "Yoshimaru, Ever Faithful");
    assert_eq!(bf(&g).iter().filter(|(v, _, _)| *v == Some(c)).count(), 1);
    assert_eq!(g.player(P0).gy.iter().filter(|&&v| v == c).count(), 1);
    assert_eq!(inventory(&g), before);
}

#[derive(Default)]
struct Messages(Mutex<Vec<(String, Option<(PlayerId, String)>)>>);
impl LogSink for Messages {
    fn line(&self, _g: &Game, public: &str, secret: Option<(PlayerId, &str)>) {
        self.0.lock().unwrap().push((public.into(), secret.map(|(p, s)| (p, s.into()))));
    }
}
impl Messages {
    fn visible(&self, p: PlayerId) -> String {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|(public, secret)| {
                secret.as_ref().filter(|(q, _)| *q == p).map_or(public.as_str(), |(_, s)| s.as_str())
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn messages(g: &mut Game) -> Arc<Messages> {
    let sink = Arc::new(Messages::default());
    g.link.sink = Some(sink.clone());
    sink
}

#[test]
fn lumarets_shows_person_all_four_looked_cards_including_ineligible_spells() {
    let mut g = fixture(FOLLOW, &FOUR);
    let sink = messages(&mut g);
    let h = seat_person(&mut g, |r| r.choices.len() - 1);
    run(&mut g, FOLLOW, 0);
    let shown = format!("{:?}\n{:?}\n{}", h.asked(), h.told(), sink.visible(P0));
    assert!(
        shown.contains("Cultivate"),
        "Oracle says LOOK at all four, but the person never receives ineligible Cultivate: {shown}"
    );
}

#[test]
fn lumarets_reveals_taken_card_publicly_without_revealing_untaken_cards() {
    let mut g = fixture(FOLLOW, &FOUR);
    let sink = messages(&mut g);
    seat_person(&mut g, |r| r.choices.iter().position(|s| s.starts_with("Forest")).unwrap());
    run(&mut g, FOLLOW, 0);
    let public = sink.visible(P1);
    assert!(public.contains("Forest"), "Oracle requires REVEAL of the taken card; opponent receives: {public:?}");
    assert!(!public.contains("Cultivate") && !public.contains("Serra Angel"), "unrevealed cards are private");
}

#[test]
fn lumarets_decline_does_not_leak_private_look_to_opponent() {
    let mut g = fixture(FOLLOW, &FOUR);
    let sink = messages(&mut g);
    seat_person(&mut g, |r| r.choices.len() - 1);
    run(&mut g, FOLLOW, 0);
    let public = sink.visible(P1);
    for name in FOUR {
        assert!(!public.contains(name), "private look leaked {name}: {public}");
    }
}

#[test]
fn hydra_decline_still_reveals_all_cards_publicly_before_shuffling() {
    let mut g = fixture(HYDRA, &FOUR);
    let sink = messages(&mut g);
    seat_person(&mut g, |r| r.choices.len() - 1);
    run(&mut g, HYDRA, 20);
    let public = sink.visible(P1);
    for name in FOUR {
        assert!(
            public.contains(name),
            "Oracle requires REVEAL of {name}, even when taking none; opponent receives: {public:?}"
        );
    }
}
