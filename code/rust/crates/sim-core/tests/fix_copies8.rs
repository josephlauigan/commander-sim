//! The eighth round on copies (the seventh review: N1 to N4, O1 to O7).
//!
//! Three questions are asked of a permanent that lost its abilities, one test group each:
//! - which abilities does it have now (`Perm::ability_cd`): none;
//! - what is it (name, types, subtypes, colour, legendary): what the effect left;
//! - what would a copy, a blink or a return of it be (`Perm::cd`): the card.

use sim_core::cardcode::transform_away;
use sim_core::cards::{Colors, Types};
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::removal::apply_wipe;
use sim_core::engine::{chars, combat, stack, values, zones};
use sim_core::hooks::{Call, Event};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::t3_aurelia;
use sim_core::state::{Ctx, Game};
use sim_core::sym::intern;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// Oko's +1: no Aura
fn oko(g: &mut Game, m: PermId) {
    transform_away(g, m, intern("elk")).unwrap();
}

/// the same effect from an Aura on m (Kenrith's Transformation, Reprobation, Darksteel Mutation)
fn aura(g: &mut Game, m: PermId, name: &str, kind: &str) {
    let p = if g.perm(m).owner == P0 { P1 } else { P0 };
    let a = perm(g, p, name);
    g.perm_mut(a).attached = Some(m);
    g.auras.push(a);
    let prev = g.rem_src.replace(a);
    transform_away(g, m, intern(kind)).unwrap();
    g.rem_src = prev;
}

fn kinds(g: &Game, m: PermId) -> (Types, Vec<&'static str>, Colors) {
    (chars::card_types(g, m), chars::subtypes(g, m), chars::colors(g, m))
}

// ---- what is it

#[test]
fn oko_makes_a_green_elk_that_keeps_its_other_types() {
    let mut g = game();
    let a = perm(&mut g, P1, "Sram, Senior Edificer");
    assert!(chars::has_subtype(&g, a, "dwarf"));
    oko(&mut g, a);
    assert_eq!(kinds(&g, a), (Types::CREATURE, vec!["elk"], Colors::from_letters("G")));
    let w = perm(&mut g, P1, "Wurmcoil Engine");
    oko(&mut g, w);
    assert_eq!(chars::card_types(&g, w), Types::union(Types::ARTIFACT, Types::CREATURE));
}

#[test]
fn the_auras_take_the_other_card_types_too() {
    let mut g = game();
    let a = perm(&mut g, P1, "Wurmcoil Engine");
    aura(&mut g, a, "Kenrith's Transformation", "elk");
    assert_eq!(kinds(&g, a), (Types::CREATURE, vec!["elk"], Colors::from_letters("G")));
    assert!(!values::is_artifact_perm(&g, a));
    let b = perm(&mut g, P1, "Sram, Senior Edificer");
    aura(&mut g, b, "Reprobation", "coward");
    assert_eq!(kinds(&g, b), (Types::CREATURE, vec!["coward"], Colors::from_letters("W")));
    let c = perm(&mut g, P1, "Llanowar Elves");
    aura(&mut g, c, "Darksteel Mutation", "mutate");
    let art = Types::union(Types::ARTIFACT, Types::CREATURE);
    assert_eq!(kinds(&g, c), (art, vec!["insect"], Colors::from_letters("G")));
    assert!(values::is_artifact_perm(&g, c) && !chars::has_subtype(&g, c, "elf"));
}

#[test]
fn an_elk_is_no_dwarf_for_magda_and_a_tidebound_dwarf_still_is() {
    let mut g = game();
    perm(&mut g, P0, "Magda, Brazen Outlaw");
    let a = perm(&mut g, P0, "Sram, Senior Edificer");
    let base = values::epow(&g, a);
    assert_eq!(base, 3, "Magda's +1/+0");
    g.perm_mut(a).neutered = true; // Tidebinder: it loses its abilities and keeps its types
    assert_eq!(values::epow(&g, a), 3);
    g.perm_mut(a).neutered = false;
    oko(&mut g, a);
    assert_eq!(values::epow(&g, a), 3, "a 3/3 Elk, no Dwarf");
}

