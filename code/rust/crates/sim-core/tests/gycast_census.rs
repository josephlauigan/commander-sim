//! Census of the two decks the graveyard-casting package is for (--- gycast, P2b), read from `data/decks.json`:
//! - every permanent card of the Noctis deck (`noctis`) with mana value 2 or less has a Lurrus way and every artifact a
//!   Noctis way (`gycast::ways`);
//! - every instant and sorcery of the `emet_selch` list that the AI would cast from its hand (in a rich table: lands for
//!   every colour, targets on the opponents' boards) is offered from the graveyard under Emet-Selch's trigger too, at the same
//!   price less {2} generic.
//! Exceptions are in `gycast_census_allow.txt`, one line each with its reason; a line no longer needed fails the test.

mod play_common;
use play_common::*;
use sim_core::ai::brain;
use sim_core::engine::gycast::{self, Way};
use sim_core::engine::zones;
use sim_core::hooks::{Action, Opt};
use sim_core::ids::CardId;
use sim_core::testkit::parts::cost_of_x;
use std::collections::BTreeSet;

fn deck(key: &str) -> Vec<String> {
    sim_core::testkit::deck(key).cards.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect()
}

fn allowed() -> BTreeSet<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/gycast_census_allow.txt");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split('|').next().unwrap().trim().to_string())
        .collect()
}

/// does the option play card c
fn refers(g: &Game, o: &Opt, c: CardId) -> bool {
    o.label.contains(&*g.db.get(c).name)
        || match &o.act {
            Some(
                Action::Cast { card, .. }
                | Action::Removal { card, .. }
                | Action::Wipe { card, .. }
                | Action::Face { card, .. },
            ) => *card == c,
            Some(Action::Plan { arg, .. } | Action::Ability { arg, .. }) => *arg == c.0 as i64,
            _ => false,
        }
}

fn report(failures: Vec<String>, allow: &BTreeSet<String>, used: &BTreeSet<String>) {
    let stale: Vec<&String> = allow.iter().filter(|a| !used.contains(*a)).collect();
    assert!(
        failures.is_empty() && stale.is_empty(),
        "missing (add a way, or a line to gycast_census_allow.txt): {failures:#?}\nlines no longer needed: {stale:#?}"
    );
}

#[test]
fn every_cheap_permanent_of_the_noctis_deck_has_a_lurrus_way_and_every_artifact_a_noctis_way() {
    let allow: BTreeSet<String> = allowed().into_iter().filter(|a| !a.starts_with("emet")).collect();
    let (mut failures, mut used) = (vec![], BTreeSet::new());
    // the live Lurrus and Noctis decks and the retired old Lurrus and Noctis lists (test seats) are all checked
    let seats: Vec<(&str, String)> = ["lurrus", "lurrus_edicts_retired", "noctis", "noctis_retired"]
        .into_iter()
        .flat_map(|k| deck(k).into_iter().map(move |n| (k, n)))
        .collect();
    for (key, name) in seats {
        let mut g = table(&[key, "mikaeus_retired"]);
        g.active = Some(P0);
        let Some(c) = g.db.id(&name) else { panic!("{name} is not in the card data") };
        let d = g.db.get(c).clone();
        if d.land || !d.perm || g.player(P0).is_commander(c) {
            continue;
        }
        perm(&mut g, P0, gycast::LURRUS);
        perm(&mut g, P0, gycast::NOCTIS);
        let c = take(&mut g, P0, &name);
        zones::put_in_gy(&mut g, P0, c);
        let ways = gycast::ways(&g, P0, c);
        for (kind, needed, has) in [
            ("lurrus", d.cmc <= 2, ways.iter().any(|w| matches!(w.way, Way::Lurrus(_)))),
            (
                "noctis",
                d.types.has(sim_core::cards::Types::ARTIFACT),
                ways.iter().any(|w| matches!(w.way, Way::Noctis(_))),
            ),
        ] {
            let key = format!("{kind}: {name}");
            if needed && !has && !allow.contains(&key) {
                failures.push(key);
            } else if allow.contains(&key) && needed && !has {
                used.insert(key);
            }
        }
    }
    report(failures, &allow, &used);
}

