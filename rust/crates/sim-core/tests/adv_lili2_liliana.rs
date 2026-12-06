//! Independent Oracle/CR probes; no engine changes. Known failures are ignored only after reproduction.
mod play_common;
use play_common::*;
use sim_core::ai::act::perform;
use sim_core::engine::{
    life, removal, turn,
    values::{epow, etgh},
    zones,
};
use sim_core::hooks::Action;
use sim_core::human::human::{AbilityKind, abilities_of};
use sim_core::impls::lili_last_hope as lh;
use std::sync::Arc;

const LH: &str = "Liliana, the Last Hope";

fn board() -> Game {
    table(&["emet_selch", "sheoldred", "gix"])
}

fn human(g: &mut Game, pick: &'static str) {
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                Answer::Action(json!({"do": "pass"}))
            } else {
                r.choices.iter().position(|s| s.contains(pick)).map_or(Answer::Decline, Answer::Pick)
            }
        })),
    );
}

fn use_human(g: &mut Game, l: PermId, word: &str) {
    let (_, ability) = abilities_of(g, P0, l).unwrap().into_iter().find(|(s, _)| s.contains(word)).unwrap();
    let AbilityKind::Extra(f) = ability else { panic!("not card-code ability") };
    assert_eq!(f(g, P0, l).unwrap(), None);
}

fn use_ai(g: &mut Game, l: PermId, arg: i64) {
    let cd = g.perm(l).cd.unwrap();
    let options = g.registry.get(cd).unwrap().options.unwrap()(g, l, P0, Some(false)).unwrap();
    let option = options.iter().find(|o| matches!(o.act, Some(Action::Ability {arg: a, ..}) if a == arg)).unwrap();
    assert!(perform(g, P0, option.act.as_ref().unwrap()).unwrap());
}

#[test]
fn shrink_survives_source_leaving_for_ai_and_person() {
    // CR 611.2a: a resolving ability's continuous effect lasts for its stated duration.
    for person in [false, true] {
        let mut g = board();
        let l = perm(&mut g, P0, LH);
        let target = perm(&mut g, P1, "Serra Angel");
        if person {
            human(&mut g, "Serra Angel");
            use_human(&mut g, l, "-2/-1");
        } else {
            use_ai(&mut g, l, 0);
        }
        removal::apply_removal(&mut g, Some(P0), l, "bounce", None).unwrap();
        assert!(!g.perm(l).on_bf);
        assert_eq!((epow(&g, target), etgh(&g, target)), (2, 3));
        g.player_mut(P0).turns += 1;
        assert_eq!((epow(&g, target), etgh(&g, target)), (4, 4));
    }
}

#[test]
#[ignore = "BUG: D01: shrink expires on elimination instead of when the next turn would begin"]
fn shrink_does_not_end_immediately_when_controller_leaves() {
    // CR 800.4: "until your next turn" survives the player's departure until that turn would begin.
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let target = perm(&mut g, P1, "Serra Angel");
    use_ai(&mut g, l, 0);
    assert_eq!((epow(&g, target), etgh(&g, target)), (2, 3));
    life::eliminate(&mut g, P0);
    assert!(!g.player(P0).alive && g.player(P1).alive && g.player(P2).alive);
    assert_eq!((epow(&g, target), etgh(&g, target)), (2, 3), "the next turn has not begun yet");
}

#[test]
fn source_leaving_does_not_bypass_protection_on_resolution() {
    // CR 608.2b, 702.16: use the source's black color even after it leaves.
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let target = perm(&mut g, P1, "Nightwind Glider");
    removal::apply_removal(&mut g, Some(P0), l, "bounce", None).unwrap();
    lh::plus_resolve(&mut g, P0, l, target).unwrap();
    assert!(g.perm(target).on_bf);
    assert_eq!(etgh(&g, target), 1);
}

