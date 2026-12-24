//! Thraximundar as the commander of P0 and Marchesa, the Black Rose as an ordinary card in the 99 (the Grixis sacrifice deck
//! after its commander change). Oracle text:
//! - Thraximundar {4}{U}{B}{R}, 6/6 haste: "Whenever Thraximundar attacks, defending player sacrifices a creature of their
//!   choice. Whenever a player sacrifices a creature, you may put a +1/+1 counter on Thraximundar."
//! - Marchesa, the Black Rose {1}{U}{B}{R}, 3/3 Human Wizard: "Dethrone. Other creatures you control have dethrone. Whenever a
//!   creature you control with a +1/+1 counter on it dies, return that card to the battlefield under your control at the
//!   beginning of the next end step."
//! - Mikaeus, the Unhallowed: "Other non-Human creatures you control get +1/+1 and have undying."
//!
//! Expected results come from that text and the comprehensive rules (CR 903.9a: the owner may leave a dying commander in the
//! graveyard instead of moving it to the command zone, so Marchesa's delayed return can find it), not from what the engine
//! did before. Card code: impls/thraximundar.rs, impls/marchesa.rs (`marchesa_dies`, `marchesa_return`), engine/zones.rs.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, combat, removal, turn, zones};
use sim_core::state::Ctx;

mod thraximundar_marchesa_tests {
    use super::*;

    const THRAX: &str = "Thraximundar";
    const MARCHESA: &str = "Marchesa, the Black Rose";
    const MIKAEUS: &str = "Mikaeus, the Unhallowed";

    /// P0 plays the emet_selch deck's seat, with a log kept
    fn tbl() -> Game {
        let mut g = table(&["emet_selch_retired", "yshtola", "sauron"]);
        g.log = Some(vec![]);
        g
    }

    /// Thraximundar becomes P0's commander and is cast from the command zone (tax 2 afterwards); returns his permanent
    fn thrax_commander(g: &mut Game) -> PermId {
        set_commander(g, P0, THRAX);
        let c = card(g, THRAX);
        assert!(
            cast::cast_card(g, P0, c, "cmd", Ctx::default())
                .map(sim_core::engine::cast::CastOutcome::resolved)
                .unwrap()
        );
        cmd_perm(g).expect("Thraximundar is on the battlefield")
    }

    /// the battlefield permanent of P0's commander, if it is there
    fn cmd_perm(g: &Game) -> Option<PermId> {
        let cmd = g.player(P0).cmd;
        g.player(P0).perms.iter().copied().find(|&m| g.perm(m).on_bf && g.perm(m).cd == Some(cmd))
    }

    /// a creature an opponent sacrifices: the counter trigger (AI seat, no Mikaeus) puts a +1/+1 counter on Thraximundar
    fn feed(g: &mut Game) {
        let fodder = token(g, P1, 1);
        zones::die(g, fodder, "sac").unwrap();
    }

    fn log_has(g: &Game, text: &str) -> bool {
        g.log.as_ref().unwrap().iter().any(|l| l.contains(text))
    }

    fn in_gy(g: &Game, name: &str) -> bool {
        g.player(P0).gy.contains(&card(g, name))
    }

    /// the beginning of the next end step (Marchesa's delayed return)
    fn end_step(g: &mut Game) {
        turn::end_step(g, P0).unwrap();
    }

