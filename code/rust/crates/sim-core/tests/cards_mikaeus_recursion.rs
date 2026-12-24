//! The Mikaeus deck's two recursion cards, engine and AI side (impls/mikaeus_recursion.rs, impls/mikaeus_trisk.rs). Every
//! expectation follows the card's Oracle text, not what the engine printed. The person's side is in
//! `practice_mikaeus_recursion.rs`.
//!
//! - Recurring Nightmare {2}{B} enchantment: "Sacrifice a creature, Return this enchantment to its owner's hand: Return
//!   target creature card from your graveyard to the battlefield. Activate only as a sorcery."
//!   (The target is chosen before the costs are paid, so the creature that is sacrificed is never the target.)
//! - Feign Death {B} instant: "Until end of turn, target creature gains 'When this creature dies, return it to the
//!   battlefield tapped under its owner's control with a +1/+1 counter on it.'"
//! - Rule 0 loop 3 (JD's guide): Recurring Nightmare + Priest of Gix + Pawn of Ulamog + Ashnod's Altar.

mod play_common;
use play_common::*;
use sim_core::engine::control::{self, Duration};
use sim_core::engine::zones;
use sim_core::hooks::Opt;
use sim_core::ids::CardId;
use sim_core::impls::combos;
use sim_core::impls::mikaeus_recursion as mr;
use sim_core::state::Step;
use sim_core::testkit::parts;

const NM: &str = "Recurring Nightmare";
const FEIGN: &str = "Feign Death";
const PRIEST: &str = "Priest of Gix";
const PAWN: &str = "Pawn of Ulamog";
const ALTAR: &str = "Ashnod's Altar";
const MIKAEUS: &str = "Mikaeus, the Unhallowed";
const LOOP: &str = "Recurring Nightmare + Priest of Gix";

fn tbl() -> Game {
    let mut g = table(&["mikaeus", "seph"]);
    // These scenarios exercise Mikaeus as commander, as before the live list switched to Bontu; live again since 2026-12-19.
    let cmd = take(&mut g, P0, MIKAEUS);
    g.player_mut(P0).cmd = cmd;
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn to_gy(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

fn in_hand(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).hand.iter().any(|&c| &*g.db.get(c).name == name)
}

fn opts_at(g: &mut Game, src: PermId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(g.perm(src).card()).unwrap().options.expect("an options hook");
    f(g, src, P0, post).unwrap()
}

fn opts(g: &mut Game, src: PermId) -> Vec<Opt> {
    opts_at(g, src, Some(false))
}

fn run(g: &mut Game, o: &Opt) -> bool {
    sim_core::ai::act::perform(g, P0, o.act.as_ref().unwrap()).unwrap()
}

fn spawns(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).token && g.perm(m).ttypes.contains(&"spawn")).count()
}

/// the Nightmare out, Pawn of Ulamog out, a cheap nontoken creature to sacrifice and a worthwhile creature card in the
/// graveyard
fn board() -> (Game, PermId, PermId, CardId) {
    let mut g = tbl();
    let nm = perm(&mut g, P0, NM);
    perm(&mut g, P0, PAWN);
    let fodder = perm(&mut g, P0, "Llanowar Elves");
    let target = to_gy(&mut g, P0, "Grave Titan");
    (g, nm, fodder, target)
}

// ================================================================== Recurring Nightmare
#[test]
fn n1_an_activation_returns_the_target_and_the_nightmare_goes_to_its_owners_hand() {
    let (mut g, nm, fodder, titan) = board();
    let o = opts(&mut g, nm);
    assert_eq!(o.len(), 1, "one value activation");
    let elves = g.perm(fodder).card();
    assert!(run(&mut g, &o[0]));
    assert!(in_hand(&g, P0, NM), "the Nightmare went back to its owner's hand");
    assert!(!g.perm(nm).on_bf);
    assert!(in_gy(&g, P0, "Llanowar Elves"), "the sacrificed creature is in the graveyard");
    assert!(g.player(P0).gy.contains(&elves));
    assert!(has_perm(&g, P0, "Grave Titan"), "the target entered");
    assert!(!g.player(P0).gy.contains(&titan));
    assert_eq!(spawns(&g, P0), 1, "Pawn of Ulamog saw the sacrifice");
}

