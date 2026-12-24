//! Practice mode (a person): colourless mana, E3a (human/mana.rs, engine/mana.rs; the `molecule_man` deck). A person taps sources
//! by hand and spends the pool: "one mana of any colour" is never {C}, Eldrazi Temple's and Shrine of the Forsaken Gods'
//! restricted {C}{C} is a bucket of the pool, Forsaken Monument's extra {C} comes with the tap.
mod play_common;
use play_common::*;
use sim_core::human::mana::{self, ManaPool, Spending};
use sim_core::state::Step;
use sim_core::testkit::parts;

fn person() -> Game {
    let mut g = table(&["molecule_man", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    seat(&mut g, P0, vec![]);
    g
}

/// the cost problem of casting `name` from the pool ({generic} and pips from the card's own cost)
fn problem(g: &Game, name: &str, generic: u32, pips: &str) -> Option<String> {
    parts::card_cost_problem(g, P0, card(g, name), generic, pips)
}

fn source_named<'a>(s: &'a [mana::SourceInfo], what: &str) -> &'a mana::SourceInfo {
    s.iter().find(|x| x.name.contains(what)).unwrap_or_else(|| panic!("no source {what:?} in {s:?}"))
}

fn pool(g: &Game) -> ManaPool {
    g.player(P0).pool.clone()
}

// ================================================================== any colour is never {C}
#[test]
fn an_any_colour_source_offers_five_colours_not_c() {
    let mut g = person();
    perm(&mut g, P0, "Lotus Petal");
    let s = mana::sources(&g, P0);
    let mox = source_named(&s, "Lotus Petal");
    assert_eq!(mox.colours, "WUBRG", "the browser shows five colour buttons");
    assert_eq!(mana::tap(&mut g, P0, mox.id as i64, Some('W')).unwrap(), None);
    assert_eq!(pool(&g).text(), "{W}", "tapping for white puts {{W}} in the pool");
    assert!(
        problem(&g, "Kozilek's Command", 0, "CC").is_some_and(|p| p.contains("{C}{C}")),
        "{{W}} cannot pay {{C}}{{C}}, and the message says what is missing"
    );
}

#[test]
fn any_colour_pool_mana_does_not_pay_a_c_pip() {
    let mut g = person();
    g.player_mut(P0).pool.add('A', 2);
    assert!(problem(&g, "Kozilek's Command", 0, "CC").is_some(), "plan_plain: m[6] pays no {{C}} pip");
    assert!(problem(&g, "Sol Ring", 1, "").is_none(), "but it pays generic mana");
    assert!(problem(&g, "Warping Wail", 1, "C").is_some(), "{{1}}{{C}} needs a real {{C}}");
    g.player_mut(P0).pool.add('C', 1);
    assert!(problem(&g, "Warping Wail", 1, "C").is_none(), "one {{C}} and one any-colour mana");
}

#[test]
fn a_treasure_is_offered_as_five_colours_in_a_colourless_deck() {
    let mut g = person();
    g.player_mut(P0).treasures = 1;
    let s = mana::sources(&g, P0);
    assert_eq!(source_named(&s, "Treasure").colours, "WUBRG");
    // the automatic tapping (a tax) skips it for a {C} pip
    assert!(!mana::can_tap_to_pay(&g, P0, 0, "C"), "a Treasure cannot pay a {{C}} pip");
    assert!(mana::can_tap_to_pay(&g, P0, 1, ""), "but it pays generic mana");
}

#[test]
fn karns_colourless_mana_pays_a_c_pip() {
    let mut g = person();
    g.player_mut(P0).pool.art = 1; // {C} that may not pay for a nonartifact spell
    g.player_mut(P0).pool.spending = Some(Spending::Card(card(&g, "Sol Ring")));
    let mut p = pool(&g);
    assert!(p.can_pay(&g, P0, 0, "C"), "it is {{C}}: an artifact spell's {{C}} pip");
    p.spending = Some(Spending::Card(card(&g, "Thought-Knot Seer")));
    assert!(!p.can_pay(&g, P0, 0, "C"), "not for a nonartifact spell");
}

