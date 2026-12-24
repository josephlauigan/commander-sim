//! Eldrazi Monument (impls/marchesa.rs, data/card_overrides.toml): the rules, on hand-built positions driven through the
//! engine's own upkeep, end step, removal and wipes (R0-R16 of the design). The AI's rules are in
//! `ai_eldrazi_monument.rs`, a person's choices in `practice_eldrazi_monument.rs`.

use sim_core::cards::Types;
use sim_core::dsl::model::Ability;
use sim_core::engine::{combat, removal, turn, values, zones};
use sim_core::hooks::Event;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::marchesa as mon;
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

const MONUMENT: &str = "Eldrazi Monument";
const STAIR: &str = "Tombstone Stairwell";

const CREATURES: [&str; 6] =
    ["Llanowar Elves", "Burglar Rat", "Stinkweed Imp", "Festering Goblin", "Guttersnipe", "Hellkite Tyrant"];

/// a table that seats the Marchesa deck, so `g.monument_deck` is true
fn four() -> Game {
    table(&["gix", "sheoldred", "korvold-jund-sacrifice", "edgar-markov-mardu-vampires"])
}

fn two() -> Game {
    table(&["gix", "sheoldred"])
}

fn gy(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names {
        let c = take(g, p, n);
        g.player_mut(p).gy.push(c);
    }
}

fn upkeep(g: &mut Game, p: PlayerId) {
    g.active = Some(p);
    turn::upkeep(g, p).unwrap();
}

fn end_step(g: &mut Game, p: PlayerId) {
    g.active = Some(p);
    turn::end_step(g, p).unwrap();
}

fn tombspawn(g: &Game, q: PlayerId, st: PermId) -> Vec<PermId> {
    g.player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && g.perm(m).data.get(DataKey::Tombspawn) == Some(&Val::Perm(st)))
        .collect()
}

fn sacrificed(g: &Game, p: PlayerId) -> i64 {
    g.player(p).stats.get("creatures_sacrificed").copied().unwrap_or(0)
}

fn wipe(g: &mut Game, p: PlayerId, kind: &'static str, card: Option<&str>) {
    let c = card.map(|n| take(g, p, n));
    removal::apply_wipe(g, p, kind, c, &Ctx::default()).unwrap();
}

fn flies(g: &Game, m: PermId) -> bool {
    sim_core::dsl::has_kw(g, m, "flying")
}

// ------------------------------------------------------------------ R0
#[test]
fn r0_the_record_and_the_registry() {
    let g = two();
    let c = card(&g, MONUMENT);
    let d = g.db.get(c);
    assert!(d.types.has(Types::ARTIFACT) && !d.creature);
    assert_eq!(d.cmc, 5);
    assert_eq!(d.tags, sim_core::cards::Tags::default(), "no hint tag: a tag would add a second +1/+1");
    let statics = d.abilities.iter().filter(|a| matches!(a, Ability::Static { .. })).count();
    assert_eq!(statics, 3, "anthem, flying, indestructible: {:?}", d.abilities);
    let text = d.abilities.iter().map(|a| format!("{a:?}")).collect::<Vec<_>>().join(" ");
    assert!(text.contains("anthem") && text.contains("flying") && text.contains("indestructible"), "{text}");
    let imp = g.registry.get(c).expect("registered");
    assert!(imp.upkeep.is_some() && imp.prio.is_some());
    assert_eq!(imp.pval, Some(mon::MON_PVAL));
    assert!(imp.is_late(Event::Upkeep));
}

