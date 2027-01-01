//! E3a, colourless mana (impls/colourless.rs, engine/mana.rs, engine/pool.rs, dsl/mod.rs, impls/karn_engines.rs, cardgen's
//! `conv_cost`; the `molecule_man` deck, whose colour identity is empty). Each test names the line it guards. Expectations
//! follow the Oracle text (data/scryfall_cache.json): {C} is colourless mana, never "one mana of any colour"; Eldrazi
//! Temple's and Shrine of the Forsaken Gods' second ability; Forsaken Monument's three abilities.
mod play_common;
use play_common::*;
use sim_core::engine::mana::{self, Source, Unit};
use sim_core::engine::pool::{Keep, Key, Kind, Restr};
use sim_core::engine::{cast, values};
use sim_core::impls::karn_engines::forge_top_card;
use sim_core::state::{Ctx, DataKey, Step, Val};
use sim_core::tag::Tag;
use sim_core::testkit::parts::{can_pay_spell, cost_of, cost_of_x, pay_spell};

fn tbl() -> Game {
    let mut g = table(&["molecule_man", "sheoldred"]);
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

/// the units p could tap to pay for `name` (the spell it is paid for is set, as a payment sets it)
fn units_for(g: &mut Game, name: &str) -> Vec<Unit> {
    g.pay_for = Some(card(g, name));
    let u = mana::mana_units(g, P0, false);
    g.pay_for = None;
    u
}

fn unit_of(u: &[Unit], src: Source) -> Option<Unit> {
    u.iter().copied().find(|w| w.src == src)
}

fn amt_of(g: &Game, src: Source) -> u32 {
    unit_of(&mana::mana_units(g, P0, false), src).expect("a unit for the source").amt
}

fn floating(g: &Game, restr: Restr) -> u32 {
    g.player(P0).mana.amount(Key { restr, kind: Kind::C, keep: Keep::Step })
}

// ================================================================== 1. the data: {C} is a pip
/// cardgen's `conv_cost` keeps {C} as a 'C' pip and takes it out of the generic mana; the mana value is unchanged
#[test]
fn c_pips_are_in_the_data_and_the_mana_value_is_unchanged() {
    let g = tbl();
    for (name, generic, pips, cmc) in [
        ("Kozilek's Command", 0, "CC", 2),
        ("Zhulodok, Void Gorger", 5, "C", 6),
        ("Thought-Knot Seer", 3, "C", 4),
        ("Eldrazi Confluence", 2, "CC", 4),
        ("Reality Smasher", 4, "C", 5),
        ("Matter Reshaper", 2, "C", 3),
        ("Endbringer", 5, "C", 6),
        ("Warping Wail", 1, "C", 2),
        ("Kozilek, the Great Distortion", 8, "CC", 10),
    ] {
        let d = g.db.get(card(&g, name));
        assert_eq!((d.generic, &*d.pips, d.cmc), (generic, pips, cmc), "{name}");
        assert!(d.colors.is_empty(), "{name} stays colourless (a 'C' pip is no colour)");
    }
}

/// Temple and Shrine lost the unrestricted `amt` tag: their {C}{C} is a second, restricted ability now
#[test]
fn temple_and_shrine_have_no_amt_tag() {
    let g = tbl();
    for n in ["Eldrazi Temple", "Shrine of the Forsaken Gods"] {
        let d = g.db.get(card(&g, n));
        assert_eq!(d.tags.int(Tag::Amt), None, "{n}");
    }
}

// ================================================================== 2. {C} pips, the AI
fn kozilek_cmd_board(g: &mut Game) {
    g.player_mut(P0).hand.clear();
    hand(g, P0, &["Kozilek's Command"]);
}

#[test]
fn kozileks_command_costs_two_real_colourless_pips() {
    let mut g = tbl();
    kozilek_cmd_board(&mut g);
    let c = card(&g, "Kozilek's Command");
    assert_eq!(cost_of(&g, P0, c), (0, "CC".to_string()));
    assert_eq!(cost_of_x(&g, P0, c, 3), (3, "CC".to_string()), "X is generic, the {{C}}{{C}} stay pips");
}

/// plan_pay's `fits`: {C} pips from Wastes and from Sol Ring
#[test]
fn c_pips_are_paid_by_wastes_and_sol_ring() {
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 2, false);
    assert!(payable(&g, "Kozilek's Command"), "two Wastes pay {{C}}{{C}}");
    let mut g = tbl();
    perm(&mut g, P0, "Sol Ring");
    assert!(payable(&g, "Kozilek's Command"), "Sol Ring's {{C}}{{C}} pays {{C}}{{C}}");
    let mut g = tbl();
    perm(&mut g, P0, "Ur-Golem's Eye");
    assert!(payable(&g, "Kozilek's Command"), "Ur-Golem's Eye: {{T}}: Add {{C}}{{C}}");
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 1, false);
    perm(&mut g, P0, "Mind Stone");
    assert!(payable(&g, "Kozilek's Command"), "a Wastes and Mind Stone, one {{C}} each");
}