// ================================================================== Eldrazi Temple
fn temple_person(extra: usize) -> (Game, sim_core::ids::PermId) {
    let mut g = person();
    lands(&mut g, P0, "Wastes", extra, false);
    let t = lands(&mut g, P0, "Eldrazi Temple", 1, false)[0];
    (g, t)
}

#[test]
fn the_temple_is_two_sources_one_named_for_its_restriction() {
    let (g, t) = temple_person(0);
    let s = mana::sources(&g, P0);
    let temples: Vec<_> = s.iter().filter(|x| x.name.starts_with("Eldrazi Temple")).collect();
    assert_eq!(temples.len(), 2);
    let plain = temples.iter().find(|x| x.name == "Eldrazi Temple").expect("the plain ability");
    let cc = temples.iter().find(|x| x.name != "Eldrazi Temple").expect("the restricted ability");
    assert_eq!((plain.colours.as_str(), plain.amount, plain.restricted), ("C", 1, None));
    assert_eq!(cc.name, "Eldrazi Temple ({C}{C}: colorless Eldrazi spells and abilities only)");
    assert_eq!((cc.colours.as_str(), cc.amount), ("C", 2));
    assert!(cc.restricted.is_some());
    assert_eq!(plain.land, cc.land, "the same land: one tap");
    assert_eq!(plain.land, g.player(P0).lands.iter().position(|&l| l == t));
    assert_eq!(mana::available(&g, P0), 2, "one land, its larger ability");
}

#[test]
fn the_restricted_cc_pays_colourless_eldrazi_spells_only() {
    let (mut g, _t) = temple_person(0);
    let s = mana::sources(&g, P0);
    let cc = s.iter().find(|x| x.restricted.is_some()).unwrap().id as i64;
    assert_eq!(mana::tap(&mut g, P0, cc, None).unwrap(), None);
    assert_eq!((pool(&g).eldrazi, pool(&g).total()), (2, 2));
    assert!(pool(&g).text().contains("{C}{C} for colorless Eldrazi spells and abilities"), "{}", pool(&g).text());
    assert!(problem(&g, "Kozilek's Command", 0, "CC").is_none(), "{{C}}{{C}} of a colourless Eldrazi instant");
    assert!(
        problem(&g, "Matter Reshaper", 1, "C").is_none(),
        "a pip and a generic mana of a colourless Eldrazi creature"
    );
    assert!(problem(&g, "Sol Ring", 1, "").is_some(), "Sol Ring is no Eldrazi");
    assert!(problem(&g, "Warping Wail", 1, "C").is_some(), "Warping Wail is no Eldrazi");
    assert!(problem(&g, "Llanowar Elves", 0, "G").is_some());
    // paying takes the restricted mana
    let c = card(&g, "Kozilek's Command");
    assert!(parts::pay_card_from_pool(&mut g, P0, c, 0, "CC").is_none());
    assert_eq!(pool(&g).total(), 0);
}

#[test]
fn the_restricted_cc_pays_an_ability_of_a_colourless_eldrazi() {
    let (mut g, _t) = temple_person(0);
    let eld = perm(&mut g, P0, "Endbringer");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    g.player_mut(P0).pool.eldrazi = 2;
    let mut p = pool(&g);
    p.spending = Some(Spending::Perm(eld));
    assert!(p.can_pay(&g, P0, 2, ""), "abilities of colourless Eldrazi");
    p.spending = Some(Spending::Perm(elf));
    assert!(!p.can_pay(&g, P0, 1, ""), "not a green creature's");
    p.spending = None;
    assert!(!p.can_pay(&g, P0, 1, ""), "not another cost, a tax");
}

#[test]
fn a_tax_never_taps_the_restricted_ability() {
    let (mut g, _t) = temple_person(0);
    assert!(mana::tap_to_pay(&mut g, P0, 1, "").unwrap());
    assert_eq!((pool(&g).eldrazi, pool(&g).m[5]), (0, 1), "the plain {{C}}: a tax is not a colourless Eldrazi spell");
}

#[test]
fn restricted_mana_empties_as_the_step_ends() {
    let (mut g, _t) = temple_person(0);
    g.player_mut(P0).pool.eldrazi = 2;
    g.player_mut(P0).pool.cless = 2;
    mana::empty_pools(&mut g);
    assert_eq!((pool(&g).eldrazi, pool(&g).cless, pool(&g).total()), (0, 0, 0));
}

