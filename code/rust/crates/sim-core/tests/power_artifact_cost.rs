//! Power Artifact's {2} reduction in the payments (Unit 2): "Enchanted artifact's activated abilities cost {2} less to
//! activate. This effect can't reduce the mana in that cost to less than one mana." Every path that pays an activated
//! ability of an artifact (a person's and the AI's, the compiled abilities, the hand-coded ones of the Karn deck, equip,
//! the Keys and Thran Weaponry) charges `t45_urza_yawgmoth::act_cost` for the permanent that activates, and its offer
//! (the dry run) agrees with its payment.
//!
//! Each test says in its first comment line what kind it is:
//! - BUG-REPRODUCING: fails on the parent commit (the Unit 1 tip, 377ae934: the Aura exists, no payment reads it);
//! - PRESERVATION: passes on both, and pins what must not change (no Power Artifact: every cost is as it was).
//!
//! How the first kind were shown to fail is in the handoff (`/tmp/handoff/pa-u2.md`).

mod play_common;
use play_common::*;
use sim_core::ai::brain::Situation;
use sim_core::dsl;
use sim_core::dsl::model::Cost;
use sim_core::engine::values::epow;
use sim_core::engine::zones;
use sim_core::hooks::{Action, Opt};
use sim_core::human::{human::abilities_of, legal};
use sim_core::impls::t45_urza_yawgmoth::{act_cost, artifact_cost};
use sim_core::impls::{cloud, power_artifact};
use sim_core::state::{DataKey, Step, Val};
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<String>>>;

const TYMNA: &str = "tymna_thrasios_retired";
const KARN: &str = "jin_gitaxias_retired";

fn table_of(key: &str) -> Game {
    let mut g = table(&[key, "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn pa_table() -> Game {
    table_of(TYMNA)
}

/// seat 0 as a person: the first priority is `first` (an action), later priorities pass; every other request goes to
/// `f` (None: the first choice). Everything asked is recorded as "kind: prompt [choices]".
fn person(g: &mut Game, first: Option<Value>, f: impl Fn(&Request) -> Option<Answer> + Send + 'static) -> Log {
    let log: Log = Arc::new(Mutex::new(vec![]));
    let l2 = log.clone();
    let first = Mutex::new(first);
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(move |r: &Request| {
            l2.lock().unwrap().push(format!("{}: {} {:?}", r.kind, r.prompt, r.choices));
            if r.kind == "priority" {
                return match first.lock().unwrap().take() {
                    Some(a) => Answer::Action(a),
                    None => Answer::Action(json!({"do": "pass"})),
                };
            }
            if let Some(a) = f(r) {
                return a;
            }
            if r.kind == "attack" || r.kind == "block" { Answer::Picks(vec![]) } else { Answer::Pick(0) }
        })),
    );
    log
}

fn run(g: &mut Game) {
    let _ = sim_core::human::human::human_main(g, P0, false);
}

fn text(r: &Request, word: &str) -> Answer {
    Answer::Pick(
        r.choices.iter().position(|c| c.contains(word)).unwrap_or_else(|| panic!("no {word:?} in {:?}", r.choices)),
    )
}

fn dump(log: &Log) -> String {
    log.lock().unwrap().join("\n")
}

/// the person uses permanent m (the ability whose label contains `word`), then answers by `f`
fn use_it(g: &mut Game, m: PermId, word: &'static str, f: impl Fn(&Request) -> Option<Answer> + Send + 'static) -> Log {
    let first = json!({"do": "use", "perm": g.player(P0).perms.iter().position(|&x| x == m).unwrap()});
    let log =
        person(g, Some(first), move |r| if r.prompt.ends_with("which ability?") { Some(text(r, word)) } else { f(r) });
    run(g);
    log
}

/// a Power Artifact put onto the battlefield on `host`, attached
fn aura_on(g: &mut Game, p: PlayerId, host: PermId) -> PermId {
    g.attach_to = Some(host);
    let a = perm(g, p, "Power Artifact");
    g.attach_to = None;
    g.perm_mut(a).attached = Some(host);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    a
}

fn ballista(g: &mut Game, p: PlayerId, x: i32) -> PermId {
    g.last_x = x;
    let c = take(g, p, "Walking Ballista");
    let how = zones::Enter { sick: false, was_cast: true, ..Default::default() };
    let b = zones::enter(g, p, c, how).unwrap();
    assert!(g.perm(b).on_bf, "the Ballista entered with counters");
    b
}

fn tapped_lands(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&l| g.perm(l).tapped).count()
}

/// run an option the way the AI would
fn run_opt(g: &mut Game, o: Opt, p: PlayerId) -> bool {
    match o.act.expect("an action") {
        Action::Plan { f, arg } => f(g, p, arg).unwrap(),
        Action::Ability { src, f, arg } => f(g, src, p, arg).unwrap(),
        Action::Dsl { src, idx } => dsl::activate(g, p, src, idx).unwrap(),
        other => panic!("unexpected action {other:?}"),
    }
}

/// the option slot of a battlefield card's code
fn options_of(g: &mut Game, m: PermId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let c = g.perm(m).cd.unwrap();
    let f = g.registry.get(c).and_then(|i| i.options).expect("options");
    f(g, m, p, post).unwrap()
}

fn labels(g: &mut Game, m: PermId) -> Vec<String> {
    abilities_of(g, P0, m).unwrap().into_iter().map(|a| a.0).collect()
}

/// for each number of lands from 0 to `max`: the AI's option is offered exactly when `cost` lands pay for it, and
/// running it spends exactly `cost` of them (the offer and the payment agree)
fn agree(
    cost: usize,
    max: usize,
    make: impl Fn(usize) -> (Game, PermId),
    offer: impl Fn(&mut Game, PermId) -> Vec<Opt>,
) {
    agree_from(cost, cost, max, make, offer)
}

/// `agree` for an AI that wants `offered_from` lands before it offers an option that costs `cost`
fn agree_from(
    offered_from: usize,
    cost: usize,
    max: usize,
    make: impl Fn(usize) -> (Game, PermId),
    offer: impl Fn(&mut Game, PermId) -> Vec<Opt>,
) {
    for n in 0..=max {
        let (mut g, m) = make(n);
        let o = offer(&mut g, m);
        assert_eq!(!o.is_empty(), n >= offered_from, "{n} lands, offered from {offered_from}: offered {}", o.len());
        if let Some(o) = o.into_iter().next() {
            assert!(run_opt(&mut g, o, P0), "{n} lands: the offered option runs");
            assert_eq!(tapped_lands(&g, P0), cost, "{n} lands: exactly the cost is paid");
        }
    }
}

// ======================================================== 1. the arithmetic
#[test]
fn act_cost_table_for_generic_0_to_5_with_auras_and_gadgeteer() {
    // PRESERVATION: Unit 1's helper already has this arithmetic (the parent passes)
    for (auras, gadgeteers, plain, with_colour) in [
        (0, 0, [0, 1, 2, 3, 4, 5], [0, 1, 2, 3, 4, 5]),
        (0, 1, [0, 1, 1, 2, 3, 4], [0, 0, 1, 2, 3, 4]),
        (1, 0, [0, 1, 1, 1, 2, 3], [0, 0, 0, 1, 2, 3]), // {1}{G} costs {G}: the generic part is 0
        (2, 0, [0, 1, 1, 1, 1, 1], [0, 0, 0, 0, 0, 1]), // two Auras, one floor: never under {1}
        (1, 1, [0, 1, 1, 1, 1, 2], [0, 0, 0, 0, 1, 2]), // Gadgeteer and the Aura: {3} off, one floor
    ] {
        let mut g = pa_table();
        let basalt = perm(&mut g, P0, "Basalt Monolith");
        for _ in 0..auras {
            aura_on(&mut g, P0, basalt);
        }
        for _ in 0..gadgeteers {
            perm(&mut g, P0, "Forensic Gadgeteer");
        }
        for generic in 0..=5u32 {
            assert_eq!(
                act_cost(&g, P0, basalt, generic, 0),
                plain[generic as usize],
                "{auras} Aura(s), {gadgeteers} Gadgeteer(s), generic {generic}"
            );
            assert_eq!(
                act_cost(&g, P0, basalt, generic, 1),
                with_colour[generic as usize],
                "{auras} Aura(s), {gadgeteers} Gadgeteer(s), generic {generic} with a coloured symbol"
            );
        }
    }
}