/// the any-colour fix: in an empty-identity deck, "one mana of any colour" is coloured mana and pays no {C} pip
#[test]
fn any_colour_mana_never_pays_a_c_pip() {
    // two Lotus Petals, Coalition Relic, Fellwar Stone: one mana of any colour each (rock n:A, with an empty identity)
    let mut g = tbl();
    for n in ["Lotus Petal", "Lotus Petal", "Coalition Relic", "Fellwar Stone"] {
        perm(&mut g, P0, n);
    }
    assert!(!payable(&g, "Kozilek's Command"), "four any-colour mana cannot pay {{C}}{{C}}");
    assert!(payable(&g, "Sol Ring"), "but they pay generic mana: Sol Ring costs {{1}}");
    // Gilded Lotus: three mana of any one colour
    let mut g = tbl();
    perm(&mut g, P0, "Gilded Lotus");
    assert!(!payable(&g, "Kozilek's Command"), "Gilded Lotus makes coloured mana");
    // a Treasure
    let mut g = tbl();
    g.player_mut(P0).treasures = 2;
    assert!(!payable(&g, "Kozilek's Command"), "a Treasure is one mana of any colour");
    // floating mana of any colour (a ritual's)
    let mut g = tbl();
    g.player_mut(P0).mana.add(Kind::Any, 4);
    assert!(!payable(&g, "Kozilek's Command"), "floating any-colour mana is coloured");
    g.player_mut(P0).mana.add(Kind::C, 2);
    assert!(payable(&g, "Kozilek's Command"), "floating {{C}} pays");
}

/// the mix: one real {C} source and one any-colour one pay only one {C} pip
#[test]
fn a_mix_of_c_and_any_colour_pays_one_pip() {
    let mut g = tbl();
    perm(&mut g, P0, "Lotus Petal");
    lands(&mut g, P0, "Wastes", 1, false);
    assert!(!payable(&g, "Kozilek's Command"));
    assert!(payable(&g, "Warping Wail"), "{{1}}{{C}}: the Wastes pays the pip and the Petal the generic");
}

#[test]
fn eldrazi_confluence_needs_c_c() {
    let mut g = tbl();
    for _ in 0..4 {
        perm(&mut g, P0, "Lotus Petal");
    }
    assert!(!payable(&g, "Eldrazi Confluence"), "{{2}}{{C}}{{C}}: four any-colour mana have no {{C}}");
    let mut g = tbl();
    for _ in 0..2 {
        perm(&mut g, P0, "Lotus Petal");
    }
    lands(&mut g, P0, "Wastes", 2, false);
    assert!(payable(&g, "Eldrazi Confluence"));
}

// ================================================================== 3. Void Mirror
/// spend_unit's `mana_colored`: any-colour mana is coloured even when the identity is empty
#[test]
fn void_mirror_sees_any_colour_mana_as_coloured() {
    let cast_seer = |relic: bool| {
        let mut g = tbl();
        perm(&mut g, P1, "Void Mirror");
        lands(&mut g, P0, "Wastes", if relic { 3 } else { 4 }, false);
        if relic {
            perm(&mut g, P0, "Coalition Relic");
        }
        let c = hand(&mut g, P0, &["Thought-Knot Seer"])[0];
        let (gn, pips) = cost_of(&g, P0, c);
        assert_eq!((gn, pips.as_str()), (3, "C"));
        assert!(pay_spell(&mut g, P0, c, gn, &pips, false).unwrap());
        let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
        g.player(P0).gy.contains(&c)
    };
    assert!(!cast_seer(true), "Coalition Relic's mana is coloured: Void Mirror does not counter it");
    assert!(cast_seer(false), "Wastes only: no coloured mana was spent, Void Mirror counters it");
}

