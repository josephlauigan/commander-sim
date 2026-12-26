//! Seventh round on copies: the findings of the sixth review, closed by general causes, and two scans that keep them
//! closed (a direct walk of `.perms` for creatures; an ability read from a permanent's card that ignores lost abilities).

use std::collections::BTreeMap;
use std::path::Path;

use sim_core::engine::control::{Duration, gain_control};
use sim_core::engine::life::check_state;
use sim_core::engine::mana::{Source, can_pay, mana_units};
use sim_core::engine::{cast, combat, removal, stack, turn, zones};
use sim_core::hooks::Action;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::sym::intern;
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

fn arbor(g: &mut Game, p: PlayerId) -> PermId {
    let a = lands(g, p, ARBOR, 1, false)[0];
    g.land_creatures = true;
    a
}

fn kill(g: &mut Game, p: PlayerId) {
    g.player_mut(p).life = 0;
    check_state(g).unwrap();
    assert!(!g.player(p).alive);
}

fn elk(g: &mut Game, m: PermId) {
    removal::apply_removal(g, None, m, "elk", None).unwrap();
    assert!(g.perm(m).neutered);
}

/// use the first option of permanent m (its AI ability list) whose label holds `label`
fn use_option(g: &mut Game, p: PlayerId, m: PermId, label: &str) {
    let imp = *g.registry.get(g.perm(m).card()).expect("card code");
    let opts = (imp.options.expect("options"))(g, m, p, Some(true)).unwrap();
    let labels: Vec<String> = opts.iter().map(|o| o.label.clone()).collect();
    let Some(Action::Ability { src, f, arg }) = opts.into_iter().find(|o| o.label.contains(label)).and_then(|o| o.act)
    else {
        panic!("no option {label:?} in {labels:?}");
    };
    assert!(f(g, src, p, arg).unwrap(), "{label}");
    stack::settle_stack(g).unwrap();
}

// ------------------------------------------------------------------ D1: Treasure Nabber

/// the controller of the effect leaves before its turn comes: the artifact goes back (800.4a)
#[test]
fn a_nabbed_artifact_goes_back_when_the_nabber_leaves() {
    let mut g = game();
    perm(&mut g, P0, "Treasure Nabber");
    let ring = perm(&mut g, P1, "Sol Ring");
    g.active = Some(P1);
    sim_core::engine::mana::pay(&mut g, P1, 2, "", false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.perm(ring).owner, P0);
    kill(&mut g, P0);
    assert!(g.perm(ring).on_bf && g.perm(ring).owner == P1);
    assert!(g.control_links.is_empty(), "the effect is over");
}

// ------------------------------------------------------------------ D3: which land is animated

#[test]
fn a_land_that_is_untapped_and_there_is_animated_first() {
    let mut g = game();
    let a = lands(&mut g, P0, "Forest", 1, true)[0];
    let b = lands(&mut g, P0, "Forest", 1, false)[0];
    let c = lands(&mut g, P0, "Forest", 1, false)[0];
    zones::phase_out(&mut g, &[c]);
    let rank = |m| sim_core::impls::lands::animate_rank(&g, m);
    assert!(rank(b) < rank(a) && rank(b) < rank(c), "untapped and phased in first");
}

// ------------------------------------------------------------------ D4: the counted tokens

#[test]
fn counted_tokens_count_only_what_is_there() {
    let mut g = game();
    for kind in ["Treasure", "Food", "Clue", "Blood"] {
        g.player_mut(P0).tokens.make(kind, 2, false);
    }
    g.player_mut(P0).tokens.incubate(3);
    zones::teferis_protection(&mut g, P0);
    let t = g.player(P0).tokens_there();
    assert_eq!((t.treasures, t.foods, t.clues, t.bloods, t.incubator), (0, 0, 0, 0, 0));
    g.player_mut(P0).tokens.make("Food", 1, false);
    assert_eq!(g.player(P0).tokens_there().foods, 1, "the new one is there");
    g.player_mut(P0).tokens.sacrifice("Food", 5);
    assert_eq!(g.player(P0).tokens_there().foods, 0);
    turn::step_start(&mut g, P0).unwrap();
    let t = g.player(P0).tokens_there();
    assert_eq!((t.treasures, t.foods, t.clues, t.bloods, t.incubator), (2, 2, 2, 2, 3), "they all come back");
}

// ------------------------------------------------------------------ D5: Dryad Arbor, the cEDH creature deck's paths

/// "As an additional cost to cast this spell, sacrifice a creature" (the other cost, `sac_fodder`, is in adv6)
#[test]
fn dryad_arbor_pays_an_additional_cost() {
    let mut g = game();
    let a = arbor(&mut g, P0);
    let c = hand(&mut g, P0, &["Village Rites"])[0];
    assert!(cast::additional_cost(&mut g, P0, c, false).unwrap(), "there is a creature to sacrifice");
    assert!(!g.perm(a).on_bf && !g.player(P0).lands.contains(&a));
}

/// convoke is not a {T} cost, so a summoning sick creature land taps for it (502, 702.51)
#[test]
fn a_summoning_sick_dryad_arbor_can_convoke() {
    let mut g = game();
    let c = hand(&mut g, P0, &[ARBOR])[0];
    g.land_creatures = true;
    turn::play_land_card(&mut g, P0, c, "plays").unwrap();
    let a = *g.player(P0).lands.last().unwrap();
    assert!(mana_units(&g, P0, false).iter().all(|u| u.src != Source::Land(a)), "no {{T}} ability yet");
    assert!(mana_units(&g, P0, true).iter().any(|u| u.src == Source::Perm(a)), "convoke");
}

/// Finale of Devastation with X of 10: creatures get +X/+X and haste
#[test]
fn finale_pumps_dryad_arbor() {
    let mut g = game();
    let a = arbor(&mut g, P0);
    lands(&mut g, P0, "Forest", 14, false);
    let c = hand(&mut g, P0, &["Finale of Devastation"])[0];
    cast::cast_card(&mut g, P0, c, "hand", Ctx { x: 10, ..Ctx::default() }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(sim_core::engine::values::epow(&g, a) >= 11 && !g.perm(a).sick);
}

/// Cryptolith Rite gives her the ability she already has; -1/-1 effects and counting see her
#[test]
fn dryad_arbor_is_counted_as_a_creature() {
    let mut g = game();
    arbor(&mut g, P1);
    perm(&mut g, P1, ELVES);
    assert_eq!(g.creature_field(P1).filter(|&&m| g.is_creature(m)).count(), 2);
    assert!(sim_core::ai::decks::wipe_loss(&g, P1, "destroy", P0) > sim_core::ai::decks::wipe_loss(&g, P1, "rift", P0));
}

// ------------------------------------------------------------------ D6: lost abilities

/// an artifact land that is an Elk taps for nothing; Urborg gives it {B} again
#[test]
fn a_land_that_lost_its_abilities_taps_only_for_what_it_is_given() {
    let mut g = game();
    let l = lands(&mut g, P0, "Great Furnace", 1, false)[0];
    g.perm_mut(l).neutered = true;
    assert!(!can_pay(&g, P0, 1, "", false), "no ability of its own");
    lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, false);
    assert!(can_pay(&g, P0, 0, "B", false) && !can_pay(&g, P0, 0, "R", false), "a Swamp too");
}