#[test]
fn the_dsl_never_reduces_an_x_cost_a_hybrid_or_phyrexian_one_and_reduces_the_plain_ones() {
    // BUG-REPRODUCING (only for the plain costs: `ability_mana` does not exist on the parent, which does not compile it)
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    aura_on(&mut g, P0, basalt);
    let c = |mana: &str, x: Option<u32>| Cost { mana: Some(mana.to_string()), x, ..Cost::default() };
    let pay = |g: &Game, cost: &Cost| dsl::ability_mana(g, P0, basalt, cost);
    assert_eq!(pay(&g, &c("3", None)), (1, String::new()), "{{3}} costs {{1}}");
    assert_eq!(pay(&g, &c("4", None)), (2, String::new()));
    assert_eq!(pay(&g, &c("1", None)), (1, String::new()), "{{1}} stays {{1}}");
    assert_eq!(pay(&g, &c("1G", None)), (0, "G".to_string()), "{{1}}{{G}} costs {{G}}");
    assert_eq!(pay(&g, &c("3G", None)), (1, "G".to_string()));
    assert_eq!(pay(&g, &c("G", None)), (0, "G".to_string()), "no generic part: nothing to reduce");
    // an {X} cost is left alone: the X is chosen first, and paying less must not lower it
    assert_eq!(pay(&g, &c("3", Some(1))), (3, String::new()));
    assert_eq!(pay(&g, &c("2G", Some(2))), (2, "G".to_string()));
    // a coloured symbol that is not a plain colour (hybrid, Phyrexian, snow): the Aura reduces nothing and none is free
    for pips in ["W/U", "P", "G/P", "S"] {
        let cost = c(&format!("2{pips}"), None);
        assert_eq!(pay(&g, &cost), (2, pips.to_string()), "2{pips}: not reduced by the Aura");
    }
    // with a Forensic Gadgeteer too, such a cost gets Gadgeteer's {1} as it always did, and no more
    perm(&mut g, P0, "Forensic Gadgeteer");
    assert_eq!(pay(&g, &c("2P", None)), (1, "P".to_string()));
    assert_eq!(pay(&g, &c("3", None)), (1, String::new()), "{{3}} less {{3}}: one floor");
    assert_eq!(pay(&g, &c("3", Some(1))), (3, String::new()));
}

// ======================================================== 2. the compiled abilities (dsl::pay_ability_cost)
#[test]
fn a_person_untaps_basalt_for_one_with_the_aura_and_not_for_nothing() {
    // BUG-REPRODUCING: the compiled untap costs {3} on the parent
    for (n, ok) in [(0, false), (1, true)] {
        let mut g = pa_table();
        let basalt = perm(&mut g, P0, "Basalt Monolith");
        g.perm_mut(basalt).tapped = true;
        aura_on(&mut g, P0, basalt);
        person(&mut g, None, |_| None);
        pool(&mut g, P0, &[('C', n)]);
        assert_eq!(dsl::activate(&mut g, P0, basalt, 0).unwrap(), ok, "{n} mana");
        assert_eq!(g.perm(basalt).tapped, !ok);
        assert_eq!(pool_total(&g, P0), 0);
    }
}

#[test]
fn the_ai_untaps_basalt_for_one_and_its_offer_agrees_with_the_payment() {
    // BUG-REPRODUCING: offered and paid at {3} on the parent. Every number of lands: offered exactly when paid, and spent
    // exactly its cost (an Aura: 1; none: 3, which is PRESERVATION)
    for (aura, cost) in [(true, 1), (false, 3)] {
        agree(
            cost,
            4,
            |n| {
                let mut g = pa_table();
                let basalt = perm(&mut g, P0, "Basalt Monolith");
                g.perm_mut(basalt).tapped = true;
                if aura {
                    aura_on(&mut g, P0, basalt);
                }
                lands(&mut g, P0, "Island", n, false);
                (g, basalt)
            },
            |g, basalt| {
                let listed = dsl::ability_options(g, P0, true).unwrap();
                let o: Vec<Opt> = listed.into_iter().filter(|o| o.label.contains("Basalt Monolith")).collect();
                // the activation is the same one the option runs
                if o.is_empty() {
                    assert!(!dsl::activate(g, P0, basalt, 0).unwrap(), "not offered: not payable");
                    return vec![];
                }
                o
            },
        );
    }
}

#[test]
fn the_labels_show_the_cost_after_the_aura_and_are_the_printed_ones_without_it() {
    // BUG-REPRODUCING (the Aura's label; the others are PRESERVATION, Gadgeteer's discount is paid and not shown)
    let mut g = pa_table();
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    let ls = labels(&mut g, basalt);
    assert!(ls.iter().any(|l| l == "{3}: untap"), "{ls:?}");
    perm(&mut g, P0, "Forensic Gadgeteer");
    let ls = labels(&mut g, basalt);
    assert!(ls.iter().any(|l| l == "{3}: untap"), "Gadgeteer alone: the label is as it always was: {ls:?}");
    aura_on(&mut g, P0, basalt);
    let ls = labels(&mut g, basalt);
    assert!(ls.iter().any(|l| l == "{1}: untap (reduced by Power Artifact)"), "{ls:?}");
}

#[test]
fn staffs_five_abilities_cost_one_one_one_two_three_with_the_aura() {
    // BUG-REPRODUCING: {1}, {2}, {3}, {4}, {5} on the parent (`ability_mana_text` is new; the numbers are the claim)
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    let costs = |g: &Game| (0..5).map(|i| dsl::ability_mana_text(g, P0, staff, i).unwrap()).collect::<Vec<_>>();
    assert_eq!(costs(&g), ["{1}", "{2}", "{3}", "{4}", "{5}"]);
    aura_on(&mut g, P0, staff);
    assert_eq!(costs(&g), ["{1}", "{1}", "{1}", "{2}", "{3}"], "untap stays {{1}}: never under one mana");
    // a second Aura: one floor
    aura_on(&mut g, P0, staff);
    assert_eq!(costs(&g), ["{1}", "{1}", "{1}", "{1}", "{1}"]);
    // Gadgeteer and one Aura: {3} off, one floor
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    aura_on(&mut g, P0, staff);
    perm(&mut g, P0, "Forensic Gadgeteer");
    assert_eq!(costs(&g), ["{1}", "{1}", "{1}", "{1}", "{2}"]);
}

#[test]
fn the_staffs_draw_costs_three_to_pay_and_two_is_refused() {
    // BUG-REPRODUCING: {5} on the parent
    for (n, ok) in [(2, false), (3, true)] {
        let mut g = pa_table();
        let staff = perm(&mut g, P0, "Staff of Domination");
        aura_on(&mut g, P0, staff);
        person(&mut g, None, |_| None);
        pool(&mut g, P0, &[('C', n)]);
        let lib = g.player(P0).library.len();
        let hand = g.player(P0).hand.len();
        assert_eq!(dsl::activate(&mut g, P0, staff, 4).unwrap(), ok, "{n} mana");
        assert_eq!(g.player(P0).library.len(), if ok { lib - 1 } else { lib });
        assert_eq!(g.player(P0).hand.len(), if ok { hand + 1 } else { hand });
        assert_eq!(pool_total(&g, P0), if ok { 0 } else { n });
    }
}

// ======================================================== 3. staff_draw: the real "draw N" action
fn staff_run(g: &mut Game, staff: PermId, mana: u32, draws: &'static str) -> (Log, usize) {
    pool(g, P0, &[('C', mana)]);
    let hand = g.player(P0).hand.len();
    let log = use_it(g, staff, "draw N cards", move |r| {
        r.prompt.starts_with("Staff of Domination: draw how many").then(|| text(r, draws))
    });
    let drew = g.player(P0).hand.len() - hand;
    (log, drew)
}

