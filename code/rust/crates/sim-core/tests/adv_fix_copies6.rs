//! Sixth adversarial round on copies.
use sim_core::engine::control::{Duration, end_links, end_turn_control, gain_control};
use sim_core::engine::life::check_state;
use sim_core::engine::mana::{can_pay, pay};
use sim_core::engine::values::{epow, mana_value};
use sim_core::engine::{cast, combat, removal, stack, turn, zones};
use sim_core::hooks::Action;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::lands::{animate, revert_animated};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const ANGEL: &str = "Serra Angel";
const ELVES: &str = "Llanowar Elves";
const ARBOR: &str = "Dryad Arbor";

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

fn cast_at(g: &mut Game, p: PlayerId, name: &str, t: Option<PermId>) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx { target: t, ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    c
}

fn kill(g: &mut Game, p: PlayerId) {
    g.player_mut(p).life = 0;
    check_state(g).unwrap();
    assert!(!g.player(p).alive);
}

fn arbor(g: &mut Game, p: PlayerId) -> PermId {
    let a = lands(g, p, ARBOR, 1, false)[0];
    g.land_creatures = true;
    a
}

// ------------------------------------------------------------------ what the AI gives up to Braids

/// Braids, Cabal Minion: "that player sacrifices an artifact, creature, or land": the AI gives up the least it has. Only a
/// creature that is a land costs a land as well
#[test]
#[ignore = "adv6: Braids: is_land_creature is true of every creature card (new), open"]
fn braids_takes_the_cheapest_creature() {
    let mut g = game();
    let big = perm(&mut g, P1, ANGEL);
    let small = perm(&mut g, P1, ELVES);
    lands(&mut g, P1, "Swamp", 3, false);
    sim_core::ai::decks::braids_sacrifice(&mut g, P1).unwrap();
    assert!(g.perm(big).on_bf && !g.perm(small).on_bf, "the Elves go, not the Angel");
}

#[test]
#[ignore = "adv6: Braids: is_land_creature is true of every creature card (new), open"]
fn braids_takes_a_small_creature_before_a_mana_rock() {
    let mut g = game();
    let small = perm(&mut g, P1, ELVES);
    let rock = perm(&mut g, P1, "Thought Vessel");
    lands(&mut g, P1, "Swamp", 6, false);
    sim_core::ai::decks::braids_sacrifice(&mut g, P1).unwrap();
    assert!(g.perm(rock).on_bf && !g.perm(small).on_bf, "the Elves (worth 1.5) go before the Vessel (2.5)");
}

// ------------------------------------------------------------------ Treasure Nabber

/// P1 taps a Sol Ring for mana in its own turn while P0 has Treasure Nabber
fn nabbed(active: PlayerId) -> (Game, PermId) {
    let mut g = game();
    perm(&mut g, P0, "Treasure Nabber");
    let ring = perm(&mut g, P1, "Sol Ring");
    g.active = Some(active);
    pay(&mut g, P1, 2, "", false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.perm(ring).owner, P0, "nabbed");
    (g, ring)
}

/// "gain control of that artifact until the end of your next turn"
#[test]
#[ignore = "adv6: Treasure Nabber gives back at the end of this turn (new), open"]
fn treasure_nabber_keeps_the_artifact_through_its_controllers_turn() {
    let (mut g, ring) = nabbed(P1);
    turn::end_step(&mut g, P1).unwrap();
    assert_eq!(g.perm(ring).owner, P0, "P1's turn has ended, P0's next one has not");
    g.active = Some(P0);
    turn::step_start(&mut g, P0).unwrap();
    assert!(!g.perm(ring).tapped, "it untaps with P0's permanents");
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.perm(ring).owner, P1, "the end of P0's next turn");
}