// ================================================================== 4. Eldrazi Temple, the AI
fn temple_board(extra_lands: usize) -> (Game, sim_core::ids::PermId) {
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", extra_lands, false);
    let t = lands(&mut g, P0, "Eldrazi Temple", 1, false)[0];
    (g, t)
}

#[test]
fn temple_makes_restricted_cc_for_a_colourless_eldrazi_spell() {
    let (mut g, t) = temple_board(0);
    let u = units_for(&mut g, "Kozilek's Command");
    assert_eq!(u.len(), 1, "one unit for one land: the AI never taps it twice");
    assert_eq!((u[0].src, u[0].amt), (Source::RestrLand(t), 2));
    assert!(u[0].cols.is_empty());
}

#[test]
fn temple_is_one_c_for_other_spells_and_abilities() {
    let (mut g, t) = temple_board(0);
    for spell in ["Sol Ring", "Warping Wail", "Llanowar Elves"] {
        let u = units_for(&mut g, spell);
        assert_eq!((u[0].src, u[0].amt), (Source::Land(t), 1), "{spell}: not a colourless Eldrazi spell");
    }
    // an ability or another cost: no spell is being paid for
    let u = mana::mana_units(&g, P0, false);
    assert_eq!((u[0].src, u[0].amt), (Source::Land(t), 1));
}

#[test]
fn a_changeling_is_an_eldrazi_for_the_temple() {
    // Mirror Entity is white, so no: a changeling must be colourless too; a colourless changeling is Eldrazi for it
    let g = tbl();
    for n in ["Thought-Knot Seer", "Reality Smasher", "Kozilek's Command", "Ulamog's Crusher", "Endbringer"] {
        assert!(sim_core::impls::colourless::colourless_eldrazi(g.db.get(card(&g, n))), "{n}");
    }
    for n in ["Warping Wail", "Sol Ring", "Mind Stone", "Llanowar Elves", "Eldrazi Temple"] {
        assert!(!sim_core::impls::colourless::colourless_eldrazi(g.db.get(card(&g, n))), "{n}");
    }
}

/// float_leftover and source_restr: the Temple's second {C} floats keeping the restriction
#[test]
fn the_temples_leftover_floats_restricted() {
    // the Temple alone, {1} left of Reality Smasher's cost (with other lands the planner taps those instead of floating
    // restricted mana)
    let (mut g, t) = temple_board(0);
    let rs = hand(&mut g, P0, &["Reality Smasher"])[0];
    assert!(pay_spell(&mut g, P0, rs, 1, "", false).unwrap());
    assert!(g.perm(t).tapped, "the Temple paid the one");
    assert_eq!(floating(&g, Restr::ColorlessEldrazi), 1, "its other {{C}} floats, restricted");
    assert_eq!(floating(&g, Restr::None), 0);
    // the leftover pays for another Eldrazi spell (three more Wastes + 1), not for Sol Ring
    lands(&mut g, P0, "Wastes", 3, false);
    let seer = card(&g, "Thought-Knot Seer");
    assert!(
        can_pay_spell(&g, P0, seer, 3, "C", false),
        "three Wastes and the floating {{C}} pay for Thought-Knot Seer"
    );
    let sol = card(&g, "Sol Ring");
    let only_float: Vec<_> =
        units_for(&mut g, "Sol Ring").into_iter().filter(|w| matches!(w.src, Source::Pool(_))).collect();
    assert!(only_float.is_empty(), "the restricted float is not offered for Sol Ring");
    assert!(can_pay_spell(&g, P0, sol, 1, "", false), "(Sol Ring is paid from the three Wastes)");
    let eld = units_for(&mut g, "Reality Smasher");
    assert!(eld.iter().any(|w| matches!(w.src, Source::Pool(k) if k.restr == Restr::ColorlessEldrazi)));
}

#[test]
fn damping_sphere_makes_the_temples_second_ability_one_c() {
    let (mut g, t) = temple_board(0);
    perm(&mut g, P1, "Damping Sphere");
    let u = units_for(&mut g, "Kozilek's Command");
    assert_eq!((u[0].src, u[0].amt), (Source::Land(t), 1), "the Temple is one {{C}} under Damping Sphere (E3-L7)");
}

#[test]
fn blood_moon_makes_the_temple_a_mountain() {
    let (mut g, t) = temple_board(0);
    perm(&mut g, P1, "Blood Moon");
    let u = units_for(&mut g, "Kozilek's Command");
    assert_eq!(u.len(), 1);
    assert_eq!((u[0].src, u[0].amt), (Source::Land(t), 1));
    assert!(u[0].cols.has('R') && u[0].cols.count() == 1, "{{T}}: Add {{R}} only");
}