#[test]
fn a_tidebound_human_is_a_human_and_an_elk_is_not() {
    let mut g = game();
    let a = perm(&mut g, P0, "Mother of Runes");
    assert!(values::card_tag(&g, a, sim_core::tag::Tag::Human));
    g.perm_mut(a).neutered = true;
    assert!(values::card_tag(&g, a, sim_core::tag::Tag::Human));
    g.perm_mut(a).neutered = false;
    oko(&mut g, a);
    assert!(!values::card_tag(&g, a, sim_core::tag::Tag::Human));
}

#[test]
fn a_face_down_permanent_has_no_types_colour_or_name_of_its_card() {
    let mut g = game();
    let c = card(&g, "Sram, Senior Edificer");
    let m = sim_core::impls::galadriel::enter_face_down(&mut g, P0, c).unwrap();
    assert_eq!(kinds(&g, m), (Types::CREATURE, vec![], Colors::NONE));
    assert!(!values::is_called(&g, m, "Sram, Senior Edificer"));
}

// ---- what would a copy, a blink or a return be

#[test]
fn a_copy_of_a_permanent_without_abilities_is_rated_as_the_card() {
    for name in ["Sol Ring", "Cursed Mirror", "Plague Stinger", "Skithiryx, the Blight Dragon", "Archon of Cruelty"] {
        let mut g = game();
        g.player_mut(P0).poison = 5;
        let a = perm(&mut g, P1, name);
        let v = values::pval_copied(&g, a);
        if g.is_creature(a) {
            oko(&mut g, a);
        } else {
            g.perm_mut(a).neutered = true;
        }
        assert_eq!(values::pval_copied(&g, a), v, "{name}");
    }
}

#[test]
fn cloud_returned_from_under_an_elk_searches_again() {
    let mut g = game();
    let a = perm(&mut g, P0, "Cloud, Midgar Mercenary");
    let eq = card(&g, "Sword of Fire and Ice");
    g.player_mut(P0).library.push(eq);
    let v = sim_core::impls::cloud::reenter_value(&g, P0, a);
    assert!(v > 0.0);
    oko(&mut g, a);
    assert_eq!(sim_core::impls::cloud::reenter_value(&g, P0, a), v);
}

// ---- the counted tokens and the protectors that only were read (N4)

fn wiped_behind(protector: &str, land: &[&str]) -> (bool, bool, u32) {
    // (a seat of an outside deck: those answer a wipe with the protector list)
    let mut g = table(&["sheoldred", "meren-golgari-recursion", "sauron"]);
    g.players.iter_mut().for_each(|p| p.hand.clear());
    g.player_mut(P1).tokens.make("Treasure", 3, false);
    let a = perm(&mut g, P1, "Wurmcoil Engine");
    let r = perm(&mut g, P1, "Mana Vault");
    hand(&mut g, P1, &[protector]);
    for l in land {
        lands(&mut g, P1, l, 1, false);
    }
    let c = card(&g, "Vandalblast");
    apply_wipe(&mut g, P0, intern("vandal"), Some(c), &Default::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.player(P1).hand.iter().any(|&c| &*g.db.get(c).name == protector), "{protector} was not cast");
    (g.perm(a).on_bf, g.perm(r).on_bf, g.player(P1).tokens_there().total())
}

#[test]
fn boros_charm_saves_the_counted_tokens_with_the_permanents() {
    assert_eq!(wiped_behind("Boros Charm", &["Mountain", "Plains"]), (true, true, 3));
}

/// "Creatures you control gain indestructible": no counted token is one, nor is the Vault
#[test]
fn flawless_maneuver_saves_no_counted_token() {
    assert_eq!(wiped_behind("Flawless Maneuver", &["Plains", "Plains", "Plains"]), (true, false, 0));
}

// ---- abilities that are gone, and abilities already on the stack

/// CR 113.7a: the enter trigger was on the stack before the loss, so it still resolves
#[test]
fn a_trigger_on_the_stack_outlives_its_sources_abilities() {
    let mut g = game();
    let c = card(&g, "Spell Pierce");
    g.player_mut(P0).library.push(c);
    let m = perm(&mut g, P0, "Spellseeker");
    let n = g.player(P0).hand.len();
    g.resolving = 1; // (hold the stack: the trigger waits on it)
    fire_trigger(&mut g, Event::Etb, Call::Etb { p: P0, m }).unwrap();
    oko(&mut g, m);
    g.resolving = 0;
    stack::flush_if_idle(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), n + 1);
    assert_eq!(values::card_name(&g, m), None, "and it has no ability again afterwards");
}