/// tapped in P0's own turn, "your next turn" is the one after
#[test]
#[ignore = "adv6: Treasure Nabber's \"your next turn\" taken as this one, open"]
fn treasure_nabber_in_its_own_turn_keeps_it_for_the_next() {
    let (mut g, ring) = nabbed(P0);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.perm(ring).owner, P0, "this turn was not the next one");
}

// ------------------------------------------------------------------ Dryad Arbor

#[test]
#[ignore = "adv6: attack walks miss creature lands, open"]
fn dryad_arbor_can_attack() {
    let mut g = game();
    let a = arbor(&mut g, P0);
    g.perm_mut(a).sick = false;
    g.player_mut(P1).life = 1;
    assert!(sim_core::human::combat::attack_candidates(&g, P0).contains(&a), "a person may attack with it");
}

#[test]
#[ignore = "adv6: the toughness check misses creature lands, open"]
fn dryad_arbor_with_no_toughness_dies() {
    let mut g = game();
    let a = arbor(&mut g, P0);
    g.perm_mut(a).eot_pt = (-1, -1);
    check_state(&mut g).unwrap();
    assert!(!g.perm(a).on_bf && !g.player(P0).lands.contains(&a), "704.5f");
}

#[test]
#[ignore = "adv6: sacrifice costs miss creature lands, open"]
fn dryad_arbor_pays_a_creature_sacrifice() {
    let mut g = game();
    arbor(&mut g, P0);
    assert!(cast::sac_fodder(&g, P0, "creature", None).is_some(), "sacrifice a creature");
    assert!(cast::sac_fodder(&g, P0, "green creature", None).is_some(), "sacrifice a green creature (Natural Order)");
}

/// 302.6: a creature land that came this turn has no {T} ability yet (its printed reminder says so)
#[test]
fn dryad_arbor_is_summoning_sick() {
    let mut g = game();
    let c = hand(&mut g, P0, &[ARBOR])[0];
    g.land_creatures = true;
    turn::play_land_card(&mut g, P0, c, "plays").unwrap();
    assert!(!can_pay(&g, P0, 0, "G", false), "it came this turn");
}

#[test]
fn a_nonland_reader_does_not_see_dryad_arbor() {
    let mut g = game();
    let a = arbor(&mut g, P1);
    assert!(
        !removal::legal_targets(&g, P0, "bounce", "nl", false, None).contains(&a),
        "a land is no nonland permanent"
    );
    assert!(removal::legal_targets(&g, P0, "destroy", "c", false, None).contains(&a), "but it is a creature");
    assert_eq!(g.creature_field(P1).filter(|&&m| m == a).count(), 1, "listed once");
    // a wipe of creatures takes it once, into one graveyard
    cast_wipe(&mut g, "Damnation");
    assert!(!g.perm(a).on_bf && !g.player(P1).lands.contains(&a));
    assert_eq!(g.player(P1).gy.iter().filter(|&&c| &*g.db.get(c).name == ARBOR).count(), 1);
}