#[test]
fn emrakuls_grant_makes_an_unrestricted_cc_not_the_restricted_one() {
    let (mut g, t) = temple_board(0);
    g.perm_mut(t).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
    let u = units_for(&mut g, "Sol Ring");
    assert_eq!(u.len(), 1, "no second unit");
    assert_eq!((u[0].src, u[0].amt), (Source::Land(t), 2), "the granted {{C}}{{C}} pays for Sol Ring too");
}

#[test]
fn nyxbloom_triples_the_temples_restricted_tap() {
    let (mut g, t) = temple_board(0);
    perm(&mut g, P0, "Nyxbloom Ancient");
    let u = units_for(&mut g, "Kozilek's Command");
    assert_eq!((u[0].src, u[0].amt), (Source::RestrLand(t), 6), "2 x 3");
}

// ================================================================== 5. Shrine of the Forsaken Gods, the AI
fn shrine_board(lands_in_all: usize) -> (Game, sim_core::ids::PermId) {
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", lands_in_all - 1, false);
    let s = lands(&mut g, P0, "Shrine of the Forsaken Gods", 1, false)[0];
    (g, s)
}

#[test]
fn shrine_needs_seven_lands_and_a_colourless_spell() {
    let (mut g, s) = shrine_board(7);
    for spell in ["Sol Ring", "Warping Wail", "Kozilek's Command"] {
        let u = units_for(&mut g, spell);
        assert_eq!(u.iter().filter(|w| matches!(w.src, Source::RestrLand(_))).count(), 1, "{spell}");
        assert_eq!(unit_of(&u, Source::RestrLand(s)).unwrap().amt, 2, "{spell}: a colourless spell");
    }
    let u = units_for(&mut g, "Llanowar Elves");
    assert_eq!(unit_of(&u, Source::Land(s)).unwrap().amt, 1, "a coloured spell: {{C}} only");
    let (mut g, s) = shrine_board(6);
    let u = units_for(&mut g, "Sol Ring");
    assert_eq!(unit_of(&u, Source::Land(s)).unwrap().amt, 1, "six lands: no {{C}}{{C}}");
    assert!(unit_of(&u, Source::RestrLand(s)).is_none());
}

// ================================================================== 6. Forsaken Monument: the extra {C}
#[test]
fn monument_adds_one_c_to_a_tap_for_c() {
    let mut g = tbl();
    let wastes = lands(&mut g, P0, "Wastes", 1, false)[0];
    let tomb = lands(&mut g, P0, "Ancient Tomb", 1, false)[0];
    let sol = perm(&mut g, P0, "Sol Ring");
    let basalt = perm(&mut g, P0, "Basalt Monolith");
    let (w0, t0, s0, b0) = (
        amt_of(&g, Source::Land(wastes)),
        amt_of(&g, Source::Land(tomb)),
        amt_of(&g, Source::Perm(sol)),
        amt_of(&g, Source::Perm(basalt)),
    );
    assert_eq!((w0, t0, s0, b0), (1, 2, 2, 3));
    perm(&mut g, P0, "Forsaken Monument");
    assert_eq!(amt_of(&g, Source::Land(wastes)), 2, "a Wastes");
    assert_eq!(amt_of(&g, Source::Land(tomb)), 3, "Ancient Tomb");
    assert_eq!(amt_of(&g, Source::Perm(sol)), 3, "Sol Ring");
    assert_eq!(amt_of(&g, Source::Perm(basalt)), 4, "Basalt Monolith");
}

#[test]
fn two_monuments_add_two() {
    let mut g = tbl();
    let sol = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Forsaken Monument");
    // a second copy is a second permanent (the legend rule is not run here)
    let second = g.db.id("Forsaken Monument").unwrap();
    let m2 = g.new_perm(P0, Some(second), "", 0, 0);
    g.perm_mut(m2).on_bf = true;
    g.hooks.push(m2);
    assert_eq!(amt_of(&g, Source::Perm(sol)), 4, "2 + 1 + 1");
}

#[test]
fn monument_adds_to_the_temples_restricted_tap_and_the_plain_one() {
    let (mut g, t) = temple_board(0);
    perm(&mut g, P0, "Forsaken Monument");
    let u = units_for(&mut g, "Kozilek's Command");
    assert_eq!((u[0].src, u[0].amt), (Source::RestrLand(t), 3));
    let u = units_for(&mut g, "Sol Ring");
    assert_eq!((u[0].src, u[0].amt), (Source::Land(t), 2));
}