#[test]
fn nyxbloom_triples_the_restricted_tap_and_the_monument_adds_plain_c() {
    let (mut g, _t) = temple_person(0);
    perm(&mut g, P0, "Nyxbloom Ancient");
    perm(&mut g, P0, "Forsaken Monument");
    let s = mana::sources(&g, P0);
    let cc = s.iter().find(|x| x.restricted.is_some()).unwrap();
    assert_eq!(cc.amount, 7, "2 x 3, then the Monument's one");
    let id = cc.id as i64;
    assert_eq!(mana::tap(&mut g, P0, id, None).unwrap(), None);
    assert_eq!((pool(&g).eldrazi, pool(&g).m[5]), (6, 1), "the Monument's trigger is its own mana: plain {{C}}");
}

// ================================================================== Shrine of the Forsaken Gods
#[test]
fn the_shrines_restricted_ability_is_listed_only_with_seven_lands() {
    let mut g = person();
    lands(&mut g, P0, "Wastes", 5, false);
    lands(&mut g, P0, "Shrine of the Forsaken Gods", 1, false);
    let s = mana::sources(&g, P0);
    assert_eq!(s.iter().filter(|x| x.name.starts_with("Shrine")).count(), 1, "six lands: the plain {{C}} only");
    lands(&mut g, P0, "Wastes", 1, false);
    let s = mana::sources(&g, P0);
    let cc = s.iter().find(|x| x.restricted.is_some()).expect("seven lands: the restricted ability");
    assert_eq!(cc.name, "Shrine of the Forsaken Gods ({C}{C}: colorless spells only)");
    let id = cc.id as i64;
    assert_eq!(mana::tap(&mut g, P0, id, None).unwrap(), None);
    assert_eq!(pool(&g).cless, 2);
    assert!(problem(&g, "Sol Ring", 1, "").is_none(), "an artifact is a colourless spell");
    assert!(problem(&g, "Warping Wail", 1, "C").is_none(), "a colourless instant");
    assert!(problem(&g, "Guttersnipe", 2, "R").is_some(), "a red creature spell: {{2}} cannot come from it");
    assert!(problem(&g, "Guttersnipe", 2, "").is_some());
}

// ================================================================== Forsaken Monument
#[test]
fn tapping_sol_ring_with_a_monument_makes_three_c() {
    let mut g = person();
    let sol = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Forsaken Monument");
    let s = mana::sources(&g, P0);
    let id = source_named(&s, "Sol Ring").id as i64;
    assert_eq!(source_named(&s, "Sol Ring").amount, 3);
    assert_eq!(mana::tap(&mut g, P0, id, None).unwrap(), None);
    assert_eq!(pool(&g).m[5], 3);
    assert!(g.perm(sol).tapped);
}

#[test]
fn a_source_that_makes_colours_too_gets_the_extra_c_when_the_person_takes_c() {
    // Brushland: {T}: Add {C}, or {G} or {W} (1 damage): the person's {C} tap is a tap for {C}; the unit has colours, so the
    // Monument's extra is added by `tap` (the planner's unit does not carry it: proposed limit E3-L3)
    let mut g = person();
    let l = lands(&mut g, P0, "Brushland", 1, false)[0];
    perm(&mut g, P0, "Forsaken Monument");
    let s = mana::sources(&g, P0);
    let b = source_named(&s, "Brushland");
    assert_eq!((b.colours.as_str(), b.amount), ("WGC", 1));
    let id = b.id as i64;
    assert_eq!(mana::tap(&mut g, P0, id, Some('C')).unwrap(), None);
    assert_eq!((pool(&g).m[5], g.player(P0).life), (2, 40), "{{C}} and the Monument's {{C}}, no pain for {{C}}");
    assert!(g.perm(l).tapped);
    // {G} from it gets nothing extra
    let mut g = person();
    lands(&mut g, P0, "Brushland", 1, false);
    perm(&mut g, P0, "Forsaken Monument");
    let s = mana::sources(&g, P0);
    let id = source_named(&s, "Brushland").id as i64;
    assert_eq!(mana::tap(&mut g, P0, id, Some('G')).unwrap(), None);
    assert_eq!((pool(&g).m[2], pool(&g).m[4], pool(&g).m[5]), (0, 1, 0), "{{G}} only (1 damage)");
    assert_eq!(g.player(P0).life, 39);
}

