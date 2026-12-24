//! Adversarial review of the seventh round on copies (`b90227e03..0041b9f58`).

use sim_core::engine::control::{Duration, end_turn_control, gain_control};
use sim_core::engine::life::check_state;
use sim_core::engine::mana::can_pay;
use sim_core::engine::{combat, removal, stack, turn, zones};
use sim_core::hooks::Action;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::lands::animate;
use sim_core::state::{Ctx, Game};
use sim_core::sym::intern;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const ARBOR: &str = "Dryad Arbor";

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

fn elk(g: &mut Game, m: PermId) {
    removal::apply_removal(g, None, m, "elk", None).unwrap();
    assert!(g.perm(m).neutered);
}

/// the counted tokens of p that are there
fn toks(g: &Game, p: PlayerId) -> u32 {
    g.player(p).tokens_there().total()
}

fn mk(g: &mut Game, p: PlayerId, kind: &'static str, n: u32) {
    g.player_mut(p).tokens.make(kind, n, false);
}

// ---- 1. lost abilities

#[test]
#[ignore = "adv7: attack triggers of a creature without abilities, open"]
fn a_neutered_attacker_has_no_attack_trigger() {
    let mut bad = vec![];
    for name in ["Archon of Cruelty", "Grave Titan", "Adeline, Resplendent Cathar", "Sun Titan"] {
        let mut g = game();
        let a = perm(&mut g, P0, name);
        elk(&mut g, a);
        hand(&mut g, P1, &["Swamp", "Swamp"]);
        let c = card(&g, "Llanowar Elves");
        g.player_mut(P0).gy.push(c);
        g.step = sim_core::state::Step::Combat;
        let seen =
            |g: &Game| (g.player(P0).perms.len(), g.player(P0).hand.len(), g.player(P1).hand.len(), g.player(P1).life);
        let before = seen(&g);
        combat::attack_triggers(&mut g, P0, &[a], P1).unwrap();
        stack::settle_stack(&mut g).unwrap();
        if before != seen(&g) {
            bad.push(format!("{name}: {before:?} -> {:?}", seen(&g)));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "adv7: compiled triggers of a permanent without abilities, open"]
fn a_neutered_permanent_has_no_compiled_trigger() {
    let mut bad = vec![];
    // upkeep
    let mut g = game();
    let k = perm(&mut g, P0, "Koma, Cosmos Serpent");
    elk(&mut g, k);
    let n = g.player(P0).perms.len();
    turn::upkeep(&mut g, P0).unwrap();
    stack::settle_stack(&mut g).unwrap();
    if g.player(P0).perms.len() != n {
        bad.push("Koma, Cosmos Serpent".to_string());
    }
    // life gain
    let mut g = game();
    let a = perm(&mut g, P0, "Archangel of Thune");
    elk(&mut g, a);
    sim_core::engine::life::gain(&mut g, P0, 1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    if g.perm(a).plus != 0 {
        bad.push("Archangel of Thune".to_string());
    }
    // a creature dies
    let mut g = game();
    let f = perm(&mut g, P0, "Falkenrath Noble");
    elk(&mut g, f);
    let l = g.player(P0).life;
    let t = token(&mut g, P0, 1);
    zones::die(&mut g, t, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    if g.player(P0).life != l {
        bad.push("Falkenrath Noble".to_string());
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "adv7: Uba Mask without abilities replaces draws, open"]
fn a_neutered_uba_mask_replaces_no_draw() {
    let mut g = game();
    let u = perm(&mut g, P1, "Uba Mask");
    g.perm_mut(u).neutered = true; // (Tishana's Tidebinder)
    g.active = Some(P1);
    let (h, x) = (g.player(P0).hand.len(), g.player(P0).exile.len());
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P0).exile.len()), (h + 1, x));
}

#[test]
#[ignore = "adv7: a person is offered abilities that are gone, open"]
fn a_person_can_use_no_compiled_ability_of_a_neutered_permanent() {
    let mut bad = vec![];
    for name in ["Wayfarer's Bauble", "Bag of Holding", "Blasting Station", "Walking Ballista", "Steel Hellkite"] {
        let mut g = game();
        let m = perm(&mut g, P0, name);
        g.perm_mut(m).neutered = true; // (Tishana's Tidebinder)
        lands(&mut g, P0, "Swamp", 6, false);
        let l: Vec<String> =
            sim_core::human::human::abilities_of(&mut g, P0, m).unwrap().into_iter().map(|a| a.0).collect();
        if !l.is_empty() {
            bad.push(format!("{name}: {l:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// name and supertypes survive a loss of abilities: the legend rule still sees them
#[test]
#[ignore = "adv7: a neutered legend has no name for the AI, open"]
fn a_neutered_legend_is_still_that_legend() {
    let mut g = game();
    perm(&mut g, P0, "Llanowar Elves");
    let l = perm(&mut g, P0, "Tatyova, Benthic Druid");
    let c = card(&g, "Tatyova, Benthic Druid");
    assert!(!sim_core::impls::eldrazi_cast::reshaper_wants(&g, P0, c));
    elk(&mut g, l);
    assert!(!sim_core::impls::eldrazi_cast::reshaper_wants(&g, P0, c), "a second one dies to the legend rule");
}

#[test]
#[ignore = "adv7: a neutered legend is no legend for the Shaku, open"]
fn a_neutered_legend_still_untaps_the_shaku() {
    let mut g = game();
    perm(&mut g, P0, "Honor-Worn Shaku");
    let l = perm(&mut g, P0, "Tatyova, Benthic Druid");
    g.perm_mut(l).sick = true;
    let n = sim_core::engine::mana::total_mana(&g, P0, false);
    assert_eq!(n, 2);
    elk(&mut g, l);
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 2);
}

// ---- 7. sweeps

/// Bag of Holding returns the cards exiled with it, and no permanent
#[test]
#[ignore = "adv7: Bag of Holding compiled as bounce all, open"]
fn bag_of_holding_returns_no_permanent() {
    let mut g = game();
    let b = perm(&mut g, P0, "Bag of Holding");
    let e = perm(&mut g, P1, "Llanowar Elves");
    lands(&mut g, P0, "Swamp", 6, false);
    mk(&mut g, P1, "Treasure", 2);
    let l = sim_core::dsl::human_abilities(&g, P0, b);
    let i = l.iter().find(|x| x.0.contains("acrifice")).unwrap_or_else(|| panic!("{l:?}")).1;
    assert!(sim_core::dsl::activate(&mut g, P0, b, i).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert_eq!((g.perm(e).on_bf, toks(&g, P1)), (true, 2));
}

/// the AI has no reason to use it: nothing was exiled with it
#[test]
#[ignore = "adv7: Bag of Holding compiled as bounce all, open"]
fn the_ai_does_not_wipe_the_table_with_bag_of_holding() {
    let mut g = game();
    perm(&mut g, P0, "Bag of Holding");
    for q in [P1, P2] {
        perm(&mut g, q, "Serra Angel");
        perm(&mut g, q, "Archon of Cruelty");
    }
    lands(&mut g, P0, "Swamp", 6, false);
    let o = sim_core::dsl::ability_options(&mut g, P0, true).unwrap();
    let l: Vec<(f64, String)> = o.iter().map(|o| (o.utility, o.label.clone())).collect();
    assert!(l.len() <= 1, "{l:?}");
}

fn walker_use(g: &mut Game, m: PermId, label: &str) {
    let imp = *g.registry.get(g.perm(m).card()).expect("card code");
    let o = g.perm(m).owner;
    let opts = (imp.options.expect("options"))(g, m, o, Some(true)).unwrap();
    let labels: Vec<String> = opts.iter().map(|o| o.label.clone()).collect();
    match opts.into_iter().find(|o| o.label.contains(label)).and_then(|o| o.act) {
        Some(Action::Ability { src, f, arg }) => assert!(f(g, src, o, arg).unwrap()),
        _ => panic!("no {label:?} in {labels:?}"),
    }
    stack::settle_stack(g).unwrap();
}

/// 0: "exile Ajani and each artifact and creature your opponents control"
#[test]
#[ignore = "adv7: Ajani 0 leaves the counted tokens, open"]
fn ajani_exiles_the_counted_tokens() {
    let mut g = game();
    let a = perm(&mut g, P0, "Ajani, Strength of the Pride");
    g.player_mut(P0).life = 60;
    let c = perm(&mut g, P1, "Archon of Cruelty");
    perm(&mut g, P2, "Archon of Cruelty");
    mk(&mut g, P1, "Treasure", 3);
    mk(&mut g, P0, "Treasure", 1);
    walker_use(&mut g, a, "+0");
    assert!(!g.perm(c).on_bf);
    assert_eq!((toks(&g, P1), toks(&g, P0)), (0, 1));
}

/// each creature sweep, and those of coloured or nontoken permanents, leaves the counted tokens
#[test]
fn a_sweep_of_other_things_leaves_the_counted_tokens() {
    for name in [
        "All Is Dust",
        "Day of Judgment",
        "Supreme Verdict",
        "Damn",
        "Winds of Abandon",
        "Hour of Reckoning",
        "Sunfall",
    ] {
        let mut g = game();
        perm(&mut g, P1, "Llanowar Elves");
        mk(&mut g, P1, "Treasure", 3);
        mk(&mut g, P1, "Food", 2);
        let c = card(&g, name);
        zones_resolve(&mut g, P0, c);
        assert_eq!(toks(&g, P1), 5, "{name}");
    }
}

fn zones_resolve(g: &mut Game, p: PlayerId, c: sim_core::ids::CardId) {
    sim_core::engine::cast::resolve(g, p, c, &Ctx::default(), "hand").unwrap();
    stack::settle_stack(g).unwrap();
}

// ---- 6. tokens as a cost

/// {B}, sacrifice X Treasures: the Treasure that pays {B} is not one of the X
#[test]
#[ignore = "adv7: one Treasure pays {B} and counts for X, open"]
fn grim_hireling_sacrifices_the_treasures_it_counts() {
    let mut g = game();
    let h = perm(&mut g, P0, "Grim Hireling");
    let t = perm(&mut g, P1, "Archon of Cruelty");
    mk(&mut g, P0, "Treasure", 6);
    // no other mana: {B} takes one of the six, so X is 5 at most, and the Archon has toughness 6
    let imp = *g.registry.get(g.perm(h).card()).unwrap();
    let opts = (imp.options.unwrap())(&mut g, h, P0, Some(false)).unwrap();
    if let Some(Action::Ability { src, f, arg }) =
        opts.into_iter().find(|o| o.label.contains("Hireling")).and_then(|o| o.act)
    {
        f(&mut g, src, P0, arg).unwrap();
        stack::settle_stack(&mut g).unwrap();
    }
    assert!(g.perm(t).on_bf, "6 Treasures pay for {{B}} and X = 5 at most");
}

/// a Treasure's mana ability needs {T}: one that is tapped makes no mana
#[test]
#[ignore = "adv7: spend_treasure takes a tapped one, open"]
fn a_tapped_treasure_is_not_spent() {
    let mut g = game();
    mk(&mut g, P0, "Treasure", 2);
    g.player_mut(P0).tokens.set_tapped(2);
    assert!(!g.player_mut(P0).tokens.spend_treasure() && toks(&g, P0) == 2);
}

/// "sacrifices an artifact, creature, or land": a Treasure is an artifact, and the cheapest thing there is
#[test]
#[ignore = "adv7: Braids does not see counted tokens, open"]
fn braids_takes_a_counted_token() {
    let mut g = game();
    let a = perm(&mut g, P1, "Archon of Cruelty");
    let l = lands(&mut g, P1, "Swamp", 3, false);
    mk(&mut g, P1, "Treasure", 2);
    sim_core::ai::decks::braids_sacrifice(&mut g, P1).unwrap();
    assert!(g.perm(a).on_bf && l.iter().all(|&l| g.perm(l).on_bf) && toks(&g, P1) == 1);
}

/// an artifact that lost its abilities is an artifact still
#[test]
#[ignore = "adv7: Braids reads the type through ability_cd, open"]
fn braids_takes_an_artifact_without_abilities() {
    let mut g = game();
    perm(&mut g, P1, "Archon of Cruelty");
    let r = perm(&mut g, P1, "Sol Ring");
    g.perm_mut(r).neutered = true;
    sim_core::ai::decks::braids_sacrifice(&mut g, P1).unwrap();
    assert!(!g.perm(r).on_bf);
}

/// "loses 3 life unless that player sacrifices a nonland permanent of their choice or discards a card": at 3 life with
/// no hand, a Food goes before the Archon
#[test]
#[ignore = "adv7: Torment does not see counted tokens, open"]
fn torment_of_hailfire_takes_a_counted_token() {
    let mut g = game();
    mk(&mut g, P1, "Food", 3);
    let a = perm(&mut g, P1, "Archon of Cruelty");
    g.player_mut(P1).life = 3;
    g.player_mut(P1).hand.clear();
    let c = card(&g, "Torment of Hailfire");
    let ctx = Ctx { x: 1, ..Ctx::default() };
    sim_core::engine::cast::resolve(&mut g, P0, c, &ctx, "hand").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!((g.player(P1).life, g.perm(a).on_bf, toks(&g, P1)), (3, true, 2));
}

/// Hellkite Tyrant: "gain control of all artifacts that player controls", the Incubator token too
#[test]
#[ignore = "adv7: steal leaves the Incubator, open"]
fn stealing_all_artifacts_takes_the_incubator() {
    let mut g = game();
    g.player_mut(P1).tokens.incubate(3);
    let [a, b, ..] = &mut g.players[..] else { unreachable!() };
    a.tokens.steal(&mut b.tokens);
    assert_eq!((toks(&g, P0), toks(&g, P1)), (1, 0));
}

// ---- values of a permanent that lost its abilities

/// a copy of a creature that lost its abilities has them all (CR 707.2: only copiable values): the AI rates the copy so
#[test]
#[ignore = "adv7: pval_copied of a neutered permanent, open"]
fn a_copy_of_an_elk_is_rated_as_the_card() {
    let mut g = game();
    let a = perm(&mut g, P1, "Archon of Cruelty");
    let v = sim_core::engine::values::pval_copied(&g, a);
    g.perm_mut(a).neutered = true;
    assert_eq!(sim_core::engine::values::pval_copied(&g, a), v);
}

// ---- 8, 9. creature lands

/// "Whenever you tap a creature for mana, add an additional {G}": Dryad Arbor is a creature (both are in the
/// Rograkh/Thrasios deck)
#[test]
#[ignore = "adv7: no ManaTapped for a creature land, open"]
fn badgermole_cub_sees_dryad_arbor_tapped_for_mana() {
    let mut g = game();
    perm(&mut g, P0, "Badgermole Cub");
    lands(&mut g, P0, ARBOR, 1, false);
    g.land_creatures = true;
    sim_core::engine::mana::pay(&mut g, P0, 1, "", false).unwrap();
    assert_eq!(g.player(P0).mana.total(), 1);
}

/// every way in: summoning sick, untapped, no mana this turn, mana in the next
#[test]
fn dryad_arbor_is_summoning_sick_however_it_enters() {
    let mut bad = vec![];
    for way in 0..5 {
        let mut g = game();
        g.step = sim_core::state::Step::Main1;
        let a = match way {
            0 => {
                let c = hand(&mut g, P0, &[ARBOR])[0];
                turn::play_land_card(&mut g, P0, c, "plays").unwrap();
                *g.player(P0).lands.last().unwrap()
            }
            1 => {
                let c = take(&mut g, P0, ARBOR);
                zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
                *g.player(P0).lands.last().unwrap()
            }
            2 => {
                let a = lands(&mut g, P0, ARBOR, 1, false)[0];
                g.land_creatures = true;
                sim_core::impls::t2::blink(&mut g, P0, a).unwrap();
                *g.player(P0).lands.last().unwrap()
            }
            3 => {
                let a = lands(&mut g, P1, ARBOR, 1, false)[0];
                g.land_creatures = true;
                gain_control(&mut g, P0, a, Duration::Permanent);
                a
            }
            _ => {
                let c = take(&mut g, P0, ARBOR);
                g.player_mut(P0).gy.push(c);
                let i = g.player(P0).gy.len() - 1;
                g.player_mut(P0).gy.remove(i);
                zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
                *g.player(P0).lands.last().unwrap()
            }
        };
        let one = |g: &Game| g.player(P0).lands.contains(&a) && !g.player(P0).perms.contains(&a);
        if g.perm(a).tapped || !g.perm(a).sick || can_pay(&g, P0, 1, "", false) || !one(&g) {
            bad.push(format!("way {way}: tapped {} sick {}", g.perm(a).tapped, g.perm(a).sick));
        }
        turn::step_start(&mut g, P0).unwrap();
        if !can_pay(&g, P0, 0, "G", false) {
            bad.push(format!("way {way}: no mana in the next turn"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// a creature land is visited once by a walk of the creatures, also as a token, a stand-in or a borrowed one
#[test]
fn the_creature_field_visits_everything_once() {
    let mut g = game();
    lands(&mut g, P0, ARBOR, 2, false);
    g.land_creatures = true;
    let v = lands(&mut g, P0, "Mutavault", 1, false)[0];
    animate(&mut g, P0, v, 2, 2, &[], false);
    let b = lands(&mut g, P1, ARBOR, 1, false)[0];
    gain_control(&mut g, P0, b, Duration::EndOfTurn);
    let mut f: Vec<PermId> = g.creature_field(P0).copied().filter(|&m| g.is_creature(m)).collect();
    assert_eq!(f.len(), 4);
    f.sort();
    f.dedup();
    assert_eq!(f.len(), 4);
}

// ---- 5. phased lands

/// lands leave and come back in their places, with a destroyed one between them and new ones after
#[test]
fn phased_lands_whose_places_no_longer_fit() {
    let mut g = game();
    let l = lands(&mut g, P0, "Swamp", 5, false);
    zones::phase_out(&mut g, &[l[1], l[4]]);
    assert_eq!(g.player(P0).lands, [l[0], l[2], l[3]]);
    for x in [l[0], l[2], l[3]] {
        turn::remove_land(&mut g, P0, x, Some(zones::Zone::Gy));
    }
    let n = lands(&mut g, P0, "Forest", 1, false)[0];
    turn::step_start(&mut g, P0).unwrap();
    let mut have = g.player(P0).lands.clone();
    have.sort();
    let mut want = vec![l[1], l[4], n];
    want.sort();
    assert_eq!(have, want);
    assert!(g.player(P0).phased_lands.is_empty() && [l[1], l[4]].iter().all(|&x| !g.perm(x).phased));
}

/// the Aura on a phased-out land goes and comes with it, and the clone the look-ahead plays on has both
#[test]
fn an_enchanted_land_phases_with_its_aura() {
    let mut g = game();
    let l = lands(&mut g, P0, "Forest", 2, false);
    let u = perm(&mut g, P0, "Utopia Sprawl");
    g.perm_mut(u).attached = Some(l[0]);
    zones::phase_out(&mut g, &[l[0]]);
    check_state(&mut g).unwrap();
    assert!(g.perm(u).on_bf && g.perm(u).phased && g.perm(u).attached == Some(l[0]));
    let mut h = g.clone();
    for g in [&mut g, &mut h] {
        turn::step_start(g, P0).unwrap();
        assert!(g.perm(u).on_bf && !g.perm(u).phased && !g.perm(l[0]).phased && g.player(P0).lands == l);
    }
}

/// a land under a control effect that ends while the land is phased out phases in at the untap step of the player it
/// phased out under, on its owner's side
#[test]
fn a_borrowed_land_phased_out_as_the_effect_ends() {
    let mut g = game();
    let l = lands(&mut g, P1, "Forest", 3, false)[1];
    gain_control(&mut g, P0, l, Duration::EndOfTurn);
    zones::phase_out(&mut g, &[l]);
    end_turn_control(&mut g);
    assert_eq!(g.perm(l).owner, P1);
    turn::step_start(&mut g, P1).unwrap();
    assert!(g.perm(l).phased);
    turn::step_start(&mut g, P0).unwrap();
    assert!(!g.perm(l).phased && g.player(P1).lands.contains(&l) && !g.player(P0).lands.contains(&l));
}

/// its owner leaves while the land is phased out under another player: it leaves too (800.4a)
#[test]
fn a_phased_out_land_leaves_with_its_owner() {
    let mut g = game();
    let l = lands(&mut g, P1, "Forest", 1, false)[0];
    gain_control(&mut g, P0, l, Duration::Permanent);
    zones::phase_out(&mut g, &[l]);
    g.player_mut(P1).life = 0;
    check_state(&mut g).unwrap();
    turn::step_start(&mut g, P0).unwrap();
    assert!(!g.perm(l).on_bf && !g.player(P0).lands.contains(&l) && !g.player(P0).phased_lands.contains(&l));
}

// ---- 4. control

/// the artifact goes back at the end of its new controller's next turn, not of the extra turn after it
#[test]
fn a_nabber_with_an_extra_turn_gives_it_back_after_that_turn() {
    let mut g = game();
    perm(&mut g, P0, "Treasure Nabber");
    let ring = perm(&mut g, P1, "Sol Ring");
    g.active = Some(P1);
    sim_core::engine::mana::pay(&mut g, P1, 2, "", false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.perm(ring).owner, P0);
    turn::end_step(&mut g, P1).unwrap();
    turn::step_start(&mut g, P2).unwrap();
    turn::end_step(&mut g, P2).unwrap();
    assert_eq!(g.perm(ring).owner, P0, "not yet: P0's next turn has not come");
    turn::step_start(&mut g, P0).unwrap();
    assert!(g.perm(ring).owner == P0 && !g.perm(ring).tapped);
    turn::end_step(&mut g, P0).unwrap();
    end_turn_control(&mut g);
    turn::step_start(&mut g, P0).unwrap(); // an extra turn
    assert_eq!(g.perm(ring).owner, P1);
}

/// an artifact land tapped for mana is an artifact tapped for mana
#[test]
fn a_nabber_takes_an_artifact_land() {
    let mut g = game();
    perm(&mut g, P0, "Treasure Nabber");
    let l = lands(&mut g, P1, "Seat of the Synod", 1, false)[0];
    g.active = Some(P1);
    sim_core::engine::mana::pay(&mut g, P1, 1, "", false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(l).owner == P0 && g.player(P0).lands == [l] && g.player(P1).lands.is_empty());
}

// ---- 10. colours

#[test]
fn the_colour_indicators_are_read() {
    let g = game();
    let d = |n: &str| g.db.get(card(&g, n)).colors;
    assert!(d("Pact of Negation").has('U') && d("Rograkh, Son of Rohgahh").has('R') && d(ARBOR).has('G'));
    for n in ["Pyroblast", "Red Elemental Blast"] {
        assert!(stack::counter_ok(&g, card(&g, n), card(&g, "Pact of Negation")), "{n}");
    }
    assert!(!stack::counter_ok(&g, card(&g, "Pyroblast"), card(&g, "Slaughter Pact")));
}

// ---- 7. protections, both ways

#[test]
#[ignore = "adv7: Avacyn does not protect counted tokens, open"]
fn what_makes_every_permanent_indestructible_saves_the_counted_tokens() {
    let mut bad = vec![];
    for name in ["Avacyn, Angel of Hope", "Darksteel Forge"] {
        let mut g = game();
        perm(&mut g, P1, name);
        mk(&mut g, P1, "Treasure", 3);
        let c = card(&g, "Vandalblast");
        removal::apply_wipe(&mut g, P0, intern("vandal"), Some(c), &Ctx::default()).unwrap();
        if toks(&g, P1) != 3 {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ---- the AI's choice of what to copy

/// Omnath, Locus of Rage as an Elk without abilities, next to a small creature: the copy is worth Omnath's abilities
/// (in a same-seed game Mockingbird chose Thassa's Oracle for X = 1 over it)
#[test]
#[ignore = "adv7: pval_copied of a neutered permanent, open"]
fn the_ai_still_copies_the_best_card_when_it_lost_its_abilities() {
    let picks = |neutered: bool| {
        let mut g = game();
        g.step = sim_core::state::Step::Main1;
        let o = perm(&mut g, P1, "Omnath, Locus of Rage");
        perm(&mut g, P2, "Fierce Empath");
        g.perm_mut(o).neutered = neutered;
        lands(&mut g, P0, "Island", 9, false);
        let c = hand(&mut g, P0, &["Mockingbird"])[0];
        let f = g.registry.get(c).unwrap().hand_options.unwrap();
        let l = f(&mut g, c, P0, Some(true)).unwrap();
        let best = l.into_iter().max_by(|a, b| a.utility.total_cmp(&b.utility));
        best.map_or("no copy at all".to_string(), |o| o.label)
    };
    let (whole, elk) = (picks(false), picks(true));
    assert!(whole.contains("Omnath"), "with its abilities: {whole}");
    assert_eq!(elk, whole);
}

/// Godo out as an Elk without abilities (Kenrith's Transformation, Oko), Hammer out, Helm in the library: a token copy
/// of Godo has every ability (CR 707.2), so the line still wins. In a same-seed game it won on b90227e03
#[test]
#[ignore = "adv7: combo lines that copy a neutered piece are gone, open"]
fn the_godo_copy_line_still_wins_from_a_godo_without_abilities() {
    use sim_core::impls::combos;
    let ready = |neutered: bool| {
        let mut g = table(&["godo", "seph", "sauron"]);
        for p in &mut g.players {
            p.hand.clear();
        }
        g.active = Some(P0);
        g.step = sim_core::state::Step::Main1;
        perm(&mut g, P0, "Hammer of Nazahn");
        let m = perm(&mut g, P0, "Godo, Bandit Warlord");
        g.perm_mut(m).neutered = neutered;
        let helm = g.player(P0).perms.iter().copied().find(|&m| &*g.perm(m).name == "Helm of the Host");
        if let Some(h) = helm {
            zones::die(&mut g, h, "sac").unwrap();
        }
        let c = card(&g, "Helm of the Host");
        g.player_mut(P0).gy.retain(|&x| x != c);
        if !g.player(P0).library.contains(&c) {
            g.player_mut(P0).library.push(c);
        }
        hand(&mut g, P0, &["Twinflame"]);
        lands(&mut g, P0, "Mountain", 2, false);
        combos::ready(&g, P0, combos::combo_index("a token copy spell on Godo").unwrap())
    };
    assert!(ready(false));
    assert!(ready(true));
}

// ---- mass effects: what the compiled filter leaves out

/// each clause's condition is part of what it takes: "that aren't enchanted", "nonenchantment", "white", "artifacts and"
#[test]
#[ignore = "adv7: a wipe filter drops its condition, open"]
fn a_wipe_takes_only_what_its_text_says() {
    let mut bad = vec![];
    // (spell, a creature it does not touch, attach an Aura to it)
    for (name, safe, enchanted) in [
        ("Winds of Rath", "Serra Angel", true),
        ("Extinguish All Hope", "Courser of Kruphix", false),
        ("Martyr's Cry", "Llanowar Elves", false),
    ] {
        let mut g = game();
        let s = perm(&mut g, P0, safe);
        let gone = perm(&mut g, P1, "Serra Angel");
        if enchanted {
            let a = perm(&mut g, P0, "Ethereal Armor");
            g.perm_mut(a).attached = Some(s);
        }
        let c = card(&g, name);
        zones_resolve(&mut g, P0, c);
        assert!(!g.perm(gone).on_bf, "{name}");
        if !g.perm(s).on_bf {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Elspeth Tirel's -5: "destroy all other permanents except for lands and tokens"
#[test]
#[ignore = "adv7: Elspeth Tirel -5 destroys nothing, open"]
fn elspeth_tirel_destroys_all_but_lands_and_tokens() {
    let mut g = game();
    let e = perm(&mut g, P0, "Elspeth Tirel");
    g.perm_mut(e).loyalty = Some(6);
    let l = lands(&mut g, P1, "Swamp", 1, false)[0];
    let (a, r) = (perm(&mut g, P1, "Serra Angel"), perm(&mut g, P1, "Sol Ring"));
    let t = token(&mut g, P1, 1);
    mk(&mut g, P1, "Treasure", 2);
    assert!(sim_core::dsl::use_loyalty(&mut g, P0, e, 2).unwrap());
    stack::settle_stack(&mut g).unwrap();
    let on = |m: PermId| g.perm(m).on_bf;
    assert_eq!((on(e), on(l), on(t), toks(&g, P1)), (true, true, true, 2));
    assert!(!on(a) && !on(r), "the nonland, nontoken permanents are destroyed");
}

// ---- 3. a land that stops being a creature under a spell

/// the spell on the stack keeps the land only if it may target it as it is then
#[test]
fn a_spell_keeps_the_land_it_may_still_target() {
    let mut bad = vec![];
    for (name, keeps) in [
        ("Beast Within", true),
        ("Chaos Warp", true),
        ("Generous Gift", true),
        ("Swords to Plowshares", false),
        ("Pongify", false),
        ("Anguished Unmaking", false),
        ("Assassin's Trophy", true),
    ] {
        let mut g = game();
        let l = lands(&mut g, P1, "Mutavault", 1, false)[0];
        let n = animate(&mut g, P1, l, 2, 2, &[], false);
        let c = card(&g, name);
        let mut ctx = Ctx { target: Some(n), ..Ctx::default() };
        ctx.perms = [n].into_iter().collect();
        let item = stack::spell_item(&mut g, P0, c, ctx, 1.0);
        g.stack.push(item);
        sim_core::impls::lands::revert_animated(&mut g).unwrap();
        let now = g.stack.last().unwrap().ctx.target;
        if (now == Some(l) && !g.is_creature(l)) != keeps {
            bad.push(format!("{name}: {now:?}, the land is {l:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Heroic Intervention answers a sweep of artifacts for the counted tokens too (they are permanents)
#[test]
fn heroic_intervention_saves_the_counted_tokens() {
    let mut g = game();
    mk(&mut g, P1, "Treasure", 3);
    perm(&mut g, P1, "Archon of Cruelty");
    let r = perm(&mut g, P1, "Mana Vault");
    hand(&mut g, P1, &["Heroic Intervention"]);
    lands(&mut g, P1, "Forest", 3, false);
    let c = card(&g, "Hour of Revelation");
    zones_resolve(&mut g, P0, c);
    assert_eq!(g.perm(r).on_bf, toks(&g, P1) == 3, "all of them or none: {} tokens", toks(&g, P1));
}