    // ------------------------------------------------------------------ 1 and 2: the commander replacement
    #[test]
    fn marchesa_keeps_a_dying_counter_thraximundar_in_the_graveyard_and_returns_him_a_commander_at_the_end_step() {
        let mut g = tbl();
        let t = thrax_commander(&mut g);
        perm(&mut g, P0, MARCHESA);
        assert!(g.marchesa_on, "she entered");
        assert!(!g.player(P0).is_commander(card(&g, MARCHESA)), "Marchesa is an ordinary card now");
        feed(&mut g);
        assert_eq!(g.perm(t).plus, 1, "the counter came from a real sacrifice");
        assert_eq!(g.player(P0).tax, 2, "one cast from the command zone so far");

        zones::die(&mut g, t, "sac").unwrap(); // an outlet
        assert!(!g.perm(t).on_bf && cmd_perm(&g).is_none());
        assert!(!g.player(P0).cmd_in_zone, "he is NOT put in the command zone");
        assert!(in_gy(&g, THRAX), "he waits in the graveyard");
        assert_eq!(g.marchesa_due.len(), 1, "Marchesa's return is waiting for the end step");
        assert!(log_has(&g, "Marchesa: Thraximundar returns at the beginning of the next end step"));

        end_step(&mut g);
        let back = cmd_perm(&g).expect("he is back on the battlefield");
        assert_ne!(back, t, "a new object");
        assert!(g.perm(back).on_bf && g.perm(back).owner == P0 && g.player(P0).perms.contains(&back));
        assert!(g.perm(back).is_cmd, "still the commander");
        assert_eq!(g.perm(back).plus, 0, "no counter: it is a new object");
        assert!(!g.player(P0).cmd_in_zone && !in_gy(&g, THRAX));
        assert_eq!(g.player(P0).tax, 2, "commander tax unchanged: Marchesa's return is not a cast");
        assert_eq!(g.player(P0).tax / 2, 1, "the commander-cast count is unchanged");
        assert!(g.marchesa_due.is_empty());
        assert!(log_has(&g, "Marchesa returns Thraximundar to the battlefield"));
        assert_eq!(g.player(P0).stats.get(&sim_core::sym::intern("marchesa_returns")).copied(), Some(1));
    }

    #[test]
    fn without_marchesa_a_dying_counter_thraximundar_goes_to_the_command_zone() {
        let mut g = tbl();
        let t = thrax_commander(&mut g);
        feed(&mut g);
        assert_eq!(g.perm(t).plus, 1);
        zones::die(&mut g, t, "sac").unwrap();
        assert!(g.player(P0).cmd_in_zone, "back in the command zone");
        assert!(!in_gy(&g, THRAX) && g.marchesa_due.is_empty());
        end_step(&mut g);
        assert!(cmd_perm(&g).is_none(), "nothing brings him back at the end step");
        assert!(g.player(P0).cmd_in_zone);
        assert_eq!(g.player(P0).tax, 2, "casting him again costs 2 more, as before");
    }

    // ------------------------------------------------------------------ 3: undying, then Marchesa
    #[test]
    fn under_mikaeus_and_marchesa_undying_returns_him_first_and_marchesa_the_second_time() {
        let mut g = tbl();
        let t = thrax_commander(&mut g);
        perm(&mut g, P0, MARCHESA);
        perm(&mut g, P0, MIKAEUS);
        assert_eq!(g.perm(t).plus, 0);

        // first death: no counter, so Mikaeus's undying returns him at once with a counter
        zones::die(&mut g, t, "destroy").unwrap();
        let once = cmd_perm(&g).expect("undying returned him");
        assert_ne!(once, t);
        assert_eq!(g.perm(once).plus, 1, "back with a +1/+1 counter");
        assert!(g.perm(once).is_cmd && !g.player(P0).cmd_in_zone);
        assert!(g.marchesa_due.is_empty(), "he had no counter when he died: Marchesa's trigger did not happen");
        assert_eq!(g.player(P0).tax, 2, "undying is not a cast");

        // second death: he has a counter, so no undying; Marchesa returns him at the end step
        zones::die(&mut g, once, "destroy").unwrap();
        assert!(cmd_perm(&g).is_none());
        assert!(!g.player(P0).cmd_in_zone && in_gy(&g, THRAX), "left in the graveyard for Marchesa");
        assert_eq!(g.marchesa_due.len(), 1);
        end_step(&mut g);
        let twice = cmd_perm(&g).expect("Marchesa returned him");
        assert!(g.perm(twice).is_cmd && !g.player(P0).cmd_in_zone && !in_gy(&g, THRAX));
        assert_eq!(g.perm(twice).plus, 0, "a new object again: undying is available once more");
        assert_eq!(g.player(P0).tax, 2, "tax unchanged through both returns");
        assert!(log_has(&g, "Marchesa returns Thraximundar to the battlefield"));
    }

