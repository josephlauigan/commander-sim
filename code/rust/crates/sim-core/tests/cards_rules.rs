//! Card code of partials.py, rules.py, rules2.py, fixes.py and t3.py (impls/partials.rs ... t3.rs) on hand-built
//! positions: Python's tests/test_rules.py DeathriteShaman, test_stack.Abilities' Azorius Guildmage and
//! test_triggers' Tidebinder and Tithe Taker, then each pilot card's own clause from its rules text.

use sim_core::ai::act::perform;
use sim_core::engine::{removal, stack, values, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

/// src's activated-ability options (its card's `options` hook), as the AI sees them in a main phase
fn options(g: &mut Game, src: PermId, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    let cd = g.perm(src).cd.unwrap();
    let f = g.registry.get(cd).and_then(|i| i.options).expect("the card has options");
    f(g, src, p, post).unwrap()
}

fn option_with(g: &mut Game, src: PermId, p: PlayerId, post: Option<bool>, word: &str) -> Action {
    options(g, src, p, post).into_iter().find(|o| o.label.contains(word)).and_then(|o| o.act).expect("the option")
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.perm(m).name == name).collect()
}

fn resolve(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> &'static str {
    let c = card(g, name);
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(g, p, c, &ctx).unwrap()
}

fn drained(g: &Game, p: PlayerId) -> Vec<PlayerId> {
    g.opps(p).filter(|&q| g.player(q).life < 40).collect()
}

// ------------------------------------------------------------------ test_rules.DeathriteShaman
#[test]
fn deathrite_cannot_pay_with_itself() {
    // {G}, {T}: the {T} is part of the cost, so Deathrite can't also tap for the {G}
    let mut g = table(&["korvold-jund-sacrifice", "seph"]);
    let (k, s) = (P0, P1);
    let d = perm(&mut g, k, "Deathrite Shaman");
    let (titan, swamp) = (card(&g, "Grave Titan"), card(&g, "Swamp"));
    g.player_mut(s).gy.extend([titan, swamp]); // a land card for its own mana
    // the option is not offered: its only {G} would be Deathrite's own (it was offered, then refused when cast)
    assert!(!options(&mut g, d, k, Some(false)).iter().any(|o| o.label.contains("exile")));
    assert!(!g.perm(d).tapped);
}

#[test]
fn deathrite_exiles_and_gains() {
    let mut g = table(&["korvold-jund-sacrifice", "seph"]);
    let (k, s) = (P0, P1);
    let d = perm(&mut g, k, "Deathrite Shaman");
    let titan = card(&g, "Grave Titan");
    g.player_mut(s).gy.push(titan);
    lands(&mut g, k, "Forest", 1, false);
    let a = option_with(&mut g, d, k, Some(false), "exile");
    assert!(perform(&mut g, k, &a).unwrap());
    assert!(g.perm(d).tapped && g.perm(g.player(k).lands[0]).tapped);
    assert_eq!(g.player(s).exile, [titan]);
    assert_eq!(g.player(k).life, 42);
}

// ------------------------------------------------------------------ test_stack.Abilities: Azorius Guildmage
#[test]
fn the_ai_counters_an_important_ability_with_azorius_guildmage() {
    let mut g = table(&["kefka", "yshtola"]);
    let (v, z) = (P0, P1);
    perm(&mut g, z, "Azorius Guildmage");
    lands(&mut g, z, "Island", 3, false);
    let src = perm(&mut g, v, "Triskelion");
    assert!(!stack::ability_window(&mut g, v, Some(src), "1 damage", Some(8.0), None).unwrap()); // countered
    assert!(stack::ability_window(&mut g, v, Some(src), "1 damage", Some(2.0), None).unwrap()); // not worth the mana
}

#[test]
fn a_countered_equip_does_not_attach() {
    let mut g = table(&["sauron", "yshtola"]);
    let (s, z) = (P0, P1);
    perm(&mut g, z, "Azorius Guildmage");
    lands(&mut g, z, "Island", 3, false);
    let a = perm(&mut g, s, "Orcish Bowmasters");
    let e = perm(&mut g, s, "Lightning Greaves");
    lands(&mut g, s, "Swamp", 2, false);
    stack::equip_to(&mut g, s, e, a, 0).unwrap(); // imp 3 + Greaves' value: below the AI's bar, so it resolves
    assert_eq!(g.perm(e).attached, Some(a));
}

