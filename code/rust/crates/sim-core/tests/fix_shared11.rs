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

// ------------------------------------------------------------------ items 2 and 3: targets chosen with their wards
#[test]
fn ai_grasp_takes_the_next_best_of_the_same_opponent() {
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let next = token(&mut g, Q, 3);
    enters(&mut g, P, "Grasp of Fate");
    assert!(g.perm(warded).on_bf && !g.perm(next).on_bf);
}

#[test]
fn person_chooses_grasp_targets_and_may_take_none() {
    let mut g = four();
    let big = token(&mut g, Q, 9);
    let small = token(&mut g, Q, 1);
    let other = token(&mut g, R, 5);
    let qname = g.player(Q).name.to_string();
    let rname = g.player(R).name.to_string();
    let h = person(&mut g, P, move |r| {
        if r.prompt.contains(&qname) {
            Some("1/1".into())
        } else if r.prompt.contains(&rname) {
            Some("no target".into())
        } else {
            None
        }
    });
    enters(&mut g, P, "Grasp of Fate");
    assert!(
        prompts(&h).iter().any(|p| p.starts_with("Grasp of Fate: exile which nonland permanent")),
        "{:?}",
        h.asked()
    );
    assert!(!g.perm(small).on_bf, "the chosen one: {:?}", h.asked());
    assert!(g.perm(big).on_bf && g.perm(other).on_bf);
}

#[test]
fn person_banishing_light_must_take_a_target_and_picks_it() {
    let mut g = four();
    let big = token(&mut g, Q, 9);
    let small = token(&mut g, R, 1);
    let h = person(&mut g, P, |_| Some("1/1".into()));
    enters(&mut g, P, "Banishing Light");
    let asked = h.asked();
    let r = asked.iter().find(|r| r.prompt.starts_with("Banishing Light")).expect("asked");
    assert!(!r.choices.iter().any(|c| c == "no target"), "{:?}", r.choices);
    assert!(g.perm(big).on_bf && !g.perm(small).on_bf);
}

#[test]
fn detention_sphere_pays_ward_and_a_person_chooses() {
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let next = enters(&mut g, R, "Sol Ring");
    enters(&mut g, P, "Detention Sphere");
    assert!(g.perm(warded).on_bf && !g.perm(next).on_bf);

    let mut g = four();
    let mine = enters(&mut g, P, "Sol Ring");
    let theirs = enters(&mut g, Q, "Sol Ring");
    let other = enters(&mut g, R, "Rhystic Study");
    let h =
        person(&mut g, P, |r| Some(if r.prompt.starts_with("Detention") { "Sol Ring".into() } else { "no".into() }));
    enters(&mut g, P, "Detention Sphere");
    assert!(!g.perm(mine).on_bf && !g.perm(theirs).on_bf && g.perm(other).on_bf, "{:?}", h.asked());
}

#[test]
fn a_person_chooses_what_calix_waits_on() {
    let mut g = four();
    let calix = enters(&mut g, P, "Calix, Destiny's Hand");
    let cheap = enters(&mut g, P, "Mirari's Wake");
    let dear = enters(&mut g, P, "Sandwurm Convergence");
    let small = token(&mut g, Q, 1);
    let h = person(&mut g, P, |r| {
        Some(if r.choices.iter().any(|c| c.contains("1/1")) { "1/1".into() } else { "Sandwurm".into() })
    });
    // (both targets are chosen as the -3 is activated, CR 602.2b, so it is activated and not resolved by hand)
    g.perm_mut(calix).loyalty = Some(20);
    let opts = sim_core::impls::common::walker_options(&mut g, calix, P, Some(false)).unwrap();
    let act = opts
        .into_iter()
        .filter_map(|o| o.act)
        .find(|x| matches!(x, sim_core::hooks::Action::Ability { arg: 1, .. }))
        .unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P, &act).unwrap(), "{:?}", h.asked());
    sim_core::engine::stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(small).on_bf, "{:?}", h.asked());
    assert!(g.perm(dear).data.get(DataKey::Oring).is_some() && g.perm(cheap).data.get(DataKey::Oring).is_none());
}

#[test]
fn person_battle_at_the_helvault_may_take_their_own() {
    let mut g = four();
    let mine = token(&mut g, P, 2);
    let h = person(&mut g, P, |_| None);
    enters(&mut g, P, "Battle at the Helvault");
    assert!(!g.perm(mine).on_bf, "{:?}", h.asked());
}