/// "creatures you control have '{T}: add one mana of any colour'" still works on an Elk
#[test]
fn an_elk_taps_for_the_mana_cryptolith_rite_gives() {
    let mut g = game();
    let m = perm(&mut g, P0, ELVES);
    elk(&mut g, m);
    assert!(!can_pay(&g, P0, 0, "G", false));
    perm(&mut g, P0, "Cryptolith Rite");
    assert!(can_pay(&g, P0, 0, "B", false));
}

/// an Elk offers none of its card's abilities and is not found by them
#[test]
fn an_elk_has_no_abilities_to_use_or_find() {
    let mut g = game();
    let m = perm(&mut g, P0, "Nevinyrral's Disk");
    g.perm_mut(m).tapped = false;
    elk(&mut g, m);
    assert!(sim_core::human::abilities::permanent_abilities(&g, P0, m).is_empty());
    assert!(sim_core::engine::values::card_name(&g, m).is_none(), "no name-based effect");
    let r = perm(&mut g, P0, "Thought Vessel");
    let tag = sim_core::tag::Tag::Rock;
    assert!(sim_core::engine::values::find(&g, P0, tag).contains(&r));
    elk(&mut g, r);
    assert!(sim_core::engine::values::find(&g, P0, tag).is_empty());
}

// ------------------------------------------------------------------ D7: phased-out lands

/// they are not among the lands, and come back where they were
#[test]
fn phased_out_lands_leave_the_land_list_and_return_in_order() {
    let mut g = game();
    let ls = lands(&mut g, P0, "Forest", 3, false);
    zones::phase_out(&mut g, &[ls[0], ls[2]]);
    assert_eq!(g.player(P0).lands, vec![ls[1]]);
    assert_eq!(g.player(P0).phased_lands, vec![ls[0], ls[2]]);
    let d = lands(&mut g, P0, "Forest", 1, false)[0];
    turn::step_start(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).lands, vec![ls[0], ls[1], ls[2], d]);
    assert!(g.player(P0).phased_lands.is_empty() && ls.iter().all(|&l| !g.perm(l).phased));
}

/// 800.4a: what gave a player who left control of a land ends; phased out, the land goes back to its owner's list and
/// phases in at its owner's next untap step (702.26k)
#[test]
fn a_land_phased_out_under_a_player_who_left_comes_back_to_its_owner() {
    let mut g = game();
    let l = lands(&mut g, P1, "Forest", 1, false)[0];
    gain_control(&mut g, P0, l, Duration::EndOfTurn);
    zones::phase_out(&mut g, &[l]);
    kill(&mut g, P0);
    assert_eq!(g.player(P1).phased_lands, vec![l]);
    turn::step_start(&mut g, P1).unwrap();
    assert!(g.player(P1).lands.contains(&l) && g.player(P1).phased_lands.is_empty() && !g.perm(l).phased);
}

/// a borrowed land that phased out goes back when the effect ends, still phased out, and returns to its owner's list
#[test]
fn a_borrowed_land_that_phased_out_goes_back() {
    let mut g = game();
    let l = lands(&mut g, P1, "Forest", 1, false)[0];
    gain_control(&mut g, P0, l, Duration::EndOfTurn);
    zones::phase_out(&mut g, &[l]);
    assert!(g.player(P0).phased_lands.contains(&l));
    sim_core::engine::control::end_turn_control(&mut g);
    assert!(g.player(P1).phased_lands.contains(&l) && !g.player(P0).phased_lands.contains(&l));
    // 702.26a: it phases in during the untap step of the player who controlled it when it phased out
    turn::step_start(&mut g, P0).unwrap();
    assert!(g.player(P1).lands.contains(&l) && !g.player(P0).lands.contains(&l));
}

// ------------------------------------------------------------------ D9: a control Aura that phased out alone

#[test]
fn a_control_aura_applies_again_at_its_old_place_when_it_is_back() {
    let mut g = game();
    let t = perm(&mut g, P1, ANGEL);
    let a = perm(&mut g, P0, "Wild Growth");
    g.perm_mut(a).attached = Some(t);
    gain_control(&mut g, P0, t, Duration::Attached(a));
    // a later effect stays later
    gain_control(&mut g, P2, t, Duration::EndOfTurn);
    zones::phase_out(&mut g, &[a]);
    assert_eq!(g.perm(t).owner, P2);
    turn::step_start(&mut g, P0).unwrap();
    assert_eq!(g.perm(t).owner, P2, "the later effect still wins");
    sim_core::engine::control::end_turn_control(&mut g);
    assert_eq!(g.perm(t).owner, P0, "then the Aura's");
}

// ------------------------------------------------------------------ open 2: wipes take the counted tokens

/// P1 has two of each counted token and a Sol Ring; P0 the wiper
fn hoard() -> (Game, PermId) {
    let mut g = game();
    for kind in ["Treasure", "Food", "Clue", "Blood"] {
        g.player_mut(P1).tokens.make(kind, 2, false);
    }
    g.player_mut(P1).tokens.incubate(2);
    let ring = perm(&mut g, P1, "Sol Ring");
    lands(&mut g, P0, "Command Tower", 12, false);
    (g, ring)
}

fn left(g: &Game, p: PlayerId) -> u32 {
    g.player(p).tokens_there().total()
}

#[test]
fn every_artifact_wipe_takes_the_counted_tokens() {
    let mut bad = vec![];
    for name in [
        "Farewell",
        "Austere Command",
        "Vandalblast",
        "Cyclonic Rift",
        "Cleansing Nova",
        "Ruinous Ultimatum",
        "Hour of Revelation",
        "Culling Ritual",
    ] {
        let (mut g, ring) = hoard();
        // Austere Command, Farewell, Cleansing Nova: give the artifact mode something worth taking
        perm(&mut g, P1, "Mana Vault");
        let c = hand(&mut g, P0, &[name])[0];
        let kicked = matches!(name, "Cyclonic Rift" | "Vandalblast");
        let kind = g.db.get(c).tags.str(sim_core::tag::Tag::Wipe).map(intern);
        match kind {
            Some(kind) if kicked => removal::apply_wipe(&mut g, P0, kind, Some(c), &Ctx::default()).unwrap(),
            _ => {
                cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
                stack::settle_stack(&mut g).unwrap();
            }
        }
        if g.perm(ring).on_bf || left(&g, P1) > 0 {
            bad.push((name, g.perm(ring).on_bf, left(&g, P1)));
        }
    }
    assert!(bad.is_empty(), "(card, Sol Ring still there, tokens left): {bad:?}");
}