#[test]
fn ancient_tomb_with_a_monument_makes_three_c() {
    let mut g = person();
    let l = lands(&mut g, P0, "Ancient Tomb", 1, false)[0];
    perm(&mut g, P0, "Forsaken Monument");
    let s = mana::sources(&g, P0);
    assert_eq!(source_named(&s, "Ancient Tomb").amount, 3, "{{C}}{{C}} and the Monument's {{C}}");
    let id = source_named(&s, "Ancient Tomb").id as i64;
    assert_eq!(mana::tap(&mut g, P0, id, None).unwrap(), None);
    assert_eq!(pool(&g).m[5], 3);
    assert!(g.perm(l).tapped);
    assert_eq!(g.player(P0).life, 38, "Ancient Tomb still deals 2 damage");
}

/// P2-2: a person spends the Temple's restricted {C}{C} on a compiled ability of a colourless Eldrazi (Spawnsire of Ulamog's
/// {4}: create two Spawn), through the real "use" path: `pay_ability_cost` pays as that permanent's ability
#[test]
fn a_person_pays_spawnsires_ability_with_the_temples_restricted_mana() {
    let mut g = person();
    seat(&mut g, P0, vec![pick(0), pass()]); // "which ability?", then the priority pass that resolves it
    let spawn = perm(&mut g, P0, "Spawnsire of Ulamog");
    lands(&mut g, P0, "Wastes", 2, false);
    lands(&mut g, P0, "Eldrazi Temple", 1, false);
    let s = mana::sources(&g, P0);
    let cc = s.iter().find(|x| x.restricted.is_some()).expect("the Temple's restricted ability").id as i64;
    assert_eq!(mana::tap(&mut g, P0, cc, None).unwrap(), None);
    for _ in 0..2 {
        // the source ids are positions in the current list: ask again after each tap
        let w = mana::sources(&g, P0).iter().find(|x| x.name == "Wastes").expect("an untapped Wastes").id as i64;
        assert_eq!(mana::tap(&mut g, P0, w, None).unwrap(), None);
    }
    assert_eq!((pool(&g).eldrazi, pool(&g).m[5]), (2, 2));
    let spawns = |g: &Game| g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count();
    assert_eq!(spawns(&g), 0);
    let idx = g.player(P0).perms.iter().position(|&m| m == spawn).unwrap();
    let r = sim_core::human::human::apply(&mut g, P0, &serde_json::json!({"do":"use", "perm": idx, "ability": 0}));
    assert_eq!(r.unwrap(), None, "the {{4}} is paid: {}", pool(&g).text());
    assert_eq!(spawns(&g), 2, "two Spawn");
    assert_eq!(pool(&g).total(), 0, "all four mana were spent: {}", pool(&g).text());
}

/// Gilded Lotus in a colourless identity (its colour set is empty, so its unit is `Shape::Free`): a person taps it for three
/// mana at once, with no "choose the colour of the next mana" prompt. The prompt, answered by "cancel", left the source
/// untapped and a policy that taps the first source looped forever (practice `adv_cali5c_session`, E3a round 4).
#[test]
fn gilded_lotus_taps_for_three_without_a_colour_prompt_in_a_colourless_identity() {
    let mut g = person();
    perm(&mut g, P0, "Gilded Lotus");
    let s = mana::sources(&g, P0);
    let lotus = source_named(&s, "Gilded Lotus");
    assert_eq!((lotus.amount, lotus.colours.as_str()), (3, "WUBRG"));
    assert_eq!(mana::tap(&mut g, P0, lotus.id as i64, None).unwrap(), None, "no prompt (the script has no answers)");
    assert_eq!(pool(&g).total(), 3);
    assert!(mana::sources(&g, P0).iter().all(|x| !x.name.contains("Gilded Lotus")), "the Lotus is tapped");
    assert!(problem(&g, "Kozilek's Command", 0, "CC").is_some(), "three mana of any colour pay no {{C}} pip");
    assert!(problem(&g, "Sol Ring", 1, "").is_none(), "but they pay generic mana");
}