/// Green Sun's Zenith, Chord of Calling: put onto the battlefield as a creature card, it is a land there too
#[test]
fn a_dryad_arbor_put_onto_the_battlefield_is_a_land_too() {
    let mut g = game();
    let c = hand(&mut g, P0, &[ARBOR])[0];
    g.player_mut(P0).hand.clear();
    g.land_creatures = true;
    zones::enter(&mut g, P0, c, zones::Enter::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let at = |g: &Game| {
        let has = |v: &[PermId]| v.iter().filter(|&&m| g.perm(m).cd == Some(c)).count();
        (
            has(&g.player(P0).perms),
            has(&g.player(P0).lands),
            g.creature_field(P0).filter(|&&m| g.perm(m).cd == Some(c)).count(),
        )
    };
    assert_eq!(at(&g), (0, 1, 1), "(nonland permanents, lands, creatures)");
    assert!(!can_pay(&g, P0, 0, "G", false), "summoning sick");
}

/// a clone of Dryad Arbor is a land and a creature while it is one, and leaves as its own card
#[test]
fn a_copy_of_dryad_arbor_is_a_land_too() {
    let mut seen = 0;
    for name in ["Mockingbird", "Phantasmal Image", "Phyrexian Metamorph"] {
        let mut g = game();
        arbor(&mut g, P1);
        lands(&mut g, P0, "Command Tower", 4, false);
        let c = cast_at(&mut g, P0, name, None);
        let all: Vec<PermId> = g.player(P0).perms.iter().chain(&g.player(P0).lands).copied().collect();
        let ms: Vec<PermId> = all.iter().copied().filter(|&m| g.perm(m).real_card() == c).collect();
        let Some(&m) = ms.first() else { continue }; // (it copied nothing and died)
        if &*g.db.get(g.perm(m).card()).name != ARBOR {
            continue;
        }
        seen += 1;
        assert_eq!(ms.len(), 1, "{name}: listed once");
        assert!(g.player(P0).lands.contains(&m), "{name}: a land");
        assert_eq!(g.creature_field(P0).filter(|&&x| x == m).count(), 1, "{name}: a creature");
        zones::die(&mut g, m, "destroy").unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(g.player(P0).gy.contains(&c), "{name}: its own card");
        assert!(!g.player(P0).lands.contains(&m) && !g.player(P0).perms.contains(&m), "{name}: gone");
    }
    assert!(seen > 0, "none of them copied it");
}

#[test]
fn dryad_arbor_moves_like_any_creature() {
    for what in ["steal", "bounce", "destroy", "exile", "sba"] {
        let mut g = game();
        let a = arbor(&mut g, P1);
        let c = g.perm(a).card();
        match what {
            "steal" => {
                gain_control(&mut g, P0, a, Duration::EndOfTurn);
                assert!(g.player(P0).lands.contains(&a) && !g.player(P1).lands.contains(&a));
                assert_eq!(g.creature_field(P0).filter(|&&m| m == a).count(), 1);
                end_turn_control(&mut g);
                assert!(g.player(P1).lands.contains(&a) && !g.player(P0).lands.contains(&a));
                continue;
            }
            "bounce" => zones::bounce(&mut g, a).unwrap(),
            "exile" => zones::exile_perm(&mut g, a).unwrap(),
            _ => zones::die(&mut g, a, sim_core::sym::intern(what)).unwrap(),
        }
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.perm(a).on_bf && !g.player(P1).lands.contains(&a), "{what}");
        let p = g.player(P1);
        let n = [p.hand.contains(&c), p.exile.contains(&c), p.gy.contains(&c)].map(usize::from);
        let want = match what {
            "bounce" => [1, 0, 0],
            "exile" => [0, 1, 0],
            _ => [0, 0, 1],
        };
        assert_eq!(n, want, "{what}: (hand, exile, graveyard)");
    }
}

#[test]
fn a_wipe_of_nonland_permanents_leaves_dryad_arbor() {
    let mut g = game();
    let a = arbor(&mut g, P1);
    let e = perm(&mut g, P1, ELVES);
    cast_wipe(&mut g, "Culling Ritual");
    assert!(g.perm(a).on_bf && !g.perm(e).on_bf);
    assert_eq!(g.player(P0).mana.total(), 1, "one permanent destroyed");
}

#[test]
#[ignore = "adv6: attack walks miss creature lands, open"]
fn the_ai_attacks_with_dryad_arbor() {
    let mut g = game();
    let a = arbor(&mut g, P0);
    g.perm_mut(a).sick = false;
    g.player_mut(P1).life = 1;
    g.player_mut(P2).life = 1;
    combat::combat(&mut g, P0).unwrap();
    assert!(g.perm(a).tapped, "it could have killed a player");
}

fn cast_wipe(g: &mut Game, name: &str) {
    lands(g, P0, "Command Tower", 8, false);
    cast_at(g, P0, name, None);
}

// ------------------------------------------------------------------ phasing (702.26)

