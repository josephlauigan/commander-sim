//! Step 2a-5a (T-tgt core): the exemplar cards choose their targets as their triggers go on the stack and check them
//! again as they resolve (CR 601.2c, 608.2b). The rules are tested on fixtures in `ttgt_core_choice`; here are the real
//! hooks, each with the case that fails if it still chose as it resolved. P1's trigger (a fixture on Mind Stone, the
//! non-active player's, so it resolves first) changes the board between the push and the resolution.
use sim_core::control::Answer;
use sim_core::engine::stack::{flush_triggers, queue_triggers, trigger_window};
use sim_core::engine::values::epow;
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event, Src, TrigAct, Trigger};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::Game;
use sim_core::testkit::*;
use std::cell::RefCell;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

thread_local! {
    static WHAT: RefCell<Option<fn(&mut Game)>> = const { RefCell::new(None) };
}

/// P1's fixture trigger: runs `WHAT` once it has priority-passed (its own window)
fn disturb(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = sim_core::engine::hooks::trigger_controller(g, src);
    if trigger_window(g, o, Some(src), "fixture: change the board", None)? {
        if let Some(f) = WHAT.with(|w| *w.borrow()) {
            f(g);
        }
    }
    Ok(())
}

fn table3(stack: bool, what: fn(&mut Game)) -> Game {
    let mut g = table(&["tymna_esior", "yshtola", "emet_selch_retired"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g.force_stack_path = stack;
    g.ttgt_full = true;
    g.active = Some(P0);
    g.probe_audit = Some(Default::default());
    WHAT.with(|w| *w.borrow_mut() = Some(what));
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    r.card(&g.db, "Mind Stone").unwrap().end_step = Some(disturb);
    g.registry = Arc::new(r);
    g
}

fn hook(g: &Game, src: PermId, e: Event, call: Call) -> Trigger {
    Trigger::new(g.perm(src).owner, Some(src), TrigAct::Hook { event: e, call })
}

fn go(g: &mut Game, mut ts: Vec<Trigger>, stone: PermId) {
    ts.push(hook(g, stone, Event::EndStep, Call::Player { p: P0 }));
    queue_triggers(g, ts).unwrap();
    flush_triggers(g).unwrap();
}

/// CR 608.2b: Sanguine Bond's chosen opponent is out of the game when it resolves: nobody loses the life. Kills "case 3
/// skips the legality recheck" (the drain would hit the dead seat, or another).
#[test]
fn sanguine_bond_does_nothing_when_its_target_has_left_the_game() {
    for stack in [true, false] {
        let mut g = table3(stack, |g| g.player_mut(P1).alive = false);
        let bond = perm(&mut g, P0, "Sanguine Bond");
        let stone = perm(&mut g, P2, "Mind Stone");
        g.player_mut(P1).life = 5; // the AI kills it: it is the target
        g.player_mut(P2).life = 40;
        let ts = vec![hook(&g, bond, Event::GainLife, Call::Life { p: P0, n: 5, first: true })];
        go(&mut g, ts, stone);
        assert_eq!(g.player(P1).life, 5, "stack={stack}: the seat that left lost nothing");
        assert_eq!(g.player(P2).life, 40, "stack={stack}: and the other opponent was not named instead");
    }
}

/// And with the target still there it loses the life (the same position, no disturbance).
#[test]
fn sanguine_bond_drains_the_chosen_opponent() {
    for stack in [true, false] {
        let mut g = table3(stack, |_| {});
        let bond = perm(&mut g, P0, "Sanguine Bond");
        let stone = perm(&mut g, P2, "Mind Stone");
        g.player_mut(P1).life = 20;
        g.player_mut(P2).life = 40;
        let ts = vec![hook(&g, bond, Event::GainLife, Call::Life { p: P0, n: 5, first: true })];
        go(&mut g, ts, stone);
        assert_eq!(g.player(P1).life + g.player(P2).life, 20 + 40 - 5, "stack={stack}: one opponent lost 5");
    }
}

/// CR 608.2b: Snapcaster's card left the graveyard while the trigger waited: nothing happens. Kills "case 3 skips the
/// recheck".
#[test]
fn snapcaster_does_nothing_when_its_card_left_the_graveyard() {
    for stack in [true, false] {
        let mut g = table3(stack, |g| g.player_mut(P0).gy.clear());
        let snap = perm(&mut g, P0, "Snapcaster Mage");
        let bolt = take(&mut g, P0, "Lightning Bolt");
        g.player_mut(P0).gy.push(bolt);
        let stone = perm(&mut g, P2, "Mind Stone");
        let ts = vec![hook(&g, snap, Event::Etb, Call::Etb { p: P0, m: snap })];
        go(&mut g, ts, stone);
        assert!(sim_core::impls::snapcaster::marked(&g, P0).is_empty(), "stack={stack}");
    }
}

/// The card is still there: it gains flashback.
#[test]
fn snapcaster_grants_flashback_to_the_card_it_chose() {
    for stack in [true, false] {
        let mut g = table3(stack, |_| {});
        let snap = perm(&mut g, P0, "Snapcaster Mage");
        let bolt = take(&mut g, P0, "Lightning Bolt");
        g.player_mut(P0).gy.push(bolt);
        let stone = perm(&mut g, P2, "Mind Stone");
        let ts = vec![hook(&g, snap, Event::Etb, Call::Etb { p: P0, m: snap })];
        go(&mut g, ts, stone);
        assert_eq!(sim_core::impls::snapcaster::marked(&g, P0), vec![bolt], "stack={stack}");
    }
}

/// CR 608.2b, partial fizzle: The Reaper's two targets, one destroyed in response: the other still gets the counter; the
/// trigger does not fizzle. Kills "the all-or-nothing fizzle drops a partial multi-target".
#[test]
fn the_reaper_still_shrinks_the_target_that_is_left() {
    for stack in [true, false] {
        let mut g = table3(stack, |g| {
            let first = g.player(P1).perms.iter().copied().filter(|&m| g.is_creature(m)).min().unwrap();
            sim_core::engine::removal::apply_removal(g, None, first, "destroy", None).unwrap();
        });
        let reaper = perm(&mut g, P0, "The Reaper, King No More");
        let a = token(&mut g, P1, 3);
        let b = token(&mut g, P1, 3);
        let stone = perm(&mut g, P2, "Mind Stone");
        let ts = vec![hook(&g, reaper, Event::Etb, Call::Etb { p: P0, m: reaper })];
        go(&mut g, ts, stone);
        assert!(!g.perm(a).on_bf, "stack={stack}: the lower id was destroyed");
        assert_eq!(epow(&g, b), 2, "stack={stack}: the other got its -1/-1 counter");
    }
}

/// CR 603.3d with "up to": no creature to name, the trigger resolves with nothing (it is not removed or erroring).
#[test]
fn the_reaper_with_no_creature_to_name_does_nothing() {
    let mut g = table3(true, |_| {});
    let reaper = perm(&mut g, P0, "The Reaper, King No More");
    let stone = perm(&mut g, P2, "Mind Stone");
    let ts = vec![hook(&g, reaper, Event::Etb, Call::Etb { p: P0, m: reaper })];
    go(&mut g, ts, stone);
    assert!(g.perm(reaper).on_bf);
}

/// Terror of the Peaks, three tokens at once: three triggers, three items on the stack, each with its own target
/// (CR 603.3b, 601.2c). Kills "the token loop is one trigger".
#[test]
fn terror_of_the_peaks_puts_one_trigger_on_the_stack_for_each_token() {
    let mut g = table3(true, |_| {});
    g.force_stack_path = true;
    let terror = perm(&mut g, P0, "Terror of the Peaks");
    let terror_card = g.perm(terror).cd.unwrap();
    perm(&mut g, P1, "Sol Ring");
    hand(&mut g, P1, &["Swords to Plowshares"]);
    g.player_mut(P1).mana.add(sim_core::engine::pool::Kind::of_letter('W'), 1);
    let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let s2 = seen.clone();
    let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Pick(0)));
    g.humans.add(P1, Arc::new(Peek(s2, terror_card)));
    drop(h);
    let spec = sim_core::engine::zones::Tokens { sick: false, ..sim_core::engine::zones::Tokens::new(3, 2) };
    sim_core::engine::zones::make_tokens(&mut g, P0, spec).unwrap();
    assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed), 3, "three Terror triggers on the stack together");
}

struct Peek(Arc<std::sync::atomic::AtomicUsize>, sim_core::ids::CardId);
impl sim_core::control::Human for Peek {
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
    fn live(&self) -> bool {
        true
    }
    fn ask(&self, g: &Game, _: PlayerId, r: sim_core::control::Request) -> Answer {
        if r.kind == "priority" {
            let n = g.stack.iter().filter(|s| s.zone == "trigger" && s.card == Some(self.1)).count();
            if n > self.0.load(std::sync::atomic::Ordering::Relaxed) {
                self.0.store(n, std::sync::atomic::Ordering::Relaxed);
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        Answer::Pick(0)
    }
}