#[test]
fn n2_the_sacrificed_creature_is_never_the_target() {
    // one creature on the battlefield and no creature card in the graveyard: there is nothing to return
    let mut g = tbl();
    let nm = perm(&mut g, P0, NM);
    let e = perm(&mut g, P0, "Llanowar Elves");
    assert!(
        mr::nightmare_targets(&g, P0).is_empty(),
        "the creature on the battlefield is not a creature card in the graveyard"
    );
    assert!(opts(&mut g, nm).is_empty());
    assert!(!mr::nightmare_can_activate(&g, P1, nm));
    // with a card in the graveyard, the targets are read before any cost is paid and never hold the fodder's card
    let t = to_gy(&mut g, P0, "Grave Titan");
    let targets = mr::nightmare_targets(&g, P0);
    assert_eq!(targets, vec![t]);
    assert!(!targets.contains(&g.perm(e).card()));
    // and the activation refuses a fodder that is not a creature p controls
    assert!(!mr::nightmare_pay(&mut g, P0, nm, nm).unwrap(), "the Nightmare is not a creature");
    assert!(g.perm(nm).on_bf, "nothing was paid");
}

#[test]
fn n3_sorcery_timing_only() {
    let (mut g, nm, _f, _t) = board();
    assert_eq!(opts(&mut g, nm).len(), 1);
    g.step = Step::Main2;
    assert_eq!(opts(&mut g, nm).len(), 1, "the second main phase counts");
    g.step = Step::Combat;
    assert!(opts(&mut g, nm).is_empty(), "not in combat");
    g.step = Step::Main1;
    g.responding = 1;
    assert!(opts(&mut g, nm).is_empty(), "not with something waiting to resolve");
    g.responding = 0;
    g.active = Some(P1);
    assert!(opts(&mut g, nm).is_empty(), "not on an opponent's turn");
    g.active = Some(P0);
    assert!(opts_at(&mut g, nm, None).is_empty(), "not in the end-of-turn window");
}

#[test]
fn n4_graveyard_hate_in_response_exiles_the_target_and_the_costs_stay_paid() {
    let (mut g, nm, _f, titan) = board();
    perm(&mut g, P1, "Tormod's Crypt");
    let o = opts(&mut g, nm);
    assert!(run(&mut g, &o[0]), "the AI used the ability");
    assert!(g.player(P0).exile.contains(&titan), "the graveyard was exiled in response");
    assert!(!has_perm(&g, P0, "Grave Titan"), "nothing entered");
    assert!(in_hand(&g, P0, NM), "the costs stay paid: the Nightmare is in the hand");
    assert!(!g.perm(nm).on_bf);
}

#[test]
fn n5_a_stifle_type_answer_counters_the_ability_and_the_costs_stay_paid() {
    let (mut g, nm, _f, titan) = board();
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    lands(&mut g, P1, "Island", 3, false);
    let o = opts(&mut g, nm);
    assert!(run(&mut g, &o[0]));
    assert!(has_perm(&g, P1, "Tishana's Tidebinder"), "the Tidebinder was cast to counter the ability");
    assert!(g.player(P0).gy.contains(&titan), "the target stayed in the graveyard");
    assert!(!has_perm(&g, P0, "Grave Titan"));
    assert!(in_hand(&g, P0, NM), "the Nightmare was returned as a cost");
    assert!(in_gy(&g, P0, "Llanowar Elves"), "and the creature was sacrificed");
}

#[test]
fn n6_with_mikaeus_out_a_counterless_non_human_returns_by_undying_and_the_target_enters_too() {
    let mut g = tbl();
    perm(&mut g, P0, MIKAEUS);
    let nm = perm(&mut g, P0, NM);
    let gm = perm(&mut g, P0, "Gray Merchant of Asphodel"); // a Zombie: no +1/+1 counter, not a Human
    let t = to_gy(&mut g, P0, "Grave Titan");
    assert!(mr::nightmare_activate(&mut g, P0, nm, t, gm).unwrap());
    assert!(has_perm(&g, P0, "Grave Titan"));
    let back = perms_named(&g, P0, "Gray Merchant of Asphodel");
    assert_eq!(back.len(), 1, "undying brought it back");
    assert_eq!(g.perm(back[0]).plus, 1, "with a +1/+1 counter");
    assert!(in_hand(&g, P0, NM));
}