/// "treated as though it doesn't exist": a phased-out land's static ability does nothing
#[test]
#[ignore = "adv6: a phased-out Tabernacle still taxes, open"]
fn a_phased_out_tabernacle_taxes_nobody() {
    let mut g = game();
    lands(&mut g, P1, "The Tabernacle at Pendrell Vale", 1, false);
    zones::teferis_protection(&mut g, P1);
    let m = perm(&mut g, P0, ELVES);
    g.perm_mut(m).tapped = true;
    turn::upkeep(&mut g, P0).unwrap();
    assert!(g.perm(m).on_bf, "no Tabernacle is there");
}

#[test]
#[ignore = "adv6: a phased-out Urborg still makes Swamps, open"]
fn a_phased_out_urborg_makes_no_swamps() {
    let mut g = game();
    lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, false);
    lands(&mut g, P0, "Island", 1, false);
    assert!(can_pay(&g, P0, 0, "B", false));
    zones::teferis_protection(&mut g, P1);
    assert!(!can_pay(&g, P0, 0, "B", false), "no Urborg is there");
}

#[test]
#[ignore = "adv6: land removal is aimed at phased-out lands, open"]
fn a_phased_out_land_is_not_picked_for_removal() {
    let mut g = game();
    let l = lands(&mut g, P1, "Ancient Tomb", 1, false)[0];
    zones::teferis_protection(&mut g, P1);
    assert_ne!(sim_core::impls::fixes::best_opp_land(&g, P0).map(|x| x.1), Some(l));
}

/// three Treasures, one tapped, phase out; one is made while they are away
#[test]
#[ignore = "adv6: a tapped Treasure that phased out counts twice, open"]
fn a_treasure_made_while_others_are_phased_out_can_be_spent() {
    let mut g = game();
    g.player_mut(P0).treasures = 3;
    g.player_mut(P0).tapped_treasures = 1;
    zones::teferis_protection(&mut g, P0);
    assert_eq!(g.player(P0).live_treasures(), 0);
    g.player_mut(P0).treasures += 1;
    assert_eq!(g.player(P0).live_treasures(), 1, "the new one is there and untapped");
}

#[test]
#[ignore = "adv6: phased-out Treasures pay costs, open"]
fn a_phased_out_treasure_pays_no_cost() {
    let mut g = game();
    g.player_mut(P0).treasures = 2;
    zones::teferis_protection(&mut g, P0);
    assert!(cast::sac_fodder(&g, P0, "artifact", None).is_none(), "no artifact is there to sacrifice");
}

/// what is attached to a land phases out with it, also while a creature stands in for the land
#[test]
#[ignore = "adv6: an Aura on an animated land stays when it phases out, open"]
fn an_aura_on_an_animated_land_phases_out_with_it() {
    let mut g = game();
    let l = lands(&mut g, P0, "Forest", 1, false)[0];
    let a = perm(&mut g, P0, "Wild Growth");
    g.perm_mut(a).attached = Some(l);
    let m = animate(&mut g, P0, l, 3, 3, &[], false);
    zones::phase_out(&mut g, &[m]);
    assert!(g.perm(m).phased && g.perm(a).phased, "702.26h: indirectly");
}

/// 611.2b, 702.26e: an Aura that phases out alone isn't there, so it controls nothing until it is back
#[test]
#[ignore = "adv6: a phased-out control Aura still controls, open"]
fn a_control_aura_that_phased_out_controls_nothing() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let a = perm(&mut g, P0, "Wild Growth");
    g.perm_mut(a).attached = Some(t);
    gain_control(&mut g, P0, t, Duration::Attached(a));
    assert_eq!(g.perm(t).owner, P0);
    zones::phase_out(&mut g, &[a]);
    assert_eq!(g.perm(t).owner, P1, "the Aura's static ability is not there");
}

