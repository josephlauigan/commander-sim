//! Fifth round of the card-choice fixes: what the counter importance asks of a win (public information only), one X for
//! the AI's {X} permanents, split cards, and Opposition Agent's controller making the search. Oracle text from
//! code/data/scryfall_cache.json.

use sim_core::ai::brain;
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, tutors};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::state::{Ctx, Game, Step};
use sim_core::sym::intern;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";
const SISAY: &str = "sisay-legends-toolbox";

fn game() -> Game {
    let mut g = table(&[KRAUM, SISAY]);
    g.active = Some(P);
    g.step = Step::Main1;
    g.player_mut(P).hand.clear();
    g.player_mut(Q).hand.clear();
    g
}

fn imp_x(g: &mut Game, name: &str, x: i32) -> f64 {
    let c = card(g, name);
    cast::spell_imp(g, P, c, &Ctx { x, ..Ctx::default() }).0
}

fn imp(g: &mut Game, name: &str) -> f64 {
    imp_x(g, name, 0)
}

fn yard(g: &mut Game, p: PlayerId, name: &str) {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
}

fn empty_library(g: &mut Game) {
    g.player_mut(P).library.clear();
}

fn cant_win(g: &mut Game, how: usize) -> &'static str {
    match how {
        0 => {
            perm(g, Q, "Platinum Angel");
            "Platinum Angel"
        }
        1 => {
            perm(g, Q, "Herald of Eternal Dawn");
            "Herald of Eternal Dawn"
        }
        _ => {
            let st = g.turn_stamp();
            g.player_mut(Q).flag_turn.insert(intern("stax_grace"), st);
            "Angel's Grace"
        }
    }
}

/// a spell that is at least very likely to win (8 or 9) with `setup`, and not once an opponent can't lose
fn wins(name: &str, x: i32, at_least: f64, setup: &dyn Fn(&mut Game)) {
    let mut g = game();
    setup(&mut g);
    let v = imp_x(&mut g, name, x);
    assert!(v >= at_least, "{name}: {v}");
    for how in 0..3 {
        let mut g = game();
        setup(&mut g);
        let why = cant_win(&mut g, how);
        let v = imp_x(&mut g, name, x);
        assert!(v < cast::LIKELY_IMP, "{name} past {why}: {v}");
    }
}

/// the same spell, when one requirement fails: not rated a win
fn fails(name: &str, x: i32, why: &str, setup: &dyn Fn(&mut Game)) {
    let mut g = game();
    setup(&mut g);
    let v = imp_x(&mut g, name, x);
    assert!(v < cast::LIKELY_IMP, "{name}, {why}: {v}");
}

// ================================================================== win_danger, card by card
#[test]
fn thassas_oracle_needs_its_trigger_and_a_small_enough_library() {
    wins("Thassa's Oracle", 0, 9.0, &empty_library);
    fails("Thassa's Oracle", 0, "library over its devotion", &|_| {});
    for hoser in ["Hushbringer", "Elesh Norn, Mother of Machines"] {
        fails("Thassa's Oracle", 0, hoser, &|g| {
            empty_library(g);
            perm(g, Q, hoser);
        });
    }
}

#[test]
fn laboratory_maniac_needs_a_draw() {
    // at their next draw step: very likely, a turn the table still has
    wins("Laboratory Maniac", 0, 8.0, &empty_library);
    let mut g = game();
    empty_library(&mut g);
    assert_eq!(imp(&mut g, "Laboratory Maniac"), 8.0);
    // a draw they can make now: the win
    perm(&mut g, P, "Mind Stone");
    lands(&mut g, P, "Island", 1, false);
    assert_eq!(imp(&mut g, "Laboratory Maniac"), 9.0);
    fails("Laboratory Maniac", 0, "no draw step (Necropotence) and no way to draw", &|g| {
        empty_library(g);
        perm(g, P, "Necropotence");
    });
    fails("Laboratory Maniac", 0, "library not empty", &|_| {});
}

