//! Independent adversarial review of f0f18b7c. Expected results follow the Oracle
//! text in the brief and the local KB, including CR 122.5: moving counters puts
//! them on the destination, so placement replacements and prohibitions apply.
mod play_common;
use play_common::*;
use sim_core::engine::hooks::enter_hook_is_trigger;
use sim_core::engine::stack::{abilities_answered, flush_triggers};
use sim_core::engine::zones::{self, Tokens, make_tokens};
use sim_core::engine::{life, repl};
use sim_core::flow::{Res, Stop};
use sim_core::hooks::{Action, Event, Opt};
use sim_core::ids::CardId;
use sim_core::impls::trostani_panther::mine_resolve;
use sim_core::state::{DataKey, Step, Val};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

const PANTHER: &str = "Black Panther, Wakandan King";

fn tbl(responses: bool) -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    if responses {
        perm(&mut g, P1, "Azorius Guildmage");
        assert!(abilities_answered(&g, None));
    }
    g
}

fn fixture(n: i32) -> (Game, PermId, PermId, PermId) {
    let mut g = tbl(false);
    let ls = lands(&mut g, P0, "Forest", 4, false);
    let src = perm(&mut g, P0, PANTHER);
    let target = token(&mut g, P0, 4);
    for &l in &ls {
        g.perm_mut(l).plus = 0;
    }
    g.perm_mut(ls[0]).plus = n;
    g.player_mut(P0).life = 20;
    (g, src, ls[0], target)
}

fn on_lands(g: &Game) -> i32 {
    g.player(P0).lands.iter().map(|&l| g.perm(l).plus).sum()
}

fn options(g: &mut Game, src: PermId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(g.perm(src).cd.unwrap()).unwrap().options.unwrap();
    f(g, src, P0, post).unwrap()
}

fn run(g: &mut Game, o: &Opt) -> Res<bool> {
    match o.act.clone().unwrap() {
        Action::Ability { src, f, arg } => f(g, src, P0, arg),
        other => panic!("unexpected action {other:?}"),
    }
}

fn person(g: &mut Game, mut answer: impl FnMut(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { answer(r) }
    }));
    g.humans.add(P0, h.clone());
    h
}

fn pick_name(r: &Request, name: &str) -> Answer {
    Answer::Pick(
        r.choices
            .iter()
            .position(|s| s.contains(name))
            .unwrap_or_else(|| panic!("missing {name}: {} {:?}", r.prompt, r.choices)),
    )
}

fn inventory(g: &Game) -> BTreeMap<CardId, usize> {
    let mut counts = BTreeMap::new();
    for p in &g.players {
        for &c in p.library.iter().chain(&p.hand).chain(&p.gy).chain(&p.exile) {
            *counts.entry(c).or_default() += 1;
        }
        for &m in p.perms.iter().chain(&p.lands) {
            let x = g.perm(m);
            if x.on_bf
                && !x.token
                && let Some(c) = x.cd
            {
                *counts.entry(c).or_default() += 1;
            }
        }
    }
    counts
}

// A deterministic position hash, not the practice crate's private event hash.
fn game_hash(g: &Game) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{:?}", (&g.players, &g.perms, &g.stack, &g.trig_queue, &g.rng, g.bf_ver)).hash(&mut h);
    h.finish()
}

// One real instant response, followed by passes, using the practice protocol.
fn respond_with(g: &mut Game, spell: &str, target_name: &'static str) -> Arc<ScriptHuman> {
    hand(g, P1, &[spell]);
    pool(g, P1, &[('W', 1), ('G', 1), ('C', 2)]);
    let mut used = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if !used {
                used = true;
                Answer::Action(json!({"do": "cast", "card": 0}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            }
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            pick_name(r, target_name)
        }
    }));
    g.humans.add(P1, h.clone());
    h
}

#[test]
fn survey_still_resolves_after_a_real_response_exiles_the_panther() {
    let mut g = tbl(false);
    lands(&mut g, P0, "Forest", 1, false);
    let h = respond_with(&mut g, "Swords to Plowshares", "Black Panther");
    let src = perm(&mut g, P0, PANTHER);
    assert!(!g.perm(src).on_bf, "the instant response actually exiled the source");
    assert!(!h.asked_kind("priority").is_empty());
    assert_eq!(on_lands(&g), 1, "the trigger exists independently of its source");
}