#[test]
fn everything_phases_out_and_in_once() {
    let mut g = game();
    let ls = lands(&mut g, P1, "Forest", 3, false);
    let m = perm(&mut g, P1, ANGEL);
    let own = perm(&mut g, P1, "Lightning Greaves");
    let theirs = perm(&mut g, P0, "Wild Growth");
    g.perm_mut(own).attached = Some(m);
    g.perm_mut(theirs).attached = Some(m);
    let man = animate(&mut g, P1, ls[0], 2, 2, &[], false);
    g.player_mut(P1).treasures = 2;
    zones::teferis_protection(&mut g, P1);
    for x in [ls[1], ls[2], m, own, theirs, man] {
        assert!(g.perm(x).phased, "{} is phased out", g.perm(x).name);
    }
    assert_eq!(g.player(P1).live_treasures(), 0);
    revert_animated(&mut g).unwrap();
    // P0's untap step brings nothing of it back, though P0 controls the Aura (702.26g: with what it is attached to)
    turn::step_start(&mut g, P0).unwrap();
    assert!(g.perm(theirs).phased && g.perm(m).phased && g.perm(ls[0]).phased);
    turn::step_start(&mut g, P1).unwrap();
    for x in [ls[0], ls[1], ls[2], m, own, theirs] {
        assert!(!g.perm(x).phased, "{} is back", g.perm(x).name);
    }
    assert_eq!((g.perm(own).attached, g.perm(theirs).attached), (Some(m), Some(m)));
    assert_eq!(g.player(P1).live_treasures(), 2);
}

#[test]
fn a_phased_out_board_survives_a_wipe_and_its_owners_death_takes_it() {
    let mut g = game();
    let m = perm(&mut g, P1, ANGEL);
    let aura = perm(&mut g, P0, "Wild Growth");
    g.perm_mut(aura).attached = Some(m);
    zones::teferis_protection(&mut g, P1);
    cast_wipe(&mut g, "Damnation");
    assert!(g.perm(m).on_bf, "not there to be destroyed");
    g.player_mut(P1).life_locked = false;
    kill(&mut g, P1);
    assert!(!g.perm(m).on_bf && !g.player(P0).perms.contains(&m));
}

// ------------------------------------------------------------------ control

/// 800.4c: with every effect over, an object goes back to the player it entered under; if that player has left, it is
/// exiled (it does not go to its owner)
#[test]
#[ignore = "adv6: 800.4c exile goes to the owner's side instead, open"]
fn a_permanent_that_entered_under_a_player_who_left_is_exiled() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let c = g.perm(t).card();
    // it entered under P2 (reanimated), and P0 has it until end of turn
    g.perm_mut(t).owner = P2;
    sim_core::engine::control::relist(&mut g, t);
    gain_control(&mut g, P0, t, Duration::EndOfTurn);
    kill(&mut g, P2);
    assert_eq!(g.perm(t).owner, P0);
    end_turn_control(&mut g);
    assert!(!g.perm(t).on_bf && g.player(P1).exile.contains(&c), "exiled");
}

/// Ray of Command: "When you lose control of the creature, tap it": once, when that happens
#[test]
#[ignore = "adv6: Ray of Command does not tap when another player takes it, open"]
fn a_tap_on_return_is_for_the_first_loss_only() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    gain_control(&mut g, P0, t, Duration::EndOfTurn);
    g.perm_mut(t).data.set(DataKey::TapOnReturn, Val::Bool(true));
    gain_control(&mut g, P2, t, Duration::Permanent);
    assert!(g.perm(t).tapped, "P0 lost control of it");
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Turn,
    Never,
    Source(PermId),
}

/// a model of 613.7: each permanent has the player it entered under and a list of effects in the order they began
struct Model {
    base: Vec<(PermId, PlayerId)>,
    fx: Vec<(PermId, PlayerId, End)>,
}