#[test]
fn rivers_rebuke_returns_the_counted_tokens() {
    let (mut g, _) = hoard();
    let c = hand(&mut g, P0, &["River's Rebuke"])[0];
    removal::apply_wipe(&mut g, P0, intern("rebuke"), Some(c), &Ctx { victim: Some(P1), ..Ctx::default() }).unwrap();
    assert_eq!(left(&g, P1), 0);
}

#[test]
fn the_activated_wipes_take_the_counted_tokens() {
    for (name, label) in [
        ("Nevinyrral's Disk", "Disk"),
        ("Oblivion Stone", "(destroy)"),
        ("Ratchet Bomb", "mana value 0"),
        ("Pernicious Deed", "Deed"),
        ("Steel Hellkite", "X=0"),
    ] {
        let (mut g, ring) = hoard();
        if name == "Ratchet Bomb" || name == "Steel Hellkite" {
            // only the tokens (mana value 0) are worth a bomb with no counters
            zones::exile_perm(&mut g, ring).unwrap();
        } else {
            for _ in 0..3 {
                perm(&mut g, P1, "Mana Vault");
            }
        }
        let m = perm(&mut g, P0, name);
        g.perm_mut(m).tapped = false;
        g.perm_mut(m).sick = false;
        lands(&mut g, P0, "Command Tower", 8, false);
        if name == "Steel Hellkite" {
            // it must have dealt combat damage to that player this turn
            let hit = Val::List(vec![Val::Stamp(g.turn_stamp()), Val::Player(P1)]);
            g.perm_mut(m).data.set(DataKey::Hit, hit);
        }
        use_option(&mut g, P0, m, label);
        assert_eq!(left(&g, P1), 0, "{name}");
    }
}

#[test]
fn dismantling_wave_cycled_takes_the_counted_tokens() {
    let (mut g, _) = hoard();
    lands(&mut g, P0, "Plains", 2, false);
    let c = hand(&mut g, P0, &["Dismantling Wave"])[0];
    let imp = *g.registry.get(c).unwrap();
    let opts = (imp.hand_options.unwrap())(&mut g, c, P0, Some(true)).unwrap();
    let Some(Action::Plan { f, arg }) = opts.into_iter().find_map(|o| o.act) else { panic!("cycle it") };
    f(&mut g, P0, arg).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(left(&g, P1), 0);
}

/// indestructible: what destroys leaves the tokens, what exiles takes them
#[test]
fn darksteel_forge_keeps_the_counted_tokens_from_destruction_only() {
    let (mut g, _) = hoard();
    perm(&mut g, P1, "Darksteel Forge");
    let before = left(&g, P1);
    let c = hand(&mut g, P0, &["Vandalblast"])[0];
    removal::apply_wipe(&mut g, P0, intern("vandal"), Some(c), &Ctx::default()).unwrap();
    assert_eq!(left(&g, P1), before);
    let c = hand(&mut g, P0, &["Farewell"])[0];
    removal::apply_wipe(&mut g, P0, intern("farewell"), Some(c), &Ctx::default()).unwrap();
    assert_eq!(left(&g, P1), 0, "exiled");
}

#[test]
fn the_ai_counts_the_tokens_a_wipe_would_take() {
    let mut g = game();
    let none = sim_core::ai::decks::wipe_loss(&g, P1, "vandal", P0);
    g.player_mut(P1).tokens.make("Treasure", 5, false);
    assert!(sim_core::ai::decks::wipe_loss(&g, P1, "vandal", P0) > none);
    assert!(sim_core::ai::decks::wipe_eval(&g, P0, "vandal").0 > 0.0);
    assert!(sim_core::ai::decks::wipe_eval(&g, P0, "rift").0 > 0.0);
}

// ------------------------------------------------------------------ blockers are declared before any damage

/// P0 attacks P1 and P2 at once. A creature that comes back to P2 when P1 loses was not there when blocks were declared
/// (509, then 510): it cannot block
#[test]
#[ignore = "here each defender's combat still resolves in turn; branch fix-shared declares every block before any damage: un-ignore at the merge"]
fn a_creature_that_returns_when_a_defender_dies_cannot_block() {
    let mut g = game();
    let atk = [token(&mut g, P0, 1), token(&mut g, P0, 1), token(&mut g, P0, 1)];
    let held = perm(&mut g, P2, ANGEL);
    gain_control(&mut g, P1, held, Duration::Permanent);
    g.player_mut(P1).life = 1;
    g.player_mut(P2).life = 20;
    for a in atk {
        g.perm_mut(a).sick = false;
    }
    combat::combat(&mut g, P0).unwrap();
    assert!(!g.player(P1).alive, "two at the player with the blocker: one gets through");
    assert_eq!(g.player(P2).life, 19, "the Angel that came back was not there to block the third");
}

// ------------------------------------------------------------------ a random test of control effects

#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Turn,
    Never,
    Source(PermId),
    Aura(PermId),
    Monarch(PlayerId),
}

/// a model of 613.7: each object has the player it entered under and a list of effects in the order they began
#[derive(Default)]
struct Model {
    base: BTreeMap<u32, PlayerId>,
    fx: Vec<(PermId, PlayerId, End)>,
}

impl Model {
    fn holder(&self, g: &Game, m: PermId) -> PlayerId {
        let base = self.base[&m.0];
        // an Aura that phased out by itself has no ability while it is away (702.26b)
        let idle = |e: &End| matches!(e, End::Aura(a) if g.perm(*a).phased && !g.perm(m).phased);
        self.fx.iter().rfind(|f| f.0 == m && !idle(&f.2)).map_or(base, |f| f.1)
    }

    fn settle(&mut self, g: &Game) {
        loop {
            // first what is over by itself
            self.fx.retain(|&(m, p, end)| {
                g.perm(m).on_bf
                    && g.player(p).alive
                    && match end {
                        End::Aura(a) => g.perm(a).on_bf && g.perm(a).attached == Some(m),
                        End::Monarch(q) => g.monarch == Some(q),
                        _ => true,
                    }
            });
            // then, one at a time, what hung on a change of hands
            let there = |s: PermId| g.perm(s).on_bf && !g.perm(s).phased;
            let over = (0..self.fx.len()).find(|&i| {
                let (_, p, end) = self.fx[i];
                matches!(end, End::Source(s) if !there(s) || self.holder(g, s) != p)
            });
            let Some(i) = over else { return };
            self.fx.remove(i);
        }
    }