#[test]
fn every_emet_selch_instant_and_sorcery_the_ai_casts_from_the_hand_is_cast_from_the_graveyard_too_for_two_less() {
    let allow = allowed();
    let (mut failures, mut used) = (vec![], BTreeSet::new());
    // the live Noctis deck (which plays Emet-Selch of the Third Seat) and the retired Emet-Selch list (a test seat)
    let seats: Vec<(&str, String)> =
        ["noctis", "emet_selch_retired"].into_iter().flat_map(|k| deck(k).into_iter().map(move |n| (k, n))).collect();
    for (key, name) in seats {
        let mut g = table(&[key, "mikaeus_retired", "molecule_man"]);
        g.active = Some(P0);
        g.player_mut(P0).hand.clear();
        for (n, k) in [("Swamp", 9), ("Island", 9)] {
            lands(&mut g, P0, n, k, false);
        }
        for n in ["Craterhoof Behemoth", "Wurmcoil Engine"] {
            perm(&mut g, P1, n);
        }
        perm(&mut g, P2, "Burnished Hart");
        perm(&mut g, P2, "Kinnan, Bonder Prodigy"); // a target worth Cut Down (total power and toughness 5 or less)
        let emet = perm(&mut g, P0, "Emet-Selch of the Third Seat");
        let Some(c) = g.db.id(&name) else { panic!("{name} is not in the card data") };
        let d = g.db.get(c).clone();
        if d.land || !(d.instant || d.sorcery) {
            continue;
        }
        let c = take(&mut g, P0, &name);
        // from the hand
        g.player_mut(P0).hand.push(c);
        let (hand_cost, hand_opts) = {
            let s = brain::Situation::new(&g, P0);
            let mut o = brain::main_options(&mut g, P0, false).unwrap();
            o.extend(brain::hook_options(&mut g, P0, &s, Some(false)).unwrap());
            (cost_of_x(&g, P0, c, 0), o.into_iter().filter(|o| refers(&g, o, c)).count())
        };
        g.player_mut(P0).hand.clear();
        // from the graveyard, the trigger resolving
        zones::put_in_gy(&mut g, P0, c);
        let s = brain::Situation::new(&g, P0);
        let gy_opts = gycast::with_now(&mut g, P0, c, Some(emet), |g| brain::gy_card_options(g, P0, &s, c)).unwrap();
        let gy_cost = gycast::with_now(&mut g, P0, c, Some(emet), |g| gycast::price(g, P0, c, 0));
        let key = format!("emet: {name}");
        let offered = gy_opts.iter().any(|o| refers(&g, o, c));
        if hand_opts > 0 && !offered {
            if allow.contains(&key) {
                used.insert(key);
            } else {
                failures.push(format!("{key}: offered from the hand ({hand_opts}) and not from the graveyard"));
            }
        } else if hand_opts > 0 && gy_cost != (hand_cost.0.saturating_sub(2), hand_cost.1.clone()) {
            failures.push(format!("{key}: hand {hand_cost:?}, graveyard {gy_cost:?}: not {{2}} less"));
        }
    }
    // an allowed card that is offered after all, or never offered from the hand, is a line to remove (only for this kind)
    let allow_emet: BTreeSet<String> = allow.iter().filter(|a| a.starts_with("emet")).cloned().collect();
    let stale: Vec<&String> = allow_emet.iter().filter(|a| !used.contains(*a)).collect();
    // (a counterspell is never in the hand's main options: those lines are kept as a note for P2c and are not stale)
    let stale: Vec<&&String> = stale
        .iter()
        .filter(|a| !["Counterspell", "Arcane Denial", "Mindbreak Trap"].iter().any(|n| a.ends_with(n)))
        .collect();
    assert!(failures.is_empty() && stale.is_empty(), "missing: {failures:#?}\nlines no longer needed: {stale:#?}");
}