#[test]
fn jace_wielder_needs_a_draw_of_his_or_the_draw_step() {
    wins("Jace, Wielder of Mysteries", 0, 8.0, &empty_library);
    let mut g = game();
    empty_library(&mut g);
    assert_eq!(imp(&mut g, "Jace, Wielder of Mysteries"), 9.0, "cast on their own turn: +1 draws");
    g.active = Some(Q);
    assert_eq!(imp(&mut g, "Jace, Wielder of Mysteries"), 8.0, "off their turn it waits");
    fails("Jace, Wielder of Mysteries", 0, "library over two", &|_| {});
}

#[test]
fn the_exile_spells_need_an_oracle_trigger_or_a_maniac_and_a_draw() {
    for name in ["Demonic Consultation", "Tainted Pact"] {
        wins(name, 0, 9.0, &|g| {
            perm(g, P, "Thassa's Oracle");
        });
        fails(name, 0, "no Oracle or Maniac on the battlefield", &|_| {});
        fails(name, 0, "the Oracle's trigger resolved long ago", &|g| {
            let m = perm(g, P, "Thassa's Oracle");
            g.turn_enter = g.perm(m).born;
        });
        fails(name, 0, "Hushbringer", &|g| {
            perm(g, Q, "Hushbringer");
            perm(g, P, "Thassa's Oracle");
        });
        wins(name, 0, 8.0, &|g| {
            perm(g, P, "Laboratory Maniac");
        });
    }
}

#[test]
fn storm_and_x_damage_need_to_be_lethal() {
    let dead = |g: &mut Game| g.player_mut(Q).life = 0;
    wins("Grapeshot", 0, 9.0, &dead);
    fails("Grapeshot", 0, "forty life", &|_| {});
    wins("Torment of Hailfire", 1000, 9.0, &|_| {});
    fails("Torment of Hailfire", 1, "X = 1", &|_| {});
}

#[test]
fn a_draw_spell_with_a_maniac_needs_the_draws() {
    let two = |g: &mut Game| {
        perm(g, P, "Laboratory Maniac");
        g.player_mut(P).library.truncate(1);
    };
    wins("Brainstorm", 0, 9.0, &two);
    fails("Brainstorm", 0, "Narset: one card", &|g| {
        two(g);
        perm(g, Q, "Narset, Parter of Veils");
    });
    fails("Brainstorm", 0, "no Maniac", &|g| g.player_mut(P).library.truncate(1));
}

#[test]
fn doomsday_needs_life_to_halve_and_its_own_search() {
    wins("Doomsday", 0, 8.0, &|_| {});
    fails("Doomsday", 0, "1 life", &|g| g.player_mut(P).life = 1);
    fails("Doomsday", 0, "Opposition Agent", &|g| {
        perm(g, Q, "Opposition Agent");
    });
}

#[test]
fn extra_turns_ad_nauseam_and_intuition() {
    for name in ["Final Fortune", "Last Chance", "Chance for Glory", "Temporal Mastery", "Temporal Trespass"] {
        wins(name, 0, 8.0, &|_| {});
    }
    wins("Ad Nauseam", 0, 8.0, &|_| {});
    fails("Ad Nauseam", 0, "empty library", &empty_library);
    wins("Intuition", 0, 8.0, &|_| {});
    fails("Intuition", 0, "Opposition Agent", &|g| {
        perm(g, Q, "Opposition Agent");
    });
    fails("Intuition", 0, "empty library", &empty_library);
}

#[test]
fn finale_needs_x_ten_creatures_and_a_combat() {
    let creature = |g: &mut Game| {
        perm(g, P, "Llanowar Elves");
    };
    wins("Finale of Devastation", 10, 8.0, &creature);
    fails("Finale of Devastation", 9, "X = 9", &creature);
    fails("Finale of Devastation", 10, "their combat is over", &|g| {
        creature(g);
        g.step = Step::Main2;
    });
}

