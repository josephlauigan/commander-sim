//! Adversarial tests for the eighth round on copies and lost abilities (written by a reviewer, not the author).
//!
//! The tests that run hold on b1ca41441. Each ignored test shows an open defect: it fails, and its reason says whether
//! the defect is new in this round or older.

use sim_core::cardcode::transform_away;
use sim_core::cards::{Colors, Types};
use sim_core::engine::{chars, combat, mana, removal, stack, values, zones};
use sim_core::human::{Target, legal};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::common::exiled_with;
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::sym::intern;
use sim_core::tag::Tag;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// Oko's +1
fn oko(g: &mut Game, m: PermId) {
    transform_away(g, m, intern("elk")).unwrap();
}

/// the same kind of effect from an Aura on m
fn aura(g: &mut Game, m: PermId, name: &str, kind: &str) {
    let p = if g.perm(m).owner == P0 { P1 } else { P0 };
    let a = perm(g, p, name);
    g.perm_mut(a).attached = Some(m);
    g.auras.push(a);
    let prev = g.rem_src.replace(a);
    transform_away(g, m, intern(kind)).unwrap();
    g.rem_src = prev;
}

fn resolve(g: &mut Game, p: PlayerId, name: &str) {
    let c = card(g, name);
    sim_core::engine::cast::resolve(g, p, c, &Ctx::default(), "hand").unwrap();
    stack::settle_stack(g).unwrap();
}

fn lives(g: &Game) -> i32 {
    g.players.iter().map(|p| p.life).sum()
}

/// what P0's removal spell c may be aimed at: (the AI, a person)
fn aims(g: &Game, c: CardId) -> (Vec<PermId>, Vec<PermId>) {
    let d = g.db.get(c).clone();
    let kind = d.tags.str(Tag::Rem).unwrap();
    let ai = removal::legal_targets(g, P0, kind, d.tags.str(Tag::Tgt).unwrap_or("c"), false, Some(c));
    let person = legal::spell_targets(g, P0, c)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|t| if let Target::Perm(m) = t { Some(m) } else { None })
        .collect();
    (ai, person)
}

/// a 2/2 artifact creature token with no card, as Thopters and Constructs are made
fn thopter(g: &mut Game, p: PlayerId) -> PermId {
    let t = token(g, p, 2);
    g.perm_mut(t).data.set(DataKey::Artifact, Val::Bool(true));
    t
}

/// P0's Phyrexian Obliterator is dealt damage by P1's attacker of power 1: P1 sacrifices one permanent
fn obliterate(g: &mut Game) {
    let ob = perm(g, P0, "Phyrexian Obliterator");
    let a = token(g, PlayerId(2), 1); // (another player's, so that it is not among the things to sacrifice)
    let f = g.registry.get(card(g, "Phyrexian Obliterator")).unwrap().blocks.unwrap();
    f(g, ob, P1, &[a], P0, &mut vec![(a, ob)]).unwrap();
    stack::settle_stack(g).unwrap();
}

// ---- 1. a wearer without abilities, and abilities that come back