#[test]
fn monument_adds_nothing_for_any_colour_a_treasure_a_sacrifice_priest_convoke_or_dark_depths() {
    let mut g = tbl();
    let petal = perm(&mut g, P0, "Lotus Petal");
    g.player_mut(P0).treasures = 1;
    let dd = lands(&mut g, P0, "Dark Depths", 1, false)[0];
    let scion = {
        let spec = sim_core::engine::zones::Tokens {
            types: vec!["eldrazi", "scion"],
            sick: false,
            ..sim_core::engine::zones::Tokens::new(1, 1)
        };
        sim_core::engine::zones::make_tokens(&mut g, P0, spec).unwrap()[0]
    };
    perm(&mut g, P0, "Forsaken Monument");
    let u = mana::mana_units(&g, P0, false);
    assert_eq!(unit_of(&u, Source::Perm(petal)).unwrap().amt, 1, "Lotus Petal makes one mana of any colour");
    assert_eq!(unit_of(&u, Source::Treasure).unwrap().amt, 1, "a Treasure");
    assert_eq!(unit_of(&u, Source::Land(dd)).unwrap().amt, 0, "Dark Depths makes no mana");
    assert_eq!(unit_of(&u, Source::Scion(scion)).unwrap().amt, 1, "a Spawn or Scion is sacrificed, not tapped");
    // convoke: each creature pays for {1}; it is no mana ability
    let u = mana::mana_units(&g, P0, true);
    let conv: Vec<u32> = u.iter().filter(|w| w.src == Source::Perm(scion)).map(|w| w.amt).collect();
    assert_eq!(conv, vec![1], "one convoke unit of {{1}} for the untapped creature, no Monument extra");
}

#[test]
fn monument_adds_nothing_for_priest_of_yawgmoth() {
    let mut g = tbl();
    perm(&mut g, P0, "Sol Ring");
    let pr = perm(&mut g, P0, "Priest of Yawgmoth");
    perm(&mut g, P0, "Forsaken Monument");
    let u = mana::mana_units(&g, P0, false);
    let priest: Vec<u32> =
        u.iter().filter(|w| matches!(w.src, Source::Priest(m, _) if m == pr)).map(|w| w.amt).collect();
    assert!(
        !priest.is_empty() && priest.iter().all(|a| [1, 5].contains(a)),
        "{{B}} equal to the sacrificed Sol Ring's (1) or Monument's (5) mana value, no extra {{C}}: {priest:?}"
    );
}

#[test]
fn nyxbloom_triples_the_mana_not_the_monuments_extra_and_kinnan_adds_its_own() {
    let mut g = tbl();
    let sol = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Forsaken Monument");
    perm(&mut g, P0, "Nyxbloom Ancient");
    assert_eq!(amt_of(&g, Source::Perm(sol)), 7, "Sol Ring: 2 x 3, then +1");
    let mut g = tbl();
    let sol = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Forsaken Monument");
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    assert_eq!(amt_of(&g, Source::Perm(sol)), 4, "Sol Ring: 2, Kinnan's {{C}}, the Monument's {{C}}");
}

#[test]
fn a_monument_that_is_not_yours_phased_or_without_abilities_adds_nothing() {
    let mut g = tbl();
    let sol = perm(&mut g, P0, "Sol Ring");
    let theirs = perm(&mut g, P1, "Forsaken Monument");
    assert_eq!(amt_of(&g, Source::Perm(sol)), 2, "an opponent's Monument");
    g.perm_mut(theirs).on_bf = false;
    let mine = perm(&mut g, P0, "Forsaken Monument");
    assert_eq!(amt_of(&g, Source::Perm(sol)), 3);
    g.perm_mut(mine).phased = true;
    assert_eq!(amt_of(&g, Source::Perm(sol)), 2, "phased out");
    g.perm_mut(mine).phased = false;
    g.perm_mut(mine).neutered = true;
    assert_eq!(amt_of(&g, Source::Perm(sol)), 2, "no abilities");
}

#[test]
fn monuments_extra_c_pays_a_c_pip() {
    // Wastes + Monument: two {C} from one tap pay {C}{C}
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 1, false);
    assert!(!payable(&g, "Kozilek's Command"));
    perm(&mut g, P0, "Forsaken Monument");
    assert!(payable(&g, "Kozilek's Command"), "{{T}}: Add {{C}}, and one more {{C}}");
}

