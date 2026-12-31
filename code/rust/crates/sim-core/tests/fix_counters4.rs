//! Casts the third review did not attack: suspend, rebound, storm copies, Isochron Scepter, ward, AI Fatehold Charm and
//! Spite // Malice, Dread Return's flashback, Harnfel, and a copy of the game taken with a spell waiting
mod play_common;

use play_common::*;
use sim_core::ai::search;
use sim_core::engine::{cast, stack};
use sim_core::hooks::{Action, Opt};
use sim_core::human::human::can_respond;
use sim_core::ids::CardId;
use sim_core::impls::t6_counters;
use sim_core::state::{Ctx, Step};

/// P1's main phase; P0 is a person, P1 and P2 are AIs
fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    g
}

/// P0 holds `name` with U mana for it and casts it at the first spell it may, asked at every priority
fn answers(g: &mut Game, name: &str, mana: u32) -> (CardId, std::sync::Arc<ScriptHuman>) {
    let c = take(g, P0, name);
    g.player_mut(P0).hand.insert(0, c);
    pool(g, P0, &[('U', mana)]);
    let mut ready = true;
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let spell = r.data["stack"].as_array().is_some_and(|s| s.iter().any(|x| x["kind"] == "spell"));
            let go = ready && spell;
            ready &= !go;
            return Answer::Action(if go { json!({"do": "cast", "card": 0}) } else { json!({"do": "pass"}) });
        }
        Answer::Pick(0)
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    (c, h)
}

fn count(zone: &[CardId], c: CardId) -> usize {
    zone.iter().filter(|&&x| x == c).count()
}

/// the play the card's own code offers from the hand
fn coded_play(g: &mut Game, p: PlayerId, c: CardId) -> Option<Opt> {
    let registry = g.registry.clone();
    let f = registry.get(c)?.hand_options?;
    [Some(false), Some(true), None]
        .into_iter()
        .find_map(|post| f(g, c, p, post).unwrap().into_iter().find(|o| matches!(o.act, Some(Action::Plan { .. }))))
}

fn perform(g: &mut Game, p: PlayerId, o: &Opt) -> bool {
    sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap()
}

#[test]
fn a_suspended_spell_can_be_countered_as_it_is_cast() {
    let mut g = game();
    let c = take(&mut g, P1, "Profane Tutor");
    g.player_mut(P1).exile.push(c);
    g.player_mut(P1).suspended.push((c, 1));
    let (lapse, _) = answers(&mut g, "Memory Lapse", 2);
    sim_core::cardcode::suspend_upkeep(&mut g, P1).unwrap();
    assert!(g.player(P0).gy.contains(&lapse), "Memory Lapse was cast");
    assert_eq!(g.player(P1).library.last(), Some(&c), "on top of the library");
    assert_eq!(g.player(P1).exile.iter().filter(|&&x| x == c).count(), 0);
}

#[test]
fn a_rebound_cast_can_be_countered() {
    let mut g = game();
    let c = take(&mut g, P1, "World at War");
    g.player_mut(P1).exile.push(c);
    g.player_mut(P1).rebound.push(c);
    let (counter, _) = answers(&mut g, "Counterspell", 2);
    sim_core::cardcode::turn_start(&mut g, P1).unwrap();
    assert!(g.player(P0).gy.contains(&counter), "Counterspell was cast");
    assert_eq!(g.player(P1).extra_combats, 0, "countered");
    assert_eq!(count(&g.player(P1).gy, c), 1);
}

#[test]
fn a_rebound_cast_counts_and_resolves() {
    let mut g = game();
    let c = take(&mut g, P1, "World at War");
    g.player_mut(P1).exile.push(c);
    g.player_mut(P1).rebound.push(c);
    sim_core::cardcode::turn_start(&mut g, P1).unwrap();
    assert_eq!((g.player(P1).extra_combats, g.player(P1).spells_this_turn), (1, 1));
    assert_eq!(count(&g.player(P1).gy, c), 1);
}

#[test]
fn each_storm_copy_can_be_countered() {
    let mut g = game();
    let c = take(&mut g, P1, "Lightning Bolt");
    let (counter, _) = answers(&mut g, "Counterspell", 2);
    let life = g.player(P0).life;
    cast::copy_spell(&mut g, P1, c, Some(&Ctx { face: Some(P0), ..Ctx::default() }), false).unwrap();
    assert!(g.player(P0).gy.contains(&counter), "Counterspell was cast at the copy");
    assert_eq!(g.player(P0).life, life, "the copy was countered");
    assert_eq!(count(&g.player(P1).gy, c), 0, "a copy goes to no zone");
}

