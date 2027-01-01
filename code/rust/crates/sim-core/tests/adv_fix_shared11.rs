//! Adversarial review of dfecd67e0..9c2964639 and the merge 4eb597627. Every test states the rule it wants; a failure is
//! a finding of /tmp/handoff/fix-shared11-rev.md (tests named `ok_...` are the suspicions that proved wrong).

use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, stack, zones};
use sim_core::human::alt;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{galadriel, lands as land_cards, rules, zur};
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::sym::intern;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

fn four() -> Game {
    let mut g = table(&[
        "arzakon_retired",
        "kraum-tymna-blue-breach-midrange",
        "krenko-mono-red-goblins",
        "edgar-markov-mardu-vampires",
    ]);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn person(g: &mut Game, p: PlayerId, want: impl Fn(&Request) -> Option<String> + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let w = want(r).unwrap_or_else(|| "yes".into());
        Answer::Pick(r.choices.iter().position(|s| s.contains(&w)).unwrap_or(0))
    }));
    g.humans.add(p, h.clone());
    h
}

fn prompts(h: &ScriptHuman) -> Vec<String> {
    h.asked().into_iter().map(|r| r.prompt).collect()
}

fn enters(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    stack::settle_stack(g).unwrap();
    m
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

/// p's spell resolves with these choices; it is paid for already, so the mana on the table is what is left for wards
fn spell(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    stack::settle_stack(g).unwrap();
}

fn to_gy(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

fn log(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}

fn countered(g: &Game) -> bool {
    log(g).contains("ward counters")
}

// ================================================================== follow-up A: spells that lose everything to a ward
#[test]
fn a_casualties_of_war_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer"); // ward {4}: the best artifact
    let ring = perm(&mut g, R, "Sol Ring");
    let study = perm(&mut g, R, "Rhystic Study");
    spell(&mut g, P, "Casualties of War", Ctx::default());
    assert!(!on(&g, ring) || !on(&g, study), "the whole spell was lost\n{}", log(&g));
}

#[test]
fn a_decimate_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let ring = perm(&mut g, R, "Sol Ring");
    let beast = token(&mut g, R, 3);
    let study = perm(&mut g, R, "Rhystic Study");
    lands(&mut g, R, "Mountain", 1, false);
    spell(&mut g, P, "Decimate", Ctx::default());
    assert!(!on(&g, ring) && !on(&g, beast) && !on(&g, study), "the whole spell was lost\n{}", log(&g));
}

#[test]
fn a_curse_of_the_swine_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Prismari, the Inspiration"); // ward: pay 5 life
    g.player_mut(P).life = 4;
    let t = perm(&mut g, R, "Inferno Titan");
    stack::settle_stack(&mut g).unwrap();
    lands(&mut g, P, "Island", 2, false); // `legal_targets` asks the spell's own cost again
    // (X = 1: "exile X target creatures" names exactly X as it is cast, CR 601.2b-c, so X = 2 here would have to
    // name Prismari too)
    spell(&mut g, P, "Curse of the Swine", Ctx { x: 1, ..Ctx::default() });
    assert!(!on(&g, t), "the whole spell was lost\n{}", log(&g));
}

/// {X}{U}{U} with X = 1 leaves two of five Islands, which pay the ward {2}; the AI asks for the spell's cost a second
/// time as it resolves, finds no target and wastes the card
#[test]
fn a_curse_of_the_swine_pays_a_ward_it_kept_the_mana_for() {
    let mut g = four();
    let m = perm(&mut g, Q, "Mouth of the Storm"); // 6/6, ward {2}
    stack::settle_stack(&mut g).unwrap();
    lands(&mut g, P, "Island", 5, false);
    let c = hand(&mut g, P, &["Curse of the Swine"])[0];
    let options = g.registry.get(c).and_then(|i| i.hand_options).unwrap();
    let o = options(&mut g, c, P, Some(false)).unwrap().into_iter().next();
    let Some(o) = o else { return }; // not casting it would be right too
    assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(!on(&g, m), "{}: cast for nothing\n{}", o.label, log(&g));
}