// ------------------------------------------------------------------ R1
#[test]
fn r1_the_static_is_yours_only_and_covers_tokens_and_later_arrivals() {
    let mut g = two();
    let m = perm(&mut g, P0, MONUMENT);
    let elves = perm(&mut g, P0, "Llanowar Elves");
    let t = token(&mut g, P0, 2);
    let theirs = perm(&mut g, P1, "Llanowar Elves");
    assert_eq!((values::epow(&g, elves), values::etgh(&g, elves)), (2, 2));
    assert!(flies(&g, elves) && values::indestructible(&g, elves));
    assert_eq!((values::epow(&g, t), values::etgh(&g, t)), (3, 3));
    assert!(flies(&g, t) && values::indestructible(&g, t));
    assert_eq!((values::epow(&g, theirs), values::etgh(&g, theirs)), (1, 1));
    assert!(!flies(&g, theirs) && !values::indestructible(&g, theirs));
    let late = perm(&mut g, P0, "Guttersnipe");
    assert_eq!((values::epow(&g, late), values::etgh(&g, late)), (3, 3));
    assert!(flies(&g, late) && values::indestructible(&g, late));
    assert!(!values::indestructible(&g, m), "the Monument itself is no creature and not indestructible");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!g.perm(m).on_bf);
    assert_eq!((values::epow(&g, elves), values::etgh(&g, elves)), (1, 1));
    assert!(!flies(&g, elves) && !values::indestructible(&g, elves));
    assert_eq!((values::epow(&g, t), values::etgh(&g, t)), (2, 2));
}

// ------------------------------------------------------------------ R2
#[test]
fn r2_flying_in_combat_only_fliers_block_its_creatures() {
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    let mine = perm(&mut g, P0, "Guttersnipe");
    let ground = perm(&mut g, P1, "Guttersnipe");
    let bats = perm(&mut g, P1, "Mirkwood Bats");
    assert!(!combat::can_block(&g, ground, mine));
    assert!(combat::can_block(&g, bats, mine));
}

// ------------------------------------------------------------------ R3
#[test]
fn r3_mikaeus_stacks_and_undying_returns_an_indestructible_flier() {
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    let mik = perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let seer = perm(&mut g, P0, "Viscera Seer");
    let zul = perm(&mut g, P0, "Zulaport Cutthroat");
    assert_eq!(values::epow(&g, seer), 3);
    assert_eq!(values::etgh(&g, seer), 3);
    assert_eq!((values::epow(&g, zul), values::etgh(&g, zul)), (2, 2));
    assert_eq!((values::epow(&g, mik), values::etgh(&g, mik)), (6, 6));
    zones::die(&mut g, seer, "sac").unwrap();
    let back = g.player(P0).perms.iter().copied().find(|&m| &*g.perm(m).name == "Viscera Seer").expect("returned");
    assert_eq!(g.perm(back).plus, 1);
    assert_eq!((values::epow(&g, back), values::etgh(&g, back)), (4, 4));
    assert!(flies(&g, back) && values::indestructible(&g, back));
}

// ------------------------------------------------------------------ R4
fn board_r4() -> (Game, PermId, PermId, PermId) {
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    let pc = perm(&mut g, P0, "Guttersnipe");
    let t = token(&mut g, P0, 2);
    let theirs = perm(&mut g, P1, "Guttersnipe");
    (g, pc, t, theirs)
}

#[test]
fn r4_destroy_damage_and_destroy_wipes_miss_them() {
    let (mut g, pc, _t, _) = board_r4();
    removal::apply_removal(&mut g, Some(P1), pc, "destroy", None).unwrap();
    assert!(g.perm(pc).on_bf, "destroy");
    removal::apply_removal(&mut g, Some(P1), pc, "dmg3", None).unwrap();
    assert!(g.perm(pc).on_bf, "damage");
}

#[test]
fn r4b_wrath_blasphemous_act_and_nibelheim_kill_only_the_other_creatures() {
    for kind in ["destroy", "dmg13"] {
        let (mut g, pc, t, theirs) = board_r4();
        wipe(&mut g, P1, kind, None);
        assert!(g.perm(pc).on_bf && g.perm(t).on_bf, "{kind}: P0's creatures stay");
        assert!(!g.perm(theirs).on_bf, "{kind}: P1's dies");
    }
    // Nibelheim Aflame cast by P0: its biggest creature is spared by the spell and the rest take that much damage
    let (mut g, pc, t, theirs) = board_r4();
    wipe(&mut g, P0, "nib", None);
    assert!(g.perm(pc).on_bf && g.perm(t).on_bf);
    assert!(!g.perm(theirs).on_bf, "P1's 3/2 takes the damage");
}

