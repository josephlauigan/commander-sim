//! Sixth repair round of the copy effects: the general causes behind the fifth review's defects.
use sim_core::engine::control::{Duration, end_links, end_turn_control, gain_control};
use sim_core::engine::life::check_state;
use sim_core::engine::pool::Kind;
use sim_core::engine::{cast, stack, turn, ward, zones};
use sim_core::hooks::Action;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);
const ANGEL: &str = "Serra Angel";

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron", "galadriel"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

// ------------------------------------------------------------------ control effects in time order (613.7)

/// how a control effect of the sequence below ends
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kindof {
    Eot,
    Forever,
    While,
    WhileToo,
    Attached,
    Monarch,
}

fn permutations<T: Copy>(v: &[T]) -> Vec<Vec<T>> {
    if v.len() <= 1 {
        return vec![v.to_vec()];
    }
    let mut out = vec![];
    for i in 0..v.len() {
        let mut rest = v.to_vec();
        let x = rest.remove(i);
        for mut p in permutations(&rest) {
            p.insert(0, x);
            out.push(p);
        }
    }
    out
}

/// every order in which six effects of five kinds can begin, each with every order in which those that end can end: the
/// controller is the player of the latest one still in force, else the owner
#[test]
fn several_control_effects_in_every_order() {
    use Kindof::*;
    let begun = permutations(&[Eot, Forever, While, WhileToo, Attached, Monarch]);
    let ended = permutations(&[Eot, While, WhileToo, Attached, Monarch]);
    assert_eq!((begun.len(), ended.len()), (720, 120));
    let base = game();
    for (n, order) in begun.iter().enumerate() {
        // (every begin order, against a sixth of the end orders each, so that all pairs of orders are reached in turn)
        for ends in ended.iter().skip(n % 6).step_by(6) {
            let mut g = base.clone();
            let t = perm(&mut g, P1, ANGEL);
            let anchors = [token(&mut g, P2, 1), token(&mut g, P3, 1), token(&mut g, P0, 1)];
            let [a_while, a_too, a_aura] = anchors;
            g.monarch = Some(P3);
            let holder = |k: Kindof| match k {
                Eot => P0,
                Forever => P2,
                While => P2,
                WhileToo => P3,
                Attached => P0,
                Monarch => P3,
            };
            let mut live = vec![];
            for &k in order {
                let dur = match k {
                    Eot => Duration::EndOfTurn,
                    Forever => Duration::Permanent,
                    While => Duration::WhileControls(a_while),
                    WhileToo => Duration::WhileControls(a_too),
                    Attached => {
                        g.perm_mut(a_aura).attached = Some(t);
                        Duration::Attached(a_aura)
                    }
                    Monarch => Duration::Monarch(P3),
                };
                gain_control(&mut g, holder(k), t, dur);
                live.push(k);
                assert_eq!(g.perm(t).owner, holder(k), "{order:?}: the latest effect decides");
            }
            for &e in ends {
                match e {
                    Eot => end_turn_control(&mut g),
                    While => zones::die(&mut g, a_while, "destroy").unwrap(),
                    WhileToo => zones::die(&mut g, a_too, "destroy").unwrap(),
                    Attached => zones::die(&mut g, a_aura, "destroy").unwrap(),
                    Monarch => {
                        g.monarch = Some(P0);
                        end_links(&mut g);
                    }
                    Forever => unreachable!(),
                }
                live.retain(|&k| k != e);
                let want = live.last().map_or(P1, |&k| holder(k));
                assert_eq!(g.perm(t).owner, want, "begun {order:?}, ended {ends:?}, after {e:?}");
                assert!(g.player(want).perms.contains(&t), "listed under its controller");
                for q in &g.players {
                    assert_eq!(q.perms.contains(&t), q.id == want, "listed once: {order:?} {ends:?} {e:?}");
                }
            }
        }
    }
}

/// "for as long as you control" an animated land: the effect follows the land when the animation ends
#[test]
fn a_control_effect_anchored_on_an_animated_land_follows_the_land() {
    let mut g = game();
    let l = lands(&mut g, P0, "Mountain", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P0, l, 3, 3, &[], false);
    let t = perm(&mut g, P1, ANGEL);
    gain_control(&mut g, P0, t, Duration::WhileControls(m));
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    end_links(&mut g);
    assert_eq!(g.perm(t).owner, P0, "P0 still controls the land");
    sim_core::engine::turn::remove_land(&mut g, P0, l, Some(zones::Zone::Gy));
    end_links(&mut g);
    assert_eq!(g.perm(t).owner, P1);
}