#[test]
fn the_breach_line_needs_the_graveyard_and_an_untouched_diamond() {
    let freeze = |g: &mut Game| {
        perm(g, P, "Lion's Eye Diamond");
        perm(g, P, "Underworld Breach");
        yard(g, P, "Brain Freeze");
    };
    let breach = |g: &mut Game| {
        perm(g, P, "Lion's Eye Diamond");
        for _ in 0..12 {
            yard(g, P, "Island");
        }
    };
    let led = |g: &mut Game| {
        perm(g, P, "Underworld Breach");
        yard(g, P, "Brain Freeze");
    };
    for (name, setup) in
        [("Brain Freeze", &freeze as &dyn Fn(&mut Game)), ("Underworld Breach", &breach), ("Lion's Eye Diamond", &led)]
    {
        wins(name, 0, 8.0, setup);
        fails(name, 0, "Rest in Peace", &|g| {
            setup(g);
            perm(g, Q, "Rest in Peace");
        });
    }
    fails("Brain Freeze", 0, "Collector Ouphe stops the Diamond", &|g| {
        freeze(g);
        perm(g, Q, "Collector Ouphe");
    });
}

// ================================================================== the combo lines (combo_imp_seen), by requirement
fn combo(g: &Game, name: &str) -> f64 {
    combos::combo_imp_seen(g, P, card(g, name))
}

/// `name` completes a combo with the permanents `others` (9), and not once `broken` happens
fn line(name: &str, others: &[&str], why: &str, broken: &dyn Fn(&mut Game, &[PermId])) {
    let mut g = game();
    lands(&mut g, P, "Plains", 3, false);
    let ms: Vec<PermId> = others.iter().map(|n| perm(&mut g, P, n)).collect();
    assert_eq!(combo(&g, name), 9.0, "{name} with {others:?}");
    broken(&mut g, &ms);
    let v = combo(&g, name);
    assert!(v < cast::LIKELY_IMP, "{name} with {others:?}, {why}: {v}");
}

#[test]
fn a_combo_needs_its_triggers() {
    line("Zealous Conscripts", &["Kiki-Jiki, Mirror Breaker"], "Hushbringer: no enters trigger", &|g, _| {
        perm(g, Q, "Hushbringer");
    });
    line("Kiki-Jiki, Mirror Breaker", &["Deceiver Exarch"], "Elesh Norn: no enters trigger", &|g, _| {
        perm(g, Q, "Elesh Norn, Mother of Machines");
    });
    line("Triskelion", &["Mikaeus, the Unhallowed"], "Hushbringer: no dies trigger", &|g, _| {
        perm(g, Q, "Hushbringer");
    });
}

#[test]
fn a_combo_needs_permanents_that_work() {
    line("Kinnan, Bonder Prodigy", &["Basalt Monolith"], "Collector Ouphe", &|g, _| {
        perm(g, Q, "Collector Ouphe");
    });
    line("Kinnan, Bonder Prodigy", &["Basalt Monolith"], "phased out", &|g, ms| g.perm_mut(ms[0]).phased = true);
    line("Kinnan, Bonder Prodigy", &["Basalt Monolith"], "lost its abilities", &|g, ms| {
        g.perm_mut(ms[0]).neutered = true;
    });
    line("Sanguine Bond", &["Exquisite Blood"], "an opponent can't lose", &|g, _| {
        perm(g, Q, "Platinum Angel");
    });
}

#[test]
fn heliod_needs_two_counters_and_waits_a_turn_without_the_mana() {
    let mut g = game();
    perm(&mut g, P, "Heliod, Sun-Crowned");
    let ballista = card(&g, "Walking Ballista");
    let at = |g: &Game, x: i32| cast::spell_imp(g, P, ballista, &Ctx { x, ..Ctx::default() }).0;
    assert!(at(&g, 1) < cast::LIKELY_IMP, "one counter: it dies before the counter comes back");
    assert_eq!(at(&g, 2), 8.0, "no {{1}}{{W}} open: the win waits a turn");
    lands(&mut g, P, "Plains", 2, false);
    assert_eq!(at(&g, 2), 9.0);
    perm(&mut g, Q, "Solemnity");
    assert!(at(&g, 2) < cast::LIKELY_IMP, "Solemnity: no counters");
}