#[test]
fn the_draw_n_action_with_the_aura_draws_two_cards_for_seven_mana() {
    // BUG-REPRODUCING: on the parent seven mana draws one card ({5}, then {1} and {5} again)
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    aura_on(&mut g, P0, staff);
    let (log, drew) = staff_run(&mut g, staff, 7, "draw 2 cards");
    let q = dump(&log);
    assert_eq!(drew, 2, "{q}");
    assert_eq!(pool_total(&g, P0), 0, "{{3}} + {{1}} + {{3}}: {q}");
    assert!(q.contains("({1} untap, then {3}, {T} each time)"), "the prompt names the costs now: {q}");
    // one mana short of the second draw: only one card
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    aura_on(&mut g, P0, staff);
    let (_, drew) = staff_run(&mut g, staff, 6, "draw 2 cards");
    assert_eq!(drew, 1);
    assert_eq!(pool_total(&g, P0), 2, "the draw ({{3}}) and the untap ({{1}}) were paid, the second draw was not");
}

#[test]
fn the_draw_n_action_with_gadgeteer_alone_is_found_and_costs_four() {
    // BUG-REPRODUCING for the prompt only (it hard-coded {5} on the parent); the draws and the pool are PRESERVATION:
    // a Forensic Gadgeteer already reduces the compiled abilities, and the lookup must still find the two abilities
    // (it found them by label text before this unit, by their structure now)
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    perm(&mut g, P0, "Forensic Gadgeteer");
    let (log, drew) = staff_run(&mut g, staff, 9, "draw 2 cards");
    let q = dump(&log);
    assert_eq!(drew, 2, "{{4}} + {{1}} + {{4}}: {q}");
    assert_eq!(pool_total(&g, P0), 0, "{q}");
    assert!(q.contains("({1} untap, then {4}, {T} each time)"), "{q}");
}