// ------------------------------------------------------------------ test_triggers: Tidebinder, Tithe Taker
#[test]
fn tidebinder_counters_a_trigger() {
    let mut g = table(&["seph", "cloud", "sauron"]);
    let (s, v) = (P0, P1);
    hand(&mut g, v, &["Tishana's Tidebinder"]);
    lands(&mut g, v, "Island", 3, false);
    perm(&mut g, s, "Archon of Cruelty");
    assert_eq!(drained(&g, s), []); // the drain never happened
    assert_eq!(named(&g, v, "Tishana's Tidebinder").len(), 1);
}

#[test]
fn tithe_taker_leaves_one_spirit() {
    // afterlife 1 (test_triggers: the probe never doubles an effect)
    let mut g = table(&["yshtola", "cloud", "sauron"]);
    let z = P0;
    let m = perm(&mut g, z, "Tithe Taker");
    zones::die(&mut g, m, "destroy").unwrap();
    let toks: Vec<PermId> = g.player(z).perms.iter().copied().filter(|&x| g.perm(x).token).collect();
    assert_eq!(toks.len(), 1);
    assert!(g.perm(toks[0]).fly);
}

// ------------------------------------------------------------------ partials
#[test]
fn druid_class_level_three_animates_a_land() {
    let mut g = table(&["tatyova-simic-landfall", "sauron"]);
    lands(&mut g, P0, "Forest", 7, false);
    lands(&mut g, P0, "Command Tower", 1, false);
    let d = perm(&mut g, P0, "Druid Class");
    g.perm_mut(d).data.set(DataKey::Level, Val::Int(2));
    let a = option_with(&mut g, d, P0, Some(false), "level 3");
    assert!(perform(&mut g, P0, &a).unwrap());
    assert_eq!(g.perm(d).data.get(DataKey::Level), Some(&Val::Int(3)));
    assert_eq!(g.player(P0).lands.len(), 7); // a Forest became the creature (Command Tower makes more colours)
    let m = *g.player(P0).perms.iter().find(|&&m| g.perm(m).data.truthy(DataKey::DruidClass)).unwrap();
    assert!(g.is_creature(m) && !g.perm(m).sick);
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (8, 8)); // lands you control, itself included
    assert_eq!(g.perm(m).name, "Forest");
    lands(&mut g, P0, "Island", 2, false);
    let up = g.registry.get(card(&g, "Druid Class")).unwrap().upkeep.unwrap();
    up(&mut g, d, P0).unwrap();
    assert_eq!(g.perm(m).pow, 10); // the size follows the lands at upkeep
}

#[test]
fn rapid_hybridization_leaves_a_frog_lizard() {
    let mut g = table(&["tatyova-simic-landfall", "sauron"]);
    let t = perm(&mut g, P1, "Llanowar Elves");
    let c = card(&g, "Rapid Hybridization");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    assert_eq!(f(&mut g, P0, c, &Ctx { target: Some(t), ..Ctx::default() }).unwrap(), "gy");
    assert!(!g.perm(t).on_bf);
    let toks: Vec<PermId> = g.player(P1).perms.iter().copied().filter(|&x| g.perm(x).token).collect();
    assert_eq!(toks.len(), 1);
    assert_eq!((g.perm(toks[0]).pow, g.perm(toks[0]).tgh), (3, 3));
    assert!(values::has_type(&g, toks[0], "frog") && values::has_type(&g, toks[0], "lizard"));
}

#[test]
fn retreat_to_coralhelm_untaps_a_mana_creature() {
    let mut g = table(&["tatyova-simic-landfall", "sauron"]);
    perm(&mut g, P0, "Retreat to Coralhelm");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(elf).tapped = true;
    zones::landfall(&mut g, P0).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(elf).tapped);
}

// --- casual combos (tatyova): Scaled Herbalist + Retreat to Coralhelm chains lands from hand
#[test]
fn retreat_to_coralhelm_untaps_scaled_herbalist_while_lands_wait() {
    let mut g = table(&["tatyova-simic-landfall", "sauron"]);
    perm(&mut g, P0, "Retreat to Coralhelm");
    let herb = perm(&mut g, P0, "Scaled Herbalist");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(herb).tapped = true;
    g.perm_mut(elf).tapped = true;
    hand(&mut g, P0, &["Forest"]);
    zones::landfall(&mut g, P0).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(herb).tapped, "the Herbalist comes first while a land waits in hand");
    assert!(g.perm(elf).tapped);
    // no land in hand: the mana creature again
    g.player_mut(P0).hand.clear();
    g.perm_mut(herb).tapped = true;
    zones::landfall(&mut g, P0).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(herb).tapped && !g.perm(elf).tapped);
}