#[test]
fn the_lattice_lock_is_no_win_and_is_read_past_a_platinum_angel() {
    let mut g = game();
    perm(&mut g, P, "Karn, the Great Creator");
    perm(&mut g, Q, "Platinum Angel");
    assert_eq!(combo(&g, "Mycosynth Lattice"), 9.0);
}

// ================================================================== one X for the AI's {X} permanents
#[test]
fn the_ai_casts_every_x_permanent_for_what_it_can_pay() {
    // (card, its lands, the counters it should enter with)
    for (name, land, n, want) in [
        ("Mikaeus, the Lunarch", "Plains", 5, 4),
        ("Guiding Hydra", "Plains", 5, 4),
        ("Wildwood Scourge", "Forest", 5, 4),
        ("Hydroid Krasis", "Breeding Pool", 6, 4),
    ] {
        let mut g = game();
        lands(&mut g, P, land, n, false);
        let c = hand(&mut g, P, &[name])[0];
        assert!(brain::do_cast(&mut g, P, c, None).unwrap(), "{name}");
        let m = g.player(P).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c));
        let m = m.unwrap_or_else(|| panic!("{name} died: cast for X = 0"));
        assert_eq!(g.perm(m).plus, want, "{name}");
    }
}

#[test]
fn the_ai_holds_an_x_permanent_that_would_die_or_do_nothing_at_zero() {
    for (name, land, n) in [("Mikaeus, the Lunarch", "Plains", 1), ("Astral Cornucopia", "Wastes", 2)] {
        let mut g = game();
        lands(&mut g, P, land, n, false);
        let c = hand(&mut g, P, &[name])[0];
        assert!(!brain::do_cast(&mut g, P, c, None).unwrap(), "{name}");
        assert!(g.player(P).hand.contains(&c), "{name}");
    }
}

#[test]
fn the_ai_casting_wan_shi_tong_pays_an_x_and_fblthp_its_fixed_one() {
    let mut g = game();
    lands(&mut g, P, "Island", 6, false);
    let c = hand(&mut g, P, &["Wan Shi Tong, Librarian"])[0];
    assert!(brain::do_cast(&mut g, P, c, None).unwrap());
    let m = g.player(P).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).unwrap();
    assert_eq!(g.perm(m).plus, 4);
    let mut g = game();
    let ls = lands(&mut g, P, "Forest", 6, false);
    let c = hand(&mut g, P, &["Fblthp, Knows the Way"])[0];
    assert!(brain::do_cast(&mut g, P, c, None).unwrap());
    assert_eq!(ls.iter().filter(|&&l| g.perm(l).tapped).count(), 3, "{{1}}{{G}}{{G}}, its X of 1 included");
}

// ================================================================== split cards
fn person(g: &mut Game, p: PlayerId, rules: &[(&str, &str)]) -> Arc<ScriptHuman> {
    let rules: Vec<(String, String)> = rules.iter().map(|&(a, b)| (a.into(), b.into())).collect();
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if let Some((_, want)) = rules.iter().find(|(key, _)| r.prompt.contains(key)) {
            let at = r.choices.iter().position(|c| c.contains(want));
            return Answer::Pick(at.unwrap_or_else(|| panic!("missing {want} in {} {:?}", r.prompt, r.choices)));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h.clone());
    h
}

fn play_card(g: &mut Game, p: PlayerId, c: CardId) -> Option<String> {
    let i = g.player(p).hand.iter().position(|&x| x == c).unwrap();
    human::apply(g, p, &serde_json::json!({"do":"cast","card":i})).unwrap()
}

fn pool(g: &mut Game, p: PlayerId, colors: &str) {
    for ch in colors.chars() {
        g.player_mut(p).pool.add(ch, 1);
    }
}