impl Model {
    fn holder(&self, m: PermId) -> PlayerId {
        let base = self.base.iter().find(|b| b.0 == m).unwrap().1;
        self.fx.iter().rfind(|f| f.0 == m).map_or(base, |f| f.1)
    }

    fn settle(&mut self, g: &Game) {
        loop {
            let there = |s: PermId| g.perm(s).on_bf && !g.perm(s).phased;
            let over: Vec<usize> = (0..self.fx.len())
                .filter(|&i| {
                    let (m, p, end) = self.fx[i];
                    !g.perm(m).on_bf
                        || !g.player(p).alive
                        || matches!(end, End::Source(s) if !there(s) || self.holder(s) != p)
                })
                .collect();
            if over.is_empty() {
                return;
            }
            for i in over.into_iter().rev() {
                self.fx.remove(i);
            }
        }
    }
}

/// 60 random steps on six permanents, 1500 times: effects of three durations that depend on one another, ends of turn,
/// deaths, blinks, phasing and a player who leaves: the controller is always the model's
#[test]
fn random_control_effects_follow_the_model() {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut rnd = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize % n
    };
    for round in 0..1500 {
        let mut g = game();
        let ps = [P0, P1, P2];
        let mut ms: Vec<PermId> = (0..6).map(|i| perm(&mut g, ps[i % 3], ANGEL)).collect();
        let mut model = Model { base: ms.iter().map(|&m| (m, g.perm(m).owner)).collect(), fx: vec![] };
        let mut story = vec![];
        for _ in 0..60 {
            let m = ms[rnd(ms.len())];
            let q = ps[rnd(3)];
            match rnd(12) {
                0..=6 => {
                    if !g.perm(m).on_bf || !g.player(q).alive {
                        continue;
                    }
                    let s = ms[rnd(ms.len())];
                    let end = match rnd(3) {
                        0 => End::Turn,
                        1 => End::Never,
                        _ if s != m && g.perm(s).on_bf && !g.perm(s).phased && g.perm(s).owner == q => End::Source(s),
                        _ => continue,
                    };
                    let dur = match end {
                        End::Turn => Duration::EndOfTurn,
                        End::Never => Duration::Permanent,
                        End::Source(s) => Duration::WhileControls(s),
                    };
                    story.push(format!("{q:?} takes {m:?} {end:?}"));
                    gain_control(&mut g, q, m, dur);
                    model.fx.push((m, q, end));
                }
                7 | 8 => {
                    story.push("end of turn".into());
                    end_turn_control(&mut g);
                    model.fx.retain(|f| f.2 != End::Turn);
                }
                9 => {
                    if g.perm(m).on_bf && !g.perm(m).phased {
                        story.push(format!("{m:?} dies"));
                        zones::die(&mut g, m, "sba").unwrap();
                        end_links(&mut g);
                    }
                }
                10 => {
                    if g.perm(m).on_bf && !g.perm(m).phased {
                        story.push(format!("{m:?} phases out"));
                        zones::phase_out(&mut g, &[m]);
                    } else {
                        let p = g.perm(m).owner;
                        story.push(format!("{p:?} untaps"));
                        turn::phase_in_for(&mut g, p);
                    }
                }
                _ => {
                    if rnd(8) == 0 && g.players.iter().filter(|p| p.alive).count() > 2 && g.player(q).alive {
                        story.push(format!("{q:?} leaves"));
                        kill(&mut g, q);
                        ms.retain(|&m| g.perm(m).on_bf);
                        model.base.iter_mut().for_each(|_| ());
                        if ms.is_empty() {
                            break;
                        }
                    }
                }
            }
            model.settle(&g);
            for &m in ms.iter().filter(|&&m| g.perm(m).on_bf) {
                let want = model.holder(m);
                assert_eq!(g.perm(m).owner, want, "round {round}, {m:?}: {}", story.join("; "));
                for q in ps {
                    let n = g.player(q).perms.iter().filter(|&&x| x == m).count();
                    assert_eq!(n, usize::from(q == want), "listed under its controller only: {}", story.join("; "));
                }
            }
        }
    }
}