// ------------------------------------------------------------------ R5
#[test]
fn r5_toxic_deluge_and_crippling_fear_kill_them() {
    let (mut g, pc, t, theirs) = board_r4();
    wipe(&mut g, P1, "minus", Some("Toxic Deluge"));
    assert!(!g.perm(pc).on_bf && !g.perm(t).on_bf, "-X/-X is not destroy");
    assert!(!g.perm(theirs).on_bf);

    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    let t = token(&mut g, P0, 2); // 3/3 under the Monument
    perm(&mut g, P1, "Llanowar Elves");
    wipe(&mut g, P1, "fear", Some("Crippling Fear"));
    assert!(!g.perm(t).on_bf, "-3/-3 kills a 3/3 indestructible token");
}

// ------------------------------------------------------------------ R6
#[test]
fn r6_exile_bounce_and_sacrifice_still_work() {
    let (mut g, pc, t, _) = board_r4();
    wipe(&mut g, P1, "farewell", Some("Farewell"));
    assert!(!g.perm(pc).on_bf && !g.perm(t).on_bf, "Farewell exiles");

    let (mut g, pc, t, _) = board_r4();
    wipe(&mut g, P1, "rift", Some("Cyclonic Rift"));
    assert!(!g.perm(pc).on_bf && !g.perm(t).on_bf, "Cyclonic Rift bounces (a token ceases to exist)");

    let (mut g, pc, t, _) = board_r4();
    zones::edict(&mut g, P0, false).unwrap();
    assert_eq!(g.perm(pc).on_bf as u8 + g.perm(t).on_bf as u8, 1, "an edict sacrifices one");
}

// ------------------------------------------------------------------ R7
#[test]
fn r7_the_upkeep_sacrifices_a_creature_at_your_upkeep_only() {
    let mut g = two();
    let m = perm(&mut g, P0, MONUMENT);
    let pc = perm(&mut g, P0, "Guttersnipe");
    let t = token(&mut g, P0, 2);
    upkeep(&mut g, P1);
    assert!(g.perm(t).on_bf && g.perm(pc).on_bf, "not at an opponent's upkeep");
    assert_eq!(sacrificed(&g, P0), 0);
    upkeep(&mut g, P0);
    assert!(!g.perm(t).on_bf, "the token is the cheapest");
    assert!(g.perm(pc).on_bf && g.perm(m).on_bf);
    assert_eq!(sacrificed(&g, P0), 1);
}

// ------------------------------------------------------------------ R8
#[test]
fn r8_no_creature_the_monument_is_sacrificed() {
    let mut g = two();
    let m = perm(&mut g, P0, MONUMENT);
    upkeep(&mut g, P0);
    assert!(!g.perm(m).on_bf);
    assert!(g.player(P0).gy.contains(&card(&g, MONUMENT)));
    assert_eq!(sacrificed(&g, P0), 0);
}

// ------------------------------------------------------------------ R9
#[test]
fn r9_the_sacrifice_is_mandatory_even_on_a_key_piece() {
    let mut g = two();
    let m = perm(&mut g, P0, MONUMENT);
    let mik = perm(&mut g, P0, "Mikaeus, the Unhallowed");
    upkeep(&mut g, P0);
    assert!(!g.perm(mik).on_bf, "Mikaeus is the only creature");
    assert!(g.perm(m).on_bf);
}

#[test]
fn r9b_marchesa_with_a_counter_is_eaten_before_mikaeus_and_returns() {
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    g.player_mut(P0).cmd_in_zone = false; // she is on the battlefield, so her card is not waiting in the command zone
    let marchesa = perm(&mut g, P0, "Marchesa, the Black Rose");
    g.perm_mut(marchesa).plus = 1;
    let mik = perm(&mut g, P0, "Mikaeus, the Unhallowed");
    upkeep(&mut g, P0);
    assert!(g.perm(mik).on_bf);
    assert!(!g.perm(marchesa).on_bf, "Marchesa with a counter is the cheap one");
    end_step(&mut g, P0);
    let back = g.player(P0).perms.iter().any(|&m| &*g.perm(m).name == "Marchesa, the Black Rose");
    assert!(back, "she returns at the beginning of the next end step");
}