fn animist_lands(neutered: bool) -> usize {
    let mut g = game();
    let a = perm(&mut g, P0, "Serra Angel");
    let s = perm(&mut g, P0, "Sword of the Animist");
    g.perm_mut(s).attached = Some(a);
    let sw = card(&g, "Swamp");
    g.player_mut(P0).library.push(sw);
    if neutered {
        oko(&mut g, a);
    }
    let n = g.player(P0).lands.len();
    combat::attack_triggers(&mut g, P0, &[a], P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    g.player(P0).lands.len() - n
}

#[test]
fn sword_of_the_animist_triggers_for_a_whole_attacker() {
    assert_eq!(animist_lands(false), 1);
}

/// the trigger is the Equipment's, not the attacker's
#[test]
#[ignore = "adv8: Sword of the Animist on an attacker without abilities, open (new in this round)"]
fn sword_of_the_animist_triggers_for_an_attacker_without_abilities() {
    assert_eq!(animist_lands(true), 1);
}

/// one ability that is already on the stack does not give the permanent its static abilities back (CR 113.7a: the
/// ability resolves by itself; the source is still without abilities)
#[test]
#[ignore = "adv8: statics come back while an ability of the source resolves, open (latent)"]
fn the_statics_stay_lost_while_an_ability_resolves() {
    let mut bad = vec![];
    let mut g = game();
    let w = perm(&mut g, P0, "Massacre Wurm");
    let elf = perm(&mut g, P1, "Llanowar Elves");
    oko(&mut g, w);
    let l = g.player(P1).life;
    stack::resolving(&mut g, w, |g| zones::die(g, elf, "destroy")).unwrap();
    stack::settle_stack(&mut g).unwrap();
    if g.player(P1).life != l {
        bad.push("Massacre Wurm drains");
    }
    let mut g = game();
    let k = perm(&mut g, P0, "Garland, Royal Kidnapper");
    let stolen = perm(&mut g, P0, "Serra Angel");
    g.perm_mut(stolen).orig = P1;
    oko(&mut g, k);
    assert_eq!(values::epow(&g, stolen), 4);
    if stack::resolving(&mut g, k, |g| values::epow(g, stolen)) != 4 {
        bad.push("Garland gives +2/+2");
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// enter triggers written as tags are on the stack when the abilities go: they still happen
#[test]
fn an_enter_trigger_on_the_stack_survives_the_loss() {
    for name in ["Massacre Wurm", "Mulldrifter", "Recruiter of the Guard"] {
        let [whole, lost] = [false, true].map(|lose| {
            let mut g = game();
            perm(&mut g, P1, "Llanowar Elves");
            let elf = card(&g, "Llanowar Elves");
            for _ in 0..3 {
                g.player_mut(P0).library.push(elf);
            }
            g.resolving = 1;
            let c = card(&g, name);
            sim_core::engine::cast::resolve(&mut g, P0, c, &Ctx::default(), "hand").unwrap();
            let m = *g.player(P0).perms.last().unwrap();
            if lose {
                oko(&mut g, m);
            }
            g.resolving = 0;
            stack::flush_if_idle(&mut g).unwrap();
            stack::settle_stack(&mut g).unwrap();
            (g.player(P0).hand.len(), g.player(P1).perms.len())
        });
        assert_eq!(whole, lost, "{name}");
    }
}

#[test]
#[ignore = "adv8: a person is offered Equip of an Equipment without abilities, open (older)"]
fn a_person_cannot_equip_with_an_equipment_without_abilities() {
    let mut bad = vec![];
    for name in ["Lightning Greaves", "Sword of the Animist", "Umezawa's Jitte"] {
        let mut g = game();
        perm(&mut g, P0, "Serra Angel");
        let s = perm(&mut g, P0, name);
        lands(&mut g, P0, "Swamp", 3, false);
        g.perm_mut(s).neutered = true;
        let l = sim_core::human::human::abilities_of(&mut g, P0, s).unwrap();
        if !l.is_empty() {
            bad.push((name, l[0].0.clone()));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "adv8: an Aura or Equipment without abilities still gives its bonus, open (older)"]
fn an_aura_without_abilities_gives_nothing() {
    let mut bad = vec![];
    for name in ["Ethereal Armor", "Rancor", "All That Glitters", "Mammoth Umbra"] {
        let mut g = game();
        let a = perm(&mut g, P0, "Serra Angel");
        let m = perm(&mut g, P0, name);
        g.perm_mut(m).attached = Some(a);
        if !g.auras.contains(&m) {
            g.auras.push(m);
        }
        g.perm_mut(m).neutered = true;
        g.bf_ver += 1;
        if (values::epow(&g, a), values::etgh(&g, a)) != (4, 4) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ---- 2. what a remade permanent is

#[test]
fn a_type_added_after_the_loss_is_there() {
    let mut g = game();
    let a = perm(&mut g, P1, "Serra Angel");
    oko(&mut g, a);
    assert!(!values::is_artifact_perm(&g, a));
    let now = g.turn_stamp();
    g.perm_mut(a).data.set(DataKey::Artifact, Val::Stamp(now)); // Liquimetal Coating
    assert!(values::is_artifact_perm(&g, a));
}

/// Kenrith's Transformation (creature only), then Oko's +1 (which keeps the types there are)
#[test]
#[ignore = "adv8: the second of two such effects forgets the first, open (new code, older gap)"]
fn oko_after_kenriths_transformation_brings_no_type_back() {
    let mut g = game();
    let w = perm(&mut g, P1, "Wurmcoil Engine");
    aura(&mut g, w, "Kenrith's Transformation", "elk");
    assert_eq!(chars::card_types(&g, w), Types::CREATURE);
    oko(&mut g, w);
    assert_eq!(chars::card_types(&g, w), Types::CREATURE);
}

/// Oko's +1 made it green; Darksteel Mutation and Reprobation set no colour
#[test]
#[ignore = "adv8: the second of two such effects forgets the first, open (new code, older gap)"]
fn darksteel_mutation_after_oko_leaves_it_green() {
    for (name, kind) in [("Darksteel Mutation", "mutate"), ("Reprobation", "coward")] {
        let mut g = game();
        let a = perm(&mut g, P1, "Sram, Senior Edificer");
        oko(&mut g, a);
        aura(&mut g, a, name, kind);
        assert_eq!(chars::colors(&g, a), Colors::from_letters("G"), "{name}");
    }
}

/// "Target artifact or creature loses all abilities and becomes a green Elk creature with base power and toughness 3/3"
#[test]
#[ignore = "adv8: Oko's +1 on a noncreature artifact makes no creature, open (older)"]
fn oko_makes_a_creature_of_an_artifact() {
    let mut g = game();
    let r = perm(&mut g, P1, "Sol Ring");
    oko(&mut g, r);
    assert!(g.is_creature(r));
    assert!(chars::card_types(&g, r).has(Types::CREATURE));
}

// ---- 3. sacrifices

fn devil_damage(what: impl Fn(&mut Game) -> zones::Sacrifice) -> i32 {
    let mut g = game();
    perm(&mut g, P0, "Mayhem Devil");
    let x = what(&mut g);
    let l = lives(&g);
    zones::sacrifice_one(&mut g, P1, x).unwrap();
    stack::settle_stack(&mut g).unwrap();
    l - lives(&g)
}

#[test]
fn each_counted_token_and_permanent_is_one_sacrifice() {
    for kind in ["Treasure", "Food", "Clue", "Blood", "Incubator"] {
        let n = devil_damage(|g| {
            let t = &mut g.player_mut(P1).tokens;
            if kind == "Incubator" {
                t.incubate(2)
            } else {
                t.make(kind, 2, false)
            }
            zones::Sacrifice::Token(kind)
        });
        assert_eq!(n, 1, "{kind}");
    }
    assert_eq!(devil_damage(|g| zones::Sacrifice::Perm(perm(g, P1, "Sol Ring"))), 1);
    assert_eq!(devil_damage(|g| zones::Sacrifice::Perm(lands(g, P1, "Dryad Arbor", 1, false)[0])), 1);
}

/// "Whenever a player sacrifices a permanent": a land is one
#[test]
#[ignore = "adv8: sacrifice_one of a land fires no sacrifice trigger, open (new in this round)"]
fn a_land_is_a_sacrifice_too() {
    assert_eq!(devil_damage(|g| zones::Sacrifice::Perm(lands(g, P1, "Swamp", 1, false)[0])), 1);
}

/// the same through a card: the only permanent of the attacker is a land
#[test]
#[ignore = "adv8: sacrifice_one of a land fires no sacrifice trigger, open (new in this round)"]
fn a_land_given_to_the_obliterator_is_a_sacrifice() {
    let mut g = game();
    perm(&mut g, P0, "Mayhem Devil");
    g.player_mut(P1).perms.clear();
    lands(&mut g, P1, "Swamp", 1, false);
    let l = lives(&g);
    obliterate(&mut g);
    assert!(g.player(P1).lands.is_empty());
    assert_eq!(l - lives(&g), 1);
}

/// "Alexios can't be sacrificed": it is not among the things to give, so the player gives up something else
#[test]
#[ignore = "adv8: sacrificeable lists what can't be sacrificed, so nothing is paid, open (older at its callers)"]
fn a_permanent_that_cannot_be_sacrificed_pays_nothing() {
    let mut g = game();
    g.player_mut(P1).perms.clear();
    let a = perm(&mut g, P1, "Alexios, Deimos of Kosmos");
    let w = perm(&mut g, P1, "Blightsteel Colossus");
    assert!(values::no_sac(&g, a) && values::pval(&g, a) < values::pval(&g, w));
    obliterate(&mut g);
    assert!(g.perm(a).on_bf);
    assert!(!g.perm(w).on_bf, "nothing was sacrificed");
}

// ---- 4. targets of removal

#[test]
fn a_removal_with_a_condition_sees_an_artifact_token() {
    for name in ["Abrade", "Putrefy", "March of Otherworldly Light"] {
        let mut g = game();
        let t = thopter(&mut g, P1);
        let (ai, person) = aims(&g, card(&g, name));
        assert!(ai.contains(&t) && person.contains(&t), "{name}");
    }
}

#[test]
#[ignore = "adv8: artifact removal cannot aim at an artifact token, open (new in this round)"]
fn artifact_removal_that_could_aim_at_a_thopter_still_can() {
    let mut bad = vec![];
    for name in ["Broken Bond", "Invoke the Divine", "Dismantling Wave"] {
        let mut g = game();
        let t = thopter(&mut g, P1);
        let (ai, person) = aims(&g, card(&g, name));
        if !(ai.contains(&t) && person.contains(&t)) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "adv8: artifact removal cannot aim at an artifact token, open (older)"]
fn artifact_removal_can_aim_at_a_thopter() {
    let mut bad = vec![];
    for name in ["Vandalblast", "Disenchant", "Return to Dust", "Nature's Claim"] {
        let mut g = game();
        let t = thopter(&mut g, P1);
        let (ai, person) = aims(&g, card(&g, name));
        if !(ai.contains(&t) && person.contains(&t)) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "adv8: \"target permanent\" cannot aim at a land, open (older)"]
fn a_removal_of_any_permanent_can_aim_at_a_land() {
    let mut bad = vec![];
    for name in ["Vindicate", "Beast Within", "Generous Gift", "Chaos Warp"] {
        let mut g = game();
        let l = lands(&mut g, P1, "Ancient Tomb", 1, false)[0];
        if !aims(&g, card(&g, name)).1.contains(&l) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "adv8: a person aims \"nonland permanent\" at Dryad Arbor, open (older)"]
fn a_nonland_removal_cannot_aim_at_dryad_arbor() {
    let mut bad = vec![];
    for name in ["Anguished Unmaking", "Cyclonic Rift", "Chain of Vapor"] {
        let mut g = game();
        let l = lands(&mut g, P1, "Dryad Arbor", 1, false)[0];
        let (ai, person) = aims(&g, card(&g, name));
        assert!(!ai.contains(&l), "{name}");
        if person.contains(&l) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// does the AI with ten lands cast `name` in its main phase, with `board` the only nonland permanent on the table?
fn ai_casts(name: &str, board: &str) -> bool {
    let mut g = table(&["molecule_man", "seph", "sauron"]);
    let sw = card(&g, "Swamp");
    for p in &mut g.players {
        p.hand.clear();
        p.lands.clear();
        p.perms.clear();
        p.library = vec![sw; 30];
    }
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        lands(&mut g, P0, l, 2, false);
    }
    let cmds: Vec<CardId> =
        g.db.iter().filter_map(|d| g.db.id(&d.name)).filter(|&c| g.player(P0).is_commander(c)).collect();
    for c in cmds {
        g.player_mut(P0).set_cmd_zone(c, false);
    }
    perm(&mut g, P1, board);
    let c = hand(&mut g, P0, &[name])[0];
    (g.active, g.round) = (Some(P0), 4);
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    !g.player(P0).hand.contains(&c)
}

#[test]
fn the_ai_casts_no_plain_removal_without_a_target_and_casts_it_with_one() {
    for (name, no, yes) in [
        ("Infernal Grasp", "Sol Ring", "Serra Angel"),
        ("Swords to Plowshares", "Sol Ring", "Serra Angel"),
        ("Vandalblast", "Serra Angel", "Wurmcoil Engine"),
    ] {
        assert!(!ai_casts(name, no), "{name} cast with only {no}");
        assert!(ai_casts(name, yes), "{name} not cast at {yes}");
    }
}

#[test]
#[ignore = "adv8: modal removal and removal with its own code are cast without a target, open (older)"]
fn the_ai_casts_no_modal_or_coded_removal_without_a_target() {
    let mut bad = vec![];
    for name in ["Erode", "Get Lost", "Destroy Evil", "Heartless Act", "Valorous Stance", "Damn"] {
        if ai_casts(name, "Sol Ring") {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "cast with only a Sol Ring to aim at: {bad:?}");
}

// ---- 5. Bag of Holding

#[test]
fn a_wheel_puts_the_whole_hand_under_the_bag() {
    let mut g = game();
    let b = perm(&mut g, P0, "Bag of Holding");
    let elf = card(&g, "Llanowar Elves");
    for p in [P0, P1] {
        g.player_mut(p).hand = vec![elf; 3];
        g.player_mut(p).library = vec![elf; 12];
        g.player_mut(p).gy.clear();
    }
    resolve(&mut g, P0, "Windfall");
    assert_eq!((g.player(P0).hand.len(), exiled_with(&g, b).len()), (3, 3));
    assert_eq!(g.player(P1).gy.len(), 3, "an opponent's discard stays in the graveyard");
}

/// the cards go to their owners' hands, whoever uses the Bag
#[test]
fn a_stolen_bag_returns_each_card_to_its_owner() {
    let mut g = game();
    let b = perm(&mut g, P0, "Bag of Holding");
    let elf = card(&g, "Llanowar Elves");
    let discard = |g: &mut Game, p: PlayerId| {
        g.player_mut(p).hand = vec![elf];
        zones::discard_cards(g, p, &[elf]).unwrap();
        stack::settle_stack(g).unwrap();
    };
    discard(&mut g, P0);
    g.player_mut(P0).perms.retain(|&x| x != b);
    g.player_mut(P1).perms.push(b);
    g.perm_mut(b).owner = P1;
    discard(&mut g, P1);
    discard(&mut g, P0); // (no longer its controller: this one stays in the graveyard)
    assert_eq!(exiled_with(&g, b).len(), 2);
    lands(&mut g, P1, "Swamp", 6, false);
    g.active = Some(P1);
    let i = sim_core::dsl::human_abilities(&g, P1, b).into_iter().find(|a| a.0.contains("acrifice")).unwrap().1;
    sim_core::dsl::activate(&mut g, P1, b, i).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!((g.player(P0).hand.clone(), g.player(P1).hand.clone()), (vec![elf], vec![elf]));
}

// ---- 6. tap events

/// "Whenever an opponent taps an artifact for mana": an artifact land once, a Swamp and Dryad Arbor not
#[test]
fn treasure_nabber_takes_the_artifact_land_and_no_other() {
    for (name, taken) in [("Seat of the Synod", true), ("Swamp", false), ("Dryad Arbor", false)] {
        let mut g = game();
        perm(&mut g, P0, "Treasure Nabber");
        g.player_mut(P1).lands.clear();
        let l = lands(&mut g, P1, name, 1, false)[0];
        g.perm_mut(l).sick = false;
        g.active = Some(P1);
        assert!(mana::can_pay(&g, P1, 1, "", false));
        assert_eq!(g.perm(l).owner, P1, "only looked at");
        mana::pay(&mut g, P1, 1, "", false).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.perm(l).owner == P0, taken, "{name}");
    }
}