#[test]
fn n7_pithing_needle_naming_it_means_no_option_and_no_activation() {
    let (mut g, nm, _f, _t) = board();
    assert_eq!(opts(&mut g, nm).len(), 1);
    let n = perm(&mut g, P1, "Pithing Needle");
    let c = card(&g, NM);
    g.perm_mut(n).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
    assert!(opts(&mut g, nm).is_empty());
    assert!(!mr::nightmare_can_activate(&g, P0, nm));
}

#[test]
fn n8_a_commander_card_in_the_graveyard_returns_and_is_still_the_commander() {
    let mut g = tbl();
    let nm = perm(&mut g, P0, NM);
    let f = token(&mut g, P0, 1);
    let cmd = g.player(P0).cmd;
    g.player_mut(P0).gy.push(cmd);
    assert!(mr::nightmare_targets(&g, P0).contains(&cmd));
    assert!(mr::nightmare_activate(&mut g, P0, nm, cmd, f).unwrap());
    let m = perms_named(&g, P0, MIKAEUS)[0];
    assert!(g.perm(m).is_cmd, "it is still the commander");
}

#[test]
fn n9_a_borrowed_nightmare_goes_to_its_owners_hand() {
    let mut g = tbl();
    let nm = perm(&mut g, P1, NM);
    // P0 controls P1's Nightmare (the control change: owner is the controller, orig the owner)
    assert!(control::gain_control(&mut g, P0, nm, Duration::Permanent));
    assert_eq!(g.perm(nm).orig, P1);
    let f = token(&mut g, P0, 1);
    let t = to_gy(&mut g, P0, "Grave Titan");
    assert!(mr::nightmare_activate(&mut g, P0, nm, t, f).unwrap());
    assert!(in_hand(&g, P1, NM), "it went to its owner's hand");
    assert!(!in_hand(&g, P0, NM));
}

#[test]
fn n10_once_a_turn_for_the_ais_value_activations() {
    let (mut g, nm, _f, _t) = board();
    let o = opts(&mut g, nm);
    assert!(run(&mut g, &o[0]));
    // cast it again and give it another line: the guard still holds this turn
    let c = g.player(P0).hand.iter().copied().find(|&c| &*g.db.get(c).name == NM).unwrap();
    g.player_mut(P0).hand.retain(|&x| x != c);
    let nm2 = zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    perm(&mut g, P0, "Llanowar Elves");
    to_gy(&mut g, P0, "Sheoldred, the Apocalypse");
    assert!(opts(&mut g, nm2).is_empty(), "one value activation a turn");
}

#[test]
fn n11_the_nightmare_in_hand_is_cast_when_it_has_a_line_and_held_otherwise() {
    let mut g = tbl();
    let c = hand(&mut g, P0, &[NM])[0];
    perm(&mut g, P0, "Llanowar Elves");
    let prio = g.registry.get(c).unwrap().prio.expect("a prio hook");
    assert_eq!(prio(&g, P0, c), 0, "no creature card in the graveyard: hold it");
    to_gy(&mut g, P0, "Grave Titan");
    assert_eq!(prio(&g, P0, c), 60, "a line exists");
}