#[test]
fn lagrella_puts_two_counters_on_your_returned_creature() {
    let mut g = four();
    let elves = enters(&mut g, P, "Llanowar Elves");
    let h = person(&mut g, P, |r| Some(if r.prompt.contains("you control") { "Llanowar".into() } else { "no".into() }));
    let l = enters(&mut g, P, "Lagrella, the Magpie");
    assert!(!g.perm(elves).on_bf, "{:?}", h.asked());
    zones::die(&mut g, l, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    let back = *g
        .player(P)
        .perms
        .iter()
        .find(|&&x| g.perm(x).cd.is_some_and(|c| &*g.db.get(c).name == "Llanowar Elves"))
        .expect("returned");
    assert_eq!(g.perm(back).plus, 2);
}

/// the adversarial test's board, with a person who aims at both: one unpaid ward counters both exiles
#[test]
fn person_angel_of_the_ruins_unpaid_ward_counters_both_exiles() {
    let mut g = four();
    perm(&mut g, Q, "Bronze Guardian");
    let ring = perm(&mut g, Q, "Sol Ring");
    let study = perm(&mut g, R, "Rhystic Study");
    let h =
        person(&mut g, P, |r| Some(if r.prompt.contains("(1 of 2)") { "Sol Ring".into() } else { "Rhystic".into() }));
    enters(&mut g, P, "Angel of the Ruins");
    assert!(g.perm(ring).on_bf && g.perm(study).on_bf, "{:?}", h.asked());
}

#[test]
fn ai_angel_of_the_ruins_takes_the_next_best_for_a_ward_it_cannot_pay() {
    let mut g = four();
    perm(&mut g, Q, "Bronze Guardian");
    let ring = perm(&mut g, Q, "The One Ring");
    let study = perm(&mut g, R, "Rhystic Study");
    let other = perm(&mut g, S, "Propaganda");
    enters(&mut g, P, "Angel of the Ruins");
    assert!(g.perm(ring).on_bf && !g.perm(study).on_bf && !g.perm(other).on_bf);
}

#[test]
fn angel_of_serenity_settles_wards_together_and_a_person_chooses() {
    // the AI: the unpayable ward target is left, the others go
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let a = enters(&mut g, Q, "Baneslayer Angel");
    let b = enters(&mut g, R, "Baneslayer Angel");
    enters(&mut g, P, "Angel of Serenity");
    let left = (g.perm(warded).on_bf, g.perm(a).on_bf, g.perm(b).on_bf);
    assert_eq!(left, (true, false, false), "{:?}", g.log);
    // a person: a creature card in a graveyard
    let mut g = four();
    let theirs = token(&mut g, Q, 4);
    let dead = take(&mut g, P, "Llanowar Elves");
    g.player_mut(P).gy.push(dead);
    let h = person(&mut g, P, |r| {
        Some(if r.prompt.contains("(1 of 3)") { "graveyard".into() } else { "no more targets".into() })
    });
    let angel = enters(&mut g, P, "Angel of Serenity");
    assert!(g.perm(theirs).on_bf, "{:?}", h.asked());
    assert!(g.player(P).exile.contains(&dead));
    zones::die(&mut g, angel, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P).hand.contains(&dead));
}

#[test]
fn hammers_of_moradin_respects_ward() {
    let mut g = four();
    let h = enters(&mut g, P, "Hammers of Moradin");
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let next = token(&mut g, Q, 1);
    let other = token(&mut g, R, 2);
    combat::attack_triggers(&mut g, P, &[h], Q).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(warded).tapped && g.perm(next).tapped && g.perm(other).tapped);

    let mut g = four();
    let h = enters(&mut g, P, "Hammers of Moradin");
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let other = token(&mut g, R, 2);
    let who = person(&mut g, P, |_| None);
    combat::attack_triggers(&mut g, P, &[h], Q).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(warded).tapped && !g.perm(other).tapped, "unpaid ward counters all of it: {:?}", who.asked());
}

#[test]
fn specimen_freighter_settles_wards_together_and_a_person_chooses() {
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let next = enters(&mut g, R, "Baneslayer Angel");
    enters(&mut g, P, "Specimen Freighter");
    assert!(g.perm(warded).on_bf && !g.perm(next).on_bf);

    let mut g = four();
    let theirs = token(&mut g, Q, 1);
    let h = person(&mut g, P, |r| Some(if r.prompt.contains("(1 of 2)") { "1/1".into() } else { "no target".into() }));
    enters(&mut g, P, "Specimen Freighter");
    assert!(!g.perm(theirs).on_bf, "{:?}", h.asked());
}

#[test]
fn riptide_gearhulk_settles_wards_together_and_a_person_chooses() {
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let next = enters(&mut g, R, "Baneslayer Angel");
    enters(&mut g, P, "Riptide Gearhulk");
    assert!(g.perm(warded).on_bf && !g.perm(next).on_bf);

    let mut g = four();
    let big = token(&mut g, Q, 9);
    let small = token(&mut g, Q, 1);
    let h = person(&mut g, P, |_| Some("1/1".into()));
    enters(&mut g, P, "Riptide Gearhulk");
    assert!(g.perm(big).on_bf && !g.perm(small).on_bf, "{:?}", h.asked());
}