#[test]
fn printed_body_and_first_strike_survive_an_equal_sized_blocker() {
    use sim_core::engine::{combat, values};
    let mut g = tbl(false);
    let src = perm(&mut g, P0, PANTHER);
    assert_eq!((values::epow(&g, src), values::etgh(&g, src)), (2, 2));
    assert!(combat::first_strike(&g, src));
    let blocker = token(&mut g, P1, 2);
    let mut total = 0;
    combat::resolve_blocks(&mut g, P0, vec![src], P1, vec![(src, blocker)], &mut total).unwrap();
    assert!(g.perm(src).on_bf);
    assert!(!g.perm(blocker).on_bf);
}

#[test]
fn mine_target_exiled_in_response_keeps_counters_on_the_land_and_draws_no_card() {
    let (mut g, src, l, t) = fixture(3);
    g.perm_mut(t).name = "review target";
    person(
        &mut g,
        |r| {
            if r.prompt.contains("from which land") { Answer::Pick(0) } else { pick_name(r, "review target") }
        },
    );
    respond_with(&mut g, "Swords to Plowshares", "review target");
    pool(&mut g, P0, &[('C', 3)]);
    let h = g.player(P0).hand.len();
    let opt = options(&mut g, src, Some(false)).remove(0);
    assert!(run(&mut g, &opt).unwrap());
    assert!(!g.perm(t).on_bf);
    assert_eq!(g.perm(l).plus, 3);
    assert_eq!(g.player(P0).hand.len(), h);
    assert_eq!(g.player(P0).pool.total(), 0, "activation cost is still paid");
}

#[test]
fn mine_resolves_after_a_real_response_exiles_its_source() {
    let (mut g, src, l, t) = fixture(3);
    g.perm_mut(t).name = "review target";
    person(
        &mut g,
        |r| {
            if r.prompt.contains("from which land") { Answer::Pick(0) } else { pick_name(r, "review target") }
        },
    );
    respond_with(&mut g, "Swords to Plowshares", "Black Panther");
    pool(&mut g, P0, &[('C', 3)]);
    let h = g.player(P0).hand.len();
    let opt = options(&mut g, src, Some(false)).remove(0);
    assert!(run(&mut g, &opt).unwrap());
    assert!(!g.perm(src).on_bf);
    assert_eq!((g.perm(l).plus, g.perm(t).plus), (0, 3));
    assert_eq!(g.player(P0).hand.len(), h + 1);
    assert_eq!(g.player(P0).life, 25, "Swords gains two, then Mine gains three");
}

#[test]
fn survey_suppression_and_doublers_cover_self_creature_and_three_tokens() {
    for responses in [false, true] {
        for (name, owner, copies) in [
            ("Sol Ring", P0, 1),
            ("Elesh Norn, Mother of Machines", P1, 0),
            ("Elesh Norn, Mother of Machines", P0, 2),
            ("Panharmonicon", P0, 2),
            ("Starfield Vocalist", P0, 2),
            ("Hushbringer", P1, 0),
        ] {
            let mut g = tbl(responses);
            let l = lands(&mut g, P0, "Forest", 1, true)[0];
            perm(&mut g, owner, name);
            perm(&mut g, P0, PANTHER);
            assert_eq!(g.perm(l).plus, copies, "self: {name}, responses={responses}");
            perm(&mut g, P0, "Elvish Mystic");
            assert_eq!(g.perm(l).plus, 2 * copies, "creature: {name}, responses={responses}");
            make_tokens(&mut g, P0, Tokens::new(3, 1)).unwrap();
            flush_triggers(&mut g).unwrap();
            assert_eq!(g.perm(l).plus, 5 * copies, "tokens: {name}, responses={responses}");
            make_tokens(&mut g, P1, Tokens::new(3, 1)).unwrap();
            perm(&mut g, P0, "Sol Ring");
            assert_eq!(g.perm(l).plus, 5 * copies, "opponent tokens/noncreature: {name}");
        }
    }
}

#[test]
fn event_doublers_are_additive_not_multiplicative() {
    for responses in [false, true] {
        let mut g = tbl(responses);
        lands(&mut g, P0, "Forest", 1, false);
        perm(&mut g, P0, "Panharmonicon");
        perm(&mut g, P0, "Starfield Vocalist");
        perm(&mut g, P0, PANTHER);
        assert_eq!(on_lands(&g), 3);
        make_tokens(&mut g, P0, Tokens::new(3, 1)).unwrap();
        flush_triggers(&mut g).unwrap();
        assert_eq!(on_lands(&g), 12);
    }
}

#[test]
fn no_land_no_trigger_target_and_no_person_prompt() {
    let mut g = tbl(false);
    let h = person(&mut g, |_| panic!("no target: must not ask"));
    perm(&mut g, P0, PANTHER);
    make_tokens(&mut g, P0, Tokens::new(3, 1)).unwrap();
    assert_eq!(on_lands(&g), 0);
    assert!(h.asked().is_empty());
}