#[test]
fn the_draw_n_action_with_the_aura_and_gadgeteer_uses_one_floor() {
    // BUG-REPRODUCING: {2} + {1} + {2} = 5 mana (the untap is {1} however many reductions)
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    aura_on(&mut g, P0, staff);
    perm(&mut g, P0, "Forensic Gadgeteer");
    let (log, drew) = staff_run(&mut g, staff, 5, "draw 2 cards");
    assert_eq!(drew, 2, "{}", dump(&log));
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn the_draw_n_action_with_no_aura_is_what_it_was() {
    // PRESERVATION: {5}, {1}, {5} for two cards; the label and the prompt are the printed ones
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    let ls = labels(&mut g, staff);
    assert!(
        ls.iter().any(|l| l == "draw N cards: untap for {1}, draw for {5} and tapping it, again and again"),
        "{ls:?}"
    );
    let (log, drew) = staff_run(&mut g, staff, 11, "draw 2 cards");
    let q = dump(&log);
    assert_eq!(drew, 2, "{q}");
    assert_eq!(pool_total(&g, P0), 0);
    assert!(q.contains("Staff of Domination: draw how many cards ({1} untap, then {5}, {T} each time)?"), "{q}");
}

#[test]
fn the_staff_label_shows_the_reduced_costs() {
    // BUG-REPRODUCING: the label hard-coded {5}
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    aura_on(&mut g, P0, staff);
    let ls = labels(&mut g, staff);
    assert!(
        ls.iter().any(|l| l == "draw N cards: untap for {1}, draw for {3} and tapping it, again and again"),
        "{ls:?}"
    );
}

// ======================================================== 4. whose Aura, whose Gadgeteer, which permanent
#[test]
fn the_reduction_follows_the_permanent_a_copy_is_its_own_and_an_opponents_aura_counts() {
    // BUG-REPRODUCING: no reduction on the parent
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    let draw = |g: &Game, p: PlayerId, m: PermId| dsl::ability_mana_text(g, p, m, 4).unwrap();
    // an opponent's Aura on the player's artifact reduces it for the player
    aura_on(&mut g, P1, staff);
    assert_eq!(draw(&g, P0, staff), "{3}");
    // and not the player's other Staff, nor a copy of this one (its own permanent: no name-based shortcut)
    let other = perm(&mut g, P0, "Staff of Domination");
    assert_eq!(draw(&g, P0, other), "{5}");
    let sc = g.perm(staff).cd.unwrap();
    let copy = zones::enter_token_copy(&mut g, P0, sc).unwrap().expect("a token copy");
    assert_eq!(draw(&g, P0, copy), "{5}", "the copy has no Aura");
    aura_on(&mut g, P0, copy);
    assert_eq!(draw(&g, P0, copy), "{3}");
    assert_eq!(draw(&g, P0, other), "{5}");
    // the player's Aura on the opponent's artifact reduces the opponent's, not the player's own
    let theirs = perm(&mut g, P1, "Staff of Domination");
    aura_on(&mut g, P0, theirs);
    assert_eq!(draw(&g, P1, theirs), "{3}");
}

#[test]
fn a_host_that_changes_controller_stacks_the_new_controllers_gadgeteer_and_not_the_auras() {
    // BUG-REPRODUCING: {5} for both on the parent
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    let a = aura_on(&mut g, P0, staff);
    perm(&mut g, P0, "Forensic Gadgeteer"); // the Aura's controller's
    let draw = |g: &Game, p: PlayerId| dsl::ability_mana_text(g, p, staff, 4).unwrap();
    assert_eq!(draw(&g, P0), "{2}");
    assert!(sim_core::engine::control::gain_control(&mut g, P1, staff, sim_core::engine::control::Duration::Permanent));
    assert_eq!(g.perm(a).attached, Some(staff), "the Aura stays on it");
    assert_eq!(g.perm(a).owner, P0, "and stays under its own controller");
    assert_eq!(draw(&g, P1), "{3}", "the Aura reduces it for its new controller: Gadgeteer is P0's, so no more");
    perm(&mut g, P1, "Forensic Gadgeteer");
    assert_eq!(draw(&g, P1), "{2}", "the new controller's Gadgeteer stacks");
}

#[test]
fn the_reduction_ends_at_once_when_the_aura_leaves_or_phases_out() {
    // BUG-REPRODUCING: there is no reduction to end on the parent
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    let a = aura_on(&mut g, P0, staff);
    let draw = |g: &Game| dsl::ability_mana_text(g, P0, staff, 4).unwrap();
    assert_eq!(draw(&g), "{3}");
    g.perm_mut(a).phased = true;
    assert_eq!(draw(&g), "{5}", "phased out");
    g.perm_mut(a).phased = false;
    assert_eq!(draw(&g), "{3}", "phased in");
    g.perm_mut(a).neutered = true;
    assert_eq!(draw(&g), "{5}", "its abilities are gone (Tishana's Tidebinder)");
    g.perm_mut(a).neutered = false;
    zones::die(&mut g, a, "destroy").unwrap();
    assert_eq!(draw(&g), "{5}", "destroyed");
}

#[test]
fn marvin_pays_for_a_borrowed_ability_from_marvin_not_from_the_donor() {
    // BUG-REPRODUCING: Marvin pays the printed {3} for Emiel's blink on the parent, Aura or not
    let mut g = pa_table();
    let marvin = perm(&mut g, P0, sim_core::impls::newcards_b::MARVIN);
    perm(&mut g, P0, "Emiel the Blessed"); // a creature with "{3}: blink"
    let from = card(&g, "Emiel the Blessed");
    let idx = dsl::borrowed_abilities(&g, P0, marvin).iter().find(|x| x.0 == from).expect("it borrows Emiel's").1;
    lands(&mut g, P0, "Island", 3, false);
    // an Aura on Marvin: {3} becomes {1}
    aura_on(&mut g, P0, marvin);
    assert!(dsl::activate_borrowed(&mut g, P0, marvin, from, idx).unwrap());
    assert_eq!(tapped_lands(&g, P0), 1, "Marvin's own Aura reduces the ability he pays for");
    // an Aura on some other artifact does not: Marvin pays {3}
    let mut g = pa_table();
    let marvin = perm(&mut g, P0, sim_core::impls::newcards_b::MARVIN);
    perm(&mut g, P0, "Emiel the Blessed");
    let other = perm(&mut g, P0, "Basalt Monolith");
    g.perm_mut(other).tapped = true; // (an untapped Monolith would pay the {3} itself)
    aura_on(&mut g, P0, other);
    lands(&mut g, P0, "Island", 2, false);
    let idx = dsl::borrowed_abilities(&g, P0, marvin).iter().find(|x| x.0 == from).unwrap().1;
    assert!(!dsl::activate_borrowed(&mut g, P0, marvin, from, idx).unwrap(), "two Islands do not pay {{3}}");
    assert_eq!(tapped_lands(&g, P0), 0, "nothing spent");
}

// ======================================================== 5. the hand-coded person payments (human/karn.rs)
#[test]
fn a_person_untaps_grim_monolith_for_two_with_the_aura() {
    // BUG-REPRODUCING: {4} on the parent. The offer and the payment agree: one short is refused and spends nothing
    for (n, ok) in [(1, false), (2, true)] {
        let mut g = table_of(KARN);
        let grim = perm(&mut g, P0, "Grim Monolith");
        g.perm_mut(grim).tapped = true;
        aura_on(&mut g, P0, grim);
        pool(&mut g, P0, &[('C', n)]);
        let ls = labels(&mut g, grim);
        assert!(ls.iter().any(|l| l == "{2}: untap Grim Monolith (reduced by Power Artifact)"), "{ls:?}");
        use_it(&mut g, grim, "untap Grim Monolith", |_| None);
        assert_eq!(g.perm(grim).tapped, !ok, "{n} mana");
        assert_eq!(pool_total(&g, P0), if ok { 0 } else { n });
    }
}

#[test]
fn grim_monolith_with_no_aura_still_costs_four() {
    // PRESERVATION
    let mut g = table_of(KARN);
    let grim = perm(&mut g, P0, "Grim Monolith");
    g.perm_mut(grim).tapped = true;
    pool(&mut g, P0, &[('C', 3)]);
    let ls = labels(&mut g, grim);
    assert!(ls.iter().any(|l| l == "{4}: untap Grim Monolith"), "{ls:?}");
    use_it(&mut g, grim, "untap Grim Monolith", |_| None);
    assert!(g.perm(grim).tapped);
    assert_eq!(pool_total(&g, P0), 3);
}

#[test]
fn the_shortcut_and_hand_play_charge_the_same_start_cost() {
    // BUG-REPRODUCING (the person's hand play on the parent costs {3} and {4}, the shortcut {1} and {2}): Unit 1's
    // practice gap. The loop's start cost is what the untap by hand costs, for Basalt (compiled) and Grim (hand-coded)
    let mut g = table_of(KARN);
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    let grim = perm(&mut g, P0, "Grim Monolith");
    let pa_b = aura_on(&mut g, P0, basalt);
    let pa_g = aura_on(&mut g, P0, grim);
    g.perm_mut(basalt).tapped = true;
    g.perm_mut(grim).tapped = true;
    assert_eq!(power_artifact::loop_valid(&g, P0, pa_b, basalt), Some(1));
    assert_eq!(power_artifact::loop_valid(&g, P0, pa_g, grim), Some(2));
    let by_hand_basalt = dsl::ability_mana_text(&g, P0, basalt, 0).unwrap();
    assert_eq!(by_hand_basalt, "{1}");
    assert_eq!(act_cost(&g, P0, grim, 4, 0), 2);
    // and the hand-coded Grim really charges it (the test above pays {2})
}

#[test]
fn a_person_grows_ballista_for_two_with_the_aura_and_the_ping_stays_free() {
    // BUG-REPRODUCING for the counter ({4} on the parent); the ping is PRESERVATION (0 mana, the counter is the cost)
    let mut g = pa_table();
    let b = ballista(&mut g, P0, 4);
    aura_on(&mut g, P0, b);
    let plus = g.perm(b).plus;
    pool(&mut g, P0, &[('C', 2)]);
    let ls = labels(&mut g, b);
    assert!(
        ls.iter().any(|l| l == "{2}: put a +1/+1 counter on Walking Ballista (reduced by Power Artifact)"),
        "{ls:?}"
    );
    use_it(&mut g, b, "put a +1/+1 counter", |_| None);
    assert_eq!(g.perm(b).plus, plus + 1);
    assert_eq!(pool_total(&g, P0), 0);
    // the ping: no mana, one counter
    let before = g.perm(b).plus;
    use_it(&mut g, b, "remove a +1/+1 counter", |_| None);
    assert_eq!(g.perm(b).plus, before - 1);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn a_ballista_with_no_aura_still_costs_four_and_a_one_short_pool_is_refused() {
    // PRESERVATION
    let mut g = pa_table();
    let b = ballista(&mut g, P0, 4);
    let plus = g.perm(b).plus;
    pool(&mut g, P0, &[('C', 3)]);
    use_it(&mut g, b, "put a +1/+1 counter", |_| None);
    assert_eq!(g.perm(b).plus, plus);
    assert_eq!(pool_total(&g, P0), 3);
}

#[test]
fn a_person_cracks_expedition_map_for_one_with_the_aura() {
    // BUG-REPRODUCING: {2} on the parent
    for (n, ok) in [(0, false), (1, true)] {
        let mut g = pa_table();
        let map = perm(&mut g, P0, "Expedition Map");
        aura_on(&mut g, P0, map);
        pool(&mut g, P0, &[('C', n)]);
        use_it(&mut g, map, "search your library for a land", |_| None);
        assert_eq!(g.perm(map).on_bf, !ok, "{n} mana");
        assert_eq!(pool_total(&g, P0), 0);
    }
}

#[test]
fn a_person_returns_batterskull_for_one_with_the_aura_and_pays_once() {
    // BUG-REPRODUCING: {3} on the parent. The check is in karn.rs and the payment in `skull_go` (the AI's too): once
    let mut g = table_of(KARN);
    let skull = perm(&mut g, P0, "Batterskull");
    aura_on(&mut g, P0, skull);
    pool(&mut g, P0, &[('C', 2)]);
    use_it(&mut g, skull, "return Batterskull", |_| None);
    assert!(g.player(P0).hand.contains(&card(&g, "Batterskull")), "it came back");
    assert_eq!(pool_total(&g, P0), 1, "{{1}} was paid, not {{2}} (not charged twice)");
}

#[test]
fn a_person_destroys_with_unstable_obelisk_for_five_with_the_aura() {
    // BUG-REPRODUCING: {7} on the parent
    for (n, ok) in [(4, false), (5, true)] {
        let mut g = table_of(KARN);
        let ob = perm(&mut g, P0, "Unstable Obelisk");
        aura_on(&mut g, P0, ob);
        perm(&mut g, P1, "Sol Ring");
        pool(&mut g, P0, &[('C', n)]);
        use_it(&mut g, ob, "destroy target permanent", |_| None);
        assert_eq!(g.perm(ob).on_bf, !ok, "{n} mana");
        assert_eq!(pool_total(&g, P0), if ok { 0 } else { n });
    }
}

#[test]
fn a_person_pumps_steel_hellkite_for_one_with_the_aura() {
    // BUG-REPRODUCING: {2} on the parent (and none of Gadgeteer's discount: that is part of this unit, see the handoff)
    let mut g = table_of(KARN);
    let h = perm(&mut g, P0, "Steel Hellkite");
    aura_on(&mut g, P0, h);
    pool(&mut g, P0, &[('C', 1)]);
    use_it(&mut g, h, "gets +1/+0", |_| None);
    assert_eq!(g.perm(h).eot_pt.0, 1);
    assert_eq!(pool_total(&g, P0), 0);
}

#[test]
fn a_gadgeteer_now_discounts_the_hand_coded_karn_paths_too() {
    // BUG-REPRODUCING (a correction this unit makes on purpose: these person paths charged the printed cost under a
    // Forensic Gadgeteer; no deck that seats a person with them plays one): Grim {4} -> {3}
    let mut g = table_of(KARN);
    perm(&mut g, P0, "Forensic Gadgeteer");
    let grim = perm(&mut g, P0, "Grim Monolith");
    g.perm_mut(grim).tapped = true;
    pool(&mut g, P0, &[('C', 3)]);
    use_it(&mut g, grim, "untap Grim Monolith", |_| None);
    assert!(!g.perm(grim).tapped);
    assert_eq!(pool_total(&g, P0), 0);
}

// ======================================================== 6. the AI's hand-coded payments
#[test]
fn the_ais_grim_untap_offer_and_payment_both_use_the_aura() {
    // BUG-REPRODUCING: offered and paid at {4} on the parent
    for (aura, cost) in [(true, 2), (false, 4)] {
        agree(
            cost,
            5,
            |n| {
                let mut g = table_of(KARN);
                let grim = perm(&mut g, P0, "Grim Monolith");
                g.perm_mut(grim).tapped = true;
                if aura {
                    aura_on(&mut g, P0, grim);
                }
                lands(&mut g, P0, "Island", n, false);
                (g, grim)
            },
            |g, _| sim_core::ai::decks::monolith_untap_options(g, P0),
        );
    }
}

#[test]
fn the_ais_expedition_map_costs_one_with_the_aura() {
    // BUG-REPRODUCING: {2} on the parent
    for (aura, cost) in [(true, 1), (false, 2)] {
        agree(
            cost,
            3,
            |n| {
                let mut g = pa_table();
                let map = perm(&mut g, P0, "Expedition Map");
                if aura {
                    aura_on(&mut g, P0, map);
                }
                lands(&mut g, P0, "Island", n, false);
                let db = g.db.clone();
                g.player_mut(P0).hand.retain(|&c| !db.get(c).land);
                (g, map)
            },
            |g, map| options_of(g, map, P0, Some(false)),
        );
    }
}

#[test]
fn the_ais_retrofitter_untap_costs_one_and_the_servo_one() {
    // BUG-REPRODUCING: untap {3} (offered with five mana: two spare beside it) and Servo {2} on the parent. The
    // threshold moves down with the cost: with the Aura the untap is offered from three mana and costs one
    for (aura, offered_from, cost) in [(true, 3, 1), (false, 5, 3)] {
        agree_from(
            offered_from,
            cost,
            6,
            |n| {
                let mut g = table_of(KARN);
                let f = perm(&mut g, P0, "Retrofitter Foundry");
                g.perm_mut(f).tapped = true;
                if aura {
                    aura_on(&mut g, P0, f);
                }
                lands(&mut g, P0, "Island", n, false);
                (g, f)
            },
            |g, f| options_of(g, f, P0, Some(false)),
        );
    }
    // the Servo: {2} -> {1}
    for (aura, cost) in [(true, 1), (false, 2)] {
        agree(
            cost,
            3,
            |n| {
                let mut g = table_of(KARN);
                let f = perm(&mut g, P0, "Retrofitter Foundry");
                if aura {
                    aura_on(&mut g, P0, f);
                }
                lands(&mut g, P0, "Island", n, false);
                (g, f)
            },
            |g, f| options_of(g, f, P0, Some(false)),
        );
    }
}

#[test]
fn a_person_untaps_retrofitter_foundry_for_one_with_the_aura_through_the_same_option() {
    // BUG-REPRODUCING: on the parent the untap is {3} and listed only with five mana. A person gets the card code's option
    // (the AI's, paid from the pool, and listed under the same spare-mana threshold on the lands): with the Aura, three
    // lands list it and one mana from the pool pays
    let mut g = table_of(KARN);
    let f = perm(&mut g, P0, "Retrofitter Foundry");
    g.perm_mut(f).tapped = true;
    aura_on(&mut g, P0, f);
    lands(&mut g, P0, "Island", 3, false);
    pool(&mut g, P0, &[('C', 1)]);
    person(&mut g, None, |_| None);
    let ls = labels(&mut g, f);
    assert!(ls.iter().any(|l| l.contains("Retrofitter Foundry untap")), "listed with three lands: {ls:?}");
    use_it(&mut g, f, "Retrofitter Foundry untap", |_| None);
    assert!(!g.perm(f).tapped, "untapped");
    assert_eq!(pool_total(&g, P0), 0, "{{1}} paid");
    // without the Aura: three lands do not list it (five), whatever the pool holds, and nothing is spent
    let mut g = table_of(KARN);
    let f = perm(&mut g, P0, "Retrofitter Foundry");
    g.perm_mut(f).tapped = true;
    lands(&mut g, P0, "Island", 3, false);
    pool(&mut g, P0, &[('C', 3)]);
    person(&mut g, None, |_| None);
    assert!(labels(&mut g, f).iter().all(|l| !l.contains("untap")), "not listed with three");
}

#[test]
fn the_ais_batterskull_returns_for_one_with_the_aura_and_the_threshold_moves_with_it() {
    // BUG-REPRODUCING: {3} and eight mana on the parent: with six lands and the Aura it is offered now
    for (aura, cost, from) in [(true, 1, 6), (false, 3, 8)] {
        for n in 0..=9usize {
            let mut g = table_of(KARN);
            let skull = perm(&mut g, P0, "Batterskull");
            g.perm_mut(skull).attached = None; // no Germ carries it: the AI only returns a Batterskull that is idle
            if aura {
                aura_on(&mut g, P0, skull);
            }
            lands(&mut g, P0, "Island", n, false);
            let o = options_of(&mut g, skull, P0, Some(false));
            assert_eq!(!o.is_empty(), n >= from, "{n} lands, aura {aura}");
            if let Some(o) = o.into_iter().next() {
                assert!(run_opt(&mut g, o, P0));
                assert_eq!(tapped_lands(&g, P0), cost, "exactly the cost, once");
                assert!(!g.perm(skull).on_bf, "it was returned to hand");
            }
        }
    }
}

#[test]
fn the_ais_unstable_obelisk_costs_five_with_the_aura() {
    // BUG-REPRODUCING: {7} on the parent. (The Obelisk's own {T}: add {C} counts toward the cost in the offer and in the
    // payment, as it always did: n lands pay for a cost of n + 1, so the lands tapped are one fewer than the cost)
    for (aura, cost) in [(true, 5), (false, 7)] {
        agree_from(
            cost - 1,
            cost - 1,
            8,
            |n| {
                let mut g = table_of(KARN);
                let ob = perm(&mut g, P0, "Unstable Obelisk");
                if aura {
                    aura_on(&mut g, P0, ob);
                }
                perm(&mut g, P1, "Wurmcoil Engine");
                lands(&mut g, P0, "Island", n, false);
                (g, ob)
            },
            |g, ob| options_of(g, ob, P0, Some(false)),
        );
    }
}

#[test]
fn the_ais_quicksilver_amulet_costs_two_and_wants_a_creature_that_costs_three() {
    // BUG-REPRODUCING: {4} on the parent, and a creature that costs three was not worth the activation (it is cast)
    for (aura, cost) in [(true, 2), (false, 4)] {
        agree(
            cost,
            5,
            |n| {
                let mut g = table_of(KARN);
                let am = perm(&mut g, P0, "Quicksilver Amulet");
                if aura {
                    aura_on(&mut g, P0, am);
                }
                g.player_mut(P0).hand.clear();
                hand(&mut g, P0, &["Blightsteel Colossus"]); // twelve mana: stuck in hand, so worth putting in
                lands(&mut g, P0, "Island", n, false);
                g.step = Step::Main2;
                (g, am)
            },
            |g, am| options_of(g, am, P0, Some(true)),
        );
    }
    // the activation-versus-casting comparison: a three-mana creature is "wanted" when the activation costs two
    let mut g = table_of(KARN);
    let am = perm(&mut g, P0, "Quicksilver Amulet");
    aura_on(&mut g, P0, am);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &["Foundry Inspector"]); // {3}: two lands cannot cast it, the Aura'd Amulet's {2} puts it in
    lands(&mut g, P0, "Island", 2, false);
    g.step = Step::Main2;
    assert_eq!(options_of(&mut g, am, P0, Some(true)).len(), 1, "wanted: it costs more than the activation");
    let mut g = table_of(KARN);
    let am = perm(&mut g, P0, "Quicksilver Amulet");
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &["Foundry Inspector"]);
    lands(&mut g, P0, "Island", 4, false);
    g.step = Step::Main2;
    assert!(options_of(&mut g, am, P0, Some(true)).is_empty(), "no Aura: a three-mana creature is cast, not put in");
}