// ================================================================== 7. Forsaken Monument: the anthem
#[test]
fn monument_gives_colourless_creatures_plus_two() {
    let mut g = tbl();
    let spawn = token(&mut g, P0, 1);
    let crusher = perm(&mut g, P0, "Ulamog's Crusher");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    let theirs = token(&mut g, P1, 1);
    let before = (values::epow(&g, spawn), values::epow(&g, crusher), values::epow(&g, elf), values::epow(&g, theirs));
    perm(&mut g, P0, "Forsaken Monument");
    assert_eq!(values::epow(&g, spawn), before.0 + 2, "a colourless token");
    assert_eq!(values::etgh(&g, crusher), 10, "Ulamog's Crusher is 8/8, now 10/10");
    assert_eq!(values::epow(&g, crusher), before.1 + 2);
    assert_eq!(values::epow(&g, elf), before.2, "Llanowar Elves is green");
    assert_eq!(values::epow(&g, theirs), before.3, "an opponent's colourless creature");
}

// ================================================================== 8. Forsaken Monument: the life
#[test]
fn casting_a_colourless_spell_gains_two_life() {
    let mut g = tbl();
    perm(&mut g, P0, "Forsaken Monument");
    let life = g.player(P0).life;
    let sol = hand(&mut g, P0, &["Sol Ring"])[0];
    let _ = cast::cast_card(&mut g, P0, sol, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).life, life + 2, "Sol Ring is a colourless spell");
    let elf = hand(&mut g, P0, &["Llanowar Elves"])[0];
    let _ = cast::cast_card(&mut g, P0, elf, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).life, life + 2, "a green spell gains nothing");
    // a card cast from the library (a cascade) is cast
    let mind = take(&mut g, P0, "Mind Stone");
    g.player_mut(P0).library.push(mind);
    g.player_mut(P0).library.pop();
    let _ = cast::cast_card(&mut g, P0, mind, "lib", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).life, life + 4, "a colourless spell cast by cascade");
}

#[test]
fn an_opponents_colourless_spell_gains_the_monuments_controller_nothing() {
    let mut g = tbl();
    perm(&mut g, P0, "Forsaken Monument");
    let life = g.player(P0).life;
    let sol = hand(&mut g, P1, &["Sol Ring"])[0];
    let _ = cast::cast_card(&mut g, P1, sol, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).life, life, "'whenever you cast': only its controller's spells");
    // and an opponent's Monument does nothing for a spell of mine
    let mut g = tbl();
    perm(&mut g, P1, "Forsaken Monument");
    let life = g.player(P0).life;
    let sol = hand(&mut g, P0, &["Sol Ring"])[0];
    let _ = cast::cast_card(&mut g, P0, sol, "hand", Ctx::default()).unwrap();
    assert_eq!(g.player(P0).life, life);
}

// ================================================================== 9. Mystic Forge
#[test]
fn mystic_forge_casts_a_c_pip_card_from_the_top() {
    let mut g = tbl();
    perm(&mut g, P0, "Mystic Forge");
    for n in ["Kozilek's Command", "Thought-Knot Seer", "Sol Ring"] {
        let c = take(&mut g, P0, n);
        g.player_mut(P0).library.push(c);
        assert_eq!(forge_top_card(&g, P0), Some(c), "{n}: colourless, so castable from the top");
    }
    let elf = take(&mut g, P0, "Llanowar Elves");
    g.player_mut(P0).library.push(elf);
    assert_eq!(forge_top_card(&g, P0), None, "a green creature is neither an artifact nor colourless");
    let land = take(&mut g, P0, "Wastes");
    g.player_mut(P0).library.push(land);
    assert_eq!(forge_top_card(&g, P0), None, "never a land");
}

// ================================================================== 10. Ur-Golem's Eye
#[test]
fn ur_golems_eye_makes_two_c() {
    let mut g = tbl();
    let eye = perm(&mut g, P0, "Ur-Golem's Eye");
    assert_eq!(amt_of(&g, Source::Perm(eye)), 2);
    perm(&mut g, P0, "Forsaken Monument");
    assert_eq!(amt_of(&g, Source::Perm(eye)), 3, "Monument: one more {{C}} per tap");
}