#[test]
fn queued_survey_survives_its_source_dying_or_phasing_out() {
    for responses in [false, true] {
        for phased in [false, true] {
            let mut g = tbl(responses);
            let l = lands(&mut g, P0, "Forest", 1, false)[0];
            let src = perm(&mut g, P0, PANTHER);
            g.resolving += 1;
            make_tokens(&mut g, P0, Tokens::new(1, 1)).unwrap();
            assert!(!g.trig_queue.is_empty());
            if phased {
                g.perm_mut(src).phased = true;
            } else {
                zones::die(&mut g, src, "destroy").unwrap();
            }
            g.resolving -= 1;
            flush_triggers(&mut g).unwrap();
            assert_eq!(g.perm(l).plus, 2, "responses={responses}, phased={phased}");
        }
    }
}

#[test]
fn survey_placements_use_permanent_and_creature_replacements() {
    for (name, expected) in [
        ("Doubling Season", 2),
        ("Innkeeper's Talent", 2),
        ("Branching Evolution", 1),
        ("Hardened Scales", 1),
        ("Conclave Mentor", 1),
        ("Solemnity", 0),
    ] {
        let mut g = tbl(false);
        lands(&mut g, P0, "Forest", 1, true);
        let effect = perm(&mut g, P0, name);
        if name == "Innkeeper's Talent" {
            g.perm_mut(effect).data.set(DataKey::Level, Val::Int(3));
        }
        perm(&mut g, P0, PANTHER);
        assert_eq!(on_lands(&g), expected, "{name}");
    }
}

#[test]
fn survey_on_a_land_with_creature_characteristics_uses_creature_replacements() {
    let mut g = tbl(false);
    let l = lands(&mut g, P0, "Forest", 1, true)[0];
    // Characteristic marker used by the engine's other animation paths.
    g.perm_mut(l).data.set(DataKey::Anim, Val::Bool(true));
    assert!(g.is_creature(l));
    perm(&mut g, P0, "Branching Evolution");
    perm(&mut g, P0, "Hardened Scales");
    perm(&mut g, P0, PANTHER);
    assert_eq!(g.perm(l).plus, 4, "(one + one) doubled");
}

#[test]
fn survey_can_target_a_land_animated_by_the_real_animation_path() {
    let mut g = tbl(false);
    let l = lands(&mut g, P0, "Forest", 1, false)[0];
    let animated = sim_core::impls::lands::animate(&mut g, P0, l, 3, 3, &[], false);
    assert!(g.is_creature(animated));
    perm(&mut g, P0, "Branching Evolution");
    perm(&mut g, P0, "Hardened Scales");
    perm(&mut g, P0, PANTHER);
    assert_eq!(g.perm(animated).plus, 4, "an animated land is still a legal land target");
}

#[test]
fn survey_does_not_target_a_shrouded_or_protected_land() {
    let mut results = vec![];
    for kw in ["shroud", "pro_G", "pro_W"] {
        let mut g = tbl(false);
        let l = lands(&mut g, P0, "Forest", 1, false)[0];
        g.perm_mut(l).eot_kw.push(kw.into());
        perm(&mut g, P0, PANTHER);
        results.push((kw, g.perm(l).plus));
    }
    assert_eq!(results, [("shroud", 0), ("pro_G", 0), ("pro_W", 0)], "no legal land target");
}

#[test]
fn fetch_land_is_avoided_even_when_it_already_has_a_large_pile() {
    let mut results = vec![];
    for name in ["Fabled Passage", "Evolving Wilds"] {
        let mut g = tbl(false);
        let fetch = lands(&mut g, P0, name, 1, false)[0];
        let stable = lands(&mut g, P0, "Forest", 1, false)[0];
        g.perm_mut(fetch).plus = 20;
        perm(&mut g, P0, PANTHER);
        results.push((g.perm(fetch).plus, g.perm(stable).plus));
    }
    assert_eq!(results, [(20, 1), (20, 1)], "never add to a fetch when another land exists");
}

fn replacement_move(name: &str, expected: i32) {
    let (mut g, src, l, t) = fixture(3);
    let effect = perm(&mut g, P0, name);
    if name == "Innkeeper's Talent" {
        g.perm_mut(effect).data.set(DataKey::Level, Val::Int(3));
    }
    g.perm_mut(l).plus = 3;
    let hand0 = g.player(P0).hand.len();
    mine_resolve(&mut g, src, P0, l, t).unwrap();
    assert_eq!(g.perm(t).plus, expected, "CR 122.5: moving counters puts them on the destination");
    assert_eq!(g.perm(l).plus, 0);
    assert_eq!(g.player(P0).hand.len(), hand0 + 1);
}