/// a chain of "for as long as you control" longer than the settling's passes
#[test]
#[ignore = "adv6: control settling stops after 16 passes, open"]
fn a_long_chain_of_control_effects_ends_together() {
    for order in [false, true] {
        let mut g = game();
        let n = 24;
        let first = perm(&mut g, P0, ANGEL);
        let links: Vec<PermId> = (0..n).map(|_| perm(&mut g, P1, ELVES)).collect();
        let mut chain = vec![first];
        chain.extend(&links);
        for w in chain.windows(2) {
            gain_control(&mut g, P0, w[1], Duration::WhileControls(w[0]));
        }
        if order {
            g.control_links.reverse();
        }
        gain_control(&mut g, P2, first, Duration::Permanent);
        let left = links.iter().filter(|&&m| g.perm(m).owner != P1).count();
        assert_eq!(left, 0, "every one is P1's again (newest link first: {order})");
    }
}

// ------------------------------------------------------------------ animated lands: the same object

/// a spell that targets a land still has its target when the land is a creature too by the time it resolves
#[test]
#[ignore = "adv6: a land animated in response is no longer the target, open"]
fn a_land_animated_in_response_is_still_the_target() {
    let mut g = game();
    let l = lands(&mut g, P1, "Mutavault", 1, false)[0];
    lands(&mut g, P0, "Command Tower", 5, false);
    let c = hand(&mut g, P0, &["Beast Within"])[0];
    let other = perm(&mut g, P1, ANGEL);
    let m = animate(&mut g, P1, l, 2, 2, &[], false); // (in response, its target already chosen)
    let ctx = Ctx { target: Some(l), ..Ctx::default() };
    cast::cast_card(&mut g, P0, c, "hand", ctx).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(m).on_bf && g.perm(other).on_bf, "the target is destroyed, nothing else");
}

/// what named the creature names the land when the animation ends, and the other way round
#[test]
fn references_follow_an_animation_both_ways() {
    let mut g = game();
    let l = lands(&mut g, P0, "Forest", 1, false)[0];
    let t = perm(&mut g, P1, ANGEL);
    gain_control(&mut g, P0, t, Duration::WhileControls(l));
    let e = perm(&mut g, P0, "Lightning Greaves");
    for _ in 0..3 {
        let m = animate(&mut g, P0, l, 3, 3, &[], false);
        g.perm_mut(e).attached = Some(m);
        g.perm_mut(m).plus += 1;
        end_links(&mut g);
        assert_eq!(g.perm(t).owner, P0, "the land is there, as a creature");
        assert_eq!(epow(&g, m), 3 + g.perm(m).plus);
        revert_animated(&mut g).unwrap();
        end_links(&mut g);
        assert_eq!(g.perm(t).owner, P0, "the land is there");
        assert!(g.perm(l).on_bf && !g.perm(m).on_bf);
        assert!(g.control_links.iter().all(|k| k.anchor != m && k.stolen != m));
    }
    assert_eq!(g.perm(l).plus, 3, "counters stay (122)");
}

/// Druid Class level 3: "target land you control becomes a creature with haste": with four untapped lands left after its
/// cost, the AI animates one of them, not a tapped one that cannot attack
#[test]
#[ignore = "adv6: Druid Class level 3 animates a tapped land (new), open"]
fn druid_class_animates_a_land_that_can_attack() {
    let mut g = game();
    lands(&mut g, P0, "Forest", 9, false);
    let class = perm(&mut g, P0, "Druid Class");
    g.perm_mut(class).data.set(DataKey::Level, Val::Int(2));
    let f = g.registry.get(g.perm(class).card()).and_then(|i| i.options).unwrap();
    let opts = f(&mut g, class, P0, Some(false)).unwrap();
    let Some(Action::Ability { src, f, arg }) = opts.into_iter().find_map(|o| o.act) else {
        panic!("no level 3 option")
    };
    assert!(f(&mut g, src, P0, arg).unwrap());
    let m = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).data.truthy(DataKey::DruidClass)).unwrap();
    assert!(g.player(P0).lands.iter().any(|&l| !g.perm(l).tapped), "lands to spare");
    assert!(!g.perm(m).tapped, "it has haste and could attack");
}

