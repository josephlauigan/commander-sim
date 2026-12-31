//! Adversarial review of 764a820e7..dfecd67e0.

use sim_core::engine::{stack, zones};
use sim_core::ids::PlayerId;
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, PermData, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);

fn four(key: &str) -> Game {
    let mut g =
        table(&[key, "kraum-tymna-blue-breach-midrange", "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"]);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn show(g: &Game, part: &str) -> String {
    let i = combos::combo_index(part).unwrap();
    if !combos::ready_to_go(g, P, i) {
        return "-".into();
    }
    let t = combos::all()[i].takes.unwrap()(g, P);
    if t.full(g, P) { "W".into() } else { t.who.iter().map(|q| q.0.to_string()).collect() }
}

/// Craterhoof with ten identical 1/1s, Chulane and no blockers; the life totals add up to exactly the attack, so only
/// the full split (not the greedy one) kills all three.
fn setup(copies: bool) -> Game {
    let mut g = four("chulane-bant-value-combo");
    for n in ["Aluren", "Chulane, Teller of Tales"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    lands(&mut g, P, "Forest", 8, false);
    hand(&mut g, P, &["Shrieking Drake"]);
    let mut v = vec![card(&g, "Wastes"); 40];
    v.push(card(&g, "Craterhoof Behemoth"));
    g.player_mut(P).library = v;
    let memnite = card(&g, "Memnite");
    for _ in 0..10 {
        let m =
            if copies { zones::enter_token_copy(&mut g, P, memnite).unwrap().unwrap() } else { token(&mut g, P, 1) };
        g.perm_mut(m).sick = false;
    }
    stack::settle_stack(&mut g).unwrap();
    g
}

fn finisher(copies: bool) -> String {
    let mut g = setup(copies);
    g.player_mut(Q).life = 13;
    g.player_mut(R).life = 69;
    g.player_mut(S).life = 79;
    show(&g, "Aluren + Chulane")
}

#[test]
fn finisher_control_identical_plain_tokens() {
    assert_eq!(finisher(false), "W");
}

/// `combos::alike` asks `data == Default::default()`; every card permanent now carries `AbilityTime`, so identical
/// token copies are no longer read as one kind and the split search gives up (2^12 > SPLIT_STATES).
#[test]
fn finisher_reads_identical_token_copies_as_one_kind() {
    assert_eq!(finisher(true), "W");
}

#[test]
fn a_vanilla_card_permanent_carries_no_per_permanent_state() {
    let mut g = four("arzakon_retired");
    let m = perm(&mut g, P, "Memnite");
    assert!(g.perm(m).data == PermData::default(), "{:?}", g.perm(m).data);
}

fn cast_grasp(g: &mut Game) {
    let c = card(g, "Grasp of Fate");
    sim_core::engine::cast::resolve(g, P, c, &Ctx::default(), "hand").unwrap();
    stack::settle_stack(g).unwrap();
}

/// "for each opponent, exile up to one target": the AI, with no mana, should take no target whose ward it can't pay,
/// not lose the whole trigger to it.
#[test]
fn ai_grasp_leaves_an_unpayable_ward_target_alone() {
    let mut g = four("arzakon_retired");
    let warded = perm(&mut g, Q, "Kappa Cannoneer"); // ward {4}
    let b = token(&mut g, R, 5);
    let c = token(&mut g, S, 5);
    cast_grasp(&mut g);
    assert!(g.perm(warded).on_bf);
    assert!(!g.perm(b).on_bf && !g.perm(c).on_bf, "b on_bf={} c on_bf={}", g.perm(b).on_bf, g.perm(c).on_bf);
}

/// two ward targets, mana for only one of them: the AI must not pay one and then lose everything to the other
#[test]
fn ai_grasp_does_not_pay_a_ward_and_then_drop_the_trigger_on_the_next() {
    let mut g = four("arzakon_retired");
    perm(&mut g, Q, "Kappa Cannoneer");
    perm(&mut g, R, "Kappa Cannoneer");
    let c = token(&mut g, S, 5);
    lands(&mut g, P, "Wastes", 4, false);
    cast_grasp(&mut g);
    assert!(!g.perm(c).on_bf, "nothing was exiled; untapped lands left: {}", {
        g.player(P).lands.iter().filter(|&&l| !g.perm(l).tapped).count()
    });
}

/// Angel of the Ruins, "exile up to two target artifacts and/or enchantments": an unpaid ward on one of the two counters
/// the whole ability (CR 702.21a), as it now does for the Oblivion Ring family. A person aims at both: the AI, choosing
/// its targets with their wards (finding 3's fix), no longer names a ward it cannot pay (fix_shared11.rs).
#[test]
fn angel_of_the_ruins_unpaid_ward_counters_both_exiles() {
    let mut g = four("arzakon_retired");
    perm(&mut g, Q, "Bronze Guardian"); // other artifacts have ward {2}
    let ring = perm(&mut g, Q, "Sol Ring");
    let study = perm(&mut g, R, "Rhystic Study");
    g.humans.add(
        P,
        Arc::new(sim_core::human::script::ScriptHuman::from_fn(|r| {
            let want = if r.prompt.contains("(1 of 2)") { "Sol Ring" } else { "Rhystic" };
            sim_core::control::Answer::Pick(r.choices.iter().position(|s| s.contains(want)).unwrap_or(0))
        })),
    );
    perm(&mut g, P, "Angel of the Ruins");
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(ring).on_bf, "ward {{2}} unpaid");
    assert!(g.perm(study).on_bf, "ring on_bf={} study exiled although the ability was countered", g.perm(ring).on_bf);
}