#[test]
fn the_ais_steel_hellkite_pumps_for_one_mana_each_and_its_budget_counts_it() {
    // BUG-REPRODUCING: {2} each, so the lethal budget (mana / 2) is short on the parent
    for aura in [true, false] {
        let mut g = pa_table();
        let h = perm(&mut g, P0, "Steel Hellkite");
        g.perm_mut(h).sick = false;
        if aura {
            aura_on(&mut g, P0, h);
        }
        lands(&mut g, P0, "Island", 2, false);
        let power = epow(&g, h);
        g.player_mut(P1).life = power + 2; // two pumps are lethal
        sim_core::impls::karn_cards::hellkite_pump_lethal(&mut g, P0, &[h], P1, &[], &[]).unwrap();
        if aura {
            assert_eq!(epow(&g, h), power + 2, "two pumps for two mana");
            assert_eq!(tapped_lands(&g, P0), 2);
        } else {
            assert_eq!(epow(&g, h), power, "{{2}} each: two Islands reach one pump, not the two it needs");
            assert_eq!(tapped_lands(&g, P0), 0, "nothing spent on a pump that cannot reach lethal");
        }
    }
}

// ======================================================== 7. equip
#[test]
fn equip_costs_one_less_with_the_aura_on_the_equipment_and_zero_stays_zero() {
    // BUG-REPRODUCING for the Sword and the Cloak ({2} -> {1}); Greaves {0} and Boots {1} are PRESERVATION
    let mut g = table_of(KARN);
    let who = token(&mut g, P0, 2);
    let sword = perm(&mut g, P0, "Sword of Fire and Ice");
    let cloak = perm(&mut g, P0, "Whispersilk Cloak");
    let greaves = perm(&mut g, P0, "Lightning Greaves");
    let boots = perm(&mut g, P0, "Swiftfoot Boots");
    let cost = |g: &Game, e: PermId| legal::equip_cost_to(g, P0, e, who).unwrap();
    assert_eq!([cost(&g, sword), cost(&g, cloak), cost(&g, greaves), cost(&g, boots)], [2, 2, 0, 1]);
    for e in [sword, cloak, greaves, boots] {
        aura_on(&mut g, P0, e);
    }
    assert_eq!([cost(&g, sword), cost(&g, cloak), cost(&g, greaves), cost(&g, boots)], [1, 1, 0, 1]);
    assert_eq!(cloud::equip_cost_full(&g, P0, sword, who, 2), 1);
    // an Equipment with an expensive equip: {5} -> {3}
    assert_eq!(cloud::equip_cost_full(&g, P0, sword, who, 5), 3);
    // the Aura follows the Equipment, not the creature or another Equipment of the same name
    let sword2 = perm(&mut g, P0, "Sword of Fire and Ice");
    assert_eq!(cost(&g, sword2), 2);
}