// ------------------------------------------------------------------ R10
#[test]
fn r10_the_trigger_is_not_an_intervening_if_it_resolves_with_the_source_gone() {
    let mut g = two();
    let m = perm(&mut g, P0, MONUMENT);
    let pc = perm(&mut g, P0, "Guttersnipe");
    let t = token(&mut g, P0, 2);
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!g.perm(m).on_bf);
    g.active = Some(P0);
    let slot = g.registry.get(card(&g, MONUMENT)).and_then(|i| i.upkeep).unwrap();
    slot(&mut g, m, P0).unwrap();
    assert!(!g.perm(t).on_bf, "a creature is still sacrificed");
    assert!(g.perm(pc).on_bf);
    assert_eq!(sacrificed(&g, P0), 1);
}

// ------------------------------------------------------------------ R11
/// the Stairwell and the Monument on P0, a Seer as the only real creature, 2 Swamps; each graveyard holds 2 creature cards.
/// `monument_first`: the Monument entered first (so it is first in `g.hooks`); `answer`: an opposing hand card that could
/// answer an ability, which sends triggers through the stack instead of resolving them in order
fn r11(monument_first: bool, answer: bool) -> (Game, PermId, PermId, PermId) {
    let mut g = two();
    gy(&mut g, P0, &CREATURES[0..2]);
    gy(&mut g, P1, &CREATURES[2..4]);
    lands(&mut g, P0, "Swamp", 2, false);
    let seer = perm(&mut g, P0, "Viscera Seer");
    let (m, st) = if monument_first {
        let m = perm(&mut g, P0, MONUMENT);
        (m, perm(&mut g, P0, STAIR))
    } else {
        let st = perm(&mut g, P0, STAIR);
        (perm(&mut g, P0, MONUMENT), st)
    };
    if answer {
        hand(&mut g, P1, &["Redirect Lightning"]);
    }
    (g, m, st, seer)
}

fn r11_check(monument_first: bool, answer: bool) {
    let (mut g, m, st, seer) = r11(monument_first, answer);
    upkeep(&mut g, P0);
    let tag = format!("monument_first={monument_first} answer={answer}");
    assert!(g.perm(seer).on_bf, "{tag}: the Seer is alive");
    assert!(g.perm(m).on_bf, "{tag}");
    assert!(!g.perm(st).on_bf, "{tag}: the Stairwell is let go");
    assert!(g.player(P0).gy.contains(&card(&g, STAIR)), "{tag}");
    assert_eq!(sacrificed(&g, P0), 1, "{tag}: one Tombspawn went to the Monument");
    let mine = g.player(P0).perms.iter().filter(|&&x| g.perm(x).token).count();
    assert_eq!(mine, 1, "{tag}: P0 keeps 1 Tombspawn");
    assert_eq!(tombspawn(&g, P1, st).len(), 0, "{tag}: P1's are destroyed by the leave trigger");
    assert_eq!(g.player(P1).perms.iter().filter(|&&x| g.perm(x).token).count(), 0, "{tag}");
}

#[test]
fn r11_order_with_the_stairwell_monument_entered_first_no_answer() {
    r11_check(true, false);
}

#[test]
fn r11_order_with_the_stairwell_monument_entered_after_no_answer() {
    r11_check(false, false);
}

#[test]
fn r11_order_with_the_stairwell_monument_entered_first_stack_path() {
    r11_check(true, true);
}

#[test]
fn r11_order_with_the_stairwell_monument_entered_after_stack_path() {
    r11_check(false, true);
}

// ------------------------------------------------------------------ R12
#[test]
fn r12_tombspawn_survive_the_end_step_and_the_opponents_do_not() {
    let mut g = two();
    gy(&mut g, P0, &CREATURES[0..3]);
    gy(&mut g, P1, &CREATURES[3..5]);
    perm(&mut g, P0, MONUMENT);
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Blood Artist");
    upkeep(&mut g, P1);
    let mine = tombspawn(&g, P0, st);
    assert_eq!(mine.len(), 3);
    assert_eq!(tombspawn(&g, P1, st).len(), 2);
    for &t in &mine {
        assert_eq!((values::epow(&g, t), values::etgh(&g, t)), (3, 3));
        assert!(flies(&g, t) && values::indestructible(&g, t));
    }
    let life = g.player(P1).life;
    end_step(&mut g, P1);
    assert_eq!(tombspawn(&g, P0, st).len(), 3);
    assert_eq!(tombspawn(&g, P1, st).len(), 0);
    assert_eq!(life - g.player(P1).life, 2, "Blood Artist drained for P1's two Tombspawn only");
}