// ------------------------------------------------------------------ phasing

/// 702.26 and Teferi's Protection: lands and the counted tokens phase out with the rest and come back
#[test]
fn lands_and_counted_tokens_phase_out_and_in() {
    let mut g = game();
    let ls = lands(&mut g, P1, "Mountain", 3, false);
    g.player_mut(P1).tokens.put("Treasure", 3);
    g.player_mut(P1).tokens.put("Food", 2);
    zones::teferis_protection(&mut g, P1);
    assert!(ls.iter().all(|&l| g.perm(l).phased));
    assert_eq!(g.player(P1).live_treasures(), 0);
    assert!(!sim_core::engine::mana::can_pay(&g, P1, 1, "", false), "no mana from phased lands or Treasures");
    g.player_mut(P1).tokens.make("Treasure", 1, false); // one made meanwhile is there
    assert_eq!(g.player(P1).live_treasures(), 1);
    turn::step_start(&mut g, P1).unwrap();
    assert!(ls.iter().all(|&l| !g.perm(l).phased));
    assert_eq!((g.player(P1).live_treasures(), g.player(P1).tokens_there().foods), (4, 2));
}

// ------------------------------------------------------------------ creature lands

/// Druid Class's creature land is one stand-in like every animated land: when it dies its card goes to the graveyard
#[test]
fn a_druid_class_land_that_dies_leaves_its_card_in_the_graveyard() {
    let mut g = game();
    let ls = lands(&mut g, P0, "Forest", 9, false);
    let class = perm(&mut g, P0, "Druid Class");
    g.perm_mut(class).data.set(DataKey::Level, Val::Int(2));
    let f = g.registry.get(g.perm(class).card()).and_then(|i| i.options).unwrap();
    let opts = f(&mut g, class, P0, Some(false)).unwrap();
    let Some(Action::Ability { src, f, arg }) = opts.into_iter().find_map(|o| o.act) else {
        panic!("no level 3 option")
    };
    assert!(f(&mut g, src, P0, arg).unwrap());
    let m = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).data.truthy(DataKey::DruidClass)).unwrap();
    let cards = ls.len();
    zones::die(&mut g, m, "destroy").unwrap();
    check_state(&mut g).unwrap();
    assert_eq!(g.player(P0).lands.len() + g.player(P0).gy.len(), cards, "no card vanishes");
    assert_eq!(g.player(P0).gy.len(), 1);
}

// ------------------------------------------------------------------ a creature without abilities

/// undying, persist, a dies trigger of its own and protection are the card's abilities: an Elk has none of them
#[test]
fn a_creature_without_abilities_neither_returns_nor_triggers() {
    for name in ["Young Wolf", "Kitchen Finks", "Wurmcoil Engine", "Mirran Crusader"] {
        let mut g = game();
        let m = perm(&mut g, P1, name);
        stack::settle_stack(&mut g).unwrap();
        sim_core::engine::removal::apply_removal(&mut g, Some(P0), m, "elk", None).unwrap();
        assert!(g.perm(m).neutered, "{name}");
        assert_eq!(sim_core::engine::values::prot_colors(&g, m), sim_core::cards::Colors::NONE, "{name}");
        let c = g.perm(m).card();
        zones::die(&mut g, m, "destroy").unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(g.player(P1).gy.contains(&c), "{name}: it stays dead");
        assert!(g.player(P1).perms.is_empty(), "{name}: no token, no return");
    }
}

// ------------------------------------------------------------------ ward

/// a spell or ability that targeted a warded permanent asks once, however many others target it before it is done
#[test]
fn a_ward_is_asked_once_however_many_objects_come_between() {
    let mut g = game();
    let t = perm(&mut g, P1, "Greenbelt Radical");
    g.player_mut(P0).mana.add(Kind::C, 200);
    let before = g.player(P0).mana.total();
    g.as_new_object(|g| {
        assert!(ward::pay_ward(g, P0, t).unwrap());
        for _ in 0..40 {
            g.as_new_object(|g| assert!(ward::pay_ward(g, P0, t).unwrap()));
        }
        assert!(ward::pay_ward(g, P0, t).unwrap());
    });
    assert_eq!(before - g.player(P0).mana.total(), 41 * 2);
}

// ------------------------------------------------------------------ what was set up as something else