#[test]
fn inferno_titan_does_not_lose_its_damage_to_an_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Bronze Guardian"); // Q's other artifacts have ward {2}
    let warded = enters(&mut g, Q, "Solemn Simulacrum"); // 2/2
    let free = token(&mut g, R, 3); // the two can't both die to 3 damage, and the warded one is worth more
    enters(&mut g, P, "Inferno Titan");
    assert!(g.perm(warded).on_bf && !g.perm(free).on_bf, "{:?}", g.log);
}

#[test]
fn drakuseth_aims_at_three_different_targets_and_pays_their_wards_together() {
    let attack = |g: &mut Game| {
        let d = enters(g, P, "Drakuseth, Maw of Flames");
        combat::attack_triggers(g, P, &[d], Q).unwrap();
        stack::settle_stack(g).unwrap();
    };
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let before: Vec<i32> = [Q, R, S].iter().map(|&q| g.player(q).life).collect();
    attack(&mut g);
    let lost: Vec<i32> = [Q, R, S].iter().zip(&before).map(|(&q, &l)| l - g.player(q).life).collect();
    assert!(g.perm(warded).on_bf);
    let mut sorted = lost.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, [3, 3, 4], "one hit each: {lost:?}");

    // a person cannot name the same target twice
    let mut g = four();
    let h = person(&mut g, P, |_| Some("yes".into()));
    attack(&mut g);
    let asked: Vec<Request> = h.asked().into_iter().filter(|r| r.prompt.starts_with("Drakuseth")).collect();
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert_eq!(asked[1].choices.len(), asked[0].choices.len(), "one target gone, 'no more targets' added");
    assert!(!asked[1].choices.contains(&asked[0].choices[0]));
}

#[test]
fn the_reaper_pays_both_wards_or_takes_another_creature() {
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let a = token(&mut g, Q, 4);
    let b = token(&mut g, R, 3);
    enters(&mut g, P, "The Reaper, King No More");
    assert_eq!((g.perm(warded).plus, g.perm(a).plus, g.perm(b).plus), (0, -1, -1));

    // a person who aims at the warded one and cannot pay loses the whole ability
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let a = token(&mut g, R, 4);
    let h = person(&mut g, P, |r| {
        if !r.prompt.starts_with("The Reaper") {
            return None;
        }
        Some(if r.choices.iter().any(|c| c.contains("4/4")) { "4/4".into() } else { "Kappa".into() })
    });
    enters(&mut g, P, "The Reaper, King No More");
    assert_eq!((g.perm(warded).plus, g.perm(a).plus), (0, 0), "{:?}", h.asked());
}

#[test]
fn ulamog_names_two_permanents_whose_wards_it_can_pay_together() {
    let mut g = four();
    let a = enters(&mut g, Q, "Kappa Cannoneer");
    let b = enters(&mut g, R, "Kappa Cannoneer");
    let c = enters(&mut g, S, "Llanowar Elves");
    lands(&mut g, P, "Wastes", 4, false);
    let ch = sim_core::impls::eldrazi_cast::hunger_pick(&g, P, &|_, _| true).unwrap();
    let t = ch.perms(0);
    assert_eq!(t.len(), 2);
    assert!(!(t.contains(&a) && t.contains(&b)), "8 mana of ward with 4 lands: {t:?}");
    assert!(t.contains(&c), "{t:?}");
}

#[test]
fn sword_of_sinew_and_steel_skips_the_ward_it_cannot_pay() {
    let mut g = four();
    let creature = enters(&mut g, P, "Kitchen Finks");
    let sword = enters(&mut g, P, "Sword of Sinew and Steel");
    g.perm_mut(sword).attached = Some(creature);
    perm(&mut g, Q, "Bronze Guardian");
    let ring = perm(&mut g, Q, "Sol Ring");
    let walker = enters(&mut g, R, "Jace, the Mind Sculptor");
    let fired = sim_core::dsl::Fired { attacker: Some(creature), defender: Some(Q), ..Default::default() };
    sim_core::dsl::fire(&mut g, "combat_damage", fired).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(ring).on_bf && !g.perm(walker).on_bf);
}

#[test]
fn amazing_acrobatics_taps_nothing_when_a_ward_goes_unpaid() {
    // the AI takes only what it can pay
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let a = token(&mut g, Q, 2);
    let b = token(&mut g, R, 2);
    bulk_blue::acrobatics_tap(&mut g, P).unwrap();
    assert!(!g.perm(warded).tapped && g.perm(a).tapped && g.perm(b).tapped);
    // a person who names it and cannot pay loses both
    let mut g = four();
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let a = token(&mut g, R, 2);
    let h = person(&mut g, P, |r| Some(if r.prompt.contains("(1 of") { "2/2".into() } else { "Kappa".into() }));
    bulk_blue::acrobatics_tap(&mut g, P).unwrap();
    assert!(!g.perm(warded).tapped && !g.perm(a).tapped, "{:?}", h.asked());
}