// ================================================================== Rule 0 loop 3
/// the loop's board: the Nightmare, Pawn, the Altar, a death payoff and Priest of Gix in the graveyard, Dark Confidant as
/// the second creature
fn loop_board() -> (Game, PermId) {
    let mut g = tbl();
    let nm = perm(&mut g, P0, NM);
    perm(&mut g, P0, PAWN);
    perm(&mut g, P0, ALTAR);
    perm(&mut g, P0, "Blood Artist");
    to_gy(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Dark Confidant");
    (g, nm)
}

fn loop_ix() -> usize {
    combos::combo_index(LOOP).expect("the loop is a catalogue line")
}

#[test]
fn l1_the_loop_is_offered_and_wins() {
    let (mut g, _nm) = loop_board();
    assert!(combos::ready(&g, P0, loop_ix()));
    let o = combos::combo_options(&mut g, P0, 0.0, Some(false)).unwrap();
    assert!(o.iter().any(|x| x.label.contains(LOOP)), "{:?}", o.iter().map(|x| &x.label).collect::<Vec<_>>());
    assert!(combos::attempt(&mut g, P0, loop_ix() as i64).unwrap());
    assert_eq!(g.winner, Some(P0));
}

#[test]
fn l2_not_ready_with_the_wrong_altar_or_without_a_payoff() {
    let (mut g, _nm) = loop_board();
    // Phyrexian Altar in place of Ashnod's
    let altar = perms_named(&g, P0, ALTAR)[0];
    zones::die(&mut g, altar, "sba").unwrap();
    perm(&mut g, P0, "Phyrexian Altar");
    assert!(!combos::ready(&g, P0, loop_ix()), "Phyrexian Altar is a different loop");
    // no payoff and X is not Gray Merchant
    let (mut g, _nm) = loop_board();
    let ba = perms_named(&g, P0, "Blood Artist")[0];
    zones::die(&mut g, ba, "sba").unwrap();
    assert!(!combos::ready(&g, P0, loop_ix()), "no death payoff");
    // Gray Merchant as the second creature is its own payoff
    let dc = perms_named(&g, P0, "Dark Confidant")[0];
    zones::die(&mut g, dc, "sba").unwrap();
    perm(&mut g, P0, "Gray Merchant of Asphodel");
    assert!(combos::ready(&g, P0, loop_ix()));
}

#[test]
fn l3_from_the_other_side_it_needs_a_black_mana() {
    let (mut g, _nm) = loop_board();
    // Priest of Gix on the battlefield, a creature card in the graveyard
    let c = g.player(P0).gy.iter().copied().find(|&c| &*g.db.get(c).name == PRIEST).unwrap();
    g.player_mut(P0).gy.retain(|&x| x != c);
    zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.player_mut(P0).mana.clear();
    let dc = perms_named(&g, P0, "Dark Confidant")[0];
    zones::die(&mut g, dc, "sba").unwrap();
    g.player_mut(P0).mana.clear();
    assert!(!combos::ready(&g, P0, loop_ix()), "no {{B}} for the first recast");
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(combos::ready(&g, P0, loop_ix()));
}

#[test]
fn l4_a_countered_recast_stops_the_line_with_one_real_activation_done() {
    // whether the AI counters is a roll: over a few seeds it does at least once, and then the line stops
    let mut countered = 0;
    for seed in 0..16u64 {
        let mut g = table_with(&["mikaeus", "seph"], seed, 40);
        g.active = Some(P0);
        g.step = Step::Main1;
        let nm = perm(&mut g, P0, NM);
        perm(&mut g, P0, PAWN);
        perm(&mut g, P0, ALTAR);
        perm(&mut g, P0, "Blood Artist");
        to_gy(&mut g, P0, PRIEST);
        perm(&mut g, P0, "Dark Confidant");
        hand(&mut g, P1, &["Counterspell"]);
        lands(&mut g, P1, "Island", 2, false);
        combos::attempt(&mut g, P0, loop_ix() as i64).unwrap();
        if g.player(P1).gy.contains(&card(&g, "Counterspell")) {
            countered += 1;
            assert_eq!(g.winner, None, "the line was stopped");
            assert!(has_perm(&g, P0, PRIEST), "the first activation was real: Priest of Gix is back");
            assert!(in_gy(&g, P0, "Dark Confidant"), "and the other creature was sacrificed");
            assert!(!g.perm(nm).on_bf, "the Nightmare was returned to the hand as a cost");
            assert!(!has_perm(&g, P0, NM), "and the recast was countered");
        }
    }
    assert!(countered >= 1, "the AI counters the recast sometimes");
}

#[test]
fn l5_a_stifle_on_the_first_activation_stops_it() {
    let (mut g, _nm) = loop_board();
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    lands(&mut g, P1, "Island", 3, false);
    combos::attempt(&mut g, P0, loop_ix() as i64).unwrap();
    assert_eq!(g.winner, None);
    assert!(!has_perm(&g, P0, PRIEST), "the ability was countered");
    assert!(in_gy(&g, P0, "Dark Confidant"), "the costs stayed paid");
}

#[test]
fn l6_removing_a_key_piece_in_the_permanent_window_stops_it() {
    let mut stopped = 0;
    for seed in 0..8u64 {
        let mut g = table_with(&["mikaeus", "seph"], seed, 40);
        g.active = Some(P0);
        g.step = Step::Main1;
        perm(&mut g, P0, NM);
        perm(&mut g, P0, PAWN);
        perm(&mut g, P0, ALTAR);
        perm(&mut g, P0, "Blood Artist");
        to_gy(&mut g, P0, PRIEST);
        perm(&mut g, P0, "Dark Confidant");
        lands(&mut g, P1, "Plains", 1, false);
        hand(&mut g, P1, &["Swords to Plowshares"]);
        combos::attempt(&mut g, P0, loop_ix() as i64).unwrap();
        if g.winner.is_none() {
            stopped += 1;
        }
    }
    assert!(stopped >= 6, "instant-speed removal on a key piece stops the line ({stopped}/8)");
}

#[test]
fn l7b_a_one_spell_a_turn_lock_means_not_ready_and_no_win() {
    for lock in ["Rule of Law", "Eidolon of Rhetoric", "Archon of Emeria", "Deafening Silence"] {
        let (mut g, _nm) = loop_board();
        assert!(combos::ready(&g, P0, loop_ix()));
        perm(&mut g, P1, lock);
        assert!(!combos::ready(&g, P0, loop_ix()), "{lock}: the Nightmare could not be cast a second time");
        combos::attempt(&mut g, P0, loop_ix() as i64).unwrap();
        assert_eq!(g.winner, None, "{lock}");
    }
}

#[test]
fn l7_rest_in_peace_or_hushbringer_means_not_ready() {
    for blocker in ["Rest in Peace", "Hushbringer"] {
        let (mut g, _nm) = loop_board();
        assert!(combos::ready(&g, P0, loop_ix()));
        perm(&mut g, P1, blocker);
        assert!(!combos::ready(&g, P0, loop_ix()), "{blocker}");
    }
}

#[test]
fn l8_pawn_is_checked_in_ready_and_not_named_in_the_groups() {
    let g = tbl();
    // Pawn is checked in `ready`, not named in the line's groups (open question Q3). It is a piece already, through the
    // Teysa catalogue line, so the pool decks' baseline does not depend on this choice
    let line = combos::all()[loop_ix()];
    assert!(line.groups.iter().all(|grp| !grp.contains(&PAWN)));
    assert!(sim_core::cardcode::is_combo_piece(&g, card(&g, PAWN)), "Pawn was a piece before this line");
    assert!(sim_core::cardcode::is_combo_piece(&g, card(&g, ALTAR)));
    assert!(sim_core::cardcode::is_combo_piece(&g, card(&g, PRIEST)));
    assert!(sim_core::cardcode::is_combo_piece(&g, card(&g, NM)));
}

#[test]
fn l9_with_mikaeus_out_and_a_non_human_creature_it_is_still_ready_and_wins() {
    let (mut g, _nm) = loop_board();
    // the board's Dark Confidant is a Human (Mikaeus's undying skips it): swap it for a creature that is not
    let human = perms_named(&g, P0, "Dark Confidant")[0];
    sim_core::engine::zones::exile_perm(&mut g, human).unwrap();
    let elves = perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P0, MIKAEUS);
    assert!(!g.db.get(g.perm(elves).card()).tag(sim_core::tag::Tag::Human));
    assert!(combos::ready(&g, P0, loop_ix()));
    assert!(combos::attempt(&mut g, P0, loop_ix() as i64).unwrap());
    assert_eq!(g.winner, Some(P0));
}

