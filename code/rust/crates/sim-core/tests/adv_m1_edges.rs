//! Independent M1 adversarial positions. Failing assertions state Oracle-required outcomes.
mod play_common;
use play_common::*;
use sim_core::engine::{cast, control, removal, turn, zones};
use sim_core::hooks::Registry;
use sim_core::ids::CardId;
use sim_core::impls::{combos, mikaeus_recursion as mr, sheoldred};
use sim_core::state::Ctx;
use sim_core::testkit::parts;
use std::sync::Arc;

const NM: &str = "Recurring Nightmare";
const FEIGN: &str = "Feign Death";
const PRIEST: &str = "Priest of Gix";
const PAWN: &str = "Pawn of Ulamog";
const ALTAR: &str = "Ashnod's Altar";

fn tbl() -> Game {
    let mut g = table(&["mikaeus", "seph"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn gy(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

fn feign(g: &mut Game, m: PermId) {
    let c = hand(g, P0, &[FEIGN])[0];
    lands(g, P0, "Swamp", 1, false);
    let (n, pips) = parts::cost_of(g, P0, c);
    assert!(parts::pay_spell(g, P0, c, n, &pips, false).unwrap());
    assert!(
        cast::cast_card(g, P0, c, "hand", Ctx { target: Some(m), ..Default::default() })
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
}

fn loop_ix() -> usize {
    combos::combo_index("Recurring Nightmare + Priest of Gix").unwrap()
}

fn loop_board() -> Game {
    let mut g = tbl();
    perm(&mut g, P0, NM);
    perm(&mut g, P0, PAWN);
    perm(&mut g, P0, ALTAR);
    perm(&mut g, P0, "Blood Artist");
    gy(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Dark Confidant");
    g
}

#[test]
fn feign_ai_must_pay_noncreature_spell_tax() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Grave Titan");
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    let c = hand(&mut g, P0, &[FEIGN])[0];
    lands(&mut g, P0, "Swamp", 1, false);
    assert_eq!(parts::cost_of(&g, P0, c), (1, "B".to_string()));
    assert!(!mr::feign_protect(&mut g, P0, m, "destroy").unwrap(), "one Swamp cannot pay {{1}}{{B}}");
    assert!(g.player(P0).hand.contains(&c));
    assert!(!g.perm(m).eot_kw.contains(&mr::FEIGN_KW));
}

#[test]
fn nightmare_loop_cannot_claim_infinite_deaths_under_thalia() {
    let mut g = loop_board();
    perm(&mut g, P1, "Thalia, Guardian of Thraben");
    // A pair makes seven mana but its two taxed recasts cost eight. With no lands or starting mana it is finite.
    assert_eq!(g.player(P0).mana.total(), 0);
    combos::attempt(&mut g, P0, loop_ix() as i64).unwrap();
    assert_eq!(g.winner, None, "a mana-negative loop cannot drain an opponent from 40");
}

#[test]
fn nightmare_loop_cannot_alternate_an_opponents_creature() {
    let mut g = loop_board();
    let own = perms_named(&g, P0, "Dark Confidant")[0];
    zones::exile_perm(&mut g, own).unwrap();
    let stolen = perm(&mut g, P1, "Dark Confidant");
    assert!(control::gain_control(&mut g, P0, stolen, control::Duration::Permanent));
    combos::attempt(&mut g, P0, loop_ix() as i64).unwrap();
    assert_eq!(g.winner, None, "the second creature goes to P1's graveyard and cannot be returned by P0's Nightmare");
}

#[test]
fn nightmare_loop_cannot_alternate_a_borrowed_priest() {
    let mut g = loop_board();
    let priest_card = card(&g, PRIEST);
    g.player_mut(P0).gy.retain(|&c| c != priest_card);
    let priest = perm(&mut g, P1, PRIEST);
    assert!(control::gain_control(&mut g, P0, priest, control::Duration::Permanent));
    gy(&mut g, P0, "Llanowar Elves");
    lands(&mut g, P0, "Swamp", 1, false);
    combos::attempt(&mut g, P0, loop_ix() as i64).unwrap();
    assert_eq!(g.winner, None, "Priest goes to P1's graveyard, so this orientation cannot repeat either");
}

#[test]
fn original_triskelion_catalogue_line_still_works_in_other_decks() {
    for key in ["sheoldred", "noctis_retired"] {
        let mut g = table(&[key, "seph"]);
        perm(&mut g, P0, "Mikaeus, the Unhallowed");
        perm(&mut g, P0, "Triskelion");
        let ix = combos::combo_index("Mikaeus + Triskelion").unwrap();
        assert!(combos::ready(&g, P0, ix));
        combos::attempt(&mut g, P0, ix as i64).unwrap();
        assert_eq!(g.winner, Some(P0));
    }
}

#[test]
#[ignore = "M1-L1: needs zones.rs return order, after the Eldrazi PR"]
fn person_can_choose_feign_return_ahead_of_persist() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Kitchen Finks");
    feign(&mut g, m);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(json!({"do": "pass"}))
        } else if let Some(i) = r.choices.iter().position(|c| c.contains("Feign Death")) {
            Answer::Pick(i)
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h);
    zones::die(&mut g, m, "sac").unwrap();
    let back = perms_named(&g, P0, "Kitchen Finks");
    assert_eq!(back.len(), 1);
    assert!(g.perm(back[0]).tapped, "the controller must be able to resolve Feign Death before persist");
    assert_eq!(g.perm(back[0]).plus, 1);
}

#[test]
fn nightmare_loop_cannot_use_a_suppressed_pawn_and_one_spare_spawn() {
    let mut g = loop_board();
    // A previously created Spawn allows the first recast, but does not make the loop repeatable.
    let pawn = perms_named(&g, P0, PAWN)[0];
    let fodder = perm(&mut g, P0, "Llanowar Elves");
    zones::die(&mut g, fodder, "sac").unwrap();
    g.perm_mut(pawn).neutered = true; // Tishana's Tidebinder's existing suppression representation
    combos::attempt(&mut g, P0, loop_ix() as i64).unwrap();
    assert_eq!(g.winner, None, "Pawn's disabled ability supplies no future Spawn");
}

#[test]
fn feign_returns_tapped_before_enter_triggers_observe_it() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Llanowar Elves");
    feign(&mut g, m);
    // Instrument the entry boundary without replacing the return implementation or changing the position.
    let mut r: Registry = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Llanowar Elves").unwrap().as_enters = Some(|g, _, entered| {
        g.player_mut(P0).stat("adv_entry_observed", 1);
        assert!(g.perm(entered).tapped, "Feign Death says return tapped: enters triggers must already see tapped");
        Ok(())
    });
    g.registry = Arc::new(r);
    zones::die(&mut g, m, "sac").unwrap();
    assert_eq!(g.player(P0).stats.get("adv_entry_observed"), Some(&1));
}