// ================================================================== round 2: the adversarial review's findings
/// a land that makes mana of any colour only (Mana Confluence, City of Brass, Exotic Orchard) is no {C} source; Wastes and
/// Cavern of Souls (a {C} ability of its own) still are
#[test]
fn any_colour_only_lands_pay_no_c_pip_but_wastes_and_cavern_do() {
    // Command Tower makes mana of the commander's identity (none in an empty one, CR 903.4f; proposed limit E3-L1b): only its
    // {C} half is pinned here, not that it pays generic mana
    for name in ["Mana Confluence", "City of Brass", "Exotic Orchard", "Command Tower"] {
        let mut g = tbl();
        lands(&mut g, P0, name, 2, false);
        assert!(!payable(&g, "Kozilek's Command"), "{name} makes mana of any colour, never {{C}}");
        if name != "Command Tower" {
            assert!(payable(&g, "Sol Ring"), "{name} still pays generic mana");
        }
    }
    for name in ["Wastes", "Cavern of Souls", "Spire of Industry"] {
        let mut g = tbl();
        lands(&mut g, P0, name, 2, false);
        assert!(payable(&g, "Kozilek's Command"), "{name} has a {{C}} ability");
    }
}

/// Emrakul's grant gives any land "{T}: Add {C}{C}": a Mana Confluence with it pays {C}{C}
#[test]
fn emrakuls_grant_makes_an_any_colour_land_pay_c_pips() {
    let mut g = tbl();
    let l = lands(&mut g, P0, "Mana Confluence", 1, false)[0];
    assert!(!payable(&g, "Kozilek's Command"));
    g.perm_mut(l).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
    assert!(payable(&g, "Kozilek's Command"), "the granted {{C}}{{C}} is real {{C}}");
}

/// what Gilded Lotus leaves floating is coloured mana of one colour ("any one color"), in a colourless deck too: it
/// pays no {C} pip, and Sol Ring's {C}{C} floats as {C}
#[test]
fn a_lotus_leftover_floats_as_one_colour_not_c() {
    let mut g = tbl();
    perm(&mut g, P0, "Gilded Lotus");
    let sol = hand(&mut g, P0, &["Sol Ring"])[0];
    let (gn, pips) = cost_of(&g, P0, sol);
    assert!(pay_spell(&mut g, P0, sol, gn, &pips, false).unwrap());
    let left: Vec<(Kind, u32)> = g.player(P0).mana.iter().map(|m| (m.key.kind, m.amt)).collect();
    assert_eq!(floating(&g, Restr::None), 0, "no {{C}}");
    assert!(matches!(left[..], [(k, 2)] if k != Kind::C && k != Kind::Any), "two mana of one colour: {left:?}");
    // a Sol Ring tapped for {C}{C} to pay {1} floats one {C}
    let mut g = tbl();
    perm(&mut g, P0, "Sol Ring");
    let c = hand(&mut g, P0, &["Lotus Petal"])[0];
    assert!(pay_spell(&mut g, P0, c, 1, "", false).unwrap());
    assert_eq!(floating(&g, Restr::None), 1);
}

/// the AI's Void Mirror estimate: a {C} pip is no coloured mana, a coloured pip is
#[test]
fn the_void_mirror_estimate_counts_a_c_pip_as_colourless() {
    let mut g = tbl();
    perm(&mut g, P1, "Void Mirror");
    lands(&mut g, P0, "Wastes", 4, false);
    perm(&mut g, P0, "Mox Diamond");
    let c = hand(&mut g, P0, &["Kozilek's Command"])[0];
    assert!(!cast::castable(&g, P0, c, "hand"), "{{C}}{{C}} is colourless mana: Void Mirror counters it");
    // control: the same board without the Void Mirror is castable, so the refusal above is the Mirror's
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    perm(&mut g, P0, "Mox Diamond");
    let c = hand(&mut g, P0, &["Kozilek's Command"])[0];
    assert!(cast::castable(&g, P0, c, "hand"), "without a Void Mirror the AI casts it");
    // Wastes only: every mana is {C}, so the Mirror counters it
    let mut g = tbl();
    perm(&mut g, P1, "Void Mirror");
    lands(&mut g, P0, "Wastes", 4, false);
    let c = hand(&mut g, P0, &["Kozilek's Command"])[0];
    assert!(!cast::castable(&g, P0, c, "hand"), "Wastes only: countered");
}