    // ------------------------------------------------------------------ 4: Marchesa cast from hand
    #[test]
    fn marchesa_cast_from_hand_turns_on_the_return_for_a_later_counter_death() {
        let mut g = tbl();
        let t = thrax_commander(&mut g);
        assert!(!g.marchesa_on, "no Marchesa has entered yet");
        let m = hand(&mut g, P0, &[MARCHESA])[0];
        assert!(
            cast::cast_card(&mut g, P0, m, "hand", Ctx::default())
                .map(sim_core::engine::cast::CastOutcome::resolved)
                .unwrap()
        );
        assert!(g.marchesa_on, "set when she enters");
        assert!(has_perm(&g, P0, MARCHESA) && !g.player(P0).hand.contains(&m));
        assert_eq!(g.player(P0).tax, 2, "casting an ordinary card does not touch the commander's tax");
        feed(&mut g);
        assert_eq!(g.perm(t).plus, 1);
        zones::die(&mut g, t, "destroy").unwrap();
        assert!(!g.player(P0).cmd_in_zone && in_gy(&g, THRAX));
        end_step(&mut g);
        let back = cmd_perm(&g).expect("returned");
        assert!(g.perm(back).is_cmd && !g.player(P0).cmd_in_zone);
    }

    // ------------------------------------------------------------------ 5: a wipe
    /// Marchesa and a counter-bearing Thraximundar die in one Damnation; `thrax_first` is the order they entered in, so the
    /// order the engine kills them in
    fn wipe_with(thrax_first: bool) {
        let mut g = tbl();
        let t;
        if thrax_first {
            t = thrax_commander(&mut g);
            perm(&mut g, P0, MARCHESA);
        } else {
            perm(&mut g, P0, MARCHESA);
            t = thrax_commander(&mut g);
        }
        feed(&mut g);
        assert_eq!(g.perm(t).plus, 1);
        let wrath = card(&g, "Damnation");
        removal::apply_wipe(&mut g, P1, "destroy", Some(wrath), &Ctx::default()).unwrap();
        let first = if thrax_first { "Thraximundar first" } else { "Marchesa first" };
        assert!(cmd_perm(&g).is_none() && !has_perm(&g, P0, MARCHESA), "both died ({first})");
        assert!(!g.player(P0).cmd_in_zone, "not in the command zone ({first})");
        assert!(in_gy(&g, THRAX) && in_gy(&g, MARCHESA), "both in the graveyard ({first})");
        assert_eq!(g.marchesa_due.len(), 1, "only Thraximundar is due: she had no counter ({first})");
        end_step(&mut g);
        let back = cmd_perm(&g).unwrap_or_else(|| panic!("Thraximundar returned ({first})"));
        assert!(g.perm(back).is_cmd && g.perm(back).owner == P0, "{first}");
        assert!(in_gy(&g, MARCHESA) && !has_perm(&g, P0, MARCHESA), "Marchesa stays dead ({first})");
        assert_eq!(g.player(P0).tax, 2, "{first}");
    }

    #[test]
    fn a_wipe_returns_a_counter_thraximundar_that_dies_before_marchesa() {
        wipe_with(true);
    }

    #[test]
    fn a_wipe_returns_a_counter_thraximundar_that_dies_after_marchesa_looking_back() {
        wipe_with(false);
    }