#[test]
fn l10_the_index_of_the_existing_lines_is_kept_and_the_new_line_follows_the_triskelion_line() {
    let a = combos::combo_index("Sanguine Bond").unwrap();
    assert_eq!(combos::all()[a].name, "Sanguine Bond + Exquisite Blood");
    let t = combos::combo_index("Mikaeus + Triskelion").unwrap();
    assert_eq!(loop_ix(), t + 1, "the new line sits in the mikaeus_trisk slice, after the Triskelion line");
    assert!(a < t);
}

// ================================================================== Feign Death
/// P0's creature with Feign Death cast on it through the real cast path
fn feign_on(g: &mut Game, m: PermId) {
    let c = hand(g, P0, &[FEIGN])[0];
    lands(g, P0, "Swamp", 1, false);
    assert!(parts::pay_spell(g, P0, c, 0, "B", false).unwrap());
    assert!(
        sim_core::engine::cast::cast_card(
            g,
            P0,
            c,
            "hand",
            sim_core::state::Ctx { target: Some(m), ..Default::default() }
        )
        .map(sim_core::engine::cast::CastOutcome::resolved)
        .unwrap()
    );
}

fn die_of(g: &mut Game, m: PermId, cause: &'static str) {
    zones::die(g, m, cause).unwrap();
}