#[test]
fn amazing_acrobatics_as_the_attacker_taps_blockers_whose_wards_it_can_pay() {
    let mut g = four();
    lands(&mut g, P, "Island", 3, false); // the spell's cost leaves nothing for ward {4}
    let warded = enters(&mut g, Q, "Kappa Cannoneer");
    let a = token(&mut g, Q, 4);
    let b = token(&mut g, Q, 3);
    hand(&mut g, P, &["Amazing Acrobatics"]);
    let atk = vec![token(&mut g, P, 5), token(&mut g, P, 5)];
    sim_core::cardcode::hand_attack(&mut g, P, &atk, Q).unwrap();
    assert!(!g.perm(warded).tapped && g.perm(a).tapped && g.perm(b).tapped, "{:?}", g.log);
}

// ------------------------------------------------------------------ item 5: graveyard abilities
fn to_gy(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

fn needle(g: &mut Game, c: CardId) {
    let n = perm(g, Q, "Pithing Needle");
    g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
}

#[test]
fn ai_graveyard_abilities_respect_pithing_needle() {
    for name in ["Reconstructed Thopter", "Earthquake Dragon"] {
        for needled in [false, true] {
            let mut g = four();
            let c = to_gy(&mut g, P, name);
            lands(&mut g, P, "Forest", 18, false);
            if needled {
                needle(&mut g, c);
            }
            let s = Situation::new(&g, P);
            let post = if name == "Earthquake Dragon" { None } else { Some(false) };
            let offered = brain::hook_options(&mut g, P, &s, post).unwrap().iter().any(|o| o.label.contains(name));
            assert_eq!(offered, !needled, "{name} needled={needled}");
        }
    }
}

fn gy_labels(g: &mut Game, c: CardId) -> Vec<String> {
    sim_core::human::alt::gy_alts(g, P, c).unwrap().into_iter().map(|x| x.0).collect()
}

#[test]
fn a_person_is_offered_the_graveyard_abilities_the_ai_holds_back() {
    for name in ["Earthquake Dragon", "Crown of Skemfar", "Otharri, Suns' Glory", "Multani, Yavimaya's Avatar"] {
        for needled in [false, true] {
            let mut g = four();
            g.active = Some(Q); // every one of them is usable at any time
            let c = to_gy(&mut g, P, name);
            if needled {
                needle(&mut g, c);
            }
            person(&mut g, P, |_| None);
            assert_eq!(!gy_labels(&mut g, c).is_empty(), !needled, "{name} needled={needled}");
        }
    }
}

#[test]
fn a_person_chooses_the_land_earthquake_dragon_sacrifices() {
    let mut g = four();
    let c = to_gy(&mut g, P, "Earthquake Dragon");
    lands(&mut g, P, "Forest", 3, false);
    let waste = lands(&mut g, P, "Wastes", 1, false)[0];
    g.player_mut(P).pool.add('G', 3); // a person pays from their pool
    let h = person(&mut g, P, |_| Some("Wastes".into()));
    let ways = sim_core::human::alt::gy_alts(&mut g, P, c).unwrap();
    assert_eq!(ways.len(), 1);
    assert_eq!(sim_core::human::alt::run(&mut g, P, c, &ways[0].1).unwrap(), None);
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.player(P).lands.contains(&waste), "{:?}", h.asked());
    assert_eq!(g.player(P).lands.len(), 3);
    assert!(g.player(P).hand.contains(&c));
}

#[test]
fn titan_and_gearhulk_do_not_target_through_protection_from_their_colour() {
    // Sword of War and Peace: the equipped creature has protection from red and from white
    let sworded = |g: &mut Game, pow: i32| {
        let m = token(g, Q, pow); // +2/+2 with the sword
        let sword = perm(g, Q, "Sword of War and Peace");
        g.perm_mut(sword).attached = Some(m);
        m
    };
    let mut g = four();
    let safe = sworded(&mut g, 1);
    let other = token(&mut g, R, 3);
    enters(&mut g, P, "Inferno Titan");
    assert!(g.perm(safe).on_bf && !g.perm(other).on_bf, "{:?}", g.log);

    let mut g = four();
    let safe = sworded(&mut g, 9); // worth more than the sword, which is Q's only other permanent
    enters(&mut g, P, "Riptide Gearhulk");
    assert!(g.perm(safe).on_bf, "{:?}", g.log);
}
