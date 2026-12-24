//! Adversarial tests for E3a (colourless mana), the AI / engine side. Each test says what it expects and why. A test that
//! fails here is a defect in the E3a diff (or a limit the builder proposed and JD has not accepted). Table: the `molecule_man`
//! deck (colour identity empty) against `sheoldred` (mono black).
mod play_common;
use play_common::*;
use sim_core::engine::cast;
use sim_core::engine::mana;
use sim_core::engine::pool::{Kind, Restr};
use sim_core::state::{Ctx, Step};
use sim_core::testkit::parts::{can_pay_spell, cost_of, pay_spell};

fn tbl() -> Game {
    let mut g = table(&["molecule_man", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g
}

fn tbl_black() -> Game {
    let mut g = table(&["sheoldred", "molecule_man"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g
}

fn payable(g: &Game, name: &str) -> bool {
    let c = card(g, name);
    let (gn, pips) = cost_of(g, P0, c);
    can_pay_spell(g, P0, c, gn, &pips, false)
}

fn floating(g: &Game) -> Vec<(Restr, Kind, u32)> {
    g.player(P0).mana.iter().map(|m| (m.key.restr, m.key.kind, m.amt)).collect()
}

// ================================================================== F1: leftover of an any-colour multi-mana source
/// Gilded Lotus makes THREE mana of any ONE colour. Paying a {1} spell with it leaves two mana of that colour. In a
/// colourless-identity deck the leftover must stay "any colour" (coloured mana), never become {C}: `float_leftover` files a
/// unit with an empty colour set as `Kind::C` (`Kind::of_leftover(NONE)`), and E3a makes {C} a real pip, so the floating
/// leftover then pays {C}{C} of Kozilek's Command.
#[test]
fn gilded_lotus_leftover_does_not_float_as_colourless() {
    let mut g = tbl();
    perm(&mut g, P0, "Gilded Lotus");
    let sol = hand(&mut g, P0, &["Sol Ring"])[0];
    let (gn, pips) = cost_of(&g, P0, sol);
    assert!(pay_spell(&mut g, P0, sol, gn, &pips, false).unwrap());
    let f = floating(&g);
    assert!(
        f.iter().all(|&(_, k, _)| k != Kind::C),
        "the two leftover mana of Gilded Lotus are mana of any colour, not {{C}}: floating = {f:?}"
    );
}

#[test]
fn gilded_lotus_leftover_cannot_pay_a_c_pip_later() {
    let mut g = tbl();
    perm(&mut g, P0, "Gilded Lotus");
    let sol = hand(&mut g, P0, &["Sol Ring"])[0];
    let (gn, pips) = cost_of(&g, P0, sol);
    assert!(pay_spell(&mut g, P0, sol, gn, &pips, false).unwrap());
    hand(&mut g, P0, &["Kozilek's Command"]);
    assert!(
        !payable(&g, "Kozilek's Command"),
        "{{C}}{{C}} from two floating any-colour mana: floating = {:?}",
        floating(&g)
    );
}

/// the same through Black Lotus (three mana of any one colour, sacrificed)
#[test]
fn black_lotus_leftover_cannot_pay_a_c_pip_later() {
    let mut g = tbl();
    perm(&mut g, P0, "Black Lotus");
    let sol = hand(&mut g, P0, &["Sol Ring"])[0];
    let (gn, pips) = cost_of(&g, P0, sol);
    assert!(pay_spell(&mut g, P0, sol, gn, &pips, false).unwrap());
    hand(&mut g, P0, &["Kozilek's Command"]);
    assert!(!payable(&g, "Kozilek's Command"), "floating = {:?}", floating(&g));
}

// ================================================================== F2: the AI's Void Mirror estimate with {C} pips
/// `cast::ai_cast_countered` guesses "coloured mana was spent" from `!pips.is_empty()`. A {C} pip is colourless mana, so
/// Kozilek's Command ({C}{C}, nothing else) paid from two Wastes spends no coloured mana: the opponent's Void Mirror
/// counters it. `castable` is what the AI asks before it casts.
#[test]
fn the_ai_does_not_cast_kozileks_command_from_wastes_into_void_mirror() {
    let mut g = tbl();
    perm(&mut g, P1, "Void Mirror");
    lands(&mut g, P0, "Wastes", 2, false);
    let c = hand(&mut g, P0, &["Kozilek's Command"])[0];
    assert!(can_pay_spell(&g, P0, c, 0, "CC", false));
    assert!(!cast::castable(&g, P0, c, "hand"), "two Wastes: only colourless mana can pay, Void Mirror counters it");
    // control: the same board without the Void Mirror is castable, so the refusal is the Mirror's
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 2, false);
    let c = hand(&mut g, P0, &["Kozilek's Command"])[0];
    assert!(cast::castable(&g, P0, c, "hand"), "without a Void Mirror it is castable");
}

/// ... and the payment really is colourless (the engine side is right; the estimate above must agree with it)
#[test]
fn kozileks_command_from_wastes_is_countered_by_void_mirror() {
    let mut g = tbl();
    perm(&mut g, P1, "Void Mirror");
    lands(&mut g, P0, "Wastes", 2, false);
    let c = hand(&mut g, P0, &["Kozilek's Command"])[0];
    assert!(pay_spell(&mut g, P0, c, 0, "CC", false).unwrap());
    assert!(!g.mana_colored, "pips {{C}}{{C}} paid with Wastes: no coloured mana");
}

// ================================================================== F3: a land that only makes ANY colour pays {C} (E3-L1)
/// Mana Confluence: "{T}, pay 1 life: Add one mana of any color." It makes no {C}. In a colourless-identity deck (Karn,
/// Legacy Reforged; Ulamog) it still pays a {C} pip (the builder's proposed limit E3-L1, not accepted).
#[test]
fn mana_confluence_cannot_pay_a_c_pip() {
    let mut g = tbl();
    lands(&mut g, P0, "Mana Confluence", 2, false);
    assert!(!payable(&g, "Kozilek's Command"), "Mana Confluence cannot make {{C}}");
}

#[test]
fn city_of_brass_cannot_pay_a_c_pip() {
    let mut g = tbl();
    lands(&mut g, P0, "City of Brass", 2, false);
    assert!(!payable(&g, "Kozilek's Command"), "City of Brass cannot make {{C}}");
}

// ================================================================== F4: Voltaic Key's untap mana is colourless
/// Voltaic Key ({1},{T}: untap target artifact) is modelled as a unit of colourless mana (`Colors::NONE`), which is what
/// Sol Ring's untap makes. In `spend_unit` / `makes_colourless` a `Source::Perm` with no rock or dork tag is "coloured",
/// so spending it makes Void Mirror think coloured mana was spent.
#[test]
fn voltaic_key_untap_mana_is_not_coloured_for_void_mirror() {
    let mut g = tbl();
    perm(&mut g, P1, "Void Mirror");
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Voltaic Key");
    lands(&mut g, P0, "Wastes", 1, false);
    let c = hand(&mut g, P0, &["Thought-Knot Seer"])[0];
    let (gn, pips) = cost_of(&g, P0, c);
    assert_eq!((gn, pips.as_str()), (3, "C"));
    // Sol Ring {C}{C} + Wastes {C} + the Key's net {C}: exactly four, all colourless
    assert!(
        pay_spell(&mut g, P0, c, gn, &pips, false).unwrap(),
        "Sol Ring + Wastes + Voltaic Key's net mana pay {{3}}{{C}}"
    );
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).gy.contains(&c), "every mana was colourless: Void Mirror counters it");
}

/// control for the test above: Sol Ring + two Wastes (no Key) pay {3}{C} and Void Mirror does counter
#[test]
fn control_sol_ring_and_wastes_into_void_mirror() {
    let mut g = tbl();
    perm(&mut g, P1, "Void Mirror");
    perm(&mut g, P0, "Sol Ring");
    lands(&mut g, P0, "Wastes", 2, false);
    let c = hand(&mut g, P0, &["Thought-Knot Seer"])[0];
    let (gn, pips) = cost_of(&g, P0, c);
    assert!(pay_spell(&mut g, P0, c, gn, &pips, false).unwrap());
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).gy.contains(&c), "every mana was colourless: Void Mirror counters it");
}