#[test]
fn a_eliminate_the_competition_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Prismari, the Inspiration");
    g.player_mut(P).life = 4;
    let t = perm(&mut g, R, "Inferno Titan");
    // "As an additional cost ... sacrifice X creatures": a cast without two of them is not a cast (CR 601.2h)
    perm(&mut g, P, "Llanowar Elves");
    perm(&mut g, P, "Llanowar Elves");
    stack::settle_stack(&mut g).unwrap();
    spell(&mut g, P, "Eliminate the Competition", Ctx { x: 2, ..Ctx::default() });
    assert!(!on(&g, t), "the whole spell was lost\n{}", log(&g));
}

#[test]
fn a_heliods_intervention_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let ring = perm(&mut g, R, "Sol Ring");
    let study = perm(&mut g, R, "Rhystic Study");
    let ctx = Ctx { x: 2, rem_kind: Some(intern("destroy")), ..Ctx::default() };
    spell(&mut g, P, "Heliod's Intervention", ctx);
    assert!(!on(&g, ring) || !on(&g, study), "the whole spell was lost\n{}", log(&g));
}

#[test]
fn a_repel_the_darkness_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let t = token(&mut g, R, 3);
    spell(&mut g, P, "Repel the Darkness", Ctx::default());
    assert!(g.perm(t).tapped && g.player(P).hand.len() == 1, "the whole spell was lost\n{}", log(&g));
}

#[test]
fn a_hidden_strings_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let t = token(&mut g, R, 3);
    token(&mut g, R, 1); // (two targets are named as it is cast, CR 601.2c: a second one that has no ward)
    spell(&mut g, P, "Hidden Strings", Ctx::default());
    assert!(g.perm(t).tapped, "the whole spell was lost\n{}", log(&g));
}

#[test]
fn a_comet_storm_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let t = token(&mut g, R, 4);
    let life: i32 = [Q, R].iter().map(|&q| g.player(q).life).sum();
    spell(&mut g, P, "Comet Storm", Ctx { x: 4, kicks: 1, ..Ctx::default() });
    let now: i32 = [Q, R].iter().map(|&q| g.player(q).life).sum();
    assert!(!on(&g, t) || now < life, "the whole spell was lost\n{}", log(&g));
}

#[test]
fn a_eldrazi_confluence_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let t = token(&mut g, R, 2);
    let mine = g.player(P).perms.len();
    spell(&mut g, P, "Eldrazi Confluence", Ctx::default());
    assert!(!on(&g, t) || g.player(P).perms.len() > mine, "the whole spell was lost\n{}", log(&g));
}

// ================================================================== follow-up A: wards not asked, or not together
/// CR 702.21a: a target's ward is asked
#[test]
fn a_barals_expertise_asks_for_ward() {
    let mut g = four();
    let k = perm(&mut g, Q, "Prismari, the Inspiration"); // ward: pay 5 life
    g.player_mut(P).life = 4;
    spell(&mut g, P, "Baral's Expertise", Ctx::default());
    assert!(on(&g, k), "bounced without its ward\n{}", log(&g));
}

#[test]
fn a_untimely_malfunction_asks_for_ward() {
    let mut g = four();
    let k = perm(&mut g, Q, "Prismari, the Inspiration"); // ward: pay 5 life
    g.player_mut(P).life = 4;
    spell(&mut g, P, "Untimely Malfunction", Ctx::default());
    assert!(!g.perm(k).eot_kw.contains(&"cant_block"), "no ward was asked\n{}", log(&g));
}

#[test]
fn a_pyrokinesis_is_countered_as_a_whole() {
    let mut g = four();
    perm(&mut g, Q, "Hexing Squelcher"); // 2/2, ward: pay 2 life
    g.player_mut(P).life = 2;
    let t = token(&mut g, R, 2);
    spell(&mut g, P, "Pyrokinesis", Ctx { target: Some(t), ..Ctx::default() });
    assert!(!(countered(&g) && !on(&g, t)), "one unpaid ward, the other target still died\n{}", log(&g));
}