    // ------------------------------------------------------------------ 6: Marchesa herself
    #[test]
    fn marchesa_without_a_counter_dies_to_the_graveyard_and_stays_there() {
        let mut g = tbl();
        thrax_commander(&mut g);
        let m = perm(&mut g, P0, MARCHESA);
        zones::die(&mut g, m, "destroy").unwrap();
        assert!(in_gy(&g, MARCHESA), "not a commander: the graveyard");
        assert!(!g.player(P0).cmd_in_zone && g.player(P0).cmd == card(&g, THRAX));
        assert!(g.marchesa_due.is_empty());
        end_step(&mut g);
        assert!(!has_perm(&g, P0, MARCHESA) && in_gy(&g, MARCHESA));
    }

    #[test]
    fn marchesa_with_a_counter_returns_herself_as_an_ordinary_card_not_a_commander() {
        let mut g = tbl();
        thrax_commander(&mut g);
        let m = perm(&mut g, P0, MARCHESA);
        g.perm_mut(m).plus = 1;
        zones::die(&mut g, m, "destroy").unwrap();
        assert!(in_gy(&g, MARCHESA) && !g.player(P0).cmd_in_zone);
        assert_eq!(g.marchesa_due.len(), 1);
        end_step(&mut g);
        let back = perms_named(&g, P0, MARCHESA);
        assert_eq!(back.len(), 1, "she came back");
        assert!(!g.perm(back[0]).is_cmd, "she is not the commander");
        assert_eq!(g.perm(back[0]).plus, 0);
        assert!(!in_gy(&g, MARCHESA));
    }

    // ------------------------------------------------------------------ 7: the AI's decline rule
    #[test]
    fn the_ai_declines_the_counter_with_mikaeus_out_even_when_marchesa_is_out_too() {
        // `declines_counter` (impls/thraximundar.rs) looks only for Mikaeus: it does not ask whether Marchesa would return
        // a counter-bearing Thraximundar. This documents what the code does (see the handoff for whether it is sensible).
        let mut g = tbl();
        let t = thrax_commander(&mut g);
        perm(&mut g, P0, MARCHESA);
        perm(&mut g, P0, MIKAEUS);
        feed(&mut g);
        assert_eq!(g.perm(t).plus, 0, "declined: Marchesa out does not change the rule");
        // with Marchesa alone the AI takes it
        let mut h = tbl();
        let u = thrax_commander(&mut h);
        perm(&mut h, P0, MARCHESA);
        feed(&mut h);
        assert_eq!(h.perm(u).plus, 1);
    }

    // ------------------------------------------------------------------ 8: dethrone
    #[test]
    fn marchesas_dethrone_gives_him_a_counter_for_attacking_the_life_leader_and_he_then_returns() {
        let mut g = tbl();
        let t = thrax_commander(&mut g);
        perm(&mut g, P0, MARCHESA);
        g.player_mut(P0).life = 30;
        g.player_mut(P1).life = 40; // the player with the most life
        g.player_mut(P2).life = 25;
        combat::attack_triggers(&mut g, P0, &[t], P1).unwrap(); // P1 has no creature: no edict, so no sacrifice counter
        assert_eq!(g.perm(t).plus, 1, "dethrone from Marchesa: other creatures you control have dethrone");
        zones::die(&mut g, t, "destroy").unwrap();
        assert!(!g.player(P0).cmd_in_zone && in_gy(&g, THRAX));
        end_step(&mut g);
        let back = cmd_perm(&g).expect("returned");
        assert!(g.perm(back).is_cmd && g.perm(back).plus == 0);
        assert_eq!(g.player(P0).tax, 2);
    }

    #[test]
    fn dethrone_gives_nothing_for_attacking_a_player_who_does_not_have_the_most_life() {
        let mut g = tbl();
        let t = thrax_commander(&mut g);
        perm(&mut g, P0, MARCHESA);
        g.player_mut(P0).life = 30;
        g.player_mut(P1).life = 20;
        g.player_mut(P2).life = 40;
        combat::attack_triggers(&mut g, P0, &[t], P1).unwrap();
        assert_eq!(g.perm(t).plus, 0);
    }
}