#[test]
fn f1_destroyed_it_returns_tapped_with_one_counter_as_a_new_object_and_its_enters_trigger_fires_again() {
    let mut g = tbl();
    let gm = perm(&mut g, P0, "Gray Merchant of Asphodel");
    let life = g.player(P1).life;
    feign_on(&mut g, gm);
    die_of(&mut g, gm, "destroy");
    let back = perms_named(&g, P0, "Gray Merchant of Asphodel");
    assert_eq!(back.len(), 1);
    assert_ne!(back[0], gm, "a new object");
    assert!(g.perm(back[0]).tapped);
    assert_eq!(g.perm(back[0]).plus, 1, "exactly one +1/+1 counter");
    assert_eq!(g.perm(back[0]).orig, P0);
    assert!(!g.perm(back[0]).undying, "it is not an undying return");
    assert!(g.player(P1).life < life, "Gray Merchant drained again as it came back");
}

#[test]
fn f2_the_grant_ends_at_end_of_turn() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    feign_on(&mut g, m);
    assert!(g.perm(m).eot_kw.contains(&mr::FEIGN_KW));
    sim_core::engine::turn::step_start(&mut g, P1).unwrap(); // the next turn: until end of turn is over
    assert!(!g.perm(m).eot_kw.contains(&mr::FEIGN_KW), "the grant is gone");
    die_of(&mut g, m, "destroy");
    assert!(!has_perm(&g, P0, "Gray Merchant of Asphodel"));
    assert!(in_gy(&g, P0, "Gray Merchant of Asphodel"), "it stays dead");
}

#[test]
fn f3_a_token_does_not_return() {
    let mut g = tbl();
    let t = token(&mut g, P0, 2);
    sim_core::impls::sheoldred::grant_eot(&mut g, t, mr::FEIGN_KW);
    die_of(&mut g, t, "destroy");
    assert!(g.player(P0).perms.iter().all(|&m| !g.perm(m).on_bf || !g.perm(m).token || m != t));
    assert!(!g.perm(t).on_bf);
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count(), 0);
    assert_eq!(g.player(P0).stats.get("feign_return"), None, "the return path never ran for a token");
}

#[test]
fn f4_exile_or_rest_in_peace_means_no_return() {
    // exile
    let mut g = tbl();
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    feign_on(&mut g, m);
    zones::exile_perm(&mut g, m).unwrap();
    assert!(!has_perm(&g, P0, "Gray Merchant of Asphodel"));
    // Rest in Peace: it dies into exile
    let mut g = tbl();
    perm(&mut g, P1, "Rest in Peace");
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    assert!(!has_perm(&g, P0, "Gray Merchant of Asphodel"));
}

#[test]
fn f5_with_undying_it_returns_once_untapped_with_one_counter() {
    let mut g = tbl();
    perm(&mut g, P0, MIKAEUS);
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel"); // a non-Human with no counter: undying will return it
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    let back = perms_named(&g, P0, "Gray Merchant of Asphodel");
    assert_eq!(back.len(), 1, "only one copy on the battlefield");
    assert!(!g.perm(back[0]).tapped, "undying went first: untapped");
    assert_eq!(g.perm(back[0]).plus, 1);
}