#[test]
fn moved_counters_are_doubled_by_doubling_season() {
    replacement_move("Doubling Season", 6);
}

#[test]
fn moved_counters_are_doubled_by_talent_level_three() {
    replacement_move("Innkeeper's Talent", 6);
}

#[test]
fn moved_counters_are_doubled_by_branching_evolution() {
    replacement_move("Branching Evolution", 6);
}

#[test]
fn moved_counters_are_increased_by_hardened_scales() {
    replacement_move("Hardened Scales", 4);
}

#[test]
fn moved_counters_are_increased_by_conclave_mentor() {
    replacement_move("Conclave Mentor", 4);
}

#[test]
fn solemnity_prevents_moving_and_leaves_the_source_counters() {
    let (mut g, src, l, t) = fixture(3);
    perm(&mut g, P0, "Solemnity");
    let h = g.player(P0).hand.len();
    assert_eq!(mine_resolve(&mut g, src, P0, l, t).unwrap(), 0);
    assert_eq!((g.perm(l).plus, g.perm(t).plus), (3, 0));
    assert_eq!((g.player(P0).life, g.player(P0).hand.len()), (20, h));
}

#[test]
fn creature_target_legality_rechecked_at_resolution() {
    for owner in [P0, P1] {
        for (kw, allowed) in [("hexproof", owner == P0), ("shroud", false), ("pro_G", false), ("pro_W", false)] {
            let (mut g, src, l, _) = fixture(3);
            let t = token(&mut g, owner, 4);
            g.perm_mut(t).eot_kw.push(kw.into());
            g.perm_mut(l).plus = 3;
            let hand0 = g.player(P0).hand.len();
            assert_eq!(mine_resolve(&mut g, src, P0, l, t).unwrap(), if allowed { 3 } else { 0 }, "{owner:?}: {kw}");
            assert_eq!(g.perm(l).plus, if allowed { 0 } else { 3 });
            assert_eq!(g.player(P0).hand.len(), hand0 + usize::from(allowed));
        }
    }
}

#[test]
fn land_target_legality_rechecked_at_resolution() {
    let mut results = vec![];
    for kw in ["shroud", "pro_G", "pro_W"] {
        let (mut g, src, l, t) = fixture(3);
        g.perm_mut(l).eot_kw.push(kw.into());
        // An illegal land target cannot supply counters, even if the other target is legal.
        let moved = mine_resolve(&mut g, src, P0, l, t).unwrap();
        results.push((kw, moved, g.perm(l).plus, g.perm(t).plus));
    }
    assert_eq!(results, [("shroud", 0, 3, 0), ("pro_G", 0, 3, 0), ("pro_W", 0, 3, 0)]);
}

#[test]
fn absent_phased_or_control_changed_targets_cannot_supply_or_receive_counters() {
    for which in 0..5 {
        let (mut g, src, l, t) = fixture(3);
        match which {
            0 => g.perm_mut(l).on_bf = false,
            1 => g.perm_mut(l).phased = true,
            2 => g.perm_mut(l).owner = P1,
            3 => g.perm_mut(t).on_bf = false,
            4 => g.perm_mut(t).phased = true,
            _ => unreachable!(),
        }
        let h = g.player(P0).hand.len();
        assert_eq!(mine_resolve(&mut g, src, P0, l, t).unwrap(), 0, "case {which}");
        assert_eq!((g.perm(l).plus, g.perm(t).plus), (3, 0));
        assert_eq!((g.player(P0).life, g.player(P0).hand.len()), (20, h));
    }
}

#[test]
fn moving_is_independent_of_source_survival_and_reads_the_current_pile() {
    for phased in [false, true] {
        let (mut g, src, l, t) = fixture(2);
        if phased {
            g.perm_mut(src).phased = true;
        } else {
            zones::die(&mut g, src, "destroy").unwrap();
        }
        g.perm_mut(l).plus = 7; // a previously selected source now has seven, not two
        assert_eq!(mine_resolve(&mut g, src, P0, l, t).unwrap(), 7);
        assert_eq!((g.perm(l).plus, g.perm(t).plus, g.player(P0).life), (0, 7, 27));
    }
}

#[test]
fn minus_counters_cancel_moved_plus_counters_without_reducing_life_gain() {
    let (mut g, src, l, t) = fixture(3);
    g.perm_mut(t).plus = -2;
    assert_eq!(mine_resolve(&mut g, src, P0, l, t).unwrap(), 3);
    life::check_state(&mut g).unwrap();
    assert_eq!(g.perm(t).plus, 1, "704.5q: three plus counters cancel two minus counters");
    assert_eq!(g.player(P0).life, 23);
}