#[test]
fn own_shroud_is_illegal_but_own_hexproof_is_legal() {
    let mut g = board();
    let l = perm(&mut g, P0, LH);
    let target = token(&mut g, P0, 3);
    g.perm_mut(target).eot_kw.push("hexproof");
    assert!(lh::plus_legal(&g, P0, l, target));
    g.perm_mut(target).eot_kw.push("shroud");
    assert!(!lh::plus_legal(&g, P0, l, target));
    lh::plus_resolve(&mut g, P0, l, target).unwrap();
    assert_eq!((epow(&g, target), etgh(&g, target)), (3, 3));
}

#[test]
fn minus_two_with_zero_or_one_library_card_does_not_lose() {
    // CR 609.3 and 701.13: mill as much as possible; milling is not drawing.
    for n in [0, 1] {
        let mut g = board();
        let l = perm(&mut g, P0, LH);
        let creature = take(&mut g, P0, "Grave Titan");
        g.player_mut(P0).library.clear();
        if n == 1 {
            g.player_mut(P0).library.push(creature);
        } else {
            g.player_mut(P0).gy.push(creature);
        }
        human(&mut g, "Grave Titan");
        use_human(&mut g, l, "mill two");
        assert!(g.player(P0).library.is_empty());
        assert!(g.player(P0).hand.contains(&creature));
        life::check_state(&mut g).unwrap();
        assert!(g.player(P0).alive);
        assert_eq!(g.perm(l).loyalty, Some(1));
    }
}

#[test]
fn identical_lilianas_obey_legend_rule() {
    let mut g = board();
    let first = perm(&mut g, P0, LH);
    let second = perm(&mut g, P0, LH);
    life::check_state(&mut g).unwrap();
    assert_eq!([first, second].iter().filter(|&&m| g.perm(m).on_bf).count(), 1);
    assert_eq!(g.player(P0).gy.iter().filter(|&&c| c == card(&g, LH)).count(), 1);
}

#[test]
fn three_emblems_count_each_resolution_and_ignore_phased_zombies() {
    let mut g = board();
    let spec = zones::Tokens { types: vec!["zombie"], tgh: Some(2), ..zones::Tokens::new(2, 2) };
    let ts = zones::make_tokens(&mut g, P0, spec).unwrap();
    g.perm_mut(ts[0]).phased = true;
    token(&mut g, P0, 4); // a non-Zombie must not count
    g.player_mut(P0).emblems.extend([lh::EMBLEM; 3]);
    turn::end_step(&mut g, P1).unwrap();
    assert_eq!(lh::zombies(&g, P0), 1);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(lh::zombies(&g, P0), 22, "1 -> 4 -> 10 -> 22");
}

#[test]
#[ignore = "BUG: D11: shared mill helper resolves Konrad triggers before the return choice"]
fn minus_two_returns_before_mill_triggers_resolve() {
    // CR 603.3/608.2: the mill trigger cannot resolve in the middle of the loyalty ability.
    let mut g = board();
    perm(&mut g, P0, "Syr Konrad, the Grim");
    let l = perm(&mut g, P0, LH);
    let c = take(&mut g, P0, "Grave Titan");
    g.player_mut(P0).library.push(c);
    struct Observer(Arc<std::sync::Mutex<Option<(i32, i32)>>>);
    impl Human for Observer {
        fn ask(&self, g: &Game, _seat: PlayerId, r: Request) -> Answer {
            if r.kind == "priority" {
                return Answer::Action(json!({"do":"pass"}));
            }
            if r.prompt.contains("return which creature") {
                *self.0.lock().unwrap() = Some((g.player(P1).life, g.player(P2).life));
            }
            r.choices.iter().position(|s| s.contains("Grave Titan")).map_or(Answer::Decline, Answer::Pick)
        }
        fn tell(&self, _seat: PlayerId, _kind: sim_core::sym::Sym, _text: &str) {}
    }
    let seen = Arc::new(std::sync::Mutex::new(None));
    g.humans.add(P0, Arc::new(Observer(seen.clone())));
    g.player_mut(P1).life = 1;
    g.player_mut(P2).life = 1;
    use_human(&mut g, l, "mill two");
    assert!(g.player(P0).hand.contains(&c));
    assert_eq!(*seen.lock().unwrap(), Some((1, 1)), "mill triggers must wait until the return has finished");
}