#[test]
fn f6_a_non_human_that_already_has_its_counter_returns_tapped_with_a_new_one() {
    let mut g = tbl();
    perm(&mut g, P0, MIKAEUS);
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    g.perm_mut(m).plus = 1;
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    let back = perms_named(&g, P0, "Gray Merchant of Asphodel");
    assert_eq!(back.len(), 1);
    assert!(g.perm(back[0]).tapped, "undying did not trigger (it had a counter): Feign Death returned it");
    assert_eq!(g.perm(back[0]).plus, 1);
}

#[test]
fn f7_a_minus_counter_cancels_the_new_plus_counter_and_undying_returns_it_next() {
    let mut g = tbl();
    perm(&mut g, P0, MIKAEUS);
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    g.perm_mut(m).plus = 1;
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    let back = perms_named(&g, P0, "Gray Merchant of Asphodel")[0];
    // Yawgmoth, Thran Physician's -1/-1 counter on it cancels the +1/+1 counter
    g.perm_mut(back).plus -= 1;
    assert_eq!(g.perm(back).plus, 0);
    die_of(&mut g, back, "sac");
    let again = perms_named(&g, P0, "Gray Merchant of Asphodel");
    assert_eq!(again.len(), 1, "undying returned it");
    assert_eq!(g.perm(again[0]).plus, 1);
    assert!(g.perm(again[0]).undying);
}

#[test]
fn f8_a_stolen_creature_returns_to_its_owner() {
    let mut g = tbl();
    let m = perm(&mut g, P1, "Gray Merchant of Asphodel");
    move_control(&mut g, m, P0);
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    assert!(has_perm(&g, P1, "Gray Merchant of Asphodel"), "it came home to P1");
    assert!(!has_perm(&g, P0, "Gray Merchant of Asphodel"));
}

#[test]
fn f9_a_creature_an_opponent_controls_returns_under_its_owner() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    move_control(&mut g, m, P1);
    // P0 casts Feign Death on its own creature that P1 controls
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    assert!(has_perm(&g, P0, "Gray Merchant of Asphodel"));
    assert!(!has_perm(&g, P1, "Gray Merchant of Asphodel"));
}

/// the control of m goes to q: its owner (`orig`) stays
fn move_control(g: &mut Game, m: PermId, q: PlayerId) {
    assert!(control::gain_control(g, q, m, Duration::Permanent));
}

#[test]
fn f10_the_commander_with_feign_death_returns_as_the_commander_with_the_tax_unchanged() {
    let mut g = tbl();
    let cmd = g.player(P0).cmd;
    let m = zones::enter(&mut g, P0, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    let tax = g.player(P0).tax;
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    let back = perms_named(&g, P0, MIKAEUS);
    assert_eq!(back.len(), 1, "the AI leaves him in the graveyard and he returns");
    assert!(g.perm(back[0]).is_cmd);
    assert!(g.perm(back[0]).tapped);
    assert_eq!(g.perm(back[0]).plus, 1);
    assert_eq!(g.player(P0).tax, tax, "the commander tax is unchanged");
}

#[test]
fn f11_hushbringer_means_no_return() {
    let mut g = tbl();
    perm(&mut g, P1, "Hushbringer");
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    assert!(!has_perm(&g, P0, "Gray Merchant of Asphodel"));
}

#[test]
fn f12_teysa_karlov_does_not_return_it_twice() {
    let mut g = tbl();
    perm(&mut g, P0, "Teysa Karlov");
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    assert_eq!(perms_named(&g, P0, "Gray Merchant of Asphodel").len(), 1);
}

#[test]
fn f13_a_stifle_type_answer_on_the_trigger_means_no_return() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    feign_on(&mut g, m);
    hand(&mut g, P1, &["Tishana's Tidebinder"]);
    lands(&mut g, P1, "Island", 3, false);
    die_of(&mut g, m, "destroy");
    assert!(has_perm(&g, P1, "Tishana's Tidebinder"));
    assert!(!has_perm(&g, P0, "Gray Merchant of Asphodel"), "the trigger was countered");
}