#[test]
fn other_land_counters_are_not_moved() {
    let (mut g, src, l, t) = fixture(3);
    g.perm_mut(l).loyalty = Some(7);
    g.perm_mut(l).data.set(DataKey::Counters, Val::Int(11));
    assert_eq!(mine_resolve(&mut g, src, P0, l, t).unwrap(), 3);
    assert_eq!(g.perm(l).loyalty, Some(7));
    assert_eq!(g.perm(l).data.int(DataKey::Counters), 11);
    assert_eq!(g.perm(t).plus, 3);
}

#[test]
fn scourge_sees_one_event_for_a_pile_and_none_for_a_hydra_target() {
    for hydra in [false, true] {
        let (mut g, src, l, t) = fixture(3);
        let c = take(&mut g, P0, "Wildwood Scourge");
        let s = zones::enter(&mut g, P0, c, zones::Enter { x: 2, ..Default::default() }).unwrap();
        if hydra {
            g.perm_mut(t).ttypes.push("hydra");
        }
        g.perm_mut(l).plus = 3;
        let before = g.perm(s).plus;
        mine_resolve(&mut g, src, P0, l, t).unwrap();
        flush_triggers(&mut g).unwrap();
        assert_eq!(g.perm(s).plus, before + i32::from(!hydra));
    }
}

#[test]
fn exactly_n_life_and_one_card_for_positive_piles_zero_for_empty_piles() {
    for n in [0, 1, 2, 17, 65_536] {
        let (mut g, src, l, t) = fixture(n);
        let before = inventory(&g);
        let h = g.player(P0).hand.len();
        assert_eq!(mine_resolve(&mut g, src, P0, l, t).unwrap(), n);
        assert_eq!((g.perm(l).plus, g.perm(t).plus), (0, n));
        assert_eq!((g.player(P0).life, g.player(P0).hand.len()), (20 + n, h + usize::from(n > 0)));
        assert_eq!(inventory(&g), before, "draw moves a card; it never creates or loses one");
    }
}

#[test]
fn huge_piles_are_capped_by_the_placement_event_and_life_without_integer_overflow() {
    let (mut g, src, l, t) = fixture(i32::MAX);
    g.perm_mut(t).plus = 10;
    assert_eq!(mine_resolve(&mut g, src, P0, l, t).unwrap(), i32::MAX);
    // the placement is one event: its size is bounded by the engine's counter cap (D7)
    assert_eq!(g.perm(t).plus, 10 + repl::COUNTER_CAP);
    assert_eq!(g.perm(l).plus, 0);
    assert_eq!(g.player(P0).life, life::LIFE_CAP);
    // Only the resolving function's arithmetic: arbitrary i32-sized creature
    // characteristics need not be safe in every other AI/SBA path.
}

#[test]
fn move_obeys_the_engines_counter_placement_event_cap() {
    let (mut g, src, l, t) = fixture(2 * repl::COUNTER_CAP);
    mine_resolve(&mut g, src, P0, l, t).unwrap();
    assert!(g.perm(t).plus <= repl::COUNTER_CAP, "a move is a placement event and must use its bound");
}

#[test]
fn rhox_doubles_life_but_not_counters_or_draws() {
    let (mut g, src, l, t) = fixture(3);
    perm(&mut g, P0, "Rhox Faithmender");
    g.perm_mut(l).plus = 3;
    let h = g.player(P0).hand.len();
    mine_resolve(&mut g, src, P0, l, t).unwrap();
    assert_eq!((g.perm(t).plus, g.player(P0).life, g.player(P0).hand.len()), (3, 26, h + 1));
}

#[test]
fn no_lifegain_still_moves_and_draws() {
    let (mut g, src, l, t) = fixture(3);
    perm(&mut g, P1, "Erebos, God of the Dead");
    let h = g.player(P0).hand.len();
    mine_resolve(&mut g, src, P0, l, t).unwrap();
    assert_eq!((g.perm(t).plus, g.player(P0).life, g.player(P0).hand.len()), (3, 20, h + 1));
}

#[test]
fn life_gain_triggers_heliod_and_archangel_once_without_retriggering_trostani() {
    let (mut g, src, l, t) = fixture(3);
    perm(&mut g, P0, "Trostani, Selesnya's Voice");
    let angel = perm(&mut g, P0, "Archangel of Thune");
    let heliod = perm(&mut g, P0, "Heliod, Sun-Crowned");
    for m in g.player(P0).perms.clone() {
        g.perm_mut(m).plus = 0;
    }
    g.perm_mut(l).plus = 3;
    g.player_mut(P0).life = 20;
    person(&mut g, move |r| if r.prompt.contains("Heliod") { pick_name(r, "Black Panther") } else { Answer::Pick(0) });
    mine_resolve(&mut g, src, P0, l, t).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.perm(t).plus, 4, "three moved, one from the gain event");
    assert_eq!(g.perm(angel).plus, 1);
    assert_eq!(g.perm(src).plus, 2, "one Archangel counter, one chosen Heliod counter");
    assert_eq!(g.perm(heliod).plus, i32::from(g.is_creature(heliod)));
    assert_eq!(g.player(P0).life, 23, "moving counters is not a creature entering");
}