#[test]
fn the_ais_protection_equipment_pays_one_for_whispersilk_cloak_with_the_aura() {
    // BUG-REPRODUCING: {2} on the parent (the packed raw EQUIP_COST); Greaves {0} stays {0}
    for (aura, cost) in [(true, 1), (false, 2)] {
        agree(
            cost,
            3,
            |n| {
                let mut g = table_of(KARN);
                let cloak = perm(&mut g, P0, "Whispersilk Cloak");
                token(&mut g, P0, 3);
                if aura {
                    aura_on(&mut g, P0, cloak);
                }
                lands(&mut g, P0, "Island", n, false);
                (g, cloak)
            },
            |g, _| {
                let s = Situation::new(g, P0);
                sim_core::ai::pool::special_options(g, P0, &s, Some(false))
                    .unwrap()
                    .into_iter()
                    .filter(|o| o.label.contains("equip Whispersilk Cloak"))
                    .collect()
            },
        );
    }
    // Lightning Greaves: {0} with the Aura, nothing paid
    let mut g = table_of(KARN);
    let greaves = perm(&mut g, P0, "Lightning Greaves");
    token(&mut g, P0, 3);
    aura_on(&mut g, P0, greaves);
    let s = Situation::new(&g, P0);
    let o: Vec<Opt> = sim_core::ai::pool::special_options(&mut g, P0, &s, Some(false))
        .unwrap()
        .into_iter()
        .filter(|o| o.label.contains("equip Lightning Greaves"))
        .collect();
    assert_eq!(o.len(), 1);
    assert!(run_opt(&mut g, o.into_iter().next().unwrap(), P0));
    assert_eq!(tapped_lands(&g, P0), 0);
    assert!(g.perm(greaves).attached.is_some());
}

// ======================================================== 8. the Keys and Thran Weaponry
#[test]
fn key_and_weaponry_costs_follow_the_permanent_voltaic_stays_one() {
    // BUG-REPRODUCING for Weaponry {2} -> {1} and Galvanic {3} -> {1}; Voltaic {1} -> {1} is PRESERVATION
    use sim_core::impls::kr_weaponry::{galvanic_cost, voltaic_cost, weaponry_cost};
    let mut g = table_of(KARN);
    let (w, v, k) =
        (perm(&mut g, P0, "Thran Weaponry"), perm(&mut g, P0, "Voltaic Key"), perm(&mut g, P0, "Galvanic Key"));
    let w2 = perm(&mut g, P0, "Thran Weaponry");
    assert_eq!((weaponry_cost(&g, P0, w), voltaic_cost(&g, P0, v), galvanic_cost(&g, P0, k)), (2, 1, 3));
    for m in [w, v, k] {
        aura_on(&mut g, P0, m);
    }
    assert_eq!((weaponry_cost(&g, P0, w), voltaic_cost(&g, P0, v), galvanic_cost(&g, P0, k)), (1, 1, 1));
    assert_eq!(weaponry_cost(&g, P0, w2), 2, "another Weaponry has no Aura");
}

#[test]
fn a_person_activates_weaponry_and_the_keys_for_the_reduced_cost() {
    // BUG-REPRODUCING for Weaponry and Galvanic; Voltaic is PRESERVATION ({1} either way: one short is refused)
    let mut g = table_of(KARN);
    let w = perm(&mut g, P0, "Thran Weaponry");
    g.perm_mut(w).data.set(sim_core::state::DataKey::Echo, sim_core::state::Val::Player(P0));
    aura_on(&mut g, P0, w);
    pool(&mut g, P0, &[('C', 1)]);
    let ls = labels(&mut g, w);
    assert!(
        ls.iter()
            .any(|l| l.starts_with("{1}, {T}: all creatures get +2/+2") && l.ends_with("(reduced by Power Artifact)")),
        "{ls:?}"
    );
    use_it(&mut g, w, "all creatures get +2/+2", |_| None);
    assert!(g.perm(w).tapped);
    assert_eq!(pool_total(&g, P0), 0);

    let mut g = table_of(KARN);
    let key = perm(&mut g, P0, "Galvanic Key");
    let ring = perm(&mut g, P0, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    aura_on(&mut g, P0, key);
    pool(&mut g, P0, &[('C', 1)]);
    let ls = labels(&mut g, key);
    assert!(ls.iter().any(|l| l.starts_with("{1}, {T}: untap target artifact")), "{ls:?}");
    use_it(&mut g, key, "untap target artifact", |r| {
        r.choices.iter().position(|c| c.contains("Sol Ring")).map(Answer::Pick)
    });
    assert!(g.perm(key).tapped && !g.perm(ring).tapped, "activated for {{1}}, and it untapped the Sol Ring");
    assert_eq!(pool_total(&g, P0), 0);

    for (n, ok) in [(0, false), (1, true)] {
        let mut g = table_of(KARN);
        let key = perm(&mut g, P0, "Voltaic Key");
        let ring = perm(&mut g, P0, "Sol Ring");
        g.perm_mut(ring).tapped = true;
        aura_on(&mut g, P0, key);
        pool(&mut g, P0, &[('C', n)]);
        use_it(&mut g, key, "untap target artifact", |r| {
            r.choices.iter().position(|c| c.contains("Sol Ring")).map(Answer::Pick)
        });
        assert_eq!(g.perm(key).tapped, ok, "Voltaic Key stays {{1}}: {n} mana");
        assert_eq!(!g.perm(ring).tapped, ok);
    }
}

// ======================================================== 9. nothing changes without a Power Artifact
#[test]
fn with_no_aura_anywhere_every_touched_path_costs_what_it_did() {
    // PRESERVATION
    let mut g = table_of(KARN);
    let staff = perm(&mut g, P0, "Staff of Domination");
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    assert_eq!(
        (0..5).map(|i| dsl::ability_mana_text(&g, P0, staff, i).unwrap()).collect::<Vec<_>>(),
        ["{1}", "{2}", "{3}", "{4}", "{5}"]
    );
    assert_eq!(dsl::ability_mana_text(&g, P0, basalt, 0).unwrap(), "{3}");
    for generic in 0..=7 {
        assert_eq!(act_cost(&g, P0, staff, generic, 0), artifact_cost(&g, P0, generic, 0));
        assert_eq!(act_cost(&g, P0, staff, generic, 1), artifact_cost(&g, P0, generic, 1));
    }
    assert_eq!(power_artifact::saved(&g, P0, staff, 5, 0), 0);
    let who = token(&mut g, P0, 2);
    let sword = perm(&mut g, P0, "Sword of Fire and Ice");
    assert_eq!(cloud::equip_cost_full(&g, P0, sword, who, 2), 2);
    // with a Gadgeteer: the old number
    perm(&mut g, P0, "Forensic Gadgeteer");
    assert_eq!(cloud::equip_cost_full(&g, P0, sword, who, 2), 1);
    assert_eq!(dsl::ability_mana_text(&g, P0, staff, 4).unwrap(), "{4}");
}

#[test]
fn a_phased_out_or_unattached_aura_changes_no_payment() {
    // PRESERVATION: an Aura that is not working (phased out) or on another artifact leaves the cost alone
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    let other = perm(&mut g, P0, "Sol Ring");
    let a = aura_on(&mut g, P0, other);
    assert_eq!(dsl::ability_mana_text(&g, P0, staff, 4).unwrap(), "{5}");
    g.perm_mut(a).attached = Some(staff);
    assert_eq!(dsl::ability_mana_text(&g, P0, staff, 4).unwrap(), "{3}");
    g.perm_mut(a).phased = true;
    assert_eq!(dsl::ability_mana_text(&g, P0, staff, 4).unwrap(), "{5}");
}

// ======================================================== after the adversarial review
/// seat q as a person who answers by `f` and otherwise passes (declines everything else), as in `power_artifact.rs`
fn responder(g: &mut Game, q: PlayerId, f: impl Fn(&Request) -> Option<Answer> + Send + 'static) {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if let Some(a) = f(r) {
            return a;
        }
        if r.kind == "priority" { Answer::Action(json!({"do": "pass"})) } else { Answer::Decline }
    }));
    h.set_autopass("all");
    g.humans.add(q, h);
}

