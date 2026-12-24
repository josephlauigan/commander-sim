//! Thraximundar ({4}{U}{B}{R}, Legendary Creature - Zombie Assassin 6/6): "Haste. Whenever Thraximundar attacks,
//! defending player sacrifices a creature of their choice. Whenever a player sacrifices a creature, you may put a +1/+1
//! counter on Thraximundar." The expected results come from that text and the comprehensive rules, not from what the
//! engine did before. Card code: impls/thraximundar.rs.

mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::{cast, combat, turn, zones};
use sim_core::hooks::{Call, Event, Sacrificed};
use sim_core::state::Ctx;
use sim_core::testkit::parts;

// the module name lets `cargo test thraximundar` select every test below
mod thraximundar_tests {
    use super::*;

    const THRAX: &str = "Thraximundar";
    const MIKAEUS: &str = "Mikaeus, the Unhallowed";

    /// P0 plays the emet_selch deck (UB) with Thraximundar on the battlefield; P1 and P2 have empty boards
    fn tbl() -> (Game, PermId) {
        let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
        set_commander(&mut g, P0, THRAX);
        let cmd = g.player(P0).cmd;
        assert!(
            cast::cast_card(&mut g, P0, cmd, "cmd", Ctx::default())
                .map(sim_core::engine::cast::CastOutcome::resolved)
                .unwrap()
        );
        let t = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).cd == Some(cmd)).unwrap();
        (g, t)
    }

    fn counters(g: &Game, m: PermId) -> i32 {
        g.perm(m).plus
    }

    fn creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
        g.player(p).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.is_creature(m)).collect()
    }

    // ------------------------------------------------------------------ what it is
    #[test]
    fn it_is_a_hasty_6_6_commander_with_card_code_for_both_triggers() {
        let (g, t) = tbl();
        let d = g.db.get(card(&g, THRAX));
        assert!(g.perm(t).is_cmd && g.player(P0).is_commander(d.id));
        assert_eq!((d.pow, d.tgh, d.cmc), (6, 6, 7));
        assert!(d.creature && d.has_subtype("zombie") && d.has_subtype("assassin"));
        assert_eq!(d.identity, Some(Colors::from_letters("UBR")));
        assert!(d.abilities.is_empty(), "both triggers are card code");
        let imp = g.registry.get(card(&g, THRAX)).unwrap();
        assert!(imp.attack.is_some() && imp.sacrifice.is_some());
        assert!(combat::has_haste(&g, t), "he attacks the turn he enters");
        assert_eq!((g.perm(t).pow, g.perm(t).tgh), (6, 6));
    }

    // ------------------------------------------------------------------ the attack trigger
    #[test]
    fn attacking_makes_the_defending_player_sacrifice_a_creature() {
        let (mut g, t) = tbl();
        let a = token(&mut g, P1, 1);
        let b = token(&mut g, P1, 4);
        let other = token(&mut g, P2, 1);
        combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
        assert_eq!(creatures(&g, P1).len(), 1, "the defender sacrificed one creature");
        assert!(!g.perm(a).on_bf && g.perm(b).on_bf, "the AI gives up the one it values least");
        assert!(g.perm(other).on_bf, "a player who is not being attacked sacrifices nothing");
    }

    #[test]
    fn the_edict_is_the_defenders_choice_when_a_person_defends() {
        let (mut g, t) = tbl();
        let small = token(&mut g, P1, 1);
        let big = token(&mut g, P1, 4);
        // the person at P1 chooses the second creature in the list (the AI would have given up the smaller one), and is asked
        // once for the edict
        let h = seat(&mut g, P1, vec![pick(1), pass()]);
        combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
        let asked: Vec<String> = h.asked().iter().map(|r| r.prompt.clone()).collect();
        assert!(asked.iter().any(|p| p.contains("Sacrifice a creature (edict)")), "{asked:?}");
        assert_eq!(creatures(&g, P1).len(), 1);
        let chosen = [small, big].into_iter().filter(|&m| !g.perm(m).on_bf).collect::<Vec<_>>();
        assert_eq!(chosen.len(), 1, "exactly one of them was sacrificed");
    }

    #[test]
    fn it_only_triggers_when_he_is_among_the_attackers_and_his_controller_attacks() {
        let (mut g, t) = tbl();
        let other = perm(&mut g, P0, "Grim Servant");
        let a = token(&mut g, P1, 1);
        combat::attack_triggers(&mut g, P0, &[other], P1).unwrap();
        assert!(g.perm(a).on_bf, "Thraximundar stayed home");
        combat::attack_triggers(&mut g, P1, &[a], P0).unwrap();
        assert!(g.perm(a).on_bf && g.perm(other).on_bf, "an opponent attacking is not Thraximundar attacking");
        assert_eq!(counters(&g, t), 0);
    }

    #[test]
    fn the_attack_trigger_edict_gives_him_a_counter_for_the_creature_it_took() {
        let (mut g, t) = tbl();
        token(&mut g, P1, 2);
        combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
        assert!(creatures(&g, P1).is_empty());
        assert_eq!(counters(&g, t), 1, "the creature the defender sacrificed is a sacrifice by a player");
    }

    #[test]
    fn a_defender_with_no_creature_sacrifices_nothing_and_gives_nothing() {
        let (mut g, t) = tbl();
        combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
        assert_eq!(counters(&g, t), 0);
    }

    // ------------------------------------------------------------------ the counter trigger
    #[test]
    fn a_creature_sacrificed_to_your_own_outlet_gives_a_counter() {
        let (mut g, t) = tbl();
        perm(&mut g, P0, "Viscera Seer");
        let fodder = token(&mut g, P0, 1);
        zones::die(&mut g, fodder, "sac").unwrap(); // Viscera Seer's cost
        assert!(!g.perm(fodder).on_bf);
        assert_eq!(counters(&g, t), 1);
        assert_eq!(g.perm(t).pow, 6);
        assert_eq!(sim_core::engine::values::epow(&g, t), 7, "6/6 and a counter");
    }

    #[test]
    fn a_creature_an_opponent_sacrifices_gives_a_counter_too() {
        let (mut g, t) = tbl();
        let theirs = token(&mut g, P2, 3);
        zones::die(&mut g, theirs, "sac").unwrap();
        assert_eq!(counters(&g, t), 1, "\"a player\": any player, you or not");
    }

    #[test]
    fn an_edict_creature_entering_makes_every_player_sacrifice_and_each_is_a_counter() {
        // Merciless Executioner: "When this creature enters, each player sacrifices a creature." Three players, three
        // sacrifices, three separate triggers
        let (mut g, t) = tbl();
        token(&mut g, P0, 1);
        token(&mut g, P1, 1);
        token(&mut g, P2, 1);
        perm(&mut g, P0, "Merciless Executioner");
        assert!(
            creatures(&g, P1).is_empty() && creatures(&g, P2).is_empty(),
            "the opponents gave up their only creature"
        );
        assert!(g.perm(t).on_bf, "P0 sacrificed the Executioner or its token, never the 6/6");
        assert_eq!(counters(&g, t), 3);
    }

    #[test]
    fn a_creature_entering_whose_edict_takes_one_creature_per_player_gives_one_counter_each() {
        // Fleshbag Marauder (compiled from its text): "When this creature enters, each player sacrifices a creature of their
        // choice." P0 (Thraximundar, a token, the Marauder), P1 (one token), P2 (two tokens): three sacrifices
        let (mut g, t) = tbl();
        token(&mut g, P0, 1);
        token(&mut g, P1, 1);
        token(&mut g, P2, 1);
        token(&mut g, P2, 1);
        perm(&mut g, P0, "Fleshbag Marauder");
        assert!(creatures(&g, P1).is_empty());
        assert_eq!(creatures(&g, P2).len(), 1);
        assert_eq!(counters(&g, t), 3);
    }

    #[test]
    fn food_treasure_land_and_noncreature_permanent_sacrifices_give_nothing() {
        let (mut g, t) = tbl();
        // a Food token (a counter on the player) and a Treasure token
        g.player_mut(P0).foods = 2;
        sim_core::impls::common::sac_food(&mut g, P0, 2).unwrap();
        g.player_mut(P1).treasures = 1;
        assert!(sim_core::impls::model_gaps_a4::sac_treasure(&mut g, P1).unwrap());
        assert_eq!(counters(&g, t), 0, "Food and Treasure");
        // a land sacrificed as a cost (what `cast` does: the land leaves, then the event names its card)
        let l = lands(&mut g, P0, "Mountain", 1, false)[0];
        let cd = g.perm(l).card();
        turn::remove_land(&mut g, P0, l, Some(zones::Zone::Gy));
        sim_core::engine::hooks::fire_trigger_for_land(
            &mut g,
            l,
            Event::Sacrifice,
            Call::Sacrifice { p: P0, what: Sacrificed::Card(cd) },
        )
        .unwrap();
        assert_eq!(counters(&g, t), 0, "a land");
        // an artifact that is not a creature
        let ring = perm(&mut g, P0, "Sol Ring");
        zones::die(&mut g, ring, "sac").unwrap();
        assert!(!g.perm(ring).on_bf);
        assert_eq!(counters(&g, t), 0, "a noncreature permanent");
        // a creature, to show the trigger is alive
        let c = token(&mut g, P0, 1);
        zones::die(&mut g, c, "sac").unwrap();
        assert_eq!(counters(&g, t), 1);
    }

    #[test]
    fn a_creature_that_is_destroyed_or_exiled_is_not_a_sacrifice() {
        let (mut g, t) = tbl();
        // Tombstone Stairwell destroys its tokens at the end step: "destroy", not a sacrifice
        let a = token(&mut g, P1, 1);
        let b = token(&mut g, P1, 1);
        zones::die(&mut g, a, "destroy").unwrap();
        zones::exile_perm(&mut g, b).unwrap();
        assert_eq!(counters(&g, t), 0);
    }

    #[test]
    fn several_sacrifices_give_several_counters_one_each() {
        let (mut g, t) = tbl();
        perm(&mut g, P0, "Viscera Seer");
        for i in 1..=4 {
            let c = token(&mut g, P0, 1);
            zones::die(&mut g, c, "sac").unwrap();
            assert_eq!(counters(&g, t), i);
        }
        assert_eq!(sim_core::engine::values::epow(&g, t), 10);
    }

    #[test]
    fn his_own_sacrifice_gives_him_nothing_and_a_dead_one_gets_no_counter() {
        let (mut g, t) = tbl();
        let x = token(&mut g, P1, 1);
        zones::die(&mut g, t, "sac").unwrap();
        assert!(!g.perm(t).on_bf);
        zones::die(&mut g, x, "sac").unwrap();
        assert_eq!(counters(&g, t), 0);
    }

    // ------------------------------------------------------------------ the "may"
    #[test]
    fn the_ai_declines_the_counter_while_its_own_mikaeus_is_out_and_takes_it_otherwise() {
        let (mut g, t) = tbl();
        let mik = perm(&mut g, P0, MIKAEUS);
        let a = token(&mut g, P1, 1);
        zones::die(&mut g, a, "sac").unwrap();
        assert_eq!(counters(&g, t), 0, "a counter would turn his undying off");
        // an opponent's Mikaeus gives him nothing: it grants undying to the opponent's creatures
        zones::die(&mut g, mik, "destroy").unwrap();
        perm(&mut g, P1, MIKAEUS);
        let b = token(&mut g, P2, 1);
        zones::die(&mut g, b, "sac").unwrap();
        assert_eq!(counters(&g, t), 1, "no Mikaeus of his own: he takes it");
    }

    #[test]
    fn once_he_has_a_counter_there_is_no_undying_left_to_protect_so_the_ai_takes_more() {
        let (mut g, t) = tbl();
        perm(&mut g, P0, MIKAEUS);
        g.perm_mut(t).plus = 1; // a counter from somewhere else
        let a = token(&mut g, P1, 1);
        zones::die(&mut g, a, "sac").unwrap();
        assert_eq!(counters(&g, t), 2);
    }

    #[test]
    fn a_person_is_asked_and_may_say_no() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let (mut g, t) = tbl();
        perm(&mut g, P0, MIKAEUS); // the AI rule does not apply to a person: they decide
        // the answer to the counter question follows `round` (yes in the odd rounds); asks are counted; a priority window
        // (the trigger is on the stack) is passed
        let round = std::sync::Arc::new(AtomicUsize::new(0));
        let asks = std::sync::Arc::new(AtomicUsize::new(0));
        let (r2, a2) = (round.clone(), asks.clone());
        let h = std::sync::Arc::new(sim_core::human::script::ScriptHuman::from_fn(move |r| {
            if r.prompt.contains("put a +1/+1 counter") {
                a2.fetch_add(1, SeqCst);
                if r2.load(SeqCst) % 2 == 1 { Answer::Pick(0) } else { Answer::Pick(1) } // "yes", "no"
            } else {
                Answer::Action(json!({"do": "pass"}))
            }
        }));
        g.humans.add(P0, h);
        for (i, want) in [0, 1, 1, 2].into_iter().enumerate() {
            round.store(i, SeqCst);
            let c = token(&mut g, P1, 1);
            zones::die(&mut g, c, "sac").unwrap();
            assert_eq!(counters(&g, t), want, "round {i}");
        }
        assert!(asks.load(SeqCst) >= 4, "asked for each of the four creatures");
    }

    // ------------------------------------------------------------------ as a commander
    /// cast p's commander from the command zone: pay its cost (tax included) from p's untapped lands, then the cast itself
    fn cast_commander(g: &mut Game) -> bool {
        let cmd = g.player(P0).cmd;
        let (generic, pips) = parts::cost_of(g, P0, cmd);
        if !parts::can_pay_spell(g, P0, cmd, generic, &pips, false) {
            return false;
        }
        assert!(parts::pay_spell(g, P0, cmd, generic, &pips, false).unwrap());
        cast::cast_card(g, P0, cmd, "cmd", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
    }

    #[test]
    fn cast_from_the_command_zone_costs_seven_then_two_more_each_time() {
        let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
        set_commander(&mut g, P0, THRAX);
        let cmd = g.player(P0).cmd;
        assert_eq!(g.db.get(cmd).name.as_ref(), THRAX);
        assert!(g.player(P0).cmd_in_zone);
        assert_eq!(parts::cost_of(&g, P0, cmd), (4, "UBR".to_string()), "{{4}}{{U}}{{B}}{{R}}");
        // six lands (all three colours) are one short
        for n in ["Island", "Swamp", "Mountain"] {
            lands(&mut g, P0, n, 1, false);
        }
        lands(&mut g, P0, "Mountain", 3, false);
        assert!(!cast_commander(&mut g), "six mana");
        assert!(g.player(P0).cmd_in_zone);
        lands(&mut g, P0, "Mountain", 1, false);
        assert!(cast_commander(&mut g), "seven mana");
        assert!(!g.player(P0).cmd_in_zone);
        let t = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).cd == Some(cmd)).unwrap();
        assert!(g.perm(t).on_bf && combat::has_haste(&g, t), "on the battlefield and able to attack at once");
        assert_eq!(g.player(P0).tax, 2, "{{2}} more for the next cast");
        // he dies: back to the command zone, and the next cast costs {2} more
        zones::die(&mut g, t, "destroy").unwrap();
        assert!(g.player(P0).cmd_in_zone, "back in the command zone");
        assert_eq!(parts::cost_of(&g, P0, cmd), (6, "UBR".to_string()));
        for &l in &g.player(P0).lands.clone() {
            g.perm_mut(l).tapped = false;
        }
        assert!(!cast_commander(&mut g), "seven lands: nine mana are needed");
        lands(&mut g, P0, "Mountain", 2, false);
        assert!(cast_commander(&mut g), "nine mana");
        assert_eq!(g.player(P0).tax, 4);
    }

    // ------------------------------------------------------------------ undying (Mikaeus) and a commander
    /// the battlefield permanent of p's commander, if it is there
    fn cmd_perm(g: &Game) -> Option<PermId> {
        let cmd = g.player(P0).cmd;
        g.player(P0).perms.iter().copied().find(|&m| g.perm(m).on_bf && g.perm(m).cd == Some(cmd))
    }

    fn board_with_mikaeus_and_cast_commander() -> Game {
        let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
        set_commander(&mut g, P0, THRAX);
        perm(&mut g, P0, MIKAEUS);
        for n in ["Island", "Swamp", "Mountain"] {
            lands(&mut g, P0, n, 1, false);
        }
        lands(&mut g, P0, "Mountain", 4, false);
        assert!(cast_commander(&mut g));
        g
    }

    #[test]
    fn mikaeus_gives_a_dying_thraximundar_undying_so_he_returns_instead_of_going_to_the_command_zone() {
        // Mikaeus: "Each other non-Human creature you control has undying" (a creature with no +1/+1 counter that dies comes
        // back with one). The commander replacement is the owner's choice (CR 903.9a), and the owner lets undying return him.
        let mut g = board_with_mikaeus_and_cast_commander();
        let t = cmd_perm(&g).unwrap();
        assert_eq!(counters(&g, t), 0, "the AI took no counter: Mikaeus is out");
        zones::die(&mut g, t, "destroy").unwrap();
        let back = cmd_perm(&g).expect("undying returned him");
        assert_ne!(back, t, "a new object");
        assert_eq!(counters(&g, back), 1, "back with a +1/+1 counter");
        assert!(!g.player(P0).cmd_in_zone && g.perm(back).is_cmd, "still the commander, not in the command zone");
        assert_eq!(g.player(P0).tax, 2, "undying is not a cast: no new tax");
        // with the counter he has no undying left: the next death sends him to the command zone
        zones::die(&mut g, back, "destroy").unwrap();
        assert!(cmd_perm(&g).is_none() && g.player(P0).cmd_in_zone);
    }

    #[test]
    fn with_a_counter_already_on_him_he_goes_to_the_command_zone() {
        let mut g = board_with_mikaeus_and_cast_commander();
        let t = cmd_perm(&g).unwrap();
        g.perm_mut(t).plus = 1;
        zones::die(&mut g, t, "destroy").unwrap();
        assert!(cmd_perm(&g).is_none() && g.player(P0).cmd_in_zone, "undying only returns a creature with no counter");
    }

    #[test]
    fn without_mikaeus_a_dying_commander_goes_to_the_command_zone() {
        let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
        set_commander(&mut g, P0, THRAX);
        for n in ["Island", "Swamp", "Mountain"] {
            lands(&mut g, P0, n, 1, false);
        }
        lands(&mut g, P0, "Mountain", 4, false);
        assert!(cast_commander(&mut g));
        let t = cmd_perm(&g).unwrap();
        zones::die(&mut g, t, "destroy").unwrap();
        assert!(cmd_perm(&g).is_none() && g.player(P0).cmd_in_zone);
    }

    // ------------------------------------------------------------------ when the AI casts him
    /// The emet_selch seat with Thraximundar as its commander (what `--swap-commander` builds) against the yshtola and sauron
    /// seats, under the loose profile and the heuristic AI: the round of P0's first cast of its commander, and the lands it
    /// had on the battlefield then. A short game, not a sim: the opponents play their own decks.
    fn first_cast(seed: u64, rounds: u32) -> Option<(u32, usize, i32)> {
        use sim_core::settings::{AiMode, Profile, Settings};
        let db = db();
        let mut me = seat_spec("emet_selch_retired");
        me.commander = db.id(THRAX).unwrap();
        // Pin the former three-colour list: the live deck now has no red mana sources.
        me.ident = sim_core::cards::Colors::from_letters("UBR");
        me.cards = include_str!("fixtures/thraximundar_deck.txt").lines().map(|n| db.id(n).unwrap()).collect();
        let seats = [me, seat_spec("yshtola"), seat_spec("sauron")];
        let mut settings = Settings::new(Profile::Loose, AiMode::Adaptive, 1.0);
        settings.rules = sim_core::format::Rules::COMMANDER;
        let mut g = turn::setup_game(db, registry(), std::sync::Arc::new(settings), seed, &seats, false);
        for r in 1..=rounds {
            g.round = r;
            for i in 0..g.players.len() {
                let p = PlayerId(i as u8);
                if g.player(p).alive && !g.over {
                    turn::play_turn(&mut g, p).unwrap();
                }
                if p == P0 && !g.player(P0).cmd_in_zone {
                    let lands = g.player(P0).lands.len();
                    return Some((r, lands, g.player(P0).tax as i32));
                }
            }
        }
        None
    }

    #[test]
    fn the_ai_casts_him_from_the_command_zone_once_it_has_seven_mana() {
        let mut casts = vec![];
        for seed in 1..=6 {
            let c = first_cast(seed, 14);
            eprintln!("seed {seed}: first cast (round, lands, tax) = {c:?}");
            casts.push(c);
        }
        let cast: Vec<_> = casts.iter().flatten().collect();
        assert!(!cast.is_empty(), "never cast in 14 rounds over six seeds: {casts:?}");
        assert!(cast.iter().all(|&&(_, lands, _)| lands >= 4), "seven mana needs lands and rocks: {casts:?}");
    }

    // ------------------------------------------------------------------ Imotekh the Stormlord
    /// Imotekh has no enters clause: its two Necron Warriors come when artifact cards leave the graveyard (Phaeron,
    /// not modelled), so putting it onto the battlefield makes no token. The generic tok/tokp tags once read the
    /// Phaeron sentence as an enters-with-tokens clause.
    #[test]
    fn imotekh_the_stormlord_makes_no_tokens_as_it_enters() {
        let mut g = table(&["noctis_retired", "mikaeus", "molecule_man"]);
        let before = g.player(P0).perms.len();
        let imotekh = perm(&mut g, P0, "Imotekh the Stormlord");
        assert!(g.perm(imotekh).on_bf && !g.perm(imotekh).token);
        assert_eq!(g.player(P0).perms.len(), before + 1, "only Imotekh entered");
        assert!(
            g.player(P0).perms.iter().all(|&m| !g.perm(m).token || !g.is_creature(m)),
            "no creature token was made"
        );
    }
}