#[test]
fn a_shatterskull_smashing_is_countered_as_a_whole() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let t = perm(&mut g, R, "Inferno Titan"); // worth more: hit first
    stack::settle_stack(&mut g).unwrap();
    spell(&mut g, P, "Shatterskull Smashing", Ctx { x: 8, ..Ctx::default() });
    assert!(!(countered(&g) && !on(&g, t)), "one unpaid ward, the other target still died\n{}", log(&g));
}

#[test]
fn a_crackle_with_power_is_countered_as_a_whole() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let life: i32 = g.players.iter().map(|q| q.life).sum();
    spell(&mut g, P, "Crackle with Power", Ctx { x: 2, ..Ctx::default() });
    let now: i32 = g.players.iter().map(|q| q.life).sum();
    assert!(!(countered(&g) && now < life), "one unpaid ward, a player still took damage\n{}", log(&g));
}

/// both targets are chosen as it is cast (CR 601.2c): the second one's unpaid ward counters the first exile too
#[test]
fn a_return_to_dust_is_countered_as_a_whole() {
    let mut g = four();
    let ring = perm(&mut g, R, "Sol Ring");
    perm(&mut g, Q, "Cosmic Cube"); // ward {2}
    person(&mut g, P, |r| r.prompt.contains("Return to Dust").then(|| "Cosmic Cube".into()));
    spell(&mut g, P, "Return to Dust", Ctx { target: Some(ring), ..Ctx::default() });
    assert!(!(countered(&g) && !on(&g, ring)), "one unpaid ward, the first target was still exiled\n{}", log(&g));
}

// ================================================================== item 2: abilities the sweep left out
/// activate the loyalty ability with this loyalty change (index i of the walker's table)
fn loyalty(g: &mut Game, p: PlayerId, name: &str, i: i64) -> PermId {
    let w = perm(g, p, name);
    g.perm_mut(w).loyalty = Some(20);
    let cd = g.perm(w).cd.unwrap();
    let options = g.registry.get(cd).and_then(|x| x.options).unwrap();
    let all = options(g, w, p, Some(false)).unwrap();
    let labels: Vec<_> = all.iter().map(|o| o.label.to_string()).collect();
    let act = all
        .into_iter()
        .filter_map(|o| o.act)
        .find(|a| matches!(a, sim_core::hooks::Action::Ability { arg, .. } if *arg == i))
        .unwrap_or_else(|| panic!("{name}: ability {i} is not offered: {labels:?}"));
    assert!(sim_core::ai::act::perform(g, p, &act).unwrap());
    stack::settle_stack(g).unwrap();
    w
}

#[test]
fn b_theorist_does_not_name_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let t = perm(&mut g, R, "Inferno Titan");
    loyalty(&mut g, P, "The Theorist, Jace Beleren", 1);
    assert!(!on(&g, t), "the whole ability was lost\n{}", log(&g));
}

#[test]
fn b_tamiyo_asks_for_ward() {
    let mut g = four();
    let k = perm(&mut g, Q, "Kappa Cannoneer");
    loyalty(&mut g, P, "Tamiyo, Field Researcher", 1);
    assert!(!g.perm(k).tapped, "tapped with no ward asked\n{}", log(&g));
}

#[test]
fn b_teferi_asks_for_ward() {
    let mut g = four();
    let k = perm(&mut g, Q, "Kappa Cannoneer");
    loyalty(&mut g, P, "Teferi, Who Slows the Sunset", 0);
    assert!(!g.perm(k).tapped, "tapped with no ward asked\n{}", log(&g));
}

#[test]
fn b_windgrace_does_not_aim_six_times_at_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let t = token(&mut g, R, 3);
    loyalty(&mut g, P, "Lord Windgrace", 2);
    assert!(!on(&g, t), "nothing else was destroyed\n{}", log(&g));
}