#[test]
fn f14_the_ai_protects_mikaeus_but_not_a_creature_undying_will_return() {
    // Mikaeus himself: no undying for him, so the AI casts Feign Death in response to the removal
    let mut g = tbl();
    let cmd = g.player(P0).cmd;
    let m = zones::enter(&mut g, P0, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    hand(&mut g, P0, &[FEIGN]);
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(mr::feign_protect(&mut g, P0, m, "destroy").unwrap());
    assert!(g.perm(m).eot_kw.contains(&mr::FEIGN_KW), "Feign Death was cast on him");
    // a counterless non-Human under Mikaeus: undying covers it
    let mut g = tbl();
    perm(&mut g, P0, MIKAEUS);
    let gm = perm(&mut g, P0, "Gray Merchant of Asphodel");
    hand(&mut g, P0, &[FEIGN]);
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(!mr::feign_protect(&mut g, P0, gm, "destroy").unwrap(), "undying will return it anyway");
    assert!(in_hand(&g, P0, FEIGN));
}

#[test]
fn f15_the_ai_against_a_wipe_protects_the_creature_that_matters() {
    let mut g = tbl();
    let cmd = g.player(P0).cmd;
    let m = zones::enter(&mut g, P0, cmd, zones::Enter { sick: false, ..Default::default() }).unwrap();
    g.perm_mut(m).is_cmd = true;
    perm(&mut g, P0, "Gray Merchant of Asphodel");
    hand(&mut g, P0, &[FEIGN]);
    lands(&mut g, P0, "Swamp", 1, false);
    mr::feign_wipe(&mut g, P0, "destroy", P1).unwrap();
    assert!(g.perm(m).eot_kw.contains(&mr::FEIGN_KW), "the commander first");
    // a wipe that is not destroy or damage gets no Feign Death
    let mut g = tbl();
    let gm = perm(&mut g, P0, "Gray Merchant of Asphodel");
    hand(&mut g, P0, &[FEIGN]);
    lands(&mut g, P0, "Swamp", 1, false);
    mr::feign_wipe(&mut g, P0, "vandal", P1).unwrap();
    assert!(!g.perm(gm).eot_kw.contains(&mr::FEIGN_KW));
}

#[test]
fn f16_a_creature_feign_death_returned_during_a_wipe_survives_the_rest_of_it() {
    let mut g = tbl();
    let gm = perm(&mut g, P0, "Gray Merchant of Asphodel");
    perm(&mut g, P0, "Dark Confidant");
    feign_on(&mut g, gm);
    // a destroy-all wipe from the opponent
    let c = hand(&mut g, P1, &["Wrath of God"])[0];
    lands(&mut g, P1, "Plains", 4, false);
    g.active = Some(P1);
    sim_core::engine::removal::apply_wipe(&mut g, P1, "destroy", Some(c), &sim_core::state::Ctx::default()).unwrap();
    assert!(has_perm(&g, P0, "Gray Merchant of Asphodel"), "it came back and the same wipe did not destroy it again");
    assert!(!has_perm(&g, P0, "Dark Confidant"), "the rest of the board died");
}

#[test]
fn f17_a_malakir_rebirth_grant_and_a_feign_death_grant_return_it_once_with_the_counter() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Gray Merchant of Asphodel");
    sim_core::impls::sheoldred::grant_eot(&mut g, m, "ret_dies_tapped");
    feign_on(&mut g, m);
    die_of(&mut g, m, "destroy");
    let back = perms_named(&g, P0, "Gray Merchant of Asphodel");
    assert_eq!(back.len(), 1, "once");
    assert_eq!(g.perm(back[0]).plus, 1, "Feign Death's return is the one taken");
    assert!(g.perm(back[0]).tapped);
}

#[test]
fn f12_the_ai_does_not_spend_feign_death_on_a_persist_creature_without_a_counter() {
    let mut g = tbl();
    let finks = perm(&mut g, P0, "Kitchen Finks");
    let c = hand(&mut g, P0, &[FEIGN])[0];
    lands(&mut g, P0, "Swamp", 2, false);
    assert!(!mr::feign_protect(&mut g, P0, finks, "destroy").unwrap(), "persist returns it first");
    assert!(g.player(P0).hand.contains(&c));
}