#[test]
fn the_ais_hellkite_pays_each_pump_at_its_cost_then_when_the_aura_is_destroyed_in_response() {
    // BUG-REPRODUCING: the cost was fixed before the first pump, so the later pumps were charged {1} after the Aura was gone
    let mut g = pa_table();
    let h = perm(&mut g, P0, "Steel Hellkite");
    g.perm_mut(h).sick = false;
    aura_on(&mut g, P0, h);
    lands(&mut g, P0, "Island", 4, false);
    let power = epow(&g, h);
    g.player_mut(P1).life = power + 3; // three pumps are lethal
    hand(&mut g, P1, &["Nature's Claim"]);
    pool(&mut g, P1, &[('G', 1)]);
    let n = std::sync::atomic::AtomicUsize::new(0);
    responder(&mut g, P1, move |r| {
        if r.kind == "priority" && n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 1 {
            return Some(Answer::Action(json!({"do": "cast", "card": 0})));
        }
        if r.kind == "target" {
            return Some(Answer::Pick(r.choices.iter().position(|c| c.contains("Power Artifact")).unwrap_or(0)));
        }
        None
    });
    sim_core::impls::karn_cards::hellkite_pump_lethal(&mut g, P0, &[h], P1, &[], &[]).unwrap();
    assert!(power_artifact::auras_on(&g, h).is_empty(), "P1's Claim destroyed the Aura in response to the first pump");
    // {1} for the first pump, then {2} for the second; the third ({2}) is one mana short of the four Islands
    assert_eq!(epow(&g, h), power + 2, "two pumps, not three");
    assert_eq!(tapped_lands(&g, P0), 3);
}

#[test]
fn an_aura_that_reduces_nothing_says_nothing_in_the_label() {
    // BUG-REPRODUCING: "(reduced by Power Artifact)" was appended to every ability of an enchanted artifact
    let mut g = pa_table();
    let key = perm(&mut g, P0, "Voltaic Key");
    let walker = perm(&mut g, P0, "Hangarback Walker");
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    for m in [key, walker, basalt] {
        aura_on(&mut g, P0, m);
    }
    let all = |g: &mut Game, m| labels(g, m);
    let ls = all(&mut g, key);
    assert!(ls.iter().any(|l| l == "{1}, {T}: untap target artifact"), "{ls:?}");
    let ls = all(&mut g, walker);
    assert!(
        ls.iter().any(|l| l.starts_with("{1}, {T}:") && !l.contains("Power Artifact")),
        "{{1}} stays {{1}}: {ls:?}"
    );
    let ls = all(&mut g, basalt);
    assert!(ls.iter().any(|l| l == "{1}: untap (reduced by Power Artifact)"), "{ls:?}");
    // a hand-coded ability that cannot go down says nothing either (Steel Hellkite's {X}), one that does says so
    let mut g = table_of(KARN);
    let h = perm(&mut g, P0, "Steel Hellkite");
    aura_on(&mut g, P0, h);
    let ls = all(&mut g, h);
    assert!(
        ls.iter().any(|l| l.starts_with("{1}: Steel Hellkite gets +1/+0") && l.contains("(reduced by Power Artifact)")),
        "{ls:?}"
    );
    assert!(ls.iter().any(|l| l.starts_with("{X}: destroy") && !l.contains("Power Artifact")), "{ls:?}");
}

/// a Karn-deck artifact on the table with its person path set up to be used: (game, permanent, label word, did it happen)
type Setup = (&'static str, &'static str, u32);

fn karn_path(name: &str, gadgeteer: bool, aura: bool) -> (Game, PermId) {
    let mut g = table_of(KARN);
    if gadgeteer {
        perm(&mut g, P0, "Forensic Gadgeteer");
    }
    let m = if name == "Walking Ballista" { ballista(&mut g, P0, 4) } else { perm(&mut g, P0, name) };
    match name {
        "Grim Monolith" => g.perm_mut(m).tapped = true,
        "Batterskull" => g.perm_mut(m).attached = None,
        "Unstable Obelisk" => {
            perm(&mut g, P1, "Sol Ring");
        }
        _ => {}
    }
    if aura {
        aura_on(&mut g, P0, m);
    }
    (g, m)
}

fn happened(g: &Game, name: &str, m: PermId, plus: i32) -> bool {
    match name {
        "Grim Monolith" => !g.perm(m).tapped,
        "Walking Ballista" => g.perm(m).plus == plus + 1,
        "Expedition Map" | "Unstable Obelisk" => !g.perm(m).on_bf,
        "Batterskull" => g.player(P0).hand.contains(&card(g, "Batterskull")),
        _ => g.perm(m).eot_pt.0 == 1, // Steel Hellkite's pump
    }
}