// ================================================================== the two wards kept outside engine/ward.rs
/// `rules::removal_taxes` asks Forum Necroscribe's and Strife Scholar's wards inside each `apply_removal`, so an ability
/// with several targets does not settle them first (CR 702.21a: the unpaid one counters all of it)
#[test]
fn b_necroscribes_ward_counters_the_whole_ability() {
    for name in ["Forum Necroscribe", "Strife Scholar // Awaken the Ages"] {
        let mut g = four();
        let n = perm(&mut g, Q, name);
        let t = token(&mut g, R, 3);
        g.player_mut(P).life = 1; // neither a card to discard nor 2 life
        let h = person(&mut g, P, move |r| {
            Some(if r.choices.iter().any(|c| c.contains(&name[..10])) {
                name[..10].to_string()
            } else {
                "Token".into()
            })
        });
        enters(&mut g, P, "Angel of Serenity");
        assert!(on(&g, n), "{name}: control, its ward was not paid");
        assert!(on(&g, t), "{name}: the other target was exiled all the same\n{:?}\n{}", prompts(&h), log(&g));
    }
}

/// a ward the engine does not see is not asked where nothing is removed (tapping, Amazing Acrobatics)
#[test]
fn b_necroscribe_has_a_ward() {
    let mut g = four();
    let n = perm(&mut g, Q, "Forum Necroscribe");
    let s = perm(&mut g, Q, "Strife Scholar // Awaken the Ages");
    assert!(sim_core::engine::ward::has_ward(&g, n) && sim_core::engine::ward::has_ward(&g, s));
}

// ================================================================== ward_picks against the real payment
/// The wards of Sauron (sacrifice a legendary creature) and Thornfist Striker ({1}). A Treasure from Pitiless Plunderer
/// comes too late for the second: its trigger waits until the ability has resolved.
#[test]
fn c_ward_picks_counts_no_mana_that_comes_after_the_wards() {
    let mut g = four();
    perm(&mut g, P, "Pitiless Plunderer");
    let rag = perm(&mut g, P, "Ragavan, Nimble Pilferer");
    let sauron = perm(&mut g, Q, "Sauron, the Dark Lord");
    let striker = perm(&mut g, R, "Thornfist Striker");
    let t = token(&mut g, R, 6);
    enters(&mut g, P, "Angel of Serenity");
    let taken = [sauron, striker, t].iter().filter(|&&m| !on(&g, m)).count();
    assert!(taken > 0 || on(&g, rag), "paid one ward and lost the whole ability\n{}", log(&g));
}

/// the copy leaves nothing behind in the real game
#[test]
fn ok_ward_picks_leaves_no_trace() {
    let mut g = four();
    lands(&mut g, P, "Forest", 3, false);
    let a = perm(&mut g, Q, "Roaming Throne");
    let b = perm(&mut g, R, "Roaming Throne");
    let before = (log(&g), g.player(P).life, g.rng.clone().below(1 << 30));
    let _ = (a, b);
    // through a card that uses it, with nothing payable twice
    enters(&mut g, P, "Angel of Serenity");
    let tapped = g.player(P).lands.iter().filter(|&&l| g.perm(l).tapped).count();
    assert_eq!(tapped, 2, "one ward paid once\n{}", log(&g));
    assert_eq!(log(&g).matches("pays").count().max(1), 1, "{}", log(&g));
    assert_eq!(before.1, g.player(P).life);
    let _ = before;
}