#[test]
fn two_feign_grants_survive_one_countered_dies_trigger() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Grave Titan");
    feign(&mut g, m);
    // Two players can legally cast their own copy on the same creature. These grant two separate triggered abilities.
    let c = hand(&mut g, P1, &[FEIGN])[0];
    lands(&mut g, P1, "Swamp", 1, false);
    assert!(parts::pay_spell(&mut g, P1, c, 0, "B", false).unwrap());
    assert!(
        cast::cast_card(&mut g, P1, c, "hand", Ctx { target: Some(m), ..Default::default() })
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    lands(&mut g, P1, "Island", 3, false);
    zones::die(&mut g, m, "sac").unwrap();
    assert!(has_perm(&g, P1, "Tishana's Tidebinder"), "one trigger was countered");
    assert!(has_perm(&g, P0, "Grave Titan"), "the other independent Feign Death trigger must still return it");
}

#[test]
fn feign_return_preserves_the_physical_clone_card() {
    let mut g = tbl();
    perm(&mut g, P0, "Grave Titan");
    let clone = perm(&mut g, P0, "Phyrexian Metamorph");
    let physical = card(&g, "Phyrexian Metamorph");
    assert_eq!(g.perm(clone).phys, Some(physical));
    feign(&mut g, clone);
    zones::die(&mut g, clone, "sac").unwrap();
    assert!(
        g.player(P0).perms.iter().any(|&m| g.perm(m).phys.or(g.perm(m).cd) == Some(physical)),
        "the physical Metamorph card must return, retaining its ability to enter as a new copy"
    );
}