// ------------------------------------------------------------------ a permanent without abilities

/// "loses all abilities": no mana ability either
#[test]
#[ignore = "adv6: a permanent without abilities still taps for mana, open"]
fn an_elk_taps_for_no_mana() {
    let mut bad = vec![];
    for name in [ELVES, "Sol Ring", "Birds of Paradise", "Arcane Signet"] {
        let mut g = game();
        let m = perm(&mut g, P0, name);
        g.perm_mut(m).sick = false;
        assert!(can_pay(&g, P0, 1, "", false), "{name}");
        removal::apply_removal(&mut g, Some(P1), m, "elk", None).unwrap();
        assert!(g.perm(m).neutered, "{name}");
        g.perm_mut(m).tapped = false;
        if can_pay(&g, P0, 1, "", false) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "these Elks still make mana: {bad:?}");
}

#[test]
fn an_elk_has_none_of_its_cards_statics() {
    let mut g = game();
    let m = perm(&mut g, P0, "Thought Vessel");
    assert!(turn::no_max_hand(&g, P0));
    removal::apply_removal(&mut g, Some(P1), m, "elk", None).unwrap();
    assert!(!turn::no_max_hand(&g, P0), "no maximum hand size again");
}

#[test]
fn an_elk_keeps_counters_and_later_grants() {
    let mut g = game();
    let m = perm(&mut g, P1, ANGEL);
    g.perm_mut(m).plus = 2;
    removal::apply_removal(&mut g, Some(P0), m, "elk", None).unwrap();
    assert_eq!(epow(&g, m), 5, "3/3 with two counters");
    assert!(!combat::kw(&g, m, "vigilance") && !g.perm(m).fly);
    assert_eq!(mana_value(&g, m), 5, "it keeps its mana cost");
}

// ------------------------------------------------------------------ wipes and shields

#[test]
fn shields_cover_what_their_cards_say() {
    let mut g = game();
    let cre = perm(&mut g, P1, ANGEL);
    let art = perm(&mut g, P1, "Sol Ring");
    let tok = token(&mut g, P1, 1);
    let kept = |g: &Game, s: Option<&'static str>| [cre, art, tok].map(|m| removal::shields(g, s, m));
    assert_eq!(kept(&g, Some("indes")), [true, true, true]);
    assert_eq!(kept(&g, Some("indes_cre")), [true, false, true]);
    assert_eq!(kept(&g, Some("indes_tok")), [false, false, true]);
    assert_eq!(kept(&g, None), [false; 3]);
    assert!(!removal::reaches_tokens(Some("indes")) && removal::reaches_tokens(Some("indes_cre")));
}

#[test]
#[ignore = "adv6: known open 2, artifact wipes leave Treasures, open"]
fn a_wipe_of_artifacts_takes_the_counted_tokens() {
    let mut bad = vec![];
    for (name, kind) in [("Farewell", "farewell"), ("Austere Command", "austere"), ("Vandalblast", "vandal")] {
        let mut g = game();
        g.player_mut(P1).treasures = 3;
        perm(&mut g, P1, "Sol Ring");
        perm(&mut g, P1, "Mana Vault");
        lands(&mut g, P0, "Command Tower", 8, false);
        let c = card(&g, name);
        removal::apply_wipe(&mut g, P0, sim_core::sym::intern(kind), Some(c), &Ctx::default()).unwrap();
        if g.player(P1).treasures > 0 {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "known open 2: {bad:?}");
}