#[test]
fn a_countered_scepter_copy_leaves_the_imprinted_card_alone() {
    for name in ["Counterspell", "Memory Lapse"] {
        let mut g = game();
        let scepter = perm(&mut g, P1, "Isochron Scepter");
        let c = take(&mut g, P1, "Brainstorm");
        g.player_mut(P1).exile.push(c);
        g.perm_mut(scepter).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
        lands(&mut g, P1, "Island", 2, false);
        let (counter, _) = answers(&mut g, name, 2);
        let registry = g.registry.clone();
        let imp = registry.get(g.db.id("Isochron Scepter").unwrap()).unwrap();
        let o = (imp.options.unwrap())(&mut g, scepter, P1, Some(false)).unwrap().remove(0);
        assert!(perform(&mut g, P1, &o));
        assert!(g.player(P0).gy.contains(&counter), "{name} was cast at the copy");
        let p = g.player(P1);
        assert_eq!(
            (count(&p.hand, c), count(&p.gy, c), count(&p.library, c), p.exile.iter().filter(|&&x| x == c).count()),
            (0, 0, 0, 1),
            "{name}"
        );
    }
}

#[test]
fn ward_counters_an_ais_card_coded_spell() {
    let mut g = game();
    let warded = perm(&mut g, P0, "Rith, Liberated Primeval"); // ward {2}
    let c = hand(&mut g, P1, &["Spite // Malice"])[0];
    lands(&mut g, P1, "Underground Sea", 6, false);
    let o = coded_play(&mut g, P1, c).expect("Malice on the warded creature");
    for l in g.player(P1).lands.clone().into_iter().take(2) {
        g.perm_mut(l).tapped = true; // four untapped: Malice, and nothing for the ward
    }
    assert!(perform(&mut g, P1, &o));
    assert!(g.perm(warded).on_bf, "no mana left for the ward");
    assert_eq!(count(&g.player(P1).gy, c), 1);
}

#[test]
fn an_ais_malice_and_fatehold_charm_pay_the_taxes() {
    for (name, land, n) in [("Spite // Malice", "Swamp", 4), ("Fatehold Charm", "Tundra", 2)] {
        let mut g = game();
        g.active = Some(P2);
        perm(&mut g, P0, "Grave Titan");
        perm(&mut g, P2, "Thalia, Guardian of Thraben");
        let c = hand(&mut g, P1, &[name])[0];
        lands(&mut g, P1, land, n, false);
        assert!(coded_play(&mut g, P1, c).is_none(), "{name} costs one more with Thalia");
        lands(&mut g, P1, land, 1, false);
        let o = coded_play(&mut g, P1, c).expect(name);
        assert!(perform(&mut g, P1, &o), "{name}");
        assert!(g.player(P1).lands.iter().all(|&l| g.perm(l).tapped), "{name}: every land paid for it");
    }
}

#[test]
fn an_ais_fatehold_charm_can_be_countered() {
    let mut g = game();
    g.active = Some(P2);
    let c = hand(&mut g, P1, &["Fatehold Charm"])[0];
    lands(&mut g, P1, "Tundra", 2, false);
    let (counter, _) = answers(&mut g, "Counterspell", 2);
    let o = coded_play(&mut g, P1, c).expect("the draw");
    let cards = g.player(P1).hand.len();
    assert!(perform(&mut g, P1, &o));
    assert!(g.player(P0).gy.contains(&counter));
    assert_eq!(g.player(P1).hand.len(), cards - 1, "no card drawn");
    assert_eq!(count(&g.player(P1).gy, c), 1);
}

#[test]
fn an_opponents_teferi_stops_an_ais_card_coded_instant() {
    let offered = |teferi: bool| {
        let mut g = game();
        g.active = Some(P2);
        if teferi {
            perm(&mut g, P2, "Teferi, Time Raveler");
        }
        hand(&mut g, P1, &["Fatehold Charm"]);
        lands(&mut g, P1, "Tundra", 2, false);
        let s = sim_core::ai::brain::Situation::new(&g, P1);
        let opts = sim_core::ai::brain::hook_options(&mut g, P1, &s, None).unwrap();
        opts.iter().any(|o| o.label.starts_with("Fatehold Charm"))
    };
    assert!(offered(false));
    assert!(!offered(true));
}