// ------------------------------------------------------------------ R13
fn r12_board() -> (Game, PermId, PermId) {
    let mut g = two();
    gy(&mut g, P0, &CREATURES[0..3]);
    gy(&mut g, P1, &CREATURES[3..5]);
    let m = perm(&mut g, P0, MONUMENT);
    let st = perm(&mut g, P0, STAIR);
    upkeep(&mut g, P1);
    (g, m, st)
}

#[test]
fn r13_the_monument_leaves_and_the_tombspawn_are_doomed_again() {
    let (mut g, m, st) = r12_board();
    removal::apply_removal(&mut g, Some(P1), m, "destroy", None).unwrap();
    assert!(!g.perm(m).on_bf);
    assert_eq!(tombspawn(&g, P0, st).len(), 3, "still there until the end step");
    end_step(&mut g, P1);
    assert_eq!(tombspawn(&g, P0, st).len(), 0);
}

#[test]
fn r13b_austere_command_on_artifacts_and_enchantments_kills_both_and_then_the_tokens() {
    let (mut g, m, st) = r12_board();
    g.perm_mut(m).tapped = false;
    // Austere Command's artifact and enchantment modes: its AI picks the modes by value, and with P0 holding a Monument
    // and a Stairwell and the opponent nothing worth hitting, those are the best two
    wipe(&mut g, P1, "austere2", Some("Austere Command"));
    assert!(!g.perm(m).on_bf && !g.perm(st).on_bf, "both went together");
    assert_eq!(tombspawn(&g, P0, st).len(), 0, "the leave trigger killed P0's Tombspawn");
}

// ------------------------------------------------------------------ R14
#[test]
fn r14_payoffs_fire_on_the_upkeep_sacrifice() {
    let mut g = two();
    perm(&mut g, P0, MONUMENT);
    perm(&mut g, P0, "Grave Pact");
    perm(&mut g, P0, "Mirkwood Bats");
    token(&mut g, P0, 2);
    let theirs = perm(&mut g, P1, "Guttersnipe");
    let life = g.player(P1).life;
    upkeep(&mut g, P0);
    assert!(!g.perm(theirs).on_bf, "Grave Pact: P1 sacrificed a creature");
    assert_eq!(life - g.player(P1).life, 1, "Mirkwood Bats: a sacrificed token drains");
}

// ------------------------------------------------------------------ R15
#[test]
fn r15_mikaeus_and_triskelion_needs_an_outlet_under_the_monument() {
    let idx = sim_core::impls::combos::all().iter().position(|c| c.name == "Mikaeus + Triskelion").unwrap();
    let build = |mon: bool, outlet: bool| {
        let mut g = two();
        perm(&mut g, P0, "Mikaeus, the Unhallowed");
        let t = perm(&mut g, P0, "Triskelion");
        g.perm_mut(t).plus = 0;
        if mon {
            perm(&mut g, P0, MONUMENT);
        }
        if outlet {
            perm(&mut g, P0, "Viscera Seer");
        }
        g
    };
    assert!(sim_core::impls::combos::ready(&build(false, false), P0, idx), "today's behaviour");
    assert!(!sim_core::impls::combos::ready(&build(true, false), P0, idx), "an indestructible Triskelion never dies");
    assert!(sim_core::impls::combos::ready(&build(true, true), P0, idx), "a free outlet kills it");
}

// ------------------------------------------------------------------ R16
#[test]
fn r16_a_phased_out_monument_gives_nothing_and_triggers_nothing() {
    let mut g = two();
    let m = perm(&mut g, P0, MONUMENT);
    let pc = perm(&mut g, P0, "Guttersnipe");
    g.perm_mut(m).phased = true;
    assert_eq!((values::epow(&g, pc), values::etgh(&g, pc)), (2, 2));
    assert!(!flies(&g, pc) && !values::indestructible(&g, pc));
    assert!(!mon::monument_live(&g, P0));
    upkeep(&mut g, P0);
    assert!(g.perm(pc).on_bf);
    assert_eq!(sacrificed(&g, P0), 0);
}