#[test]
fn commander_sacrifice_pays_cost_and_does_not_become_the_target() {
    let mut g = tbl();
    let nm = perm(&mut g, P0, NM);
    let cmd = g.player(P0).cmd;
    let m = zones::enter(&mut g, P0, cmd, zones::Enter::default()).unwrap();
    g.perm_mut(m).is_cmd = true;
    g.player_mut(P0).cmd_in_zone = false;
    let target = gy(&mut g, P0, PRIEST);
    assert!(!mr::nightmare_targets(&g, P0).contains(&cmd));
    assert!(mr::nightmare_activate(&mut g, P0, nm, target, m).unwrap());
    assert!(g.player(P0).cmd_in_zone);
    assert!(!g.perm(m).on_bf);
    assert!(has_perm(&g, P0, PRIEST));
}

#[test]
fn nightmare_missing_target_fizzles_without_returning_any_other_card() {
    let mut g = tbl();
    let target = gy(&mut g, P0, PRIEST);
    g.player_mut(P0).gy.retain(|&c| c != target);
    g.player_mut(P0).exile.push(target);
    assert_eq!(mr::nightmare_resolve(&mut g, P0, target).unwrap(), None);
    assert!(!has_perm(&g, P0, PRIEST));
}

#[test]
fn feign_exile_and_bounce_do_not_trigger_a_return() {
    for exile in [false, true] {
        let mut g = tbl();
        let m = perm(&mut g, P0, PRIEST);
        feign(&mut g, m);
        if exile {
            zones::exile_perm(&mut g, m).unwrap();
        } else {
            zones::bounce(&mut g, m).unwrap();
        }
        assert!(!has_perm(&g, P0, PRIEST));
        assert_eq!(g.player(P0).stats.get("feign_return"), None);
    }
}

#[test]
fn legacy_return_grants_keep_their_existing_results_without_feign() {
    for (key, tapped) in [("ret_dies_tapped", true), ("ret_dies_suspect", false)] {
        let mut g = tbl();
        let m = perm(&mut g, P0, PRIEST);
        sheoldred::grant_eot(&mut g, m, key);
        zones::die(&mut g, m, "sac").unwrap();
        let back = perms_named(&g, P0, PRIEST);
        assert_eq!(back.len(), 1);
        assert_eq!(g.perm(back[0]).tapped, tapped);
        assert_eq!(g.perm(back[0]).plus, 0);
    }
}

#[test]
fn ai_loop_fixture_finishes_within_four_turns_and_work_budget() {
    for payoff in [false, true] {
        let mut g = loop_board();
        if !payoff {
            let artist = perms_named(&g, P0, "Blood Artist")[0];
            zones::exile_perm(&mut g, artist).unwrap();
        }
        g.work_cap = g.work + 1_000;
        for _ in 0..2 {
            for p in [P0, P1] {
                if g.over {
                    break;
                }
                turn::take_turn(&mut g, p).expect("AI must not exhaust its work budget");
            }
        }
        assert!(g.work <= g.work_cap);
        if payoff {
            assert_eq!(g.winner, Some(P0));
        }
    }
}

#[test]
fn feign_response_hooks_are_state_neutral_when_card_is_absent() {
    for keys in [["mikaeus", "seph"], ["sheoldred", "yshtola"], ["noctis_retired", "captain_sisay"]] {
        let mut g = table(&keys);
        let m = perm(&mut g, P0, "Grave Titan");
        hand(&mut g, P0, &["Malakir Rebirth // Malakir Mire"]);
        lands(&mut g, P0, "Swamp", 3, false);
        let before = format!("{:?}", g);
        assert!(!mr::feign_protect(&mut g, P0, m, "destroy").unwrap());
        mr::feign_wipe(&mut g, P0, "destroy", P1).unwrap();
        assert_eq!(format!("{:?}", g), before, "new calls may not change state, including RNG, without Feign Death");
    }
}

#[test]
fn generic_destroy_response_still_uses_malakir_rebirth() {
    let mut g = table(&["noctis_retired", "seph"]);
    let m = perm(&mut g, P0, "Grave Titan");
    hand(&mut g, P0, &["Malakir Rebirth // Malakir Mire"]);
    lands(&mut g, P0, "Swamp", 1, false);
    removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
    let back = perms_named(&g, P0, "Grave Titan");
    assert_eq!(back.len(), 1);
    assert_ne!(back[0], m);
    assert!(g.perm(back[0]).tapped);
    assert_eq!(g.perm(back[0]).plus, 0);
}