#[test]
fn a_person_casts_either_half_of_wear_tear_or_both() {
    for (mana, half, art_stays, ench_stays) in
        [("RR", "Wear (", false, true), ("W", "Tear (", true, false), ("WRR", "fused", false, false)]
    {
        let mut g = game();
        let art = perm(&mut g, Q, "Sol Ring");
        let ench = perm(&mut g, Q, "Rhystic Study");
        let c = hand(&mut g, P, &["Wear // Tear"])[0];
        pool(&mut g, P, mana);
        person(&mut g, P, &[("which half", half), ("(wear)", "Sol Ring"), ("(tear)", "Rhystic Study")]);
        assert_eq!(play_card(&mut g, P, c), None, "{half}");
        assert_eq!(g.perm(art).on_bf, art_stays, "{half}: Sol Ring");
        assert_eq!(g.perm(ench).on_bf, ench_stays, "{half}: Rhystic Study");
    }
}

#[test]
fn the_ai_pays_the_half_it_casts() {
    // one Plains: Tear at the enchantment
    let mut g = game();
    let ench = perm(&mut g, Q, "Rhystic Study");
    lands(&mut g, P, "Plains", 1, false);
    let c = hand(&mut g, P, &["Wear // Tear"])[0];
    assert!(brain::cast_removal(&mut g, P, c, &[ench], 0, None).unwrap(), "Tear costs {{W}}");
    assert!(!g.perm(ench).on_bf);
    // three lands and both kinds of target: fused
    let mut g = game();
    let ench = perm(&mut g, Q, "Rhystic Study");
    let art = perm(&mut g, Q, "Wurmcoil Engine");
    lands(&mut g, P, "Plateau", 3, false);
    let c = hand(&mut g, P, &["Wear // Tear"])[0];
    assert!(brain::cast_removal(&mut g, P, c, &[ench], 0, None).unwrap());
    assert!(!g.perm(ench).on_bf && !g.perm(art).on_bf, "fused: both");
}

#[test]
fn a_person_casts_malice_from_hand() {
    let mut g = game();
    let bear = perm(&mut g, Q, "Llanowar Elves");
    let c = hand(&mut g, P, &["Spite // Malice"])[0];
    pool(&mut g, P, "BBBB");
    person(&mut g, P, &[("target", "Llanowar Elves")]);
    assert_eq!(play_card(&mut g, P, c), None);
    assert!(!g.perm(bear).on_bf);
    assert!(g.player(P).gy.contains(&c));
}

// ================================================================== Opposition Agent
#[test]
fn an_ai_opposition_agent_chooses_what_a_persons_search_finds() {
    let mut g = game();
    perm(&mut g, Q, "Opposition Agent");
    g.player_mut(P).library = ["Island", "Sol Ring", "Forest"].iter().map(|n| card(&g, n)).collect();
    let h = person(&mut g, P, &[]);
    tutors::tutor(&mut g, P, "any", "Demonic Tutor").unwrap();
    assert!(h.asked_kind("search").is_empty(), "the Agent's controller searches, not the person");
    assert_eq!(g.player(Q).hand.len(), 1, "a search for any card finds one (CR 701.19b)");
    assert_eq!(g.player(P).library.len(), 2);
    assert!(g.player(P).hand.is_empty());
}

#[test]
fn a_person_with_opposition_agent_may_find_nothing_in_a_restricted_search() {
    let mut g = game();
    perm(&mut g, Q, "Opposition Agent");
    g.player_mut(P).library = ["Island", "Sol Ring", "Forest"].iter().map(|n| card(&g, n)).collect();
    let h = person(&mut g, Q, &[("Opposition Agent", "find nothing")]);
    tutors::tutor(&mut g, P, "art", "Fabricate").unwrap();
    assert_eq!(h.asked_kind("search").len(), 1);
    assert!(g.player(Q).hand.is_empty());
    assert_eq!(g.player(P).library.len(), 3);
}