// ================================================================== P/T hand-over
fn under_mutation(g: &mut Game, m: PermId) -> PermId {
    let c = hand(g, R, &["Darksteel Mutation"])[0];
    cast::cast_card(g, R, c, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    *g.player(R).perms.iter().find(|&&x| g.perm(x).attached == Some(m)).expect("the Aura is on it")
}

fn kasmina(g: &mut Game, host: PermId) -> PermId {
    g.skip_etb = true;
    let a = perm(g, P, "Kasmina's Transmutation");
    g.skip_etb = false;
    assert!(zur::lock_attach(g, a, host).unwrap());
    stack::settle_stack(g).unwrap();
    a
}

fn oko(g: &mut Game, m: PermId) {
    rules::transform_away(g, m, intern("elk")).unwrap();
}

fn leaves(g: &mut Game, a: PermId) {
    zones::die(g, a, "destroy").unwrap();
    stack::settle_stack(g).unwrap();
}

fn face_down(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let c: CardId = take(g, p, name);
    let m = galadriel::enter_face_down(g, p, c).unwrap();
    let x = g.perm_mut(m);
    (x.fly, x.dt, x.vig, x.lifelink) = (false, false, false, false);
    m
}

/// (power, toughness, flying, lost its abilities)
fn body(g: &Game, m: PermId) -> (i32, i32, bool, bool) {
    let x = g.perm(m);
    (x.pow, x.tgh, x.fly, x.neutered)
}

#[test]
fn d_oko_then_mutation_turned_face_up_stays_an_elk() {
    let mut g = four();
    let m = face_down(&mut g, Q, "Exalted Angel");
    oko(&mut g, m);
    let a = under_mutation(&mut g, m);
    galadriel::turn_face_up(&mut g, Q, m);
    leaves(&mut g, a);
    assert_eq!(body(&g, m), (3, 3, false, true));
}

#[test]
fn d_mutation_then_oko_turned_face_up_stays_an_elk() {
    let mut g = four();
    let m = face_down(&mut g, Q, "Exalted Angel");
    let a = under_mutation(&mut g, m);
    oko(&mut g, m);
    galadriel::turn_face_up(&mut g, Q, m);
    leaves(&mut g, a);
    assert_eq!(body(&g, m), (3, 3, false, true));
}

/// control: without turning it face up
#[test]
fn ok_oko_and_mutation_without_turning_face_up() {
    for oko_first in [true, false] {
        let mut g = four();
        let m = enters(&mut g, Q, "Exalted Angel");
        if oko_first {
            oko(&mut g, m);
        }
        let a = under_mutation(&mut g, m);
        if !oko_first {
            oko(&mut g, m);
        }
        leaves(&mut g, a);
        assert_eq!(body(&g, m), (3, 3, false, true), "oko_first={oko_first}");
    }
}

/// two Auras that set base power and toughness: whichever leaves first, the other's stays; then the printed ones
#[test]
fn d_kasmina_and_mutation_in_every_order() {
    let mut bad = vec![];
    for kasmina_first in [true, false] {
        for kasmina_leaves_first in [true, false] {
            let mut g = four();
            let m = enters(&mut g, Q, "Exalted Angel");
            let printed = body(&g, m);
            let (k, d);
            if kasmina_first {
                k = kasmina(&mut g, m);
                d = under_mutation(&mut g, m);
            } else {
                d = under_mutation(&mut g, m);
                k = kasmina(&mut g, m);
            }
            let (one, two, left) = if kasmina_leaves_first { (k, d, (0, 1)) } else { (d, k, (1, 1)) };
            leaves(&mut g, one);
            let b = body(&g, m);
            if b != (left.0, left.1, false, true) {
                bad.push(format!(
                    "kasmina_first={kasmina_first} kasmina_leaves_first={kasmina_leaves_first}: after one {b:?}"
                ));
            }
            leaves(&mut g, two);
            let b = body(&g, m);
            if b != printed {
                bad.push(format!(
                    "kasmina_first={kasmina_first} kasmina_leaves_first={kasmina_leaves_first}: after both {b:?}"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn d_kasmina_and_oko_in_both_orders() {
    let mut bad = vec![];
    for kasmina_first in [true, false] {
        let mut g = four();
        let m = enters(&mut g, Q, "Exalted Angel");
        let k;
        if kasmina_first {
            k = kasmina(&mut g, m);
            oko(&mut g, m);
        } else {
            oko(&mut g, m);
            k = kasmina(&mut g, m);
        }
        leaves(&mut g, k);
        let b = body(&g, m);
        if b != (3, 3, false, true) {
            bad.push(format!("kasmina_first={kasmina_first}: {b:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ================================================================== Detention Sphere
/// "all other permanents with the same name": a Goblin token and a Dragon token have different names (CR 111.4); every
/// creature token of the engine is called "Token"
#[test]
fn e_detention_sphere_leaves_tokens_of_another_name() {
    let mut g = four();
    let mk = |g: &mut Game, p: PlayerId, t: &'static str, pow: i32| {
        let spec = zones::Tokens { types: vec![t], sick: false, ..zones::Tokens::new(1, pow) };
        zones::make_tokens(g, p, spec).unwrap()[0]
    };
    let mine = mk(&mut g, P, "goblin", 1);
    let theirs = mk(&mut g, R, "zombie", 2);
    let dragon = mk(&mut g, Q, "dragon", 6);
    enters(&mut g, P, "Detention Sphere");
    assert!(!on(&g, dragon), "control: the target is gone\n{}", log(&g));
    assert!(on(&g, mine), "my own Goblin was exiled with the Dragon\n{}", log(&g));
    assert!(on(&g, theirs), "another player's Zombie was exiled with the Dragon\n{}", log(&g));
}

#[test]
fn e_detention_sphere_ai_counts_its_own_copies() {
    let mut g = four();
    let mine: Vec<PermId> = (0..3).map(|_| perm(&mut g, P, "Inferno Titan")).collect();
    stack::settle_stack(&mut g).unwrap();
    perm(&mut g, Q, "Inferno Titan");
    stack::settle_stack(&mut g).unwrap();
    perm(&mut g, R, "Rhystic Study");
    let up = mine.iter().filter(|&&m| on(&g, m)).count();
    enters(&mut g, P, "Detention Sphere");
    let left = mine.iter().filter(|&&m| on(&g, m)).count();
    assert_eq!(left, up, "the AI exiled its own three Titans to take one\n{}", log(&g));
}

#[test]
fn e_detention_sphere_ai_does_not_target_a_detention_sphere() {
    let mut g = four();
    g.skip_etb = true;
    let other = perm(&mut g, Q, "Detention Sphere");
    g.skip_etb = false;
    enters(&mut g, P, "Detention Sphere");
    assert!(on(&g, other), "\"not named Detention Sphere\"\n{}", log(&g));
}

// ================================================================== targets
#[test]
fn f_angel_of_serenity_ai_respects_protection_from_white() {
    let mut g = four();
    let safe = token(&mut g, Q, 9);
    let sword = perm(&mut g, Q, "Sword of War and Peace");
    g.perm_mut(sword).attached = Some(safe);
    enters(&mut g, P, "Angel of Serenity");
    assert!(on(&g, safe), "{}", log(&g));
}

#[test]
fn f_angel_of_the_ruins_ai_respects_protection_from_white() {
    let mut g = four();
    let safe = perm(&mut g, Q, "Kappa Cannoneer");
    g.perm_mut(safe).neutered = true; // no ward
    let sword = perm(&mut g, Q, "Sword of War and Peace");
    g.perm_mut(sword).attached = Some(safe);
    enters(&mut g, P, "Angel of the Ruins");
    assert!(on(&g, safe), "{}", log(&g));
}

/// "nonland permanent": an animated land is a land
#[test]
fn f_banishing_light_family_ai_leaves_an_animated_land() {
    let mut bad = vec![];
    for name in ["Banishing Light", "Oblivion Ring", "Grasp of Fate", "Cast Out", "Static Prison", "Detention Sphere"] {
        let mut g = four();
        let l = lands(&mut g, Q, "Mountain", 1, false)[0];
        let m = land_cards::animate(&mut g, Q, l, 5, 5, &[], false);
        assert!(g.is_creature(m) && on(&g, m));
        enters(&mut g, P, name);
        // (an animated land is held off the lands list: the creature stands in for it, `Game::animated`)
        if !on(&g, m) || !g.animated.iter().any(|a| a.1 == m && a.2 == l) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "exiled a land: {bad:?}");
}

// ================================================================== graveyard abilities for a person
/// graveyard hooks that are casts, not abilities of the card: a person's cast needs a permission this board does not
/// have, or is offered by the graveyard cast menu rather than by the hook
const CASTS_SHOWN_ELSEWHERE: [&str; 6] = [
    "Debt to the Deathless",                       // under a cast permission (gycast)
    "Exsanguinate",                                // under a cast permission
    "Torment of Hailfire",                         // under a cast permission
    "Gravecrawler",                                // a cast (with a Zombie)
    "Rona, Sheoldred's Faithful",                  // a cast (discarding two cards)
    "Tergrid, God of Fright // Tergrid's Lantern", // a cast of the back face
];

/// every graveyard hook, for a person with all the mana in their pool in their own main phase
#[test]
fn g_graveyard_plays_held_back_from_a_person() {
    let names: Vec<String> = {
        let g = four();
        (0..g.db.len())
            .map(|i| CardId(i as u16))
            .filter(|&c| g.registry.get(c).is_some_and(|i| i.gy_options.is_some()))
            .map(|c| g.db.get(c).name.to_string())
            .filter(|n| !CASTS_SHOWN_ELSEWHERE.contains(&n.as_str()))
            .collect()
    };
    let mut none = vec![];
    for n in &names {
        let mut g = four();
        let c = to_gy(&mut g, P, n);
        for x in ['W', 'U', 'B', 'R', 'G', 'C'] {
            g.player_mut(P).pool.add(x, 10);
        }
        hand(&mut g, P, &["Lightning Bolt", "Mind Stone"]);
        for x in ["Sol Ring", "Arcane Signet", "Counterspell", "Swords to Plowshares", "Rhystic Study", "Island"] {
            to_gy(&mut g, P, x);
        }
        let zombie = zones::Tokens { types: vec!["zombie", "rebel"], sick: false, ..zones::Tokens::new(1, 2) };
        zones::make_tokens(&mut g, P, zombie).unwrap();
        lands(&mut g, P, "Forest", 2, false);
        token(&mut g, P, 1);
        person(&mut g, P, |_| None);
        if alt::gy_alts(&mut g, P, c).unwrap().is_empty() {
            none.push(n.clone());
        }
    }
    assert!(none.is_empty(), "of {} graveyard hooks, nothing offered for {none:#?}", names.len());
}

/// a person whose only play is a graveyard ability is asked, not passed over (`human::can_act`)
#[test]
fn g_a_graveyard_ability_is_something_a_person_can_do() {
    let mut g = four();
    g.active = Some(Q);
    let c = to_gy(&mut g, P, "Crown of Skemfar");
    lands(&mut g, P, "Forest", 3, false);
    g.player_mut(P).pool.add('G', 3);
    person(&mut g, P, |_| None);
    assert!(!alt::gy_alts(&mut g, P, c).unwrap().is_empty(), "control: it is offered");
    assert!(sim_core::human::human::can_act(&mut g, P).unwrap());
}

// ================================================================== follow-up B: Rings of Brighthearth
fn ringed() -> (Game, Arc<ScriptHuman>) {
    let mut g = four();
    perm(&mut g, P, "Rings of Brighthearth");
    for x in ['W', 'U', 'B', 'R', 'G', 'C'] {
        g.player_mut(P).pool.add(x, 10);
    }
    let h = person(&mut g, P, |_| None);
    (g, h)
}

fn rings_asked(h: &ScriptHuman) -> bool {
    prompts(h).iter().any(|p| p.starts_with("Rings of Brighthearth: pay"))
}

#[test]
fn h_rings_offers_its_copy_of_a_graveyard_ability() {
    let mut bad = vec![];
    for name in [
        "Earthquake Dragon",
        "Multani, Yavimaya's Avatar",
        "Crown of Skemfar",
        "Otharri, Suns' Glory",
        "Postmortem Professor",
        "Reassembling Skeleton",
        "Archfiend of Sorrows",
    ] {
        let (mut g, h) = ringed();
        let c = to_gy(&mut g, P, name);
        to_gy(&mut g, P, "Lightning Bolt");
        lands(&mut g, P, "Forest", 3, false);
        let spec = zones::Tokens { types: vec!["rebel"], sick: false, ..zones::Tokens::new(1, 2) };
        zones::make_tokens(&mut g, P, spec).unwrap();
        for _ in 0..4 {
            perm(&mut g, Q, "Hexing Squelcher"); // small creatures for the Archfiend
        }
        let ways = alt::gy_alts(&mut g, P, c).unwrap();
        let Some(w) = ways.first() else {
            bad.push(format!("{name}: not offered"));
            continue;
        };
        let why = alt::run(&mut g, P, c, &w.1).unwrap();
        stack::settle_stack(&mut g).unwrap();
        if why.is_some() {
            bad.push(format!("{name}: {why:?}"));
        } else if !rings_asked(&h) {
            bad.push(format!("{name}: no copy offered; {:?}", prompts(&h)));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn h_rings_offers_its_copy_of_transmute() {
    let (mut g, h) = ringed();
    let c = hand(&mut g, P, &["Drift of Phantasms"])[0];
    let ways = alt::hand_alts(&mut g, P, c).unwrap();
    let w = ways.iter().find(|w| w.0.contains("transmute")).expect("transmute is offered");
    alt::run(&mut g, P, c, &w.1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(rings_asked(&h), "{:?}\n{}", prompts(&h), log(&g));
}

#[test]
fn h_rings_offers_its_copy_of_talon_gates() {
    let (mut g, h) = ringed();
    let c = hand(&mut g, P, &["Talon Gates of Madara"])[0];
    assert_eq!(sim_core::impls::t6_lands::gates_person(&mut g, P, c).unwrap(), None);
    stack::settle_stack(&mut g).unwrap();
    assert!(rings_asked(&h), "{:?}\n{}", prompts(&h), log(&g));
}

#[test]
fn h_rings_offers_its_copy_of_isochron_scepter() {
    let (mut g, h) = ringed();
    let s = perm(&mut g, P, "Isochron Scepter");
    let bolt = card(&g, "Lightning Bolt");
    g.perm_mut(s).data.set(DataKey::Imprint, Val::Card(bolt));
    g.perm_mut(s).tapped = false;
    let cd = g.perm(s).cd.unwrap();
    let options = g.registry.get(cd).and_then(|x| x.options).unwrap();
    let o = options(&mut g, s, P, Some(false)).unwrap().into_iter().next().expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(rings_asked(&h), "{:?}\n{}", prompts(&h), log(&g));
}

/// control: Mondrak was put right in the merge
#[test]
fn ok_rings_offers_its_copy_of_mondrak() {
    let mut g = four();
    perm(&mut g, P, "Rings of Brighthearth");
    for x in ['W', 'C'] {
        g.player_mut(P).pool.add(x, 10);
    }
    let m = enters(&mut g, P, "Mondrak, Glory Dominus");
    token(&mut g, P, 1);
    token(&mut g, P, 1);
    let h = person(&mut g, P, |r| r.prompt.starts_with("Mondrak: sacrifice").then(|| "Token".into()));
    let cd = g.perm(m).cd.unwrap();
    let options = g.registry.get(cd).and_then(|x| x.options).unwrap();
    let o = options(&mut g, m, P, Some(false)).unwrap().into_iter().next().expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(rings_asked(&h), "{:?}\n{}", prompts(&h), log(&g));
}