// ------------------------------------------------------------------ R17, R18 (Opus final review B1)
/// P0: a creature that entered before the Monument, the Monument, a token made after it. A wipe that destroys the Monument
/// destroys everything together: indestructible is checked as they all go, so the creatures stay (the engine destroys one
/// at a time, and the Monument must go last)
fn r17_board() -> (Game, PermId, PermId, PermId) {
    let mut g = two();
    let early = perm(&mut g, P0, "Guttersnipe");
    let m = perm(&mut g, P0, MONUMENT);
    let late = token(&mut g, P0, 2);
    (g, early, m, late)
}

#[test]
fn r17_ruinous_ultimatum_destroys_the_monument_and_the_creatures_stay() {
    let (mut g, early, m, late) = r17_board();
    lands(&mut g, P1, "Mountain", 2, false);
    lands(&mut g, P1, "Plains", 3, false);
    lands(&mut g, P1, "Swamp", 3, false);
    let c = hand(&mut g, P1, &["Ruinous Ultimatum"])[0];
    g.active = Some(P1);
    assert!(
        sim_core::engine::cast::cast_card(&mut g, P1, c, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert!(!g.perm(m).on_bf, "the Monument is destroyed (every opponent's nonland permanent is)");
    assert!(g.perm(early).on_bf && g.perm(late).on_bf, "the creatures were indestructible as it was destroyed");
}

#[test]
fn r18_austere_command_artifacts_and_small_creatures_destroys_the_monument_and_the_creatures_stay() {
    let (mut g, early, m, late) = r17_board();
    removal::wipe_victim(&mut g, P1, "austere2", P0, None, &["art", "le3"], None).unwrap();
    assert!(!g.perm(m).on_bf);
    assert!(g.perm(early).on_bf && g.perm(late).on_bf);
    // and the same board without the Monument: the creatures die (the control)
    let mut g = two();
    let early = perm(&mut g, P0, "Guttersnipe");
    let late = token(&mut g, P0, 2);
    removal::wipe_victim(&mut g, P1, "austere2", P0, None, &["art", "le3"], None).unwrap();
    assert!(!g.perm(early).on_bf && !g.perm(late).on_bf);
}

// ------------------------------------------------------------------ R19 (Opus delta review S1)
/// the Monument goes last in a destroy-all, so its controller's permanents are not contiguous in the selection: each player
/// is still asked for a wipe response once (the old `dedup` of neighbours would have listed P0 twice)
#[test]
fn r19_a_destroy_all_asks_each_player_once_with_the_monument_last() {
    let mut g = four();
    let early = perm(&mut g, P0, "Guttersnipe");
    let m = perm(&mut g, P0, MONUMENT);
    let elves = perm(&mut g, P2, "Llanowar Elves");
    // the selection after the Monument-last sort: P0's creature, P2's, then P0's Monument
    let ms = [early, elves, m];
    assert_eq!(sim_core::dsl::wipe_owners(&g, &ms), vec![P0, P2]);
    let plain: Vec<PlayerId> = ms.iter().map(|&x| g.perm(x).owner).collect();
    let mut dedup = plain.clone();
    dedup.dedup();
    assert_eq!(dedup, vec![P0, P2, P0], "the control: dedup of neighbours lists P0 twice");
}

#[test]
fn r19b_ruinous_ultimatum_at_four_players_destroys_the_monument_and_spares_the_creatures() {
    let mut g = four();
    let early = perm(&mut g, P0, "Guttersnipe");
    let m = perm(&mut g, P0, MONUMENT);
    let late = token(&mut g, P0, 2);
    let elves = perm(&mut g, P2, "Llanowar Elves");
    lands(&mut g, P1, "Mountain", 2, false);
    lands(&mut g, P1, "Plains", 3, false);
    lands(&mut g, P1, "Swamp", 3, false);
    let c = hand(&mut g, P1, &["Ruinous Ultimatum"])[0];
    g.active = Some(P1);
    assert!(
        sim_core::engine::cast::cast_card(&mut g, P1, c, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert!(!g.perm(m).on_bf && !g.perm(elves).on_bf);
    assert!(g.perm(early).on_bf && g.perm(late).on_bf);
}