/// ... and an enter trigger fired after the loss is none at all
#[test]
fn a_permanent_without_abilities_triggers_nothing_new() {
    let mut g = game();
    let c = card(&g, "Spell Pierce");
    g.player_mut(P0).library.push(c);
    let m = perm(&mut g, P0, "Spellseeker");
    oko(&mut g, m);
    let n = g.player(P0).hand.len();
    fire_trigger(&mut g, Event::Etb, Call::Etb { p: P0, m }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), n);
}

#[test]
fn a_neutered_shadow_creature_blocks_and_is_blocked_as_any_other() {
    let mut g = game();
    let shade = perm(&mut g, P0, "Dauthi Voidwalker");
    let elf = perm(&mut g, P1, "Llanowar Elves");
    assert!(!combat::can_block(&g, elf, shade) && !combat::can_block(&g, shade, elf));
    oko(&mut g, shade);
    assert!(combat::can_block(&g, elf, shade) && combat::can_block(&g, shade, elf));
}

#[test]
fn a_neutered_gisela_doubles_nothing() {
    let mut g = game();
    let a = perm(&mut g, P0, "Gisela, Blade of Goldnight");
    assert_eq!(t3_aurelia::gisela_scale(&g, P1, 3), 6);
    oko(&mut g, a);
    assert_eq!(t3_aurelia::gisela_scale(&g, P1, 3), 3);
}

/// a person's Marvin without abilities borrows none
#[test]
fn a_neutered_marvin_offers_a_person_nothing() {
    let mut g = game();
    let m = perm(&mut g, P0, "Marvin, Murderous Mimic");
    perm(&mut g, P0, "Viscera Seer");
    perm(&mut g, P0, "Wayfarer's Bauble");
    g.perm_mut(m).neutered = true;
    let l = sim_core::human::human::abilities_of(&mut g, P0, m).unwrap();
    assert!(l.is_empty(), "{:?}", l.iter().map(|a| &a.0).collect::<Vec<_>>());
}

// ---- Bag of Holding

fn use_bag(g: &mut Game, b: PermId) {
    let l = sim_core::dsl::human_abilities(g, P0, b);
    let i = l.iter().find(|x| x.0.contains("acrifice")).unwrap_or_else(|| panic!("{l:?}")).1;
    assert!(sim_core::dsl::activate(g, P0, b, i).unwrap());
    stack::settle_stack(g).unwrap();
}

#[test]
fn bag_of_holding_keeps_what_you_discard_and_returns_it() {
    let mut g = game();
    let b = perm(&mut g, P0, "Bag of Holding");
    lands(&mut g, P0, "Swamp", 6, false);
    let c = card(&g, "Llanowar Elves");
    let other = card(&g, "Spell Pierce");
    g.player_mut(P0).exile.push(other); // exiled by something else
    g.player_mut(P0).hand.push(c);
    zones::discard_cards(&mut g, P0, &[c]).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P0).gy.is_empty() && g.player(P0).exile.contains(&c), "exiled from the graveyard");
    // the AI uses it by the cards under it
    assert!(sim_core::dsl::ability_options(&mut g, P0, true).unwrap().iter().all(|o| o.utility < 0.5));
    use_bag(&mut g, b);
    assert!(!g.perm(b).on_bf);
    assert_eq!(g.player(P0).hand, [c]);
    assert!(g.player(P0).exile.contains(&other) && !g.player(P0).exile.contains(&c));
}

#[test]
fn the_ai_values_bag_of_holding_by_the_cards_under_it() {
    let best = |n: usize| {
        let mut g = game();
        perm(&mut g, P0, "Bag of Holding");
        lands(&mut g, P0, "Swamp", 6, false);
        let c = card(&g, "Llanowar Elves");
        for _ in 0..n {
            g.player_mut(P0).hand.push(c);
            zones::discard_cards(&mut g, P0, &[c]).unwrap();
            stack::settle_stack(&mut g).unwrap();
        }
        let o = sim_core::dsl::ability_options(&mut g, P0, true).unwrap();
        o.iter().map(|o| (o.utility, o.label.clone())).collect::<Vec<_>>()
    };
    // (nothing under it: only the draw-and-discard)
    assert_eq!(best(0).len(), 1, "{:?}", best(0));
    let five = best(5);
    assert!(five.len() == 2 && five.iter().any(|(u, _)| *u > 3.0), "{five:?}");
}