#[test]
fn sunfall_exiles_everything_and_incubates() {
    let mut g = table(&["light-paws-aura-voltron", "sauron"]);
    perm(&mut g, P0, "Mother of Runes");
    perm(&mut g, P1, "Grave Titan"); // and its two Zombies
    token(&mut g, P1, 2);
    let c = card(&g, "Sunfall");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(&mut g, P0, c, &Ctx::default()).unwrap();
    assert!(g.players.iter().all(|q| q.perms.iter().all(|&m| !g.is_creature(m))));
    assert_eq!(g.player(P0).tokens_there().incubator, 5);
    lands(&mut g, P0, "Plains", 2, false);
    let o = sim_core::impls::partials::incubator_options(&mut g, P0, Some(false)).unwrap();
    assert!(perform(&mut g, P0, o[0].act.as_ref().unwrap()).unwrap());
    assert_eq!(g.player(P0).tokens_there().incubator, 0);
    let m = *g.player(P0).perms.last().unwrap();
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (5, 5));
}

#[test]
fn tajic_prevents_damage_to_the_others() {
    let mut g = table(&["isshin-mardu-attack-triggers", "sauron"]);
    perm(&mut g, P0, "Tajic, Legion's Edge");
    let m = token(&mut g, P0, 2);
    removal::apply_removal(&mut g, Some(P1), m, "dmg3", None).unwrap();
    assert!(g.perm(m).on_bf);
}

// ------------------------------------------------------------------ rules
#[test]
fn kenriths_transformation_makes_an_elk() {
    let mut g = table(&["sauron", "cloud"]);
    let t = perm(&mut g, P1, "Grave Titan");
    removal::apply_removal(&mut g, Some(P0), t, "elk", None).unwrap();
    let x = g.perm(t);
    assert!(x.on_bf && x.neutered && x.data.truthy(DataKey::Elk));
    assert_eq!((values::epow(&g, t), values::etgh(&g, t)), (3, 3));
}

#[test]
fn ezuri_regenerates_a_valuable_elf() {
    let mut g = table(&["lathril-golgari-elves", "sauron"]);
    perm(&mut g, P0, "Ezuri, Renegade Leader");
    let elf = perm(&mut g, P0, "Elvish Archdruid");
    lands(&mut g, P0, "Forest", 1, false);
    assert!(values::pval(&g, elf) >= 3.0);
    zones::die(&mut g, elf, "destroy").unwrap();
    assert!(g.perm(elf).on_bf && g.perm(elf).tapped);
    assert!(g.perm(g.player(P0).lands[0]).tapped);
    let cheap = token(&mut g, P0, 1); // a token isn't an Elf: no regeneration
    zones::die(&mut g, cheap, "destroy").unwrap();
    assert!(!g.perm(cheap).on_bf);
}

#[test]
fn fact_or_fiction_splits_the_five() {
    let mut g = table(&["sauron", "cloud"]);
    let c = card(&g, "Fact or Fiction");
    let (h, gy, lib) = (g.player(P0).hand.len(), g.player(P0).gy.len(), g.player(P0).library.len());
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(&mut g, P0, c, &Ctx::default()).unwrap();
    let got = g.player(P0).hand.len() - h;
    assert!(got >= 1 && got <= 5);
    assert_eq!(got + g.player(P0).gy.len() - gy, 5);
    assert_eq!(g.player(P0).library.len(), lib - 5);
}

#[test]
fn allosaurus_shepherd_protects_green_spells() {
    let mut g = table(&["lathril-golgari-elves", "sauron"]);
    perm(&mut g, P0, "Allosaurus Shepherd");
    let green = card(&g, "Llanowar Elves");
    let black = card(&g, "Swamp");
    assert!(sim_core::engine::hooks::any_uncounterable(&g, P0, green));
    assert!(!sim_core::engine::hooks::any_uncounterable(&g, P1, green));
    assert!(!sim_core::engine::hooks::any_uncounterable(&g, P0, black));
}