#[test]
fn a_countered_harnfel_sends_birgi_where_the_counter_says() {
    let mut g = game();
    g.active = Some(P0);
    let c = take(&mut g, P0, "Birgi, God of Storytelling // Harnfel, Horn of Bounty");
    g.player_mut(P0).hand.push(c);
    let theirs = hand(&mut g, P1, &["Memory Lapse"])[0];
    lands(&mut g, P1, "Island", 2, false);
    seat(&mut g, P0, (0..60).map(|_| pass()).collect());
    pool(&mut g, P0, &[('R', 5)]);
    let o = coded_play(&mut g, P0, c).expect("Harnfel");
    let id = g.db.id("Harnfel, Horn of Bounty").unwrap();
    assert!(perform(&mut g, P0, &o));
    let lapsed = g.player(P1).gy.contains(&theirs);
    let entered = g.player(P0).perms.iter().any(|&m| g.perm(m).cd == Some(id));
    assert_eq!(lapsed, !entered, "it resolves unless countered");
    if lapsed {
        assert_eq!(g.player(P0).library.last(), Some(&c));
    } else {
        // (the AI let it through: cast it at the stack by hand)
        assert_eq!(count(&g.player(P0).hand, c), 0);
    }
}

#[test]
fn a_game_copied_with_a_spell_waiting_leaves_the_original_to_finish() {
    let mut g = game();
    g.humans = Default::default();
    let c = hand(&mut g, P1, &["Demonic Tutor"])[0];
    g.player_mut(P1).hand.retain(|&x| x != c);
    let spell = stack::cast_begin(&mut g, P1, c, "hand", Ctx::default(), 3.0, vec![]).unwrap();
    let mut copy = search::clone(&mut g);
    sim_core::engine::turn::play_turn(&mut copy, P2).unwrap();
    assert_eq!(g.stack.len(), 1, "the original is untouched");
    assert!(stack::cast_finish(&mut g, P1, spell).unwrap().is_some());
    assert!(g.stack.is_empty());
}

/// an ability answer on the battlefield is a stop only when it can do something: Tidebinder's ability is its enters
/// trigger, and Guildmage needs its mana and something to counter or tap
#[test]
fn no_stop_for_an_ability_answer_that_can_do_nothing() {
    let mut g = game();
    seat(&mut g, P0, vec![]);
    perm(&mut g, P0, "Tishana's Tidebinder");
    assert!(!can_respond(&g, P0), "Tidebinder has entered: it has nothing left to do");
    let mage = perm(&mut g, P0, "Azorius Guildmage");
    assert!(!can_respond(&g, P0), "no mana for either ability");
    pool(&mut g, P0, &[('W', 1), ('C', 2)]);
    assert!(can_respond(&g, P0), "{{2}}{{W}}: tap the Guildmage or another creature");
    g.perm_mut(mage).neutered = true;
    assert!(!can_respond(&g, P0), "it has lost its abilities");
}

/// a copy of the game taken while a cast's own triggers resolve (`stack::flush_since`) keeps the older triggers that
/// wait for the effect around the cast
#[test]
fn a_look_ahead_keeps_the_triggers_that_wait_for_the_effect() {
    let mut g = game();
    let m = perm(&mut g, P0, "Sun Titan");
    let act = sim_core::hooks::TrigAct::WarpExile { caster: P0, m };
    let waiting = sim_core::hooks::Trigger::new(P0, Some(m), act);
    g.held_triggers.push(waiting);
    let copy = search::clone(&mut g);
    assert_eq!((copy.trig_queue.len(), copy.held_triggers.len()), (1, 0));
    assert_eq!((g.trig_queue.len(), g.held_triggers.len()), (0, 1), "the game itself is untouched");
}

/// an AI that takes Clever Concealment (several targets) picks its own permanents for it
#[test]
fn an_ai_that_takes_clever_concealment_targets_its_own_permanents() {
    let mut g = game();
    let theirs = perm(&mut g, P0, "Sun Titan");
    let own = perm(&mut g, P1, "Sun Titan");
    let c = take(&mut g, P0, "Clever Concealment");
    let it = stack::spell_item(&mut g, P0, c, Ctx { perms: vec![theirs], ..Ctx::default() }, 4.0);
    let id = it.id;
    g.stack.push(it);
    assert!(t6_counters::commandeer(&mut g, P1, id).unwrap());
    assert_eq!(g.stack.iter().find(|x| x.id == id).unwrap().ctx.perms, [own]);
}