// ---- conditions of destroy and exile effects (O3)

fn resolve(g: &mut Game, p: PlayerId, name: &str) {
    let c = card(g, name);
    sim_core::engine::cast::resolve(g, p, c, &Ctx::default(), "hand").unwrap();
    stack::settle_stack(g).unwrap();
}

#[test]
fn martyrs_cry_draws_for_each_creatures_controller() {
    let mut g = game();
    for q in [P0, P1] {
        lands(&mut g, q, "Swamp", 1, false);
        g.player_mut(q).library = vec![card(&g, "Swamp"); 8];
    }
    let (a, b, c) = (perm(&mut g, P0, "Serra Angel"), perm(&mut g, P1, "Serra Angel"), perm(&mut g, P1, "Serra Angel"));
    let green = perm(&mut g, P1, "Llanowar Elves");
    resolve(&mut g, P0, "Martyr's Cry");
    assert!(![a, b, c].iter().any(|&m| g.perm(m).on_bf) && g.perm(green).on_bf);
    assert_eq!((g.player(P0).hand.len(), g.player(P1).hand.len()), (1, 2));
}

#[test]
fn the_ai_counts_only_what_a_wipe_takes() {
    let mut g = game();
    let a = perm(&mut g, P1, "Serra Angel");
    let c = card(&g, "Winds of Rath");
    let value = |g: &Game| sim_core::ai::decks::wipe_eval_of(g, P0, "destroy", Some(c)).0;
    assert!(value(&g) > 0.0);
    let aura = perm(&mut g, P0, "Ethereal Armor");
    g.perm_mut(aura).attached = Some(a);
    g.auras.push(aura);
    assert_eq!(value(&g), 0.0, "an enchanted creature survives Winds of Rath");
    assert_eq!(sim_core::ai::decks::wipe_loss_of(&g, P1, "destroy", P0, Some(c)), 0.0);
}

#[test]
fn the_ai_counts_no_indestructible_creature_in_a_destroy_wipe() {
    let mut g = game();
    perm(&mut g, P1, "Darksteel Colossus");
    assert_eq!(sim_core::ai::decks::wipe_eval(&g, P0, "destroy").0, 0.0);
    assert_eq!(sim_core::ai::decks::wipe_loss(&g, P1, "destroy", P0), 0.0);
    assert!(sim_core::ai::decks::wipe_eval(&g, P0, "exile").0 > 0.0);
}

/// what `name`, in P0's hand, may be aimed at, by the AI and by a person
fn aims(g: &Game, name: &str, kind: &str, tgt: &str) -> (Vec<PermId>, Vec<PermId>) {
    let c = card(g, name);
    let ai = sim_core::engine::removal::legal_targets(g, P0, kind, tgt, false, Some(c));
    let person = sim_core::human::legal::spell_targets(g, P0, c)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|t| match t {
            sim_core::human::Target::Perm(m) => Some(m),
            _ => None,
        })
        .collect();
    (ai, person)
}

#[test]
fn removal_aims_only_at_what_its_text_names() {
    let mut g = game();
    // Elves 1/1, Angel 4/4, Courser 2/4
    let elf = perm(&mut g, P1, "Llanowar Elves");
    let angel = perm(&mut g, P1, "Serra Angel");
    let courser = perm(&mut g, P1, "Courser of Kruphix");
    for name in ["Destroy Evil", "Valorous Stance"] {
        let (ai, person) = aims(&g, name, "destroy", "c");
        assert!(!ai.contains(&elf) && ai.contains(&angel) && ai.contains(&courser), "{name} {ai:?}");
        // a person picks the mode afterwards: Valorous Stance's other mode takes any creature
        assert_eq!(person.contains(&elf), name == "Valorous Stance", "{name} {person:?}");
        assert!(person.contains(&angel) && person.contains(&courser), "{name} {person:?}");
    }
    g.perm_mut(angel).plus = 1;
    let (ai, person) = aims(&g, "Heartless Act", "destroy", "c");
    assert!(ai.contains(&elf) && !ai.contains(&angel), "{ai:?}");
    // a person may aim it at the counters themselves (its other mode, card code)
    assert!(person.contains(&elf) && person.contains(&angel), "{person:?}");
}