#[test]
fn empty_library_loses_at_the_next_state_check_after_moving_and_gaining() {
    let (mut g, src, l, t) = fixture(3);
    g.player_mut(P0).library.clear();
    mine_resolve(&mut g, src, P0, l, t).unwrap();
    assert_eq!((g.perm(t).plus, g.player(P0).life), (3, 23));
    assert!(g.player(P0).decked);
    life::check_state(&mut g).unwrap();
    assert!(!g.player(P0).alive);
}

#[test]
fn opponent_ward_is_paid_and_counters_remain_if_it_cannot_be_paid() {
    for affordable in [false, true] {
        let (mut g, src, l, _) = fixture(3);
        let t = perm(&mut g, P1, "Treebeard, Gracious Host"); // ward {2}
        if !affordable {
            for x in g.player(P0).lands.clone() {
                g.perm_mut(x).tapped = true;
            }
        }
        let moved = mine_resolve(&mut g, src, P0, l, t).unwrap();
        assert_eq!(moved, if affordable { 3 } else { 0 });
        assert_eq!(g.perm(l).plus, if affordable { 0 } else { 3 });
        assert_eq!(g.perm(t).plus, moved);
        let tapped = g.player(P0).lands.iter().filter(|&&x| g.perm(x).tapped).count();
        assert_eq!(tapped, if affordable { 2 } else { 4 });
    }
}

#[test]
fn ai_option_timing_payment_and_stale_option_cannot_double_spend() {
    let (mut g, src, l, t) = fixture(3);
    for active in [P0, P1] {
        for post in [Some(false), Some(true), None] {
            g.active = Some(active);
            assert_eq!(options(&mut g, src, post).len(), usize::from(active == P1 && post.is_none()));
        }
    }
    g.active = Some(P1);
    g.step = Step::End;
    let opt = options(&mut g, src, None).remove(0);
    assert!(run(&mut g, &opt).unwrap());
    assert_eq!(g.player(P0).lands.iter().filter(|&&x| g.perm(x).tapped).count(), 3);
    g.perm_mut(l).plus = 2;
    assert!(!run(&mut g, &opt).unwrap(), "a cached action cannot spend the same mana twice");
    assert_eq!(g.perm(l).plus, 2);
    assert_eq!(g.perm(src).plus + g.perm(t).plus, 3);
}

#[test]
fn inactive_sources_offer_no_activation() {
    for kind in 0..3 {
        let (mut g, src, _, _) = fixture(3);
        g.active = Some(P1);
        match kind {
            0 => g.perm_mut(src).phased = true,
            1 => g.perm_mut(src).on_bf = false,
            2 => g.perm_mut(src).neutered = true,
            _ => unreachable!(),
        }
        assert!(options(&mut g, src, None).is_empty());
    }
}

#[test]
fn person_selects_own_land_and_any_legal_creature_without_hidden_cards_in_prompts() {
    let (mut g, src, l, t) = fixture(3);
    let plains = lands(&mut g, P0, "Plains", 1, true)[0];
    let island = lands(&mut g, P1, "Island", 1, true)[0];
    let enemy = perm(&mut g, P1, "Serra Angel");
    let hidden = hand(&mut g, P1, &["Llanowar Elves"])[0];
    let protected = perm(&mut g, P1, "Elvish Mystic");
    g.perm_mut(protected).eot_kw.push("hexproof");
    g.perm_mut(l).plus = 3;
    g.perm_mut(plains).plus = 5;
    g.perm_mut(island).plus = 9;
    let h = person(&mut g, |r| {
        if r.prompt.contains("from which land") {
            pick_name(r, "Plains")
        } else if r.prompt.contains("onto which creature") {
            pick_name(r, "Serra Angel")
        } else {
            Answer::Pick(0)
        }
    });
    pool(&mut g, P0, &[('C', 3)]);
    let opt = options(&mut g, src, Some(false)).remove(0);
    assert!(run(&mut g, &opt).unwrap());
    assert_eq!((g.perm(l).plus, g.perm(plains).plus, g.perm(island).plus), (3, 0, 9));
    assert_eq!((g.perm(t).plus, g.perm(enemy).plus), (0, 5));
    let qs: Vec<_> = h.asked().into_iter().filter(|r| r.kind == "target").collect();
    assert_eq!(qs.len(), 2);
    assert!(qs[0].choices.iter().any(|s| s.contains("Forest")));
    assert!(qs[0].choices.iter().any(|s| s.contains("Plains")));
    assert!(qs[0].choices.iter().all(|s| !s.contains("Island")));
    assert!(qs[1].choices.iter().all(|s| !s.contains("Elvish Mystic") && !s.contains("Llanowar Elves")));
    assert_eq!(qs[1].choices.len(), 3, "Panther, our token and the opponent's legal creature");
    assert_eq!(g.player(P1).hand, [hidden]);
    assert_eq!(g.player(P0).pool.total(), 0);
}