// ================================================================== F5: ordinary coloured deck, unchanged payments
#[test]
fn black_deck_pays_generic_and_coloured_costs_as_before() {
    // {2}{B}{B} with Swamps, with a Treasure for generic, with Lotus Petal for a coloured pip
    let mut g = tbl_black();
    lands(&mut g, P0, "Swamp", 2, false);
    perm(&mut g, P0, "Lotus Petal");
    g.player_mut(P0).treasures = 1;
    assert!(can_pay_spell(&g, P0, card(&g, "Sheoldred, the Apocalypse"), 2, "BB", false));
    // a Treasure and a Petal alone pay {B}{B}: one mana of any colour is {B}
    let mut g = tbl_black();
    perm(&mut g, P0, "Lotus Petal");
    g.player_mut(P0).treasures = 1;
    assert!(mana::can_pay(&g, P0, 0, "BB", false), "any-colour mana pays black pips in a black deck");
    // Sol Ring makes {C}{C}: no black pip
    let mut g = tbl_black();
    perm(&mut g, P0, "Sol Ring");
    assert!(!mana::can_pay(&g, P0, 0, "B", false));
    assert!(mana::can_pay(&g, P0, 2, "", false));
}

#[test]
fn black_deck_any_colour_leftover_still_floats_as_its_colour() {
    // Gilded Lotus (three of one colour) pays a {1} spell in a mono-black deck: the leftover is {B}{B}, as before E3a
    let mut g = tbl_black();
    perm(&mut g, P0, "Gilded Lotus");
    let sol = hand(&mut g, P0, &["Sol Ring"])[0];
    assert!(pay_spell(&mut g, P0, sol, 1, "", false).unwrap());
    let f = floating(&g);
    assert_eq!(f.iter().map(|x| x.2).sum::<u32>(), 2, "{f:?}");
    assert!(f.iter().all(|&(_, k, _)| k == Kind::B), "{f:?}");
}

#[test]
fn x_spell_and_generic_cost_with_colourless_sources_in_a_coloured_deck() {
    // Dack's white-stax: Eldrazi Confluence is {2}{C}{C}: Sol Ring pays the {C}{C}, Plains the generic
    let mut g = table(&["dack-fayden-white-stax", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    lands(&mut g, P0, "Plains", 2, false);
    assert!(!payable(&g, "Eldrazi Confluence"), "two Plains pay no {{C}}{{C}}");
    perm(&mut g, P0, "Sol Ring");
    assert!(payable(&g, "Eldrazi Confluence"), "Sol Ring {{C}}{{C}} + two Plains {{2}}");
}