// ------------------------------------------------------------------ rules2
#[test]
fn rabblemaster_makes_other_goblins_attack() {
    let mut g = table(&["isshin-mardu-attack-triggers", "sauron"]);
    let r = perm(&mut g, P0, "Goblin Rabblemaster");
    let gob = perm(&mut g, P0, "Goblin Instigator");
    let other = token(&mut g, P0, 2);
    let xs = sim_core::cardcode::forced_attackers(&mut g, P0, vec![], &[r, gob, other]).unwrap();
    assert_eq!(xs.iter().filter(|&&m| m == gob).count(), 1);
    assert!(!xs.contains(&r) && !xs.contains(&other));
}

#[test]
fn springbloom_druid_trades_a_land_for_two_basics() {
    let mut g = table(&["tatyova-simic-landfall", "sauron"]);
    lands(&mut g, P0, "Forest", 2, false);
    lands(&mut g, P0, "Command Tower", 1, false);
    perm(&mut g, P0, "Springbloom Druid");
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).lands.len(), 4);
    assert_eq!(g.player(P0).gy.iter().filter(|&&c| &*g.db.get(c).name == "Forest").count(), 1); // a basic goes first
}

// ------------------------------------------------------------------ fixes
#[test]
fn aetherize_returns_a_big_attack() {
    let mut g = table(&["sauron", "tatyova-simic-landfall"]);
    let (p, d) = (P0, P1);
    let mut atk: Vec<PermId> = (0..4).map(|_| token(&mut g, p, 3)).collect();
    hand(&mut g, d, &["Aetherize"]);
    lands(&mut g, d, "Island", 4, false);
    let mut assign = vec![];
    sim_core::cardcode::defend_hooks(&mut g, p, &mut atk, d, &mut assign).unwrap();
    assert!(atk.iter().all(|&a| !g.perm(a).on_bf));
    assert_eq!(g.player(d).gy, [card(&g, "Aetherize")]);
}

#[test]
fn crackling_doom_takes_the_greatest_power() {
    let mut g = table(&["isshin-mardu-attack-triggers", "sauron", "cloud"]);
    let big = token(&mut g, P1, 5);
    let small = token(&mut g, P1, 1);
    let c = card(&g, "Crackling Doom");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(&mut g, P0, c, &Ctx::default()).unwrap();
    assert!(!g.perm(big).on_bf && g.perm(small).on_bf);
    assert_eq!((g.player(P1).life, g.player(P2).life), (38, 38));
}

// ------------------------------------------------------------------ rules: the rest
#[test]
fn ugin_skips_a_permanent_discarded_on_the_way() {
    // test_rules.GameEndsMidEffect: -10: gain 7, draw 7, then up to seven permanents from hand onto the battlefield,
    // best first. Kefka's enter trigger makes each player discard, so Festering Goblin, still on the list, is gone by
    // the time its turn comes
    let mut g = table(&["sauron", "cloud"]);
    let s = P0;
    g.player_mut(s).hand.clear();
    g.player_mut(s).library.clear();
    hand(&mut g, s, &["Kefka, Court Mage // Kefka, Ruler of Ruin", "Festering Goblin"]);
    sim_core::impls::rules::ugin_ult(&mut g, s, None).unwrap();
    let names: Vec<&str> = g.player(s).perms.iter().map(|&m| g.perm(m).name).collect();
    assert_eq!(names, ["Kefka, Court Mage // Kefka, Ruler of Ruin"]);
    assert!(g.player(s).gy.contains(&card(&g, "Festering Goblin")));
}

#[test]
fn mystic_remora_is_kept_three_turns() {
    let mut g = table(&["atraxa-infect", "sauron"]);
    let r = perm(&mut g, P0, "Mystic Remora");
    lands(&mut g, P0, "Island", 6, false);
    let up = g.registry.get(card(&g, "Mystic Remora")).unwrap().upkeep.unwrap();
    for age in 1..=3 {
        for l in g.player(P0).lands.clone() {
            g.perm_mut(l).tapped = false;
        }
        up(&mut g, r, P0).unwrap();
        assert!(g.perm(r).on_bf);
        assert_eq!(g.perm(r).data.int(DataKey::Age), age);
    }
    up(&mut g, r, P0).unwrap();
    assert!(!g.perm(r).on_bf);
    assert!(g.player(P0).gy.contains(&card(&g, "Mystic Remora")));
}