/// Voltaic Key untapping a Sol Ring makes {C}: it pays a {C} pip, and the mana is colourless; untapping a coloured rock does not
#[test]
fn voltaic_keys_untap_mana_follows_the_rock_it_untaps() {
    let mut g = tbl();
    perm(&mut g, P0, "Sol Ring");
    let key = perm(&mut g, P0, "Voltaic Key");
    let u = mana::mana_units(&g, P0, false);
    let k = unit_of(&u, Source::Perm(key)).expect("the Key makes net mana");
    assert!(sim_core::impls::colourless::makes_colourless(&g, &k), "Sol Ring's second tap is {{C}}");
    let mut g = tbl();
    perm(&mut g, P0, "Gilded Lotus");
    let key = perm(&mut g, P0, "Voltaic Key");
    let u = mana::mana_units(&g, P0, false);
    let k = unit_of(&u, Source::Perm(key)).expect("the Key makes net mana");
    assert!(!sim_core::impls::colourless::makes_colourless(&g, &k), "Gilded Lotus's second tap is coloured mana");
}

// ================================================================== round 3: Opus's final review
/// P2-1: the gate is the owner's identity. In a coloured deck an empty colour set is {C}, as before E3a: Exotic Orchard
/// against opponents that share none of its colours makes no coloured mana a person could choose.
#[test]
fn an_empty_colour_set_is_c_in_a_coloured_deck() {
    let mut g = table(&["captain_sisay", "molecule_man"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    seat(&mut g, P0, vec![]);
    lands(&mut g, P0, "Exotic Orchard", 1, false);
    let s = sim_core::human::mana::sources(&g, P0);
    let o = s.iter().find(|x| x.name.contains("Exotic Orchard")).expect("the Orchard is a source");
    assert_eq!(o.colours, "C", "no colour of the opponents' is in the identity: {{C}}, not WUBRG");
}

/// P2-1: Lotus Field under Damping Sphere taps for one {C}, which pays a {C} pip in a coloured deck
#[test]
fn lotus_field_under_damping_sphere_pays_a_c_pip_in_a_coloured_deck() {
    let mut g = table(&["captain_sisay", "molecule_man"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    lands(&mut g, P0, "Lotus Field", 1, false);
    lands(&mut g, P0, "Forest", 3, false);
    let c = hand(&mut g, P0, &["Thought-Knot Seer"])[0];
    assert!(
        !can_pay_spell(&g, P0, c, 3, "C", false),
        "without the Sphere Lotus Field makes three mana of one colour, no {{C}}"
    );
    perm(&mut g, P1, "Damping Sphere");
    assert!(can_pay_spell(&g, P0, c, 3, "C", false), "under Damping Sphere it makes one {{C}}");
}

/// P3-2: every `c=A` land that Scryfall's `produced_mana` lists with {C} is in `ANY_COLOUR_AND_C_LANDS`, and nothing else is,
/// except Reflecting Pool ("any type" includes colourless; Scryfall omits it). A bulk-sync that adds such a land fails here.
#[test]
fn any_colour_and_c_lands_match_scryfall() {
    let cards: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(sim_core::testkit::data_dir().join("cards.json")).unwrap())
            .unwrap();
    let cache: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(sim_core::testkit::data_dir().join("scryfall_cache.json")).unwrap(),
    )
    .unwrap();
    let mut want: Vec<String> = vec![];
    let mut pool_seen = false;
    for c in cards["cards"].as_array().unwrap() {
        if c["derived"]["land"] != true || c["tags"]["c"] != "A" {
            continue;
        }
        let name = c["name"].as_str().unwrap();
        let e = cache
            .get(name)
            .or_else(|| cache.get(name.to_lowercase()))
            .unwrap_or_else(|| panic!("{name} not in the cache"));
        let has_c = e["produced_mana"].as_array().is_some_and(|a| a.iter().any(|x| x == "C"));
        if has_c || name == "Reflecting Pool" {
            want.push(name.to_string());
        }
        pool_seen |= name == "Reflecting Pool";
    }
    assert!(pool_seen, "the named exception is a c=A land");
    want.sort();
    let mut have: Vec<String> =
        sim_core::impls::colourless::ANY_COLOUR_AND_C_LANDS.iter().map(|s| s.to_string()).collect();
    have.sort();
    assert_eq!(
        have, want,
        "ANY_COLOUR_AND_C_LANDS must list the c=A lands with a {{C}} ability (Scryfall produced_mana + Reflecting Pool)"
    );
}