/// "creature, enchantment, or planeswalker" is all three, and a damage mode is not bound by the words of the other
/// mode's "destroy target artifact or enchantment"
#[test]
fn a_type_list_and_another_modes_filter_take_no_target_away() {
    let mut g = game();
    let elf = perm(&mut g, P1, "Llanowar Elves");
    let prayer = perm(&mut g, P1, "Ghostly Prison");
    let walker = perm(&mut g, P1, "Elspeth Tirel");
    let (ai, person) = aims(&g, "Get Lost", "destroy", "cep");
    for tg in [&ai, &person] {
        assert!(tg.contains(&elf) && tg.contains(&prayer) && tg.contains(&walker), "{tg:?}");
    }
    // (the AI aims damage only at creatures it kills, so no planeswalker for it)
    let (ai, person) = aims(&g, "Rip Apart", "dmg3", "cp");
    assert!(ai.contains(&elf), "{ai:?}");
    assert!(person.contains(&elf) && person.contains(&walker), "{person:?}");
}

/// "destroy all Equipment attached to that creature" is no board wipe: only the creature the damage kills goes
#[test]
fn blastfire_bolt_wipes_no_board() {
    let mut g = game();
    perm(&mut g, P1, "Llanowar Elves");
    perm(&mut g, P1, "Serra Angel");
    perm(&mut g, P0, "Courser of Kruphix");
    resolve(&mut g, P0, "Blastfire Bolt");
    let left: usize = [P0, P1].iter().map(|&p| g.player(p).perms.len()).sum();
    assert_eq!(left, 2);
}

/// Haywire Mite's "noncreature artifact or noncreature enchantment" is neither a planeswalker nor an artifact creature
#[test]
fn haywire_mite_exiles_no_planeswalker() {
    let mut g = game();
    lands(&mut g, P0, "Forest", 1, false);
    let mite = perm(&mut g, P0, "Haywire Mite");
    let walker = perm(&mut g, P1, "Elspeth Tirel");
    let colossus = perm(&mut g, P1, "Darksteel Colossus");
    let ring = perm(&mut g, P1, "Sol Ring");
    let (_, i) = sim_core::dsl::human_abilities(&g, P0, mite).remove(0);
    assert!(sim_core::dsl::activate(&mut g, P0, mite, i).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(walker).on_bf && g.perm(colossus).on_bf && !g.perm(ring).on_bf);
}

#[test]
fn a_removal_whose_condition_nothing_says_aims_at_nothing() {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    for name in ["Power Word Kill", "Divine Verdict", "Rending Vines"] {
        let d = g.db.get(card(&g, name));
        assert!(!d.tags.has(sim_core::tag::Tag::Rem), "{name}");
    }
}

#[test]
fn cut_down_takes_total_power_and_toughness_five_or_less_and_skyclave_no_token() {
    let mut g = game();
    let elf = perm(&mut g, P1, "Llanowar Elves");
    let angel = perm(&mut g, P1, "Serra Angel");
    let (ai, person) = aims(&g, "Cut Down", "destroy", "c");
    for tg in [&ai, &person] {
        assert!(tg.contains(&elf) && !tg.contains(&angel), "{tg:?}");
    }
    let t = token(&mut g, P1, 1);
    let (ai, person) = aims(&g, "Skyclave Apparition", "exile", "nl");
    for tg in [&ai, &person] {
        assert!(tg.contains(&elf) && !tg.contains(&t), "{tg:?}");
    }
}

#[test]
fn march_exiles_up_to_the_x_paid() {
    let mut g = game();
    let ring = perm(&mut g, P1, "Sol Ring");
    let angel = perm(&mut g, P1, "Serra Angel"); // mana value 5
    let c = card(&g, "March of Otherworldly Light");
    lands(&mut g, P0, "Plains", 5, false);
    let tg = sim_core::engine::removal::legal_targets(&g, P0, "exile", "ace", false, Some(c));
    assert!(tg.contains(&ring) && !tg.contains(&angel), "X is at most 4 with five Plains: {tg:?}");
    lands(&mut g, P0, "Plains", 1, false);
    hand(&mut g, P0, &["March of Otherworldly Light"]);
    assert!(sim_core::ai::brain::cast_removal(&mut g, P0, c, &[angel], 0, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(angel).on_bf && g.perm(ring).on_bf);
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "X = 5 and {{W}}");
}