    /// the object m goes by another id now (a land that is animated, or stops being a creature)
    fn rename(&mut self, m: PermId, to: PermId) {
        if let Some(b) = self.base.remove(&m.0) {
            self.base.insert(to.0, b);
        }
        for f in &mut self.fx {
            if f.0 == m {
                f.0 = to;
            }
            if f.2 == End::Source(m) {
                f.2 = End::Source(to);
            }
        }
    }
}

/// exchanges, blinks, control Auras, the monarch and an animated land, with effects of five durations, ends of turn,
/// deaths, phasing and a player who leaves: every object's controller is the model's, and it is listed once, under it
#[test]
fn random_control_effects_with_exchanges_blinks_auras_and_lands_follow_the_model() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut rnd = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize % n
    };
    for round in 0..1500 {
        let mut g = game();
        let ps = [P0, P1, P2];
        let mut ms: Vec<PermId> = (0..5).map(|i| perm(&mut g, ps[i % 3], ANGEL)).collect();
        ms.push(lands(&mut g, ps[rnd(3)], "Forest", 1, false)[0]);
        let mut model = Model::default();
        for &m in &ms {
            model.base.insert(m.0, g.perm(m).owner);
        }
        let mut story: Vec<String> = vec![];
        for _ in 0..60 {
            if ms.is_empty() {
                break;
            }
            let i = rnd(ms.len());
            let m = ms[i];
            let q = ps[rnd(3)];
            let there = g.perm(m).on_bf && !g.perm(m).phased;
            match rnd(20) {
                0..=4 => {
                    if !g.perm(m).on_bf || !g.player(q).alive {
                        continue;
                    }
                    let s = ms[rnd(ms.len())];
                    let end = match rnd(4) {
                        0 => End::Turn,
                        1 => End::Never,
                        2 if s != m && g.perm(s).on_bf && !g.perm(s).phased && g.perm(s).owner == q => End::Source(s),
                        3 if g.monarch == Some(q) => End::Monarch(q),
                        _ => continue,
                    };
                    let dur = match end {
                        End::Turn => Duration::EndOfTurn,
                        End::Never => Duration::Permanent,
                        End::Source(s) => Duration::WhileControls(s),
                        End::Monarch(q) => Duration::Monarch(q),
                        End::Aura(_) => unreachable!(),
                    };
                    story.push(format!("{q:?} takes {m:?} {end:?}"));
                    gain_control(&mut g, q, m, dur);
                    model.fx.push((m, q, end));
                }
                5 => {
                    // a control Aura on a creature
                    if !there || !g.is_creature(m) || !g.player(q).alive {
                        continue;
                    }
                    let a = perm(&mut g, q, "Ethereal Armor");
                    if !g.perm(a).on_bf {
                        continue;
                    }
                    g.perm_mut(a).attached = Some(m);
                    story.push(format!("{q:?} takes {m:?} with Aura {a:?}"));
                    gain_control(&mut g, q, m, Duration::Attached(a));
                    model.fx.push((m, q, End::Aura(a)));
                }
                6 => {
                    // an exchange: two effects (701.10)
                    let n = ms[rnd(ms.len())];
                    if !there || !g.perm(n).on_bf || g.perm(n).phased || g.perm(n).owner == g.perm(m).owner {
                        continue;
                    }
                    let (a, b) = (g.perm(m).owner, g.perm(n).owner);
                    story.push(format!("exchange {m:?} and {n:?}"));
                    gain_control(&mut g, b, m, Duration::Permanent);
                    model.fx.push((m, b, End::Never));
                    model.settle(&g);
                    gain_control(&mut g, a, n, Duration::Permanent);
                    model.fx.push((n, a, End::Never));
                }
                7 => {
                    // a blink: a new object, under its owner
                    if !there || g.perm(m).cd.is_none_or(|c| g.db.get(c).land) {
                        continue;
                    }
                    let (c, orig) = (g.perm(m).card(), g.perm(m).orig);
                    if !g.player(orig).alive {
                        continue;
                    }
                    zones::exile_perm(&mut g, m).unwrap();
                    sim_core::engine::control::end_links(&mut g);
                    model.settle(&g);
                    model.base.remove(&m.0);
                    assert!(g.player_mut(orig).exile.take(c));
                    let n = zones::enter(&mut g, orig, c, zones::Enter::default()).unwrap();
                    story.push(format!("{m:?} blinks as {n:?}"));
                    model.base.insert(n.0, orig);
                    ms[i] = n;
                }
                8 => {
                    if g.player(q).alive && g.monarch != Some(q) {
                        story.push(format!("{q:?} is the monarch"));
                        sim_core::cardcode::become_monarch(&mut g, q).unwrap();
                        sim_core::engine::control::end_links(&mut g);
                    }
                }
                9 => {
                    // the land becomes a creature, or every animation ends
                    if let Some(k) =
                        ms.iter().position(|&l| g.perm(l).on_bf && g.perm(l).cd.is_some_and(|c| g.db.get(c).land))
                    {
                        let l = ms[k];
                        if g.animated.is_empty() {
                            if g.perm(l).phased {
                                continue;
                            }
                            let p = g.perm(l).owner;
                            let n = sim_core::impls::lands::animate(&mut g, p, l, 2, 2, &[], false);
                            story.push(format!("{l:?} is animated as {n:?}"));
                            model.rename(l, n);
                            ms[k] = n;
                        }
                    } else if !g.animated.is_empty() {
                        let pairs: Vec<(PermId, PermId)> = ms
                            .iter()
                            .filter_map(|&n| match g.perm(n).data.get(DataKey::Land) {
                                Some(Val::Land(l)) => Some((n, *l)),
                                _ => None,
                            })
                            .collect();
                        story.push("animations end".into());
                        sim_core::impls::lands::revert_animated(&mut g).unwrap();
                        for (n, l) in pairs {
                            model.rename(n, l);
                            *ms.iter_mut().find(|x| **x == n).unwrap() = l;
                        }
                    }
                }
                10 | 11 => {
                    story.push("end of turn".into());
                    sim_core::engine::control::end_turn_control(&mut g);
                    model.fx.retain(|f| f.2 != End::Turn);
                }
                12 => {
                    if there && g.animated.is_empty() {
                        story.push(format!("{m:?} dies"));
                        zones::die(&mut g, m, "sba").unwrap();
                        sim_core::engine::control::end_links(&mut g);
                    }
                }
                13 | 14 => {
                    // something phases out: a permanent here, or one of the control Auras
                    let auras: Vec<PermId> = model
                        .fx
                        .iter()
                        .filter_map(|f| match f.2 {
                            End::Aura(a) if g.perm(a).on_bf && !g.perm(a).phased => Some(a),
                            _ => None,
                        })
                        .collect();
                    let x = if !auras.is_empty() && rnd(2) == 0 { auras[rnd(auras.len())] } else { m };
                    if g.perm(x).on_bf && !g.perm(x).phased {
                        story.push(format!("{x:?} phases out"));
                        zones::phase_out(&mut g, &[x]);
                    }
                }
                15 | 16 => {
                    if g.player(q).alive {
                        story.push(format!("{q:?} untaps"));
                        turn::phase_in_for(&mut g, q);
                    }
                }
                _ => {
                    if rnd(8) == 0 && g.players.iter().filter(|p| p.alive).count() > 2 && g.player(q).alive {
                        story.push(format!("{q:?} leaves"));
                        kill(&mut g, q);
                        ms.retain(|&m| g.perm(m).on_bf && g.player(g.perm(m).owner).alive);
                    }
                }
            }
            check_state(&mut g).unwrap(); // (before anyone gets priority again: an Aura on what is no creature falls)
            model.settle(&g);
            for &m in ms.iter().filter(|&&m| g.perm(m).on_bf && g.player(g.perm(m).owner).alive) {
                let want = model.holder(&g, m);
                let tail = || story[story.len().saturating_sub(14)..].join("; ");
                assert_eq!(g.perm(m).owner, want, "round {round}, {m:?}: {}", tail());
                for q in ps {
                    let pl = g.player(q);
                    let n = pl.perms.iter().chain(&pl.lands).chain(&pl.phased_lands).filter(|&&x| x == m).count();
                    assert_eq!(n, usize::from(q == want), "round {round}, {m:?} listed under {q:?}: {}", tail());
                }
            }
        }
    }
}

