//! Adversarial tests for E3a, practice mode (a person's pool: `human/mana.rs`). Table: `molecule_man` (empty identity) vs `sheoldred`.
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

fn pool(g: &Game) -> ManaPool {
    g.player(P0).pool.clone()
}

fn source_named<'a>(s: &'a [mana::SourceInfo], what: &str) -> &'a mana::SourceInfo {
    s.iter().find(|x| x.name.contains(what)).unwrap_or_else(|| panic!("no source {what:?} in {s:?}"))
}

/// a person cannot ask an any-colour source for {C}
#[test]
fn tapping_a_lotus_petal_for_c_is_refused() {
    let mut g = person();
    perm(&mut g, P0, "Lotus Petal");
    let s = mana::sources(&g, P0);
    let id = source_named(&s, "Lotus Petal").id as i64;
    let r = mana::tap(&mut g, P0, id, Some('C')).unwrap();
    assert!(r.is_some(), "Lotus Petal makes one mana of any colour, never {{C}}: got {r:?}, pool {}", pool(&g).text());
    assert_eq!(pool(&g).m[5], 0);
}

/// Mana Confluence is a land that makes one mana of any colour: the person is offered five colours, not {C} (E3-L1)
#[test]
fn a_person_cannot_tap_mana_confluence_for_c() {
    let mut g = person();
    lands(&mut g, P0, "Mana Confluence", 1, false);
    let s = mana::sources(&g, P0);
    let b = source_named(&s, "Mana Confluence");
    assert!(!b.colours.contains('C'), "Mana Confluence offers {{C}}: {}", b.colours);
}

/// the short-payment text counts the Temple's restricted bucket (E3a-N1)
#[test]
fn the_missing_text_counts_the_restricted_bucket() {
    let mut g = person();
    g.player_mut(P0).pool.eldrazi = 2;
    g.player_mut(P0).pool.m[5] = 2; // two plain {C}
    // Reality Smasher {4}{C}: five mana wanted, four in the pool: one short
    let why = parts::card_cost_problem(&g, P0, card(&g, "Reality Smasher"), 4, "C").expect("four mana cannot pay five");
    assert!(why.contains("Missing {1}."), "one mana short, the message must say so: {why}");
}

/// once the plain {C} of the Temple is tapped the restricted entry is gone (one tap), and the other way round
#[test]
fn the_temple_is_tapped_once() {
    let mut g = person();
    lands(&mut g, P0, "Eldrazi Temple", 1, false);
    let s = mana::sources(&g, P0);
    let plain = s.iter().find(|x| x.name == "Eldrazi Temple").unwrap().id as i64;
    assert_eq!(mana::tap(&mut g, P0, plain, None).unwrap(), None);
    assert!(
        mana::sources(&g, P0).iter().all(|x| !x.name.starts_with("Eldrazi Temple")),
        "the land is tapped: neither ability is offered"
    );
    assert_eq!((pool(&g).eldrazi, pool(&g).m[5]), (0, 1));
    let mut g = person();
    lands(&mut g, P0, "Eldrazi Temple", 1, false);
    let s = mana::sources(&g, P0);
    let cc = s.iter().find(|x| x.restricted.is_some()).unwrap().id as i64;
    assert_eq!(mana::tap(&mut g, P0, cc, None).unwrap(), None);
    assert!(mana::sources(&g, P0).iter().all(|x| !x.name.starts_with("Eldrazi Temple")));
}

/// a Temple and a Monument: the plain {C} is {C}{C} (the extra), the restricted {C}{C} keeps the restriction
#[test]
fn temple_plain_tap_with_a_monument_is_two_c() {
    let mut g = person();
    lands(&mut g, P0, "Eldrazi Temple", 1, false);
    perm(&mut g, P0, "Forsaken Monument");
    let s = mana::sources(&g, P0);
    let plain = s.iter().find(|x| x.name == "Eldrazi Temple").unwrap();
    assert_eq!(plain.amount, 2, "{{C}} and the Monument's {{C}}");
    let id = plain.id as i64;
    assert_eq!(mana::tap(&mut g, P0, id, None).unwrap(), None);
    assert_eq!((pool(&g).m[5], pool(&g).eldrazi), (2, 0));
}

/// the pool text and total with both buckets
#[test]
fn both_buckets_are_in_total_and_text_and_empty_together() {
    let mut g = person();
    g.player_mut(P0).pool.eldrazi = 2;
    g.player_mut(P0).pool.cless = 3;
    let p = pool(&g);
    assert_eq!(p.total(), 5);
    assert!(p.text().contains("{C}{C} for colorless Eldrazi spells and abilities"), "{}", p.text());
    assert!(p.text().contains("{C}{C}{C} for colorless spells"), "{}", p.text());
    let mut p = p;
    p.empty();
    assert_eq!(p.total(), 0);
    assert_eq!(p.has_text(), "is empty");
}

/// Reality Smasher {4}{C} from the Temple's {C}{C} + two plain {C} + one any-colour mana: five mana, all of them usable
#[test]
fn restricted_bucket_plus_any_colour_pays_an_eldrazi_with_a_c_pip() {
    let mut g = person();
    g.player_mut(P0).pool.eldrazi = 2;
    g.player_mut(P0).pool.m[5] = 1;
    g.player_mut(P0).pool.m[6] = 2; // any colour: pays generic
    let c = card(&g, "Reality Smasher");
    assert!(parts::card_cost_problem(&g, P0, c, 4, "C").is_none());
    assert!(parts::pay_card_from_pool(&mut g, P0, c, 4, "C").is_none());
    assert_eq!(pool(&g).total(), 0, "{}", pool(&g).text());
}

/// the pip is paid by the restricted {C} first so the plain {C} stays for a later non-Eldrazi spell
#[test]
fn the_c_pip_takes_restricted_mana_before_plain() {
    let mut g = person();
    g.player_mut(P0).pool.eldrazi = 1;
    g.player_mut(P0).pool.m[5] = 1;
    let c = card(&g, "Matter Reshaper");
    g.player_mut(P0).pool.spending = Some(Spending::Card(c));
    let mut p = pool(&g);
    assert!(p.pay(&g, P0, 0, "C"));
    assert_eq!((p.eldrazi, p.m[5]), (0, 1), "the restricted {{C}} paid the {{C}} pip, the plain one is kept");
}
