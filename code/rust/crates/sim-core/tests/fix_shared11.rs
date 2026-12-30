//! Fixes for the review of 764a820e7..dfecd67e0 (the items adv_fix_shared10c.rs does not already cover).

use sim_core::ai::brain::{self, Situation};
use sim_core::control::{Answer, Request};
use sim_core::engine::{combat, removal, stack, ward, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{bulk_blue, galadriel, partials, rules};
use sim_core::state::{Ctx, DataKey, Game, StackItem, StackKind, Step, Val};
use sim_core::sym::intern;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);

fn four() -> Game {
    let mut g = table(&[
        "arzakon",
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

/// seat p as a person who answers each prompt with the first choice containing what `want` returns for it ("yes" when it
/// returns None)
fn person(g: &mut Game, p: PlayerId, want: impl Fn(&Request) -> Option<String> + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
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

fn mutate(g: &mut Game, m: PermId) {
    rules::transform_away(g, m, intern("mutate")).unwrap();
}

// ------------------------------------------------------------------ item 4: a Class level gives no new timestamp
/// CR 613.7a: the level's ability is granted by the Class's own static ability, so a creature that lost all abilities
/// after the Class entered does not get the ward the Class reaches later.
#[test]
fn a_class_level_gives_no_new_timestamp() {
    let mut g = four();
    let talent = enters(&mut g, Q, "Innkeeper's Talent");
    let m = token(&mut g, Q, 2);
    mutate(&mut g, m);
    g.perm_mut(m).plus = 1; // a counter put on it after the mutation
    g.active = Some(Q);
    lands(&mut g, Q, "Forest", 3, false);
    let c = g.perm(talent).cd.unwrap();
    let options = g.registry.get(c).and_then(|i| i.options).unwrap();
    let up = options(&mut g, talent, Q, Some(false)).unwrap().into_iter().next().expect("level 2 is offered");
    assert!(sim_core::ai::act::perform(&mut g, Q, up.act.as_ref().unwrap()).unwrap());
    assert_eq!(g.perm(talent).data.get(DataKey::Level), Some(&Val::Int(2)));
    assert!(!ward::has_ward(&g, m));
    let later = token(&mut g, Q, 2);
    g.perm_mut(later).plus = 1;
    assert!(ward::has_ward(&g, later), "control: the level grants ward");
}

// ------------------------------------------------------------------ item 7: abilities coming back
/// P flashes in Tidebinder against an ability of m on the stack
fn tidebind(g: &mut Game, m: PermId) -> PermId {
    hand(g, P, &["Tishana's Tidebinder"]);
    lands(g, P, "Island", 3, false);
    let owner = g.perm(m).owner;
    g.stack_pushes += 1;
    let id = g.stack_pushes;
    g.stack.push(StackItem {
        id,
        controller: owner,
        card: None,
        ctx: Ctx { source: Some(m), ..Ctx::default() },
        zone: "trigger",
        imp: 6.0,
        aff: vec![],
        generic: false,
        kind: StackKind::Ability,
        name: "an ability".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    partials::answer_ability(g, P, id).unwrap();
    g.stack.clear();
    *g.player(P)
        .perms
        .iter()
        .find(|&&x| g.perm(x).cd.is_some_and(|c| &*g.db.get(c).name == "Tishana's Tidebinder"))
        .expect("Tidebinder entered")
}

fn face_down(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let c: CardId = take(g, p, name);
    let m = galadriel::enter_face_down(g, p, c).unwrap();
    let x = g.perm_mut(m);
    (x.fly, x.dt, x.vig, x.lifelink) = (false, false, false, false);
    m
}

/// a face-down disguise creature has ward {2}; Tidebinder takes it, and it is back when Tidebinder leaves, while the
/// creature stays face down and without its card's abilities
#[test]
fn a_disguise_ward_returns_when_tidebinder_leaves_and_the_face_stays_down() {
    let mut g = four();
    let m = face_down(&mut g, Q, "Exit Specialist");
    assert!(ward::has_ward(&g, m) && g.perm(m).neutered);
    let tb = tidebind(&mut g, m);
    assert!(!ward::has_ward(&g, m));
    zones::die(&mut g, tb, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(ward::has_ward(&g, m), "the ward is back");
    assert!(g.perm(m).neutered, "a face-down creature gains no printed ability");
}

#[test]
fn tidebinder_leaving_does_not_undo_a_darksteel_mutation() {
    let mut g = four();
    let m = enters(&mut g, Q, "Kappa Cannoneer");
    mutate(&mut g, m);
    let tb = tidebind(&mut g, m);
    zones::die(&mut g, tb, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(m).neutered && !ward::has_ward(&g, m));
}

fn kasmina(g: &mut Game, host: PermId) -> PermId {
    g.skip_etb = true; // the Aura without its enters effect; the test attaches it
    let a = perm(g, P, "Kasmina's Transmutation");
    g.skip_etb = false;
    assert!(sim_core::impls::zur::lock_attach(g, a, host).unwrap(), "{:?} {:?}", g.perm(a).on_bf, g.perm(host).on_bf);
    stack::settle_stack(g).unwrap();
    a
}

#[test]
fn kasmina_takes_a_face_down_ward_and_gives_back_no_printed_ability() {
    let mut g = four();
    let m = face_down(&mut g, Q, "Exit Specialist");
    let a = kasmina(&mut g, m);
    assert!(!ward::has_ward(&g, m), "Kasmina takes the disguise ward");
    zones::die(&mut g, a, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(ward::has_ward(&g, m));
    assert!(g.perm(m).neutered, "still face down");
}

#[test]
fn kasmina_leaving_does_not_free_a_creature_tidebinder_holds() {
    let mut g = four();
    let m = enters(&mut g, Q, "Kappa Cannoneer");
    let a = kasmina(&mut g, m);
    tidebind(&mut g, m);
    zones::die(&mut g, a, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(m).neutered && !ward::has_ward(&g, m));
}

#[test]
fn a_creature_turned_face_up_under_kasmina_keeps_no_abilities_until_it_leaves() {
    let mut g = four();
    let m = face_down(&mut g, Q, "Exalted Angel");
    let a = kasmina(&mut g, m);
    galadriel::turn_face_up(&mut g, Q, m);
    let x = g.perm(m);
    assert_eq!((x.pow, x.tgh, x.fly, x.neutered), (1, 1, false, true));
    zones::die(&mut g, a, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    let x = g.perm(m);
    assert_eq!((x.pow, x.tgh, x.fly, x.neutered), (4, 5, true, false));
}

// ------------------------------------------------------------------ item 6: one live ward everywhere
#[test]
fn removal_targets_are_priced_by_the_live_ward() {
    let mut g = four();
    let sheltered = token(&mut g, R, 2);
    let a = enters(&mut g, R, "Sheltered by Ghosts");
    assert_eq!(g.perm(a).attached, Some(sheltered));
    let stripped = enters(&mut g, Q, "Kappa Cannoneer");
    mutate(&mut g, stripped);
    let swords = card(&g, "Swords to Plowshares");
    let t = removal::legal_targets(&g, P, "exile", "c", false, Some(swords));
    assert!(t.contains(&stripped), "no ward left to pay {t:?} {stripped:?} {sheltered:?}");
    assert!(!t.contains(&sheltered), "a granted ward it cannot pay");
}

#[test]
fn iron_man_offers_a_person_a_creature_whose_ward_is_gone() {
    let mut g = four();
    enters(&mut g, P, "Iron Man, Armored Avenger");
    let m = enters(&mut g, Q, "Kappa Cannoneer");
    mutate(&mut g, m);
    g.perm_mut(m).plus = 0;
    let h = person(&mut g, P, |_| Some("Kappa".into()));
    zones::draw(&mut g, P, 1, false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(h.asked().iter().any(|r| r.choices.iter().any(|c| c.contains("Kappa"))), "{:?}", h.asked());
    assert_eq!(g.perm(m).plus, 1);
}