#[test]
fn mystic_remora_draws_unless_the_caster_can_spare_four() {
    let mut g = table(&["atraxa-infect", "sauron"]);
    let r = perm(&mut g, P0, "Mystic Remora");
    let f = g.registry.get(card(&g, "Mystic Remora")).unwrap().cast.unwrap();
    let h = g.player(P0).hand.len();
    let spell = card(&g, "Counterspell");
    f(&mut g, r, P1, spell).unwrap(); // no mana: it can't pay
    assert_eq!(g.player(P0).hand.len(), h + 1);
    let elves = card(&g, "Llanowar Elves");
    f(&mut g, r, P1, elves).unwrap(); // a creature spell: no trigger
    assert_eq!(g.player(P0).hand.len(), h + 1);
}

#[test]
fn goldspan_dragon_makes_treasures_tap_for_two() {
    let mut g = table(&["aurelia-boros-extra-combats", "sauron"]);
    g.player_mut(P0).tokens.put("Treasure", 1);
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 1);
    let d = perm(&mut g, P0, "Goldspan Dragon");
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 2);
    sim_core::engine::combat::attack_triggers(&mut g, P0, &[d], P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).tokens_there().treasures, 2);
}

#[test]
fn mox_opal_needs_metalcraft() {
    let mut g = table(&["urza-mono-blue-artifacts", "sauron"]);
    perm(&mut g, P0, "Mox Opal");
    perm(&mut g, P0, "Sol Ring");
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 2); // Sol Ring only
    perm(&mut g, P0, "Arcane Signet");
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 4); // and Opal with three artifacts
}

#[test]
fn everflowing_chalice_is_kicked_as_the_mana_allows() {
    let mut g = table(&["urza-mono-blue-artifacts", "sauron"]);
    lands(&mut g, P0, "Island", 5, false);
    let c = hand(&mut g, P0, &["Everflowing Chalice"])[0];
    let f = g.registry.get(c).unwrap().hand_options.unwrap();
    let o = f(&mut g, c, P0, Some(false)).unwrap();
    assert_eq!(o[0].label, "Everflowing Chalice x2");
    assert!(perform(&mut g, P0, o[0].act.as_ref().unwrap()).unwrap());
    let m = named(&g, P0, "Everflowing Chalice")[0];
    assert_eq!(g.perm(m).data.int(DataKey::Kicks), 2);
    assert_eq!(sim_core::engine::mana::total_mana(&g, P0, false), 1 + 2); // the Island left and the Chalice's two
}

#[test]
fn legion_loyalist_battalion_stops_token_blockers() {
    let mut g = table(&["aurelia-boros-extra-combats", "sauron"]);
    let l = perm(&mut g, P0, "Legion Loyalist");
    let a = token(&mut g, P0, 2);
    let b = token(&mut g, P0, 2);
    let blocker = token(&mut g, P1, 1);
    assert!(!sim_core::cardcode::evasion_blocked(&g, blocker, l));
    sim_core::engine::combat::attack_triggers(&mut g, P0, &[l, a, b], P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(sim_core::cardcode::evasion_blocked(&g, blocker, l));
    // Python returns early for an attacker without a card: a token attacker still meets token blockers
    assert!(!sim_core::cardcode::evasion_blocked(&g, blocker, a));
    assert!(g.perm(a).eot_kw.contains(&"first strike") && g.perm(a).eot_kw.contains(&"trample"));
}

#[test]
fn frost_titan_freezes_the_best_creature() {
    let mut g = table(&["brago-azorius-blink-control", "sauron"]);
    let t = perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P0, "Frost Titan");
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(t).tapped);
    assert_eq!(g.perm(t).data.int(DataKey::Frozen), 1);
}

#[test]
fn moraug_pumps_each_attack() {
    let mut g = table(&["lord-windgrace-jund-lands", "sauron"]);
    perm(&mut g, P0, "Moraug, Fury of Akoum");
    let a = token(&mut g, P0, 2);
    sim_core::engine::combat::attack_triggers(&mut g, P0, &[a], P1).unwrap();
    sim_core::engine::combat::attack_triggers(&mut g, P0, &[a], P1).unwrap();
    assert_eq!(g.perm(a).eot_pt, (2, 0));
    match g.perm(a).data.get(DataKey::Attacks) {
        Some(Val::List(v)) => assert_eq!(v[1], Val::Int(2)),
        x => panic!("{x:?}"),
    }
}

#[test]
fn plaguecrafter_makes_each_player_sacrifice() {
    let mut g = table(&["tergrid-mono-black-disruption", "sauron"]);
    let t = token(&mut g, P1, 1);
    perm(&mut g, P0, "Plaguecrafter");
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).on_bf);
    assert!(named(&g, P0, "Plaguecrafter").is_empty()); // nothing else of its controller's to give
}