#[test]
fn person_can_target_an_empty_land_because_the_ability_has_no_loaded_land_restriction() {
    let (mut g, src, _, _) = fixture(0);
    person(&mut g, |_| Answer::Pick(0));
    pool(&mut g, P0, &[('C', 3)]);
    assert_eq!(options(&mut g, src, Some(false)).len(), 1);
}

#[test]
fn person_land_prompt_includes_unloaded_lands_alongside_a_loaded_land() {
    let (mut g, src, _, _) = fixture(3);
    let empty = lands(&mut g, P0, "Plains", 1, true)[0];
    let h = person(&mut g, |r| {
        if r.prompt.contains("from which land") { pick_name(r, "Plains") } else { pick_name(r, "Black Panther") }
    });
    pool(&mut g, P0, &[('C', 3)]);
    let hand0 = g.player(P0).hand.len();
    let opt = options(&mut g, src, Some(false)).remove(0);
    assert!(run(&mut g, &opt).unwrap());
    let q = h.asked().into_iter().find(|r| r.prompt.contains("from which land")).expect("all five lands offered");
    assert_eq!(q.choices.len(), 5);
    assert_eq!(g.perm(empty).plus, 0);
    assert_eq!(g.player(P0).hand.len(), hand0, "no counters moved: no draw");
}

struct ObserveScourge {
    script: Arc<ScriptHuman>,
    seen: Mutex<Vec<(i32, usize)>>,
}

impl Human for ObserveScourge {
    fn ask(&self, g: &Game, p: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" && r.prompt.contains("Wildwood Scourge") {
            self.seen.lock().unwrap().push((g.player(P0).life, g.player(P0).hand.len()));
        }
        self.script.ask(g, p, r)
    }
    fn tell(&self, p: PlayerId, kind: sim_core::sym::Sym, text: &str) {
        self.script.tell(p, kind, text);
    }
    fn autopass(&self) -> Option<&'static str> {
        Some("all") // observe priority on our own triggered ability, too
    }
}

#[test]
fn scourge_trigger_gets_priority_only_after_the_entire_mine_ability_resolves() {
    let (mut g, src, l, t) = fixture(3);
    let c = take(&mut g, P0, "Wildwood Scourge");
    zones::enter(&mut g, P0, c, zones::Enter { x: 2, ..Default::default() }).unwrap();
    g.perm_mut(l).plus = 3;
    g.perm_mut(t).name = "review target";
    let script = person(&mut g, |r| {
        if r.prompt.contains("from which land") { Answer::Pick(0) } else { pick_name(r, "review target") }
    });
    let observer = Arc::new(ObserveScourge { script, seen: Mutex::new(vec![]) });
    g.humans.add(P0, observer.clone());
    pool(&mut g, P0, &[('C', 3)]);
    let h = g.player(P0).hand.len();
    let opt = options(&mut g, src, Some(false)).remove(0);
    assert!(run(&mut g, &opt).unwrap());
    let seen = observer.seen.lock().unwrap();
    assert!(!seen.is_empty(), "the trigger really got a priority window");
    assert!(seen.iter().all(|&s| s == (23, h + 1)), "life and draw must precede trigger priority: {seen:?}");
}

#[test]
fn person_survey_chooses_between_own_lands_once_and_does_not_ask_for_a_single_land() {
    for responses in [false, true] {
        for two in [false, true] {
            let mut g = tbl(responses);
            let l = lands(&mut g, P0, "Forest", 1, true)[0];
            let second = two.then(|| lands(&mut g, P0, "Plains", 1, true)[0]);
            lands(&mut g, P1, "Island", 1, false);
            let h = person(&mut g, |r| pick_name(r, "Plains"));
            perm(&mut g, P0, PANTHER);
            let qs: Vec<_> = h.asked().into_iter().filter(|r| r.prompt.contains("which land")).collect();
            assert_eq!(qs.len(), usize::from(two));
            if let Some(p) = second {
                assert_eq!((g.perm(l).plus, g.perm(p).plus), (0, 1));
                assert_eq!(qs[0].choices.len(), 2);
            } else {
                assert_eq!(g.perm(l).plus, 1);
            }
        }
    }
}

