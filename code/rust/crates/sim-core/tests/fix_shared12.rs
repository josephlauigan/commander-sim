//! fix-shared12: the fixes of the round-11 review that had no test of the reviewer's. Each states the rule it wants.

use sim_core::control::{Answer, Request};
use sim_core::engine::pool::{Keep, Key, Kind, Restr};
use sim_core::engine::{cast, removal, stack, values, zones};
use sim_core::human::alt;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{rules, zur};
use sim_core::state::{Ctx, Game, StackItem, StackKind, Step};
use sim_core::sym::intern;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

fn four() -> Game {
    let mut g = table(&[
        "arzakon_retired",
        "kraum-tymna-blue-breach-midrange",
        "krenko-mono-red-goblins",
        "edgar-markov-mardu-vampires",
    ]);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn person(g: &mut Game, p: PlayerId, want: impl Fn(&Request) -> Option<String> + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let w = want(r).unwrap_or_else(|| "yes".into());
        Answer::Pick(r.choices.iter().position(|s| s.contains(&w)).unwrap_or(0))
    }));
    g.humans.add(p, h.clone());
    h
}

fn enters(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    stack::settle_stack(g).unwrap();
    m
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn spell(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    stack::settle_stack(g).unwrap();
}

fn to_gy(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

fn log(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}

fn countered(g: &Game) -> bool {
    log(g).contains("ward counters")
}

/// activate the loyalty ability at index i of the walker's table
fn loyalty(g: &mut Game, p: PlayerId, name: &str, i: i64) {
    let w = perm(g, p, name);
    g.perm_mut(w).loyalty = Some(20);
    let cd = g.perm(w).cd.unwrap();
    let options = g.registry.get(cd).and_then(|x| x.options).unwrap();
    let act = options(g, w, p, Some(false))
        .unwrap()
        .into_iter()
        .filter_map(|o| o.act)
        .find(|a| matches!(a, sim_core::hooks::Action::Ability { arg, .. } if *arg == i))
        .expect("the ability is offered");
    assert!(sim_core::ai::act::perform(g, p, &act).unwrap());
    stack::settle_stack(g).unwrap();
}

/// the one ability a permanent's hook offers, used
fn use_perm(g: &mut Game, p: PlayerId, m: PermId) {
    let cd = g.perm(m).cd.unwrap();
    let options = g.registry.get(cd).and_then(|x| x.options).unwrap();
    let o = options(g, m, p, Some(false)).unwrap().into_iter().next().expect("offered");
    assert!(sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap());
    stack::settle_stack(g).unwrap();
}

// ================================================================== wards settled together
#[test]
fn a_persons_prismari_charm_ping_is_countered_as_a_whole() {
    let mut g = four();
    let t = token(&mut g, R, 1);
    perm(&mut g, Q, "Kappa Cannoneer"); // ward {4}
    person(&mut g, P, |r| {
        let want = match &*r.prompt {
            "Prismari Charm: choose one" => "1 damage",
            "Prismari Charm: a second target?" => "Kappa",
            "Prismari Charm: 1 damage to which target?" => "1/1",
            _ => "yes",
        };
        Some(want.into())
    });
    spell(&mut g, P, "Prismari Charm", Ctx::default());
    assert!(countered(&g) && on(&g, t), "one unpaid ward, the other target still died\n{}", log(&g));
}

#[test]
fn the_ais_prismari_charm_names_no_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Hexing Squelcher"); // Q's creatures: ward, pay 2 life
    // two X/1s worth pinging, the warded one more
    let warded = token(&mut g, Q, 30);
    let open = token(&mut g, R, 20);
    for m in [warded, open] {
        g.perm_mut(m).tgh = 1;
    }
    g.player_mut(P).life = 2;
    spell(&mut g, P, "Prismari Charm", Ctx::default());
    assert!(!on(&g, open) && !countered(&g), "{}", log(&g));
}

#[test]
fn a_persons_crackle_with_power_is_countered_as_a_whole() {
    let mut g = four();
    perm(&mut g, Q, "Kappa Cannoneer");
    let name = g.player(R).name.to_string();
    person(&mut g, P, move |r| Some(if r.prompt.contains("(1 of up to") { name.clone() } else { "Kappa".into() }));
    let life = g.player(R).life;
    spell(&mut g, P, "Crackle with Power", Ctx { x: 2, ..Ctx::default() });
    assert!(countered(&g) && g.player(R).life == life, "the player still took damage\n{}", log(&g));
}

#[test]
fn will_of_the_mardu_names_no_unpayable_ward() {
    let mut g = four();
    for _ in 0..8 {
        token(&mut g, P, 1);
    }
    perm(&mut g, Q, "Hexing Squelcher"); // Q's creatures: ward, pay 2 life
    // (the kill is worth more than the eight Warriors the other mode would make)
    let warded = token(&mut g, Q, 80);
    g.perm_mut(warded).tgh = 8;
    let open = token(&mut g, R, 60);
    g.perm_mut(open).tgh = 8;
    g.player_mut(P).life = 2;
    spell(&mut g, P, "Will of the Mardu", Ctx::default());
    assert!(!on(&g, open) && on(&g, warded) && !countered(&g), "{}", log(&g));
}

#[test]
fn the_ai_does_not_cast_decimate_without_four_payable_targets() {
    let mut g = four();
    perm(&mut g, Q, "Hexing Squelcher"); // the only creature, and Q's creatures have ward: pay 2 life
    perm(&mut g, R, "Sol Ring");
    perm(&mut g, R, "Rhystic Study");
    lands(&mut g, R, "Mountain", 1, false);
    lands(&mut g, P, "Forest", 2, false);
    lands(&mut g, P, "Mountain", 2, false);
    g.player_mut(P).life = 4;
    let c = hand(&mut g, P, &["Decimate"])[0];
    let prio = g.registry.get(c).and_then(|i| i.prio).unwrap();
    assert_eq!(prio(&g, P, c), 0);
}

#[test]
fn kozileks_command_names_no_unpayable_ward() {
    let mut g = four();
    perm(&mut g, Q, "Hexing Squelcher"); // Q's creatures: ward, pay 2 life
    let warded = token(&mut g, Q, 30);
    let open = token(&mut g, R, 20);
    g.player_mut(P).life = 2;
    spell(&mut g, P, "Kozilek's Command", Ctx { x: 6, ..Ctx::default() });
    assert!(!on(&g, open) && on(&g, warded) && !countered(&g), "{}", log(&g));
}

/// a person who lets the ward counter it gets none of the other mode either
#[test]
fn a_persons_kozileks_command_is_countered_as_a_whole() {
    let mut g = four();
    let k = perm(&mut g, Q, "Kappa Cannoneer");
    g.player_mut(P).pool.add('C', 4); // enough for the ward, if they chose to pay it
    person(&mut g, P, |_| Some("no".into()));
    spell(&mut g, P, "Kozilek's Command", Ctx { x: 6, ..Ctx::default() });
    assert!(on(&g, k), "{}", log(&g));
    assert!(g.player(P).hand.is_empty(), "drew from a countered spell\n{}", log(&g));
}

/// the counter mode and a return: one spell, so an unpaid ward on the creature counters the counter too
#[test]
fn a_persons_mystic_confluence_is_countered_as_a_whole() {
    let mut g = four();
    let k = perm(&mut g, Q, "Kappa Cannoneer");
    let target = take(&mut g, Q, "Counterspell");
    g.stack_pushes = 1;
    g.stack.push(StackItem {
        id: 1,
        controller: Q,
        card: Some(target),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 5.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: "Counterspell".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    person(&mut g, P, |_| Some("no".into()));
    let confluence = take(&mut g, P, "Mystic Confluence");
    g.confluence = Some((1, vec![k], 0));
    stack::resolve_counter(&mut g, P, confluence, 1).unwrap();
    assert!(on(&g, k), "{}", log(&g));
    assert!(g.stack.iter().any(|x| x.id == 1 && !x.countered), "the spell was countered all the same\n{}", log(&g));
}

#[test]
fn mystic_confluence_cannot_return_a_creature_with_protection_from_blue() {
    let mut g = four();
    let safe = perm(&mut g, Q, "Serra Angel");
    let sword = perm(&mut g, Q, "Sword of Fire and Ice");
    g.perm_mut(sword).attached = Some(safe);
    let h = person(&mut g, P, |_| Some("draw".into()));
    sim_core::human::confluence::modes(&g, P, false).unwrap();
    let choices = h.asked()[0].choices.clone();
    assert!(!choices.iter().any(|c| c.contains("return target creature")), "{choices:?}");
}

/// Razia's controller chooses the new target, so Razia's controller pays its ward; unpaid, nothing is redirected
#[test]
fn razias_unpaid_ward_leaves_the_damage_where_it_was() {
    let mut g = four();
    perm(&mut g, P, "Razia, Boros Archangel");
    let mine = token(&mut g, P, 2);
    let k = perm(&mut g, Q, "Kappa Cannoneer");
    removal::apply_removal(&mut g, Some(Q), mine, "dmg2", None).unwrap();
    assert!(!on(&g, mine), "the damage was prevented\n{}", log(&g));
    assert!(on(&g, k));
}

#[test]
fn razia_pays_the_ward_of_the_new_target() {
    let mut g = four();
    perm(&mut g, P, "Razia, Boros Archangel");
    let mine = token(&mut g, P, 2);
    perm(&mut g, Q, "Kappa Cannoneer");
    let ls = lands(&mut g, P, "Mountain", 4, false);
    removal::apply_removal(&mut g, Some(Q), mine, "dmg2", None).unwrap();
    assert!(on(&g, mine), "not redirected\n{}", log(&g));
    assert!(ls.iter().all(|&l| g.perm(l).tapped), "the ward was not paid by Razia's controller\n{}", log(&g));
}

/// Calix's ability targets, so protection is from Calix's colours, not those of the enchantment that will hold the card
#[test]
fn calix_respects_protection_from_its_own_colours() {
    let mut g = four();
    enters(&mut g, P, "Rhystic Study");
    let safe = perm(&mut g, Q, "Sun Titan");
    let sword = perm(&mut g, Q, "Sword of Feast and Famine"); // protection from black and from green
    g.perm_mut(sword).attached = Some(safe);
    let other = perm(&mut g, R, "Serra Angel");
    loyalty(&mut g, P, "Calix, Destiny's Hand", 1);
    assert!(on(&g, safe), "{}", log(&g));
    assert!(!on(&g, other), "nothing was exiled\n{}", log(&g));
}

#[test]
fn oko_asks_the_ward_of_what_it_turns_into_an_elk() {
    let mut g = four();
    perm(&mut g, Q, "Hexing Squelcher");
    let warded = token(&mut g, Q, 20);
    let open = token(&mut g, R, 15);
    g.player_mut(P).life = 2;
    loyalty(&mut g, P, "Oko, Thief of Crowns", 1);
    assert_eq!(values::epow(&g, warded), 20, "no ward asked\n{}", log(&g));
    assert_eq!(values::epow(&g, open), 3, "{}", log(&g));
}

/// a review suspicion that proved wrong: the AI's own permanents are candidates like any other, so it names no unpayable
/// ward while it has one
#[test]
fn ok_hunger_pick_fills_up_with_its_own_before_an_unpayable_ward() {
    let mut g = four();
    let k = perm(&mut g, Q, "Kappa Cannoneer");
    let ring = perm(&mut g, R, "Sol Ring");
    let own = token(&mut g, P, 1);
    let ch = sim_core::impls::eldrazi_cast::hunger_pick(&g, P, &|_, _| true).unwrap();
    let got = format!("{ch:?}");
    for (m, want) in [(k, false), (ring, true), (own, true)] {
        assert_eq!(got.contains(&format!("{m:?}")), want, "{got}");
    }
}

// ================================================================== Darksteel Mutation's indestructibility
#[test]
fn darksteel_mutations_indestructibility_goes_with_it_under_a_later_aura() {
    let mut g = four();
    let m = perm(&mut g, Q, "Sun Titan");
    let aura = |g: &mut Game, name: &str| {
        let c = hand(g, R, &[name])[0];
        cast::cast_card(g, R, c, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
        stack::settle_stack(g).unwrap();
        *g.player(R).perms.iter().find(|&&x| g.perm(x).cd == Some(c)).expect("the Aura is on the battlefield")
    };
    let mutation = aura(&mut g, "Darksteel Mutation");
    aura(&mut g, "Kenrith's Transformation");
    assert!(values::indestructible(&g, m));
    zones::die(&mut g, mutation, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!values::indestructible(&g, m), "{}", log(&g));
}

/// Kasmina's Transmutation leaving under Oko's permanent change: Oko's 3/3 stays
#[test]
fn kasmina_hands_its_base_to_a_later_oko() {
    let mut g = four();
    let m = perm(&mut g, Q, "Sun Titan");
    g.skip_etb = true;
    let a = perm(&mut g, P, "Kasmina's Transmutation");
    g.skip_etb = false;
    assert!(zur::lock_attach(&mut g, a, m).unwrap());
    rules::transform_away(&mut g, m, intern("elk")).unwrap();
    zones::die(&mut g, a, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (3, 3), "{}", log(&g));
}

// ================================================================== abilities
/// the AI's Talon Gates {4} at instant speed goes on the stack: the attacker may respond
#[test]
fn the_ais_talon_gates_on_defence_can_be_answered() {
    let mut g = four();
    let big = token(&mut g, P, 20); // worth phasing out
    lands(&mut g, Q, "Island", 4, false);
    let c = hand(&mut g, Q, &["Talon Gates of Madara"])[0];
    // an instant in hand and its mana: the attacker is given priority on what goes on the stack
    hand(&mut g, P, &["Lightning Bolt"]);
    g.player_mut(P).pool.add('R', 1);
    let h = person(&mut g, P, |_| None);
    let defend = g.registry.get(c).and_then(|i| i.hand_defend).unwrap();
    let mut atk = vec![big];
    defend(&mut g, c, Q, P, &mut atk, &mut vec![]).unwrap();
    assert!(g.perm(big).phased, "{}", log(&g));
    let asked = h.asked().iter().filter(|r| r.kind == "priority").count();
    assert!(asked >= 2, "only the enter trigger could be answered ({asked} priority)\n{}", log(&g));
}

/// an activated ability's cost: mana that casts only spells does not pay it
#[test]
fn postmortem_professor_cannot_be_returned_with_spell_only_mana() {
    let mut g = four();
    let c = to_gy(&mut g, P, "Postmortem Professor");
    to_gy(&mut g, P, "Lightning Bolt");
    g.player_mut(P).mana.add_key(Key { restr: Restr::SpellOnly, kind: Kind::Any, keep: Keep::Turn }, 2);
    let options = g.registry.get(c).and_then(|i| i.gy_options).unwrap();
    assert!(options(&mut g, c, P, Some(false)).unwrap().is_empty());
}

#[test]
fn a_person_chooses_radical_ideas_jump_start_discard() {
    let mut g = four();
    let c = to_gy(&mut g, P, "Radical Idea");
    let cards = hand(&mut g, P, &["Lightning Bolt", "Rhystic Study"]);
    for x in ['U', 'C'] {
        g.player_mut(P).pool.add(x, 2);
    }
    let h = person(&mut g, P, |r| r.prompt.contains("discard which").then(|| "Rhystic Study".into()));
    let ways = alt::gy_alts(&mut g, P, c).unwrap();
    assert_eq!(alt::run(&mut g, P, c, &ways[0].1).unwrap(), None);
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P).gy.contains(&cards[1]), "{:?}\n{}", h.asked(), log(&g));
    assert!(g.player(P).hand.contains(&cards[0]));
}

#[test]
fn a_person_chooses_urzas_discard() {
    let mut g = four();
    let urza = perm(&mut g, P, "Urza, Powerstone Prodigy");
    g.perm_mut(urza).sick = false;
    let cards = hand(&mut g, P, &["Sol Ring", "Rhystic Study"]);
    g.player_mut(P).pool.add('C', 1);
    let h = person(&mut g, P, |r| r.prompt.contains("discard which").then(|| "Rhystic Study".into()));
    use_perm(&mut g, P, urza);
    assert!(g.player(P).gy.contains(&cards[1]), "{:?}\n{}", h.asked(), log(&g));
    assert!(g.player(P).hand.contains(&cards[0]));
}

/// Forum Necroscribe's ward for a person: they choose the card, or let the spell be countered
#[test]
fn a_person_chooses_what_to_discard_for_necroscribes_ward() {
    for (answer, exiled) in [("Sol Ring", true), ("let it be countered", false)] {
        let mut g = four();
        let n = perm(&mut g, Q, "Forum Necroscribe");
        hand(&mut g, P, &["Sol Ring", "Rhystic Study"]);
        person(&mut g, P, move |r| r.prompt.contains("ward - discard").then(|| answer.to_string()));
        spell(&mut g, P, "Swords to Plowshares", Ctx { target: Some(n), ..Ctx::default() });
        assert_eq!(!on(&g, n), exiled, "{answer}\n{}", log(&g));
        assert_eq!(g.player(P).hand.len(), if exiled { 1 } else { 2 }, "{answer}");
    }
}

#[test]
fn a_person_may_refuse_strife_scholars_two_life() {
    for (answer, exiled) in [("yes", true), ("no", false)] {
        let mut g = four();
        let n = perm(&mut g, Q, "Strife Scholar // Awaken the Ages");
        person(&mut g, P, move |r| r.prompt.starts_with("Ward (pay 2 life)").then(|| answer.to_string()));
        let life = g.player(P).life;
        spell(&mut g, P, "Swords to Plowshares", Ctx { target: Some(n), ..Ctx::default() });
        assert_eq!(!on(&g, n), exiled, "{answer}\n{}", log(&g));
        assert_eq!(g.player(P).life, if exiled { life - 2 } else { life }, "{answer}");
    }
}

/// a target already chosen is not swapped for another when its ward cannot be paid: the spell is countered
#[test]
fn a_chosen_unpayable_target_counters_repel_and_pyrokinesis() {
    for spell_name in ["Repel the Darkness", "Pyrokinesis"] {
        let mut g = four();
        let chosen = perm(&mut g, Q, "Kappa Cannoneer");
        g.perm_mut(chosen).tgh = 2;
        let other = token(&mut g, R, 3);
        g.perm_mut(other).tgh = 2;
        spell(&mut g, P, spell_name, Ctx { target: Some(chosen), ..Ctx::default() });
        assert!(on(&g, chosen) && on(&g, other), "{spell_name}\n{}", log(&g));
        assert!(!g.perm(other).tapped && g.player(P).hand.is_empty(), "{spell_name}\n{}", log(&g));
    }
}