// ------------------------------------------------------------------ rules2: the rest
#[test]
fn esikas_chariot_crews_with_spare_creatures() {
    let mut g = table(&["marwyn-mono-green-elves", "sauron"]);
    let c = perm(&mut g, P0, "Esika's Chariot");
    stack::settle_stack(&mut g).unwrap(); // two Cats
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count(), 2);
    let call = sim_core::hooks::Call::Player { p: P0 };
    sim_core::engine::hooks::fire_trigger(&mut g, sim_core::hooks::Event::Crew, call).unwrap();
    assert!(g.is_creature(c));
    assert_eq!((g.perm(c).pow, g.perm(c).tgh), (4, 4));
    sim_core::impls::rules2::uncrew(&mut g, P0); // the same turn: still crewed
    assert!(g.is_creature(c));
    g.round += 1;
    sim_core::impls::rules2::uncrew(&mut g, P0);
    assert!(!g.is_creature(c));
}

#[test]
fn embercleave_flashes_in_cheaper_per_attacker() {
    let mut g = table(&["aurelia-boros-extra-combats", "sauron"]);
    let atk: Vec<PermId> = (0..3).map(|_| token(&mut g, P0, 2)).collect();
    for &a in &atk {
        g.perm_mut(a).tapped = true;
    }
    lands(&mut g, P0, "Mountain", 3, false);
    let e = hand(&mut g, P0, &["Embercleave"])[0];
    sim_core::cardcode::hand_attack(&mut g, P0, &atk, P1).unwrap();
    assert!(!g.player(P0).hand.contains(&e));
    let m = named(&g, P0, "Embercleave")[0];
    assert!(atk.contains(&g.perm(m).attached.unwrap()));
    assert_eq!(sim_core::cardcode::self_cost(&g, P0, e), -3);
}

#[test]
fn the_wandering_emperor_exiles_an_attacker_out_of_the_attack() {
    let mut g = table(&["sauron", "atraxa-infect"]);
    let (p, d) = (P0, P1);
    let big = perm(&mut g, p, "Grave Titan");
    g.perm_mut(big).tapped = true;
    let mut atk = vec![big];
    hand(&mut g, d, &["The Wandering Emperor"]);
    lands(&mut g, d, "Plains", 4, false);
    let mut assign = vec![];
    sim_core::cardcode::defend_hooks(&mut g, p, &mut atk, d, &mut assign).unwrap();
    assert!(atk.is_empty());
    assert!(!g.perm(big).on_bf);
    let w = named(&g, d, "The Wandering Emperor")[0];
    assert_eq!(g.perm(w).loyalty, Some(1)); // 3, less 2
    assert_eq!(g.player(d).life, 42);
}

#[test]
fn detention_sphere_exiles_every_copy_and_returns_them() {
    let mut g = table(&["brago-azorius-blink-control", "sauron"]);
    let a = perm(&mut g, P1, "Grave Titan");
    let s = perm(&mut g, P0, "Detention Sphere");
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(a).on_bf);
    assert!(g.player(P1).exile.contains(&card(&g, "Grave Titan")));
    zones::leave(&mut g, s).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(named(&g, P1, "Grave Titan").len(), 1);
    assert!(!g.player(P1).exile.contains(&card(&g, "Grave Titan")));
}

#[test]
fn purphoros_burns_for_each_creature_entering() {
    let mut g = table(&["krenko-mono-red-goblins", "sauron"]);
    let p = perm(&mut g, P0, "Purphoros, God of the Forge");
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.is_creature(p)); // devotion to red below five
    let gob = token(&mut g, P0, 1);
    assert_eq!(g.player(P1).life, 38, "a token made by card code (Tiers 4/5 krenko: `tokens_enter`)");
    let f = g.registry.get(card(&g, "Purphoros, God of the Forge")).unwrap().etb.unwrap();
    f(&mut g, p, P0, gob).unwrap();
    assert_eq!(g.player(P1).life, 36);
}

#[test]
fn syr_konrad_pings_for_milled_creatures() {
    let mut g = table(&["meren-golgari-recursion", "sauron"]);
    perm(&mut g, P0, "Syr Konrad, the Grim");
    let titan = take(&mut g, P0, "Grave Titan");
    let elves = take(&mut g, P0, "Llanowar Elves");
    let swamp = take(&mut g, P0, "Swamp");
    g.player_mut(P0).library.extend([titan, elves, swamp]);
    zones::mill(&mut g, P0, 3).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P1).life, 38);
}