#[test]
fn session_cancel_during_target_selection_spends_nothing_and_moves_nothing() {
    let (mut g, src, l, t) = fixture(3);
    person(&mut g, |_| Answer::Cancel);
    pool(&mut g, P0, &[('C', 3)]);
    let opt = options(&mut g, src, Some(false)).remove(0);
    assert!(matches!(run(&mut g, &opt), Err(Stop::Cancelled)));
    assert_eq!((g.perm(l).plus, g.perm(t).plus, g.player(P0).pool.total()), (3, 0, 3));
}

#[test]
fn a_second_legend_still_contributes_both_of_its_entry_triggers() {
    for responses in [false, true] {
        let mut g = tbl(responses);
        lands(&mut g, P0, "Forest", 1, false);
        perm(&mut g, P0, PANTHER);
        perm(&mut g, P0, PANTHER);
        life::check_state(&mut g).unwrap();
        flush_triggers(&mut g).unwrap();
        assert_eq!(on_lands(&g), 3, "one first entry; both copies see the second entry");
        assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).name == PANTHER).count(), 1);
    }
}

#[test]
fn token_copy_legend_and_blink_keep_entry_triggers_and_card_inventory() {
    let mut g = tbl(false);
    lands(&mut g, P0, "Forest", 1, false);
    let src = perm(&mut g, P0, PANTHER);
    let before = inventory(&g);
    zones::token_copy_of(&mut g, P0, src, &[]).unwrap();
    life::check_state(&mut g).unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(on_lands(&g), 3);
    assert_eq!(inventory(&g), before);
    let survivor = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).on_bf && !g.perm(m).token).unwrap();
    let new = sim_core::impls::t2::blink(&mut g, P0, survivor).unwrap().unwrap();
    assert_ne!(survivor, new);
    assert_eq!(on_lands(&g), 4);
    assert_eq!(inventory(&g), before);
}

#[test]
fn identical_position_sequences_have_identical_hash_and_rng() {
    let mut hashes = vec![];
    for _ in 0..2 {
        let (mut g, src, l, t) = fixture(3);
        make_tokens(&mut g, P0, Tokens::new(3, 1)).unwrap();
        mine_resolve(&mut g, src, P0, l, t).unwrap();
        hashes.push((game_hash(&g), g.rng.clone()));
    }
    assert_eq!(hashes[0], hashes[1]);
}

#[test]
fn no_panther_hook_options_match_a_registry_without_the_new_registration() {
    use sim_core::ai::brain::{Situation, hook_options};
    let mut current = tbl(false);
    lands(&mut current, P0, "Forest", 4, false);
    perm(&mut current, P0, "Elvish Mystic");
    let mut reference = current.clone();
    let mut reg = sim_core::impls::registry(&current.db).unwrap();
    *reg.card(&current.db, PANTHER).unwrap() = Default::default();
    reference.registry = Arc::new(reg);
    // The parent has other engine changes. This isolates the new registration;
    // it makes no whole-game or exact-parent equivalence claim and runs no sims.
    for active in [P0, P1] {
        current.active = Some(active);
        reference.active = Some(active);
        for post in [Some(false), Some(true), None] {
            let s = Situation::new(&current, P0);
            let r = Situation::new(&reference, P0);
            let a = hook_options(&mut current, P0, &s, post).unwrap();
            let b = hook_options(&mut reference, P0, &r, post).unwrap();
            let signature = |v: &[Opt]| v.iter().map(|o| (o.label.clone(), o.utility.to_bits())).collect::<Vec<_>>();
            assert_eq!(signature(&a), signature(&b));
            assert_eq!(current.rng, reference.rng);
            assert_eq!(game_hash(&current), game_hash(&reference));
        }
    }
}

#[test]
fn enters_inventory_matches_the_actual_dispatcher_classes() {
    let g = tbl(false);
    let imp = g.registry.get(card(&g, PANTHER)).unwrap();
    let inventory = include_str!("enters_inventory.txt");
    for e in [Event::Etb, Event::TokensEnter] {
        let row = format!("{PANTHER} | {e:?} | T");
        assert!(inventory.lines().any(|l| l.starts_with(&row)), "{row}");
        assert!(enter_hook_is_trigger(imp, e));
    }
    assert!(imp.is_enter_queues(Event::TokensEnter));
}
