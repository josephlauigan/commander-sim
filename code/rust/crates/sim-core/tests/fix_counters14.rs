//! The last repair round of fix-counters-2026-12-22: the checks the last review found no test made, and the cases the
//! repairs add beside the review's own (tests/adv_fix_counters_last.rs). Oracle text: code/data/scryfall_cache.json.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, stack};
use sim_core::state::Ctx;
use std::sync::{Arc, Mutex};

/// the choices a person was offered, question by question
type Asked = Arc<Mutex<Vec<Vec<String>>>>;
struct Person {
    wants: Vec<&'static str>,
    asked: Asked,
    casts: Mutex<Option<sim_core::ids::CardId>>,
    me: PlayerId,
}
impl Human for Person {
    fn ask(&self, g: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" || r.kind == "respond" {
            let mut casts = self.casts.lock().unwrap();
            let ix = casts.and_then(|c| g.player(self.me).hand.iter().position(|&x| x == c));
            if let Some(i) = ix.filter(|_| !g.stack.is_empty()) {
                *casts = None;
                return Answer::Action(json!({"do":"cast","card":i}));
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        self.asked.lock().unwrap().push(r.choices.clone());
        let pick = self.wants.iter().find_map(|w| r.choices.iter().position(|x| x.contains(w)));
        Answer::Pick(pick.unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
    fn autopass(&self) -> Option<&'static str> {
        Some("all")
    }
}
/// a person at p who takes a choice containing one of `wants` (else the first) and casts `casts` once, as soon as
/// something is on the stack
fn person(g: &mut Game, p: PlayerId, wants: &[&'static str], casts: Option<sim_core::ids::CardId>) -> Asked {
    let asked = Asked::default();
    let who = Person { wants: wants.to_vec(), asked: asked.clone(), casts: Mutex::new(casts), me: p };
    g.humans.add(p, Arc::new(who));
    asked
}
fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
    g.active = Some(P1);
    g.step = sim_core::state::Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).gy.clear();
    }
    g.log = Some(vec![]);
    g
}
fn log(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}
fn walker(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    g.perm_mut(m).loyalty = Some(30);
    m
}
/// p takes the option of `m` whose label contains `word`, if it is offered
fn use_option(g: &mut Game, p: PlayerId, m: PermId, word: &str) {
    let options = g.registry.get(g.perm(m).card()).unwrap().options.unwrap();
    let opts = options(g, m, p, Some(false)).unwrap();
    if let Some(act) = opts.into_iter().find(|o| o.label.contains(word)).and_then(|o| o.act) {
        sim_core::ai::act::perform(g, p, &act).unwrap();
        stack::settle_stack(g).unwrap();
    }
}

// ------------------------------------------------------------------ Grist's reflexive targets ask protection (m01)
#[test]
fn grists_destroy_is_not_offered_a_creature_with_protection_from_it() {
    let mut g = game();
    let grist = walker(&mut g, P1, "Grist, the Hunger Tide");
    token(&mut g, P1, 1);
    perm(&mut g, P0, "Mirran Crusader"); // protection from black and from green
    let elves = perm(&mut g, P0, "Llanowar Elves");
    let asked = person(&mut g, P1, &["Token", "Llanowar Elves"], None);
    use_option(&mut g, P1, grist, "-2");
    let asked = asked.lock().unwrap().concat();
    assert!(asked.iter().any(|x| x.contains("Llanowar Elves")), "{asked:?}: {}", log(&g));
    assert!(!asked.iter().any(|x| x.contains("Mirran Crusader")), "{asked:?}");
    assert!(!g.perm(elves).on_bf, "{}", log(&g));
}

// ------------------------------------------------------------------ a walker's targets ask protection (m06)
/// Dakkon is white, blue and black: nothing to exile beside a creature with protection from black
#[test]
fn the_ais_dakkon_is_not_activated_at_a_creature_with_protection_from_it() {
    for protected in [false, true] {
        let mut g = game();
        let dakkon = walker(&mut g, P1, "Dakkon, Shadow Slayer");
        let t = perm(&mut g, P0, if protected { "Mirran Crusader" } else { "Koma, Cosmos Serpent" });
        g.perm_mut(t).plus = 6; // worth Dakkon's -3
        use_option(&mut g, P1, dakkon, "-3");
        assert_eq!(g.perm(dakkon).loyalty, Some(if protected { 30 } else { 27 }), "{protected}: {}", log(&g));
    }
}