#[test]
fn a_persons_hand_coded_labels_say_what_they_charge_with_a_gadgeteer_and_with_an_aura() {
    // BUG-REPRODUCING (with a Gadgeteer the labels said the printed cost and the charge was already reduced; with an
    // Aura they said the reduced cost on the parent too only for the loop): each label's cost is exactly what is paid
    let paths: [Setup; 6] = [
        ("Grim Monolith", "untap Grim Monolith", 4),
        ("Walking Ballista", "put a +1/+1 counter", 4),
        ("Expedition Map", "search your library for a land", 2),
        ("Batterskull", "return Batterskull", 3),
        ("Unstable Obelisk", "destroy target permanent", 7),
        ("Steel Hellkite", "gets +1/+0", 2),
    ];
    for (name, word, base) in paths {
        for (gadgeteer, aura) in [(true, false), (true, true), (false, true), (false, false)] {
            let (mut g, m) = karn_path(name, gadgeteer, aura);
            let label =
                labels(&mut g, m).into_iter().find(|l| l.contains(word)).unwrap_or_else(|| panic!("{name}: no {word}"));
            let shown: u32 = label[1..label.find('}').unwrap()].parse().unwrap();
            let expected = act_cost(&g, P0, m, base, 0);
            assert_eq!(shown, expected, "{name}, gadgeteer {gadgeteer}, aura {aura}: {label}");
            // the note appears when the Aura is what lowers the cost (not when Gadgeteer already brought it to the floor)
            let by_aura = power_artifact::saved(&g, P0, m, base, 0) > 0;
            assert_eq!(by_aura, aura && !(gadgeteer && base == 2), "{name}: the Aura lowers {base} here or not");
            assert_eq!(label.contains("(reduced by Power Artifact)"), by_aura, "{name}: {label}");
            // and that is what a person pays: the shown cost in the pool does it, one less does not
            for (n, ok) in [(shown, true), (shown.saturating_sub(1), shown == 0)] {
                let (mut g, m) = karn_path(name, gadgeteer, aura);
                let plus = g.perm(m).plus;
                pool(&mut g, P0, &[('C', n)]);
                use_it(&mut g, m, word, |_| None);
                assert_eq!(
                    happened(&g, name, m, plus),
                    ok,
                    "{name}, gadgeteer {gadgeteer}, aura {aura}, {n} mana: {label}"
                );
            }
        }
    }
}

#[test]
fn marvins_label_for_a_hand_coded_ability_shows_what_marvin_pays() {
    // BUG-REPRODUCING: the label used the donor (Steel Hellkite) as the cost source, the payment Marvin
    for (on_marvin, label_cost, pays) in [(true, "{1}", 1), (false, "{2}", 2)] {
        let mut g = table_of(KARN);
        let marvin = perm(&mut g, P0, sim_core::impls::newcards_b::MARVIN);
        let donor = perm(&mut g, P0, "Steel Hellkite");
        aura_on(&mut g, P0, if on_marvin { marvin } else { donor });
        let l = labels(&mut g, marvin);
        let l = l
            .iter()
            .find(|l| l.starts_with("Marvin copies Steel Hellkite: ") && l.contains("gets +1/+0"))
            .unwrap_or_else(|| panic!("{l:?}"));
        assert!(l.contains(&format!("Hellkite: {label_cost}: Steel Hellkite gets")), "{l}");
        assert_eq!(l.contains("(reduced by Power Artifact)"), on_marvin, "{l}");
        for (n, ok) in [(pays, true), (pays - 1, false)] {
            let mut g = table_of(KARN);
            let marvin = perm(&mut g, P0, sim_core::impls::newcards_b::MARVIN);
            let donor = perm(&mut g, P0, "Steel Hellkite");
            aura_on(&mut g, P0, if on_marvin { marvin } else { donor });
            pool(&mut g, P0, &[('C', n)]);
            use_it(&mut g, marvin, "gets +1/+0", |_| None);
            assert_eq!(g.perm(marvin).eot_pt.0 == 1, ok, "{n} mana, Aura on Marvin {on_marvin}");
        }
    }
}

// ---- the cheap missing tests
#[test]
fn the_hellkite_x_ability_is_paid_as_chosen_with_an_aura_on_it() {
    // PRESERVATION: the X chosen is the mana paid; the Aura does not touch it
    let mut g = table_of(KARN);
    let hk = perm(&mut g, P0, "Steel Hellkite");
    aura_on(&mut g, P0, hk);
    let (stone, ring) = (perm(&mut g, P1, "Mind Stone"), perm(&mut g, P1, "Sol Ring"));
    let st = g.turn_stamp();
    g.perm_mut(hk).data.set(DataKey::Hit, Val::List(vec![Val::Stamp(st), Val::Player(P1)]));
    pool(&mut g, P0, &[('C', 3)]);
    use_it(&mut g, hk, "{X}: destroy", |r| {
        if r.prompt.contains("Steel Hellkite: X = ?") {
            r.choices.iter().position(|c| c == "X = 2").map(Answer::Pick)
        } else {
            None
        }
    });
    assert!(!g.perm(stone).on_bf && g.perm(ring).on_bf, "X = 2 destroys the Mind Stone");
    assert_eq!(pool_total(&g, P0), 1, "X = 2 was paid in full");
}

#[test]
fn two_auras_on_one_host_are_one_floor_in_a_real_payment() {
    // PRESERVATION against 328bd85a (it passed there: a coverage gap the review named; against the Unit 1 tip it is
    // BUG-REPRODUCING, {5} there). {5} less {4} is {1}, never nothing
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    aura_on(&mut g, P0, staff);
    aura_on(&mut g, P0, staff);
    person(&mut g, None, |_| None);
    pool(&mut g, P0, &[('C', 1)]);
    let hand_before = g.player(P0).hand.len();
    assert!(dsl::activate(&mut g, P0, staff, 4).unwrap(), "the draw costs {{1}}");
    assert_eq!(g.player(P0).hand.len(), hand_before + 1);
    assert_eq!(pool_total(&g, P0), 0);
    // the untap costs {1} however many reductions: nothing is free
    g.perm_mut(staff).tapped = true;
    assert!(!dsl::activate(&mut g, P0, staff, 0).unwrap(), "{{1}} untap with an empty pool is refused");
}

#[test]
fn a_sculpting_steel_copy_of_an_enchanted_artifact_is_not_enchanted() {
    // PRESERVATION against 328bd85a (a coverage gap the review named; against the Unit 1 tip it cannot compile, new API):
    // the copy is its own permanent and pays the printed cost
    let mut g = pa_table();
    let staff = perm(&mut g, P0, "Staff of Domination");
    aura_on(&mut g, P0, staff);
    let steel = perm(&mut g, P0, "Sculpting Steel");
    assert_eq!(g.perm(steel).name, g.perm(staff).name, "it entered as a copy of the Staff");
    assert_ne!(steel, staff);
    assert_eq!(dsl::ability_mana_text(&g, P0, steel, 4).unwrap(), "{5}", "the copy has no Aura");
    assert_eq!(dsl::ability_mana_text(&g, P0, staff, 4).unwrap(), "{3}", "the original still has it");
}

#[test]
fn an_equipment_with_a_coloured_equip_cost_is_not_reduced() {
    // PRESERVATION: Veteran's Powerblade's equip {W} for a Soldier has no generic part; the Aura changes nothing
    let mut g = table_of(KARN);
    let cloud_c = perm(&mut g, P0, "Cloud, Midgar Mercenary"); // a Soldier
    let pb = perm(&mut g, P0, "Veteran's Powerblade");
    assert_eq!(cloud::equip_cost_full(&g, P0, pb, cloud_c, 2), 1);
    aura_on(&mut g, P0, pb);
    assert_eq!(cloud::equip_cost_full(&g, P0, pb, cloud_c, 2), 1, "{{W}} stays {{W}}");
}

#[test]
fn a_persons_quicksilver_amulet_costs_two_with_the_aura_and_the_label_says_so() {
    // BUG-REPRODUCING (fails on e768bf20: the person paid {4} and the label said {4}, while the AI paid {2}); with no Aura
    // nothing changes (the label and the charge are the printed {4})
    for (aura, cost, label) in [
        (true, 2, "{2}, {T}: put a creature card from your hand onto the battlefield (reduced by Power Artifact)"),
        (false, 4, "{4}, {T}: put a creature card from your hand onto the battlefield"),
    ] {
        for (n, ok) in [(cost, true), (cost - 1, false)] {
            let mut g = table_of(KARN);
            let am = perm(&mut g, P0, "Quicksilver Amulet");
            hand(&mut g, P0, &["Duplicant"]);
            if aura {
                aura_on(&mut g, P0, am);
            }
            let ls = labels(&mut g, am);
            assert!(ls.iter().any(|l| l == label), "{ls:?}");
            pool(&mut g, P0, &[('C', n)]);
            use_it(&mut g, am, "put a creature card", |_| None);
            assert_eq!(g.perm(am).tapped, ok, "aura {aura}, {n} mana");
            assert_eq!(pool_total(&g, P0), if ok { 0 } else { n });
            assert_eq!(
                !perms_named(&g, P0, "Duplicant").is_empty(),
                ok,
                "the creature is put in only when it was paid"
            );
        }
    }
}