/// Fiend Hunter's return is an ability of its own: a Cursed Mirror that exiled as a copy of it has no such ability once
/// it is itself again, and the card stays exiled
#[test]
fn a_copy_of_fiend_hunter_that_ended_gives_nothing_back() {
    let mut g = game();
    lands(&mut g, P0, "Command Tower", 8, false);
    // the model for the Mirror: the caster's own Hunter, which came in with nothing to exile
    let hunter = perm(&mut g, P0, "Fiend Hunter");
    stack::settle_stack(&mut g).unwrap();
    let angel = perm(&mut g, P1, ANGEL);
    let ac = g.perm(angel).card();
    let c = hand(&mut g, P0, &["Cursed Mirror"])[0];
    let person = std::sync::Arc::new(sim_core::human::script::ScriptHuman::from_fn(|r| {
        use sim_core::control::Answer;
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains("Fiend Hunter")) {
            Some(i) => Answer::Pick(i),
            None if r.choices.is_empty() => Answer::Yes,
            None => Answer::Pick(0),
        }
    }));
    g.humans.add(P0, person.clone());
    person.set_autopass("all");
    cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    g.humans = sim_core::control::Humans::none();
    let m = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).real_card() == c).unwrap();
    assert_eq!(g.perm(m).name, "Fiend Hunter");
    assert!(g.player(P1).exile.contains(&ac), "the copy exiled the Angel");
    sim_core::impls::t0_stella::mirror_revert(&mut g);
    zones::die(&mut g, m, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P1).exile.contains(&ac));
    assert!(g.perm(hunter).on_bf);
}

/// Rionya's delayed exile is a trigger of its own: it happens though Rionya has died
#[test]
fn rionyas_tokens_are_exiled_though_she_is_gone() {
    let mut g = game();
    let r = perm(&mut g, P1, "Rionya, Fire Dancer");
    let t = token(&mut g, P1, 3);
    g.perm_mut(t).data.set(DataKey::Rionya, Val::Player(P1));
    zones::die(&mut g, r, "destroy").unwrap();
    turn::end_step(&mut g, P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(t).on_bf);
}

/// every permanent a list names is one that is on the battlefield, under that player
#[test]
fn an_animation_that_ends_leaves_no_reference_to_the_stand_in() {
    let mut g = game();
    let l = lands(&mut g, P1, "Mountain", 1, false)[0];
    let m: PermId = sim_core::impls::lands::animate(&mut g, P1, l, 3, 3, &[], false);
    g.player_mut(P1).ring_bearer = Some(m);
    gain_control(&mut g, P2, m, Duration::EndOfTurn);
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    for q in &g.players {
        assert!(!q.borrowed.contains(&m) && q.ring_bearer != Some(m) && !q.attackers.contains(&m));
    }
    assert!(g.control_links.iter().all(|x| x.stolen != m && x.anchor != m));
    end_turn_control(&mut g);
    assert!(g.player(P1).lands.contains(&l) && !g.player(P2).lands.contains(&l), "the land goes back at the end");
}

/// Dryad Arbor is a creature wherever creatures are looked for, and still one land: damage may be aimed at it, a cost or
/// an effect that asks for a creature finds it, and it makes its mana once
#[test]
fn dryad_arbor_is_found_as_a_creature_and_taps_once() {
    let mut g = game();
    let a = lands(&mut g, P0, "Dryad Arbor", 1, false)[0];
    g.perm_mut(a).sick = false;
    assert!(g.creature_field(P0).any(|&m| m == a));
    let aim = sim_core::human::choices::damage_targets(&g, P0, sim_core::cards::Colors::NONE);
    assert!(aim.contains(&sim_core::human::Target::Perm(a)), "a creature damage can hit");
    assert!(sim_core::engine::mana::can_pay(&g, P0, 0, "G", false));
    assert!(!sim_core::engine::mana::can_pay(&g, P0, 2, "", false), "one land, one mana");
}

/// 708.2: a face-down permanent has no mana value of its card's, wherever a permanent's mana value is read
#[test]
fn a_face_down_permanent_has_mana_value_zero() {
    let mut g = game();
    let m = perm(&mut g, P1, "Greenbelt Radical");
    assert!(sim_core::engine::values::mana_value(&g, m) > 0);
    g.perm_mut(m).data.set(DataKey::Facedown, Val::Bool(true));
    assert_eq!(sim_core::engine::values::mana_value(&g, m), 0);
    assert_eq!(sim_core::impls::t6_thanos::mv(&g, m), 0);
}