// ------------------------------------------------------------------ a card held in exile is checked before it is taken (m10)
#[test]
fn a_rift_held_in_exile_with_no_target_is_not_taken() {
    for target in [true, false] {
        let mut g = game();
        if target {
            perm(&mut g, P0, "Llanowar Elves");
        }
        let c = take(&mut g, P1, "Cyclonic Rift");
        g.player_mut(P1).exile.push(c);
        let taken = Arc::new(Mutex::new(false));
        let seen = taken.clone();
        let outcome = cast::cast_held(&mut g, P1, c, "exile", "exile", Ctx::default(), move |_| {
            *seen.lock().unwrap() = true; // where the caller pays
            Ok(false)
        })
        .unwrap();
        assert!(!outcome.was_cast());
        assert_eq!(*taken.lock().unwrap(), target, "{}", log(&g));
    }
}

// ------------------------------------------------------------------ Conduit of Worlds stays tapped
#[test]
fn a_conduit_whose_card_can_no_longer_be_cast_stays_tapped() {
    let mut g = game();
    let conduit = perm(&mut g, P1, "Conduit of Worlds");
    g.perm_mut(conduit).sick = false;
    lands(&mut g, P1, "Island", 3, false);
    let ring = take(&mut g, P1, "Sol Ring");
    g.player_mut(P1).gy = vec![ring];
    let options = g.registry.get(g.perm(conduit).card()).unwrap().options.unwrap();
    let act = options(&mut g, conduit, P1, Some(false)).unwrap().remove(0).act.expect("offered");
    perm(&mut g, P0, "Drannith Magistrate"); // no spells from graveyards, after the offer
    // (the ability's own function: `perform` refuses the whole play up front under a lock, `guards::locked_as_made`)
    let sim_core::hooks::Action::Ability { src, f, arg } = act else { panic!("an ability") };
    f(&mut g, src, P1, arg).unwrap();
    assert!(g.perm(conduit).tapped && g.player(P1).gy.contains(&ring), "{}", log(&g));
}

// ------------------------------------------------------------------ a person's equip asks shroud
#[test]
fn a_person_cannot_equip_a_shrouded_creature() {
    let mut g = game();
    let clamp = perm(&mut g, P1, "Skullclamp");
    let greaves = perm(&mut g, P1, "Lightning Greaves");
    let titan = perm(&mut g, P1, "Grave Titan");
    lands(&mut g, P1, "Island", 1, false);
    g.player_mut(P1).pool.add('C', 1);
    let check = |g: &Game| sim_core::human::legal::check_equip(g, P1, clamp, titan);
    assert_eq!(check(&g), None);
    g.perm_mut(greaves).attached = Some(titan);
    assert!(check(&g).is_some_and(|why| why.contains("can't be targeted")), "{:?}", check(&g));
}

// ------------------------------------------------------------------ a person's Disrupting Shoal paid in mana
/// under an opposing Void Winnower the Shoal's X is odd, so a mana value 2 spell's own X is not offered
#[test]
fn a_persons_mana_shoal_is_offered_no_even_mana_value() {
    for winnower in [false, true] {
        let mut g = game();
        if winnower {
            perm(&mut g, P1, "Void Winnower");
        }
        let shoal = hand(&mut g, P0, &["Disrupting Shoal"])[0];
        g.player_mut(P0).pool.add('U', 4);
        let asked = person(&mut g, P0, &["X = 1"], Some(shoal));
        lands(&mut g, P1, "Island", 2, false);
        let signet = hand(&mut g, P1, &["Arcane Signet"])[0];
        cast::cast_card(&mut g, P1, signet, "hand", Ctx::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let asked = asked.lock().unwrap().concat();
        if winnower {
            assert!(asked.iter().any(|x| x == "X = 1"), "{asked:?}: {}", log(&g));
            assert!(!asked.iter().any(|x| x == "X = 2" || x == "X = 0"), "{asked:?}");
        } else {
            // the spell's own mana value can be paid: it is countered without a question
            assert!(!g.player(P0).hand.contains(&shoal), "{}", log(&g));
            assert!(!asked.iter().any(|x| x.starts_with("X = ")), "{asked:?}");
        }
    }
}