// ------------------------------------------------------------------ the scans

/// the source with comments and the insides of strings blanked
fn strip(src: &str) -> Vec<u8> {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                out[i] = b' ';
                i += 1;
            }
        } else if b[i] == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                let n = if b[i] == b'\\' { 2 } else { 1 };
                for k in i..(i + n).min(b.len()) {
                    if b[k] != b'\n' {
                        out[k] = b'_';
                    }
                }
                i += n;
            }
            i += 1;
        } else if b[i] == b'\''
            && (b.get(i + 2) == Some(&b'\'') || (b.get(i + 1) == Some(&b'\\') && b.get(i + 3) == Some(&b'\'')))
        {
            let n = if b[i + 1] == b'\\' { 4 } else { 3 };
            out[i + 1..i + n - 1].fill(b'_');
            i += n;
        } else {
            i += 1;
        }
    }
    out
}

/// the statement (a `for` or `if` with its block) that holds byte p
fn statement(s: &[u8], p: usize) -> (usize, usize) {
    let mut depth = 0i32;
    let mut i = p;
    while i > 0 {
        match s[i - 1] {
            b')' | b']' => depth += 1,
            b'(' | b'[' => depth = (depth - 1).max(0),
            b';' | b'{' | b'}' if depth == 0 => break,
            _ => {}
        }
        i -= 1;
    }
    let mut depth = 0i32;
    let mut j = p;
    while j < s.len() {
        match s[j] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth < 0 {
                    break;
                }
                if depth == 0 && s[j] == b'}' {
                    let rest: Vec<u8> =
                        s[j + 1..].iter().copied().skip_while(u8::is_ascii_whitespace).take(4).collect();
                    let goes_on = rest.first().is_some_and(|c| b".)?;,&|".contains(c)) || rest.starts_with(b"else");
                    if !goes_on {
                        j += 1;
                        break;
                    }
                }
            }
            b';' if depth == 0 => {
                j += 1;
                break;
            }
            _ => {}
        }
        j += 1;
    }
    (i, j)
}

/// (file under crates/, the source, stripped) of every source file of the game and the practice server
fn sources() -> Vec<(String, String, Vec<u8>)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, root, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let src = std::fs::read_to_string(&p).unwrap();
                let s = strip(&src);
                out.push((p.strip_prefix(root).unwrap().to_string_lossy().into_owned(), src, s));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut out = vec![];
    for c in ["sim-core", "practice"] {
        walk(&root.join(c).join("src"), root, &mut out);
    }
    assert!(out.len() > 100, "the sources are there");
    out.sort();
    out
}