#[test]
fn a_person_picks_marchs_x_and_exiles_an_artifact() {
    let mut g = game();
    let ring = perm(&mut g, P1, "Sol Ring");
    let h = std::sync::Arc::new(sim_core::human::script::ScriptHuman::from_fn(|r: &sim_core::control::Request| {
        if r.kind == "priority" {
            return sim_core::control::Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.prompt.contains("choose X") {
            return sim_core::control::Answer::Pick(r.choices.len() - 1);
        }
        sim_core::control::Answer::Pick(0)
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    let c = hand(&mut g, P0, &["March of Otherworldly Light"])[0];
    g.player_mut(P0).pool.add('W', 3);
    assert_eq!(sim_core::human::human::cast(&mut g, P0, c, "hand").unwrap(), None);
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(ring).on_bf, "{:?}", h.asked());
}

// ---- what a player can sacrifice (O4), and who takes a tapped artifact (O7)

#[test]
fn phyrexian_obliterator_takes_counted_tokens_and_lands() {
    let mut g = game();
    let ob = perm(&mut g, P0, "Phyrexian Obliterator");
    let atk = perm(&mut g, P1, "Llanowar Elves"); // power 1: one permanent
    let angel = perm(&mut g, P0, "Serra Angel");
    let f = g.registry.get(card(&g, "Phyrexian Obliterator")).unwrap().blocks.unwrap();
    let block = |g: &mut Game| {
        let mut assign = vec![(atk, ob)];
        f(g, ob, P1, &[atk], P0, &mut assign).unwrap();
        stack::settle_stack(g).unwrap();
    };
    g.player_mut(P1).tokens.put("Treasure", 1);
    block(&mut g);
    assert_eq!((g.player(P1).tokens_there().treasures, g.perm(atk).on_bf), (0, true));
    let mut h = game();
    let ob = perm(&mut h, P0, "Phyrexian Obliterator");
    let atk = perm(&mut h, P1, "Serra Angel"); // power 4: the Angel and three lands
    lands(&mut h, P1, "Swamp", 3, false);
    let mut assign = vec![(atk, ob)];
    f(&mut h, ob, P1, &[atk], P0, &mut assign).unwrap();
    assert!(h.player(P1).lands.is_empty() && !h.perm(atk).on_bf);
    assert!(g.perm(angel).on_bf);
}

#[test]
fn two_treasure_nabbers_resolve_in_turn_order() {
    for (active, takes) in [(P1, P2), (P0, P0), (P2, P2)] {
        let mut g = game();
        perm(&mut g, P0, "Treasure Nabber");
        perm(&mut g, P2, "Treasure Nabber");
        let ring = perm(&mut g, P1, "Sol Ring");
        g.active = Some(active);
        sim_core::engine::mana::pay(&mut g, P1, 2, "", false).unwrap();
        stack::settle_stack(&mut g).unwrap();
        // the triggers go on the stack in turn order from the active player, so the first of them resolves last and
        // keeps the Ring
        assert_eq!(g.perm(ring).owner, takes, "active {active:?}");
    }
}

#[test]
fn tezzerets_ultimate_animates_artifact_lands() {
    let mut g = game();
    let t = perm(&mut g, P0, "Tezzeret the Seeker");
    g.perm_mut(t).loyalty = Some(6);
    let seat = lands(&mut g, P0, "Seat of the Synod", 1, false)[0];
    (sim_core::impls::rules::TEZZ_ULT.eff)(&mut g, P0, t).unwrap();
    let c: Vec<PermId> = g.creature_field(P0).copied().filter(|&m| g.is_creature(m)).collect();
    assert_eq!(c.len(), 1, "the Seat is a creature");
    assert!(values::is_artifact_perm(&g, c[0]) && c[0] != seat);
    assert_eq!((values::epow(&g, c[0]), values::etgh(&g, c[0])), (5, 5));
}