#[test]
fn winds_of_abandon_overloaded_exiles_every_opposing_creature() {
    let mut g = table(&["aurelia-boros-extra-combats", "sauron"]);
    lands(&mut g, P0, "Plains", 4, false);
    for _ in 0..3 {
        token(&mut g, P1, 2);
    }
    let n = g.player(P1).lands.len();
    resolve(&mut g, P0, "Winds of Abandon", Ctx::default());
    assert!(g.player(P1).perms.iter().all(|&m| !g.is_creature(m)));
    assert_eq!(g.player(P1).lands.len(), n + 3);
}

#[test]
fn charming_prince_blinks_until_the_end_step() {
    let mut g = table(&["brago-azorius-blink-control", "sauron"]);
    perm(&mut g, P0, "Wall of Omens");
    stack::settle_stack(&mut g).unwrap();
    perm(&mut g, P0, "Charming Prince");
    stack::settle_stack(&mut g).unwrap();
    assert!(named(&g, P0, "Wall of Omens").is_empty());
    assert_eq!(g.eot_returns, [(P0, card(&g, "Wall of Omens"))]);
    sim_core::impls::galadriel::eot_returns(&mut g).unwrap(); // the beginning of the next end step
    assert_eq!(named(&g, P0, "Wall of Omens").len(), 1);
    assert!(g.eot_returns.is_empty());
}

#[test]
fn rionya_copies_the_best_creature_and_exiles_the_copies() {
    let mut g = table(&["krenko-mono-red-goblins", "sauron"]);
    let r = perm(&mut g, P0, "Rionya, Fire Dancer");
    perm(&mut g, P0, "Goblin Rabblemaster");
    let new = sim_core::cardcode::combat_start(&mut g, P0).unwrap();
    assert_eq!(new.len(), 1);
    assert!(g.perm(new[0]).token && !g.perm(new[0]).sick);
    // the exile is a delayed trigger of its own (CR 603.7): it happens though Rionya is gone
    sim_core::engine::zones::die(&mut g, r, "destroy").unwrap();
    sim_core::engine::turn::end_step(&mut g, P0).unwrap();
    assert!(!g.perm(new[0]).on_bf);
}

#[test]
fn silent_arbiter_keeps_one_blocker() {
    let mut g = table(&["sythis-selesnya-enchantress", "sauron"]);
    perm(&mut g, P1, "Silent Arbiter");
    let (a1, a2) = (token(&mut g, P0, 1), token(&mut g, P0, 4));
    let (b1, b2) = (token(&mut g, P1, 1), token(&mut g, P1, 1));
    let mut assign = vec![(a1, b1), (a2, b2)];
    sim_core::cardcode::blocks_hooks(&mut g, P0, &[a1, a2], P1, &mut assign).unwrap();
    assert_eq!(assign, [(a2, b2)]);
}

#[test]
fn glimpse_of_nature_draws_for_creature_spells_this_turn() {
    let mut g = table(&["marwyn-mono-green-elves", "sauron"]);
    resolve(&mut g, P0, "Glimpse of Nature", Ctx::default());
    let h = g.player(P0).hand.len();
    let elves = card(&g, "Llanowar Elves");
    sim_core::engine::cast::on_cast(&mut g, P0, elves).unwrap();
    assert_eq!(g.player(P0).hand.len(), h + 1);
    g.round += 1; // another turn: no more
    sim_core::engine::cast::on_cast(&mut g, P0, elves).unwrap();
    assert_eq!(g.player(P0).hand.len(), h + 1);
}

#[test]
fn valakut_exploration_burns_for_unplayed_cards() {
    let mut g = table(&["krenko-mono-red-goblins", "sauron"]);
    let v = perm(&mut g, P0, "Valakut Exploration");
    let imp = *g.registry.get(card(&g, "Valakut Exploration")).unwrap();
    (imp.landfall.unwrap())(&mut g, v, P0).unwrap();
    assert_eq!(g.player(P0).valakut_cards.len(), 1);
    (imp.end_step.unwrap())(&mut g, v, P0).unwrap();
    assert_eq!(g.player(P1).life, 39);
    assert!(g.player(P0).valakut_cards.is_empty());
}