fn fn_name(s: &[u8], p: usize) -> String {
    let head = String::from_utf8_lossy(&s[..p]);
    let at = head.rfind("fn ").map_or(0, |i| i + 3);
    head[at..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect()
}

/// positions of `needle` in s
fn find_all(s: &[u8], needle: &str) -> Vec<usize> {
    let n = needle.as_bytes();
    s.windows(n.len()).enumerate().filter(|(_, w)| *w == n).map(|(i, _)| i).collect()
}

fn word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// does `text` hold `needle` not continued by another word character?
fn has_word(text: &str, needle: &str) -> bool {
    text.match_indices(needle).any(|(i, _)| {
        !needle.ends_with(|c: char| c.is_alphanumeric() || c == '_')
            || !text[i + needle.len()..].bytes().next().is_some_and(word)
    })
}

/// a walk of a player's `perms` that reads like a search for creatures must go through `Game::creature_field` (the
/// a creature land is a legal target for a person's creature removal, as it is for the AI's
#[test]
fn a_person_may_target_dryad_arbor_with_creature_removal() {
    let mut g = game();
    let a = lands(&mut g, P1, ARBOR, 1, false)[0];
    let swords = card(&g, "Swords to Plowshares");
    let ts = sim_core::human::legal::spell_targets(&g, P0, swords).unwrap();
    assert!(ts.contains(&sim_core::human::Target::Perm(a)), "{ts:?}");
}

#[test]
fn twinflame_copies_dryad_arbor() {
    let mut g = game();
    let a = lands(&mut g, P0, ARBOR, 1, false)[0];
    sim_core::human::urdragon::twinflame_tokens(&mut g, P0, &[a], None).unwrap();
    let copies = g.creature_field(P0).filter(|&&m| m != a && g.perm(m).token).count();
    assert_eq!(copies, 1);
}

/// creature lands are listed with the lands). Allowed: walks that are about something else
const PERMS_WALKS: &[(&str, &str, &str)] = &[
    ("sim-core/src/dsl/mod.rs", "has_targets", "601.2c: any permanent may be the target; power is the requirement's"),
    (
        "sim-core/src/ai/decks.rs",
        "gy_worth",
        "`.creature` is the card in the graveyard; the walk looks for engines by name",
    ),
    ("sim-core/src/ai/planner.rs", "next_turn", "untaps: the lands are done just above"),
    ("sim-core/src/ai/pool.rs", "special_options", "walks for Equipment; its creatures come from `creature_field`"),
    ("sim-core/src/ai/rules.rs", "next_upkeep_affordable", "untaps: the lands are done just above"),
    ("sim-core/src/dsl/mod.rs", "equip_options", "walks for Equipment; its creatures come from `creature_field`"),
    ("sim-core/src/dsl/mod.rs", "num", "devotion: mana symbols, which a land has none of"),
    ("sim-core/src/engine/life.rs", "sba_attachments", "walks for what is attached; a land is never attached"),
    ("sim-core/src/engine/mana.rs", "units", "mana of nonland permanents: the lands have a loop of their own"),
    ("sim-core/src/engine/removal.rs", "targets_of", "chains the creature lands and those an Aura reaches"),
    ("sim-core/src/engine/turn.rs", "step_start", "the untap step of nonlands: the lands are done just above"),
    ("sim-core/src/engine/turn.rs", "untapped_by_rule", "planeswalkers"),
    ("sim-core/src/engine/turn.rs", "upkeep", "upkeep abilities by card; no creature land has one"),
    ("sim-core/src/human/gaps_c.rs", "mirage_mirror", "chains the lands"),
    ("sim-core/src/human/legal.rs", "spell_targets", "chains the creature lands and those an Aura reaches"),
    ("sim-core/src/human/proliferate.rs", "candidates", "chains the lands"),
    ("sim-core/src/human/specs.rs", "decimate_cands", "chains the lands"),
    ("sim-core/src/impls/bulk_white.rs", "white_protect", "looks for one named creature card, which is no land"),
    ("sim-core/src/impls/combos.rs", "nonland_mana", "nonland sources only, by name of the value"),
    ("sim-core/src/impls/combos.rs", "on_bf_with", "looks for a named creature card, which is no land"),
    ("sim-core/src/impls/common.rs", "theorist_creatures", "chains the creature lands"),
    ("sim-core/src/impls/doomsday.rs", "build_uncached", "untaps a copy of the game: the lands are done just above"),
    ("sim-core/src/impls/fixes.rs", "foundry", "looks for Thopter and Servo tokens"),
    (
        "sim-core/src/impls/galadriel.rs",
        "attack_answers",
        "the defender's cards with an answer, by name; no land is one",
    ),
    ("sim-core/src/impls/galadriel.rs", "typed_pt", "walks for the banners and Door of Destinies"),
    ("sim-core/src/impls/kr_weaponry.rs", "resolve_pump", "chains the lands"),
    (
        "sim-core/src/impls/newcards_b.rs",
        "stagger_bonus",
        "looks for one named creature card; its blockers come from `creature_field`",
    ),
    (
        "sim-core/src/impls/rules.rs",
        "tezz_ult",
        "the ultimate animates artifacts; artifact lands are left out, as before this walk (open)",
    ),
    ("sim-core/src/impls/t0_anikthea.rs", "behemoth_cost", "noncreature enchantments"),
    ("sim-core/src/impls/t12_lathril.rs", "banner_pt", "walks for Patchwork Banner"),
    (
        "sim-core/src/impls/t12_lathril.rs",
        "prolif_value",
        "a value of counters on the nonlands; no creature land here gets counters by itself",
    ),
    ("sim-core/src/impls/t2.rs", "end_step_flicker", "a flicker worth making: a creature land has no enters ability"),
    ("sim-core/src/impls/t3_aurelia.rs", "fighter_options", "walks for Equipment"),
    ("sim-core/src/impls/trostani_panther.rs", "lands", "the lands and the animated ones"),
];

#[test]
fn no_walk_of_perms_looks_for_creatures() {
    const CREATURE: &[&str] = &[
        "is_creature",
        "Types::CREATURE",
        ".creature",
        "epow(",
        "etgh(",
        "can_attack",
        "can_block",
        ".sick",
        ".noatk",
        "has_haste",
        "has_type(",
    ];
    let mut found = BTreeMap::new();
    for (file, _, s) in sources() {
        for p in find_all(&s, ".perms") {
            if s.get(p + 6).copied().is_some_and(word) {
                continue;
            }
            // the arena of every permanent (`g.perms`) is no player's list
            let head = &s[..p];
            let owner: Vec<u8> = head.iter().rev().copied().take_while(|&c| word(c)).collect();
            if [&b"g"[..], b"2g", b"w", b"fles"].contains(&&owner[..]) {
                continue;
            }
            let (a, b) = statement(&s, p);
            let text = String::from_utf8_lossy(&s[a..b]);
            if let Some(hit) = CREATURE.iter().find(|n| has_word(&text, n)) {
                let line = s[..p].iter().filter(|&&c| c == b'\n').count() + 1;
                found.entry((file.clone(), fn_name(&s, p))).or_insert((line, *hit));
            }
        }
    }
    let new: Vec<_> = found
        .iter()
        .filter(|((f, n), _)| !PERMS_WALKS.iter().any(|a| a.0 == f && a.1 == n))
        .map(|((f, n), (line, hit))| format!("{f}:{line} fn {n} ({hit})"))
        .collect();
    assert!(new.is_empty(), "walk `Game::creature_field`, or say why not in PERMS_WALKS:\n{}", new.join("\n"));
    let gone: Vec<_> =
        PERMS_WALKS.iter().filter(|a| !found.contains_key(&(a.0.to_string(), a.1.to_string()))).collect();
    assert!(gone.is_empty(), "no longer needed in PERMS_WALKS: {gone:?}");
}

/// an ability, tag or name read from the card of a permanent must use `Perm::ability_cd` (a permanent that lost its
/// abilities has none). Allowed: reads of what the permanent is, or of the card itself
const CARD_READS: &[(&str, &str, &str)] = &[
    (
        "sim-core/src/engine/chars.rs",
        "station_met",
        "creature type from charge counters: what an Elk or Insect made of it is a creature either way",
    ),
    (
        "sim-core/src/engine/zones.rs",
        "to_zone_card_inner",
        "what the object was (a token's own mark), read as it leaves",
    ),
    ("sim-core/src/impls/alela.rs", "venser_blink_target", "which card to blink: it comes back with its abilities"),
    ("sim-core/src/impls/breach_line.rs", "breach_line", "the same name already on the table (the legend rule)"),
    ("sim-core/src/impls/breach_line.rs", "line_state", "the same name already on the table (the legend rule)"),
    ("sim-core/src/impls/bulk_white.rs", "extra_ward", "disguise: the ward a face-down creature has"),
    ("sim-core/src/impls/combos.rs", "gravecrawler", "another Zombie: not Gravecrawler itself, by name"),
    ("sim-core/src/impls/combos.rs", "loop_payoff", "leaves Goblin Bombardment itself out, by name"),
    ("sim-core/src/impls/common.rs", "altar", "an ability already being resolved: what made it"),
    ("sim-core/src/impls/common.rs", "blink_value", "what comes back after the blink, abilities and all"),
    ("sim-core/src/impls/common.rs", "reanimator_detach", "which Aura left: its own effect ends with it"),
    ("sim-core/src/impls/eldrazi_core.rs", "ulamog_pick", "whether a land is basic, which is no ability"),
    ("sim-core/src/impls/galadriel.rs", "name_type", "its own enters choice: the name only ranks the answers"),
    ("sim-core/src/impls/garland_cards.rs", "coerce_detach", "which Aura left: its own effect ends with it"),
    (
        "sim-core/src/impls/green_cards.rs",
        "is_face_down_radical",
        "a face-down card: turning it up is what gives it abilities",
    ),
    ("sim-core/src/impls/karn_cards.rs", "amulet_twin", "the same legendary name (the legend rule)"),
    ("sim-core/src/impls/karn_cards.rs", "name_of", "the name, for the log"),
    ("sim-core/src/impls/kr_weaponry.rs", "is_weaponry", "which Aura it is: its effect ends with it"),
    ("sim-core/src/impls/mine.rs", "kefka_ruin_do", "its own ability resolving: which card transforms"),
    ("sim-core/src/impls/sephfs.rs", "dread_fodder", "Reassembling Skeleton's ability works from the graveyard"),
    ("sim-core/src/impls/t0_zurgo.rs", "goaded_by", "which Aura goads"),
    ("sim-core/src/impls/t12_brago_meren.rs", "flicker_picks", "what is worth blinking: it comes back with its mana"),
    ("sim-core/src/impls/t2.rs", "brago", "what is worth blinking: it comes back with its abilities"),
    ("sim-core/src/impls/t5.rs", "felidar", "which creature to leave out of a blink: it comes back with its abilities"),
    ("sim-core/src/impls/t6_green2.rs", "woodland_can_copy", "the same legendary name (the legend rule)"),
    ("sim-core/src/impls/t6_scion.rs", "copy_clash", "the same legendary name (the legend rule)"),
];

#[test]
fn no_ability_is_read_past_a_loss_of_abilities() {
    const READS: &[&str] = &[
        ".tag(",
        ".tags.str(",
        ".tags.int(",
        ".tags.has(",
        ".has_kw(",
        ".kws",
        ".abilities",
        ".name",
        "cname(",
        "name_of(",
    ];
    let mut found = BTreeMap::new();
    for (file, _, s) in sources() {
        for how in [".cd.is_some_and(", ".cd.is_none_or(", ".cd.and_then(", ".cd.map_or("] {
            for p in find_all(&s, how) {
                let (_, b) = statement(&s, p);
                let text = String::from_utf8_lossy(&s[p..b.min(p + 260)]).into_owned();
                // legendary is what it is, not an ability
                let text = text.replace(".tag(Tag::Leg)", "").replace(".tag(crate::tag::Tag::Leg)", "");
                if READS.iter().any(|n| text.contains(n)) && !text.contains("neutered") {
                    let line = s[..p].iter().filter(|&&c| c == b'\n').count() + 1;
                    found.entry((file.clone(), fn_name(&s, p))).or_insert(line);
                }
            }
        }
    }
    let new: Vec<_> = found
        .iter()
        .filter(|((f, n), _)| !CARD_READS.iter().any(|a| a.0 == f && a.1 == n))
        .map(|((f, n), line)| format!("{f}:{line} fn {n}"))
        .collect();
    assert!(new.is_empty(), "read `ability_cd`, or say why not in CARD_READS:\n{}", new.join("\n"));
    let gone: Vec<_> = CARD_READS.iter().filter(|a| !found.contains_key(&(a.0.to_string(), a.1.to_string()))).collect();
    assert!(gone.is_empty(), "no longer needed in CARD_READS: {gone:?}");
}

/// the two forms the scan above missed (the seventh review): a card bound out of `.cd` and then asked for its
/// abilities, and a permanent picked by `.cd == Some(..)`. Allowed, by what the site asks: what the permanent is, what a
/// copy or a blink of it would be, which card it is, or an ability that is resolving
const BOUND_READS: &[(&str, &str)] = &[
    // the ability already resolving, or the card that has just entered and resolves its own enters ability
    ("sim-core/src/engine/hooks.rs", "run_hook"),
    ("sim-core/src/human/choices.rs", "etb_removal"),
    ("sim-core/src/impls/t0_anikthea.rs", "ondu"),
    // every read of an ability is behind `neutered`; Mikaeus's grant reaches a creature without abilities
    ("sim-core/src/impls/marchesa.rs", "mon_tier"),
    // every loss of abilities is filtered out first (`neutered`)
    ("sim-core/src/dsl/mod.rs", "borrowed_abilities"),
    ("sim-core/src/dsl/mod.rs", "fire_inner"),
    ("sim-core/src/dsl/mod.rs", "note_batch_death"),
    ("sim-core/src/engine/chars.rs", "has_keyword"),
    ("sim-core/src/engine/chars.rs", "pt_changes"),
    ("sim-core/src/engine/chars.rs", "static_bonus"),
    ("sim-core/src/engine/chars.rs", "subtypes"),
    ("sim-core/src/engine/hooks.rs", "hooked"),
    ("sim-core/src/engine/mana.rs", "marvin_donor"),
    ("sim-core/src/human/combos.rs", "fodder_pool"),
    ("sim-core/src/impls/mikaeus_recursion.rs", "undying_covers"),
    // what a copy, a blink or a recast of it would be
    ("sim-core/src/impls/common.rs", "blink_value"),
    ("sim-core/src/impls/common.rs", "mine_etb_value"),
    ("sim-core/src/impls/karn_gilded_cards.rs", "copy_value"),
    ("sim-core/src/impls/mine.rs", "etb_value"),
    ("sim-core/src/impls/mine.rs", "t2_blink_value"),
    ("sim-core/src/impls/mine.rs", "twinflame_reach"),
    ("sim-core/src/impls/mine.rs", "twinflame_value"),
    ("sim-core/src/impls/partials.rs", "etb_val"),
    ("sim-core/src/impls/rules2.rs", "etb_val"),
    ("sim-core/src/impls/t12_brago_meren.rs", "worth"),
    ("sim-core/src/impls/t45_chulane_kinnan.rs", "rebuy_value"),
    ("sim-core/src/impls/t45_krenko.rs", "untap_gain"),
    ("sim-core/src/impls/bulk_white.rs", "face_up_go"),
    // which card it is: found again after it was put out, or "do I already have one"
    ("sim-core/src/ai/plan_data.rs", "wish_for"),
    ("sim-core/src/ai/pool.rs", "tutor_pick"),
    ("sim-core/src/human/human.rs", "cast_rean"),
    ("sim-core/src/impls/blue_cards.rs", "warp_go"),
    ("sim-core/src/impls/card_models3.rs", "cornucopia_cast"),
    ("sim-core/src/impls/karn_engines.rs", "mirror_land"),
    ("sim-core/src/impls/kefka.rs", "voidborn_warp"),
    ("sim-core/src/impls/mikaeus_recursion.rs", "nightmare_best"),
    ("sim-core/src/impls/mine.rs", "necro_flash_go"),
    ("sim-core/src/impls/sheoldred.rs", "warp_go"),
    ("sim-core/src/impls/t1.rs", "guardian"),
    ("sim-core/src/impls/t3_marwyn.rs", "kick_go"),
    ("sim-core/src/impls/t45_heliod_zur.rs", "haliya_warp"),
    ("sim-core/src/impls/t45_prosper.rs", "ardent_warp"),
    ("sim-core/src/impls/t6_combos_godo.rs", "cast_mirror"),
    ("sim-core/src/impls/t6_dack.rs", "stalker_warp"),
    ("sim-core/src/impls/t6_godo.rs", "tez_finds"),
    ("sim-core/src/impls/threats.rs", "dualcaster_perm"),
    ("sim-core/src/t6stats.rs", "flow_turn_end"),
];

/// does the function holding `p` ask the card bound as `x` (or a `CardDef` named for it) about its abilities?
fn asks_abilities(body: &str, x: &str) -> bool {
    const ASKS: &[&str] = &[".abilities", ".tags", ".tag(", ".has_kw(", ".kws"];
    let direct = [format!("abilities(g, {x})"), format!("registry.get({x})"), format!("imp_of(g, {x})")];
    if direct.iter().any(|n| body.contains(n.as_str())) {
        return true;
    }
    let get = format!("db.get({x})");
    let mut names: Vec<String> = vec![get.clone()];
    for (i, _) in body.match_indices(&format!(" = g.{get};")) {
        let head = &body[..i];
        if let Some(n) = head.rsplit("let ").next() {
            names.push(n.to_string());
        }
    }
    names.iter().any(|n| {
        ASKS.iter().any(|a| {
            let read = format!("{n}{a}");
            // (legendary is what it is, not an ability)
            body.match_indices(&read).any(|(i, _)| {
                !body[i + read.len()..].starts_with("Tag::Leg") && !body[..i].ends_with(|c: char| c.is_alphanumeric())
            })
        })
    })
}

#[test]
fn no_ability_is_read_through_a_card_taken_from_a_permanent() {
    let mut found = BTreeMap::new();
    for (file, _, s) in sources() {
        let text = String::from_utf8_lossy(&s).into_owned();
        for p in find_all(&s, ".cd") {
            if s.get(p + 3).copied().is_some_and(word) {
                continue;
            }
            let (a, b) = statement(&s, p);
            let st = String::from_utf8_lossy(&s[a..b]).into_owned();
            let head = String::from_utf8_lossy(&s[a..p]).into_owned();
            let line = s[..p].iter().filter(|&&c| c == b'\n').count() + 1;
            let bound = head.rfind("let Some(").map(|i| {
                head[i + "let Some(".len()..]
                    .chars()
                    .take_while(|&c| c.is_alphanumeric() || c == '_')
                    .collect::<String>()
            });
            // the rest of the function: up to the next item at the left margin
            let body: String = text[text.floor_char_boundary(p)..].split("\n}").next().unwrap_or("").to_string();
            let picked = s[p + 3..].starts_with(b" == Some(") && !st.contains("neutered");
            if picked || bound.is_some_and(|x| !x.is_empty() && asks_abilities(&body, &x)) {
                found.entry((file.clone(), fn_name(&s, p))).or_insert(line);
            }
        }
    }
    let new: Vec<_> = found
        .iter()
        .filter(|((f, n), _)| !BOUND_READS.iter().any(|a| a.0 == f && a.1 == n))
        .map(|((f, n), line)| format!("{f}:{line} fn {n}"))
        .collect();
    assert!(new.is_empty(), "read `ability_cd`, or say why not in BOUND_READS:\n{}", new.join("\n"));
    let gone: Vec<_> =
        BOUND_READS.iter().filter(|a| !found.contains_key(&(a.0.to_string(), a.1.to_string()))).collect();
    assert!(gone.is_empty(), "no longer needed in BOUND_READS: {gone:?}");
}

/// the counted tokens are changed through `CountedTokens`' own methods, never through the read-only view (a write to
/// a copy of it would be lost without an error)
#[test]
fn counted_tokens_are_written_through_their_functions() {
    for (file, _, s) in sources() {
        let text = String::from_utf8_lossy(&s).into_owned();
        for (i, _) in text.match_indices("tokens_there()") {
            let rest = text[i + "tokens_there()".len()..].trim_start();
            let Some(rest) = rest.strip_prefix('.') else { continue };
            let after = rest.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_').trim_start();
            let writes = ["+=", "-="].iter().any(|op| after.starts_with(op))
                || (after.starts_with('=') && !after.starts_with("=="));
            assert!(!writes, "{file}: a write to the view of the counted tokens");
        }
        assert!(
            file.ends_with("counted.rs") || !text.contains(".tokens.put("),
            "{file}: `put` is for setting up tests"
        );
    }
}

#[test]
fn a_split_card_cast_as_its_front_half_has_that_halfs_colour() {
    // CR 709.3b: on the stack a split card has only the characteristics of the half cast. The engine casts the front
    // half (Wear {1}{R}, Spite {3}{U}), so a white cost reducer does not reach Wear.
    let mut g = game();
    let c = hand(&mut g, P0, &["Wear // Tear", "Spite // Malice"]);
    let plain = sim_core::engine::mana::cost_of(&g, P0, c[0]);
    perm(&mut g, P0, "Pearl Medallion");
    assert_eq!(sim_core::engine::mana::cost_of(&g, P0, c[0]), plain, "Pearl Medallion reduces white spells only");
    assert!(!g.db.get(c[0]).colors.has('W'));
    assert!(!g.db.get(c[1]).colors.has('B'));
}

#[test]
fn a_mystic_forge_does_not_cast_the_blue_pact_from_the_top() {
    // Pact of Negation has a blue colour indicator (CR 204): neither artifact nor colourless
    let mut g = game();
    perm(&mut g, P0, "Mystic Forge");
    let pact = card(&g, "Pact of Negation");
    g.player_mut(P0).library.push(pact);
    assert_eq!(sim_core::engine::stack::counter_on_top(&g, P0), None);
}
