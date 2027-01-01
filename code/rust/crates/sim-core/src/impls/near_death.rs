//! Near-Death Experience and Necropotence paid on the stack (`tymna_thrasios`). The design: engine design, units U0 and U2.
//!
//! **Near-Death Experience** ({2}{W}{W}{W}, enchantment): "At the beginning of your upkeep, if you have exactly 1 life, you
//! win the game." The trigger is an upkeep hook (`nde_upkeep`) with the intervening "if": exactly 1 life as it triggers and
//! again as it resolves (CR 603.4), and it exists apart from its source (removing the enchantment with the trigger on the
//! stack does not stop it). It is marked `first` for the upkeep: among its controller's upkeep triggers it resolves before
//! Mana Crypt's damage and The One Ring's burden (`stack::late_order`).
//!
//! **Necropotence's ability** ("Pay 1 life: Exile the top card of your library face down. Put that card into your hand at the
//! beginning of your next end step."), paid for real: `necro_activate` pays the life as the cost, then puts the ability on
//! the stack and exiles the cards face down into `Player::necro_wait`, delivered by `ai::decks::necro_deliver` at the
//! beginning of the end step it names. A person's Necropotence (`human::cards::necro`) uses the same function. The AI's own
//! end-step abstraction (`ai::decks::necro_pay`, which pays and puts the cards straight into the hand) stays as it was,
//! except that it pays nothing under a life lock. Paying life is possible with an empty library (the cost is only life).
//! A player whose life total can't change can't pay life (Teferi's Protection): `necro_activate` refuses, where
//! `life::lose_life` under the lock silently loses 0 and would hand out free cards.
//!
//! **The AI's line** (`nde_end_step`, an action at the beginning of its own end step, marked at once): with Near-Death
//! Experience and Necropotence out, Teferi's Protection in hand and its mana open, the AI casts Teferi's Protection and,
//! holding priority, pays all but 1 of its life into Necropotence before anyone can respond
//! (`zones::cast_teferis_protection_then`). If the spell resolves its life is locked at 1 and everything phases out;
//! the next untap phases the permanents back in, the upkeep clears the lock and the protection, and Near-Death
//! Experience's trigger (the first of its controller's) wins. The line goes only after a dry run of the opponents' upkeep
//! triggers on a copy leaves the player alive at 1 life (PROVISIONAL), and, when an opponent could stop the spell, after Silence
//! if the AI holds it and can pay both (else only when the table's risk is within the AI's threshold, PROVISIONAL).
//!
//! **Teferi's Protection is not changed.** Its Approximate label stays (documents/design-teferis-protection-phasing.md);
//! the line rests on five facts that `tests/cards_near_death.rs` pins: the lock covers every life change of the
//! opponents' turns; the lock and the protection end before Near-Death Experience is checked; nothing in
//! `cardcode::turn_start`, which still runs under the lock, changes this deck's life; the cleanup that follows the cast
//! discards to the graveyard (Necropotence is phased out, so its exile does not trigger); and paying life under the lock
//! is refused.
//!
//! **A person** gets priority in the end step of their own turn when this line is open (`person_end_stop`) and on their own
//! Teferi's Protection on the stack (`person_spell_window`), where they use Necropotence's ability themselves.

use crate::cardcode::ability_locked;
use crate::cards::CardDb;
use crate::engine::cast::castable;
use crate::engine::hooks::fire_trigger_where;
use crate::engine::life::{check_state, lose_life};
use crate::engine::mana::{can_pay, can_pay_price, cost_of};
use crate::engine::stack::{ability_run, flush_triggers, trigger_window};
use crate::engine::values::{hand_proper, silenced, stopped};
use crate::engine::zones::{TEFERIS_PROTECTION, cast_teferis_protection_then};
use crate::flow::Res;
use crate::hooks::{Call, Event, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Game, StackItem, StackKind, Step};

pub const NDE: &str = "Near-Death Experience";
pub const NECROPOTENCE: &str = "Necropotence";
const SILENCE: &str = "Silence";
/// PROVISIONAL: the importance of a spell or trigger that wins the game (or saves the line), as the table's answers read it
const WIN_IMP: f64 = 9.0;
/// PROVISIONAL: an opponent that holds an answer with at least this chance counts as a stopper
const STOP_AT: f64 = 0.15;

/// p's permanent called `name` that counts now: on the battlefield, not phased out, abilities not lost
fn live_named(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && !x.neutered && &*x.name == name
    })
}

/// p's Near-Death Experience, on the battlefield and live
pub fn nde_live(g: &Game, p: PlayerId) -> Option<PermId> {
    live_named(g, p, NDE)
}

/// p's Necropotence, on the battlefield, not phased, its ability not locked (Pithing Needle, Phyrexian Revoker,
/// `cardcode::ability_locked`) and not named by a Disruptor Flute
pub fn necro_usable(g: &Game, p: PlayerId) -> Option<PermId> {
    if stopped(g, NECROPOTENCE) {
        return None;
    }
    let m = live_named(g, p, NECROPOTENCE)?;
    (!ability_locked(g, m, p)).then_some(m)
}

/// Teferi's Protection's card, when p holds it in the real hand (`values::hand_proper`)
fn tp_in_hand(g: &Game, p: PlayerId) -> Option<CardId> {
    let c = g.db.id(TEFERIS_PROTECTION)?;
    hand_proper(g, p).contains(&c).then_some(c)
}

/// Silence in p's real hand
fn silence_in_hand(g: &Game, p: PlayerId) -> Option<CardId> {
    hand_proper(g, p).into_iter().find(|&c| &*g.db.get(c).name == SILENCE)
}

/// how many opponents could stop a spell or ability of p's right now (`t6_table::stop_chance`)
fn stoppers(g: &Game, p: PlayerId) -> usize {
    g.opps(p).filter(|&q| crate::ai::t6_table::stop_chance(g, q) >= STOP_AT).count()
}

// ------------------------------------------------------------------ Necropotence paid on the stack
/// the turn count of the end step the cards exiled now are put into the hand at: this turn's when it is p's turn before the
/// end step, else the next
fn exile_ready(g: &Game, p: PlayerId) -> u32 {
    if g.active == Some(p) && g.step != Step::End { g.player(p).turns } else { g.player(p).turns + 1 }
}

/// Necropotence's effect for `n` points of life: the top cards exiled face down until p's end step (`exile_ready`)
fn exile_top(g: &mut Game, p: PlayerId, n: usize) {
    let ready = exile_ready(g, p);
    let k = n.min(g.player(p).library.len());
    for _ in 0..k {
        let c = g.player_mut(p).library.pop().unwrap();
        g.player_mut(p).necro_wait.push((c, ready));
    }
    if !crate::human::is_human(g, p) {
        crate::t6stats::flow_engine_cards(g, p, NECROPOTENCE, k as i64); // --- ai-flow
    }
}

/// p activates Necropotence for `n` life. False (nothing paid) when its ability can't be activated (`necro_usable`), p's life
/// total can't change (Teferi's Protection), `n` is under 1 or over p's life. Otherwise the life is paid at once as the cost
/// and the ability goes on the stack (the table may answer it): it exiles the top `n` cards face down (all that are left,
/// when the library is shorter: the cost is only life) to be put into the hand at p's next end step. `each`: one activation per
/// point of life, so an ability counter stops one card; else one activation for the batch. A person with Rings of
/// Brighthearth is asked once whether to copy every activation of a batch.
pub fn necro_activate(g: &mut Game, p: PlayerId, n: i32, each: bool) -> Res<bool> {
    let Some(m) = necro_usable(g, p) else { return Ok(false) };
    let pl = g.player(p);
    if pl.life_locked || n < 1 || pl.life < n {
        return Ok(false);
    }
    lose_life(g, p, n, Some(p), "other", None)?;
    crate::glog!(g, "  {} pays {} life to Necropotence", g.player(p).name, n);
    // paying all the life left is legal; the state-based loss comes before the ability resolves (no cards are exiled for a
    // player who is gone)
    check_state(g)?;
    if g.over || !g.player(p).alive {
        return Ok(true);
    }
    let human = crate::human::is_human(g, p);
    if !human {
        crate::t6stats::flow_life(g, p, NECROPOTENCE, n as i64); // --- ai-flow
    }
    let rings = human && n > 1 && !crate::engine::stack::rings_of(g, p).is_empty();
    if rings || (each && n > 1) {
        // each of the n life payments is an activation of its own, as Walking Ballista's pings are
        let auto = if rings {
            // Rings of Brighthearth is asked once for the run
            let q =
                format!("Rings of Brighthearth: pay {{2}} to copy each of the {n} activations (one more card each)?");
            Some(crate::human::choices::yes_no(g, p, &q)?)
        } else {
            None
        };
        let run = |g: &mut Game| -> Res {
            for _ in 0..n {
                if g.over {
                    break;
                }
                ability_run(g, p, Some(m), None, "exile the top card face down", None, None, |g| {
                    if !g.over {
                        exile_top(g, p, 1);
                    }
                    Ok(())
                })?;
            }
            Ok(())
        };
        if rings {
            crate::engine::stack::with_rings_auto(auto, || run(g))?;
        } else {
            run(g)?;
        }
    } else {
        let what = format!("exile the top {n} card(s) face down");
        ability_run(g, p, Some(m), None, &what, None, None, |g| {
            if !g.over {
                exile_top(g, p, n as usize);
            }
            Ok(())
        })?;
    }
    check_state(g)?;
    Ok(true)
}

// ------------------------------------------------------------------ Near-Death Experience
/// At the beginning of your upkeep, if you have exactly 1 life, you win the game. (The "if" is read as the trigger goes on
/// the stack and again as it resolves, CR 603.4; there is no `live(src)` test: the trigger exists apart from its source.)
fn nde_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || g.player(p).life != 1 {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "win the game (exactly 1 life)", Some(WIN_IMP))? || g.player(p).life != 1 {
        return Ok(());
    }
    crate::ai::win(g, p, NDE, Some(false))
}

/// Teferi's Protection's price for the line, with Silence's cost when `with_silence` and p holds it (the reservation and the
/// line's own check read it): (generic, pips)
fn line_cost(g: &Game, p: PlayerId, tp: Option<CardId>, with_silence: bool) -> (u32, String) {
    let (mut gn, mut pips) = tp.or_else(|| g.db.id(TEFERIS_PROTECTION)).map_or((2, "W".to_string()), |c| {
        let cost = cost_of(g, p, c);
        (cost.generic(), cost.pips().to_string())
    });
    if with_silence && let Some(s) = silence_in_hand(g, p) {
        let sg_cost = cost_of(g, p, s);
        // (under Damping Sphere the spell after Silence costs one more)
        gn += sg_cost.generic() + super::line_check::damping(g);
        pips.push_str(sg_cost.pips());
    }
    (gn, pips)
}

/// a copy of the game to play a few triggers on: the trace log, the audit and every person left behind, a playout's own
/// call stack (as `ai::search::clone`, which needs the game by `&mut`)
pub(crate) fn copy_of(g: &Game) -> Game {
    let mut g2 = g.clone();
    g2.log = None;
    g2.audit = None;
    g2.humans = crate::control::Humans::none();
    for q in &mut g2.players {
        q.visitor_busy = false;
        q.visitor_pending = 0;
    }
    g2.cur_cast = None;
    g2.resolving = 0;
    g2.trig_probe = false;
    g2.trig_current = None;
    g2
}

/// PROVISIONAL: the dry run of the opponents' upkeep triggers (the ones that would resolve at p's upkeep), played on a copy with p
/// at 1 life, nothing locked, and p's own permanents' triggers left out: p must be alive at 1 life afterwards. The copy has its
/// own random numbers and reads only what is public.
fn upkeep_survives(g: &Game, p: PlayerId) -> bool {
    let mut g2 = copy_of(g);
    g2.active = Some(p);
    g2.turn_round = g2.round;
    let pl = g2.player_mut(p);
    pl.life = 1;
    pl.life_locked = false;
    pl.ring_prot = false;
    let r = (|| -> Res {
        fire_trigger_where(&mut g2, Event::Upkeep, Call::Player { p }, &|g, m| g.perm(m).owner != p, false)?;
        flush_triggers(&mut g2)
    })();
    r.is_ok() && g2.player(p).alive && g2.player(p).life == 1
}

/// the Near-Death Experience line (pay down to 1 life with Teferi's Protection on the stack) is possible for p now: Near-Death
/// Experience and Necropotence live; Teferi's Protection in the real hand, castable and payable (`tp_arriving`: it is
/// about to be in the hand, so only its mana is read: {2}{W}); at least 2 life and a life total that can change; no
/// skipped turn; and the upkeep dry run (`upkeep_survives`) leaves p alive at 1 life.
pub fn nde_line_possible(g: &Game, p: PlayerId, tp_arriving: bool) -> bool {
    let pl = g.player(p);
    if !pl.alive || pl.life < 2 || pl.life_locked || pl.skip_turns != 0 {
        return false;
    }
    if nde_live(g, p).is_none() || necro_usable(g, p).is_none() {
        return false;
    }
    match tp_in_hand(g, p) {
        Some(c) => {
            let (gn, pips) = cost_of(g, p, c).parts();
            if silenced(g, p) || !castable(g, p, c, "hand") || !can_pay_price(g, p, c, gn, &pips, false) {
                return false;
            }
        }
        None => {
            // (not in hand yet: at its price now, a tax included)
            let (gn, pips) = line_cost(g, p, None, false);
            if !tp_arriving || !can_pay(g, p, gn, &pips, false) {
                return false;
            }
        }
    }
    upkeep_survives(g, p)
}

/// the AI's line, at the beginning of its own end step (an action, not a trigger): Silence first against a stopper
/// (when held and payable with the spell), then Teferi's Protection with the life paid down to 1 while it is on the stack
fn nde_end_step(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || g.active != Some(p) || crate::human::is_human(g, p) || g.over {
        return Ok(());
    }
    if !nde_line_possible(g, p, false) {
        return Ok(());
    }
    if stoppers(g, p) > 0 && !crate::impls::doomsday::silence_up(g, p) {
        let tp = tp_in_hand(g, p);
        let need = line_cost(g, p, tp, false);
        // (nor a protection spell that a one-spell limit would leave no spell after)
        let reprice = |g: &Game, s: CardId| {
            tp.is_some_and(|t| super::combos::casts_in_a_row(g, p, &[(s, "hand"), (t, "hand")]))
                .then(|| (need.0 + super::line_check::damping(g), need.1.clone()))
        };
        // Silence first when it is held and payable together with the spell; else only a risk the table's threshold covers
        let cast = crate::ai::t6_table::protect_before_go_opt_in(g, p, need.clone(), &reprice)?;
        if !cast && crate::ai::t6_table::go_risk_covered(g, p, false) > crate::ai::t6_table::go_threshold(g, p) {
            return Ok(());
        }
        if g.over || !nde_line_possible(g, p, false) {
            return Ok(());
        }
    }
    let life = g.player(p).life;
    crate::glog!(
        g,
        "  {} holds priority on Teferi's Protection and pays {} life to Necropotence",
        g.player(p).name,
        life - 1
    );
    if cast_teferis_protection_then(g, p, WIN_IMP, &mut |g| necro_activate(g, p, life - 1, false).map(|_| ()))? {
        g.player_mut(p).stat("nde_line", 1);
    }
    Ok(())
}

/// the menu's filter: with the line open (Near-Death Experience and Necropotence out, Teferi's Protection in the hand or among
/// the cards Necropotence delivers this turn), an AI's main phase keeps the mana for the spell at its end step (and Silence's
/// {W} against a stopper): the options after which it could not be paid are dropped (`library_out::keep_payable`)
pub fn filter_opts(g: &mut Game, p: PlayerId, opts: &mut Vec<Opt>) -> Res {
    if crate::human::is_human(g, p) || g.active != Some(p) || !matches!(g.step, Step::Main1 | Step::Main2) {
        return Ok(());
    }
    if nde_live(g, p).is_none() || necro_usable(g, p).is_none() || g.player(p).life_locked {
        return Ok(());
    }
    let turns = g.player(p).turns;
    let Some(tp) = g.db.id(TEFERIS_PROTECTION) else { return Ok(()) };
    let due = g.player(p).necro_wait.iter().any(|&(c, ready)| c == tp && ready <= turns);
    if tp_in_hand(g, p).is_none() && !due {
        return Ok(());
    }
    let cost = line_cost(g, p, Some(tp), stoppers(g, p) > 0);
    *opts = super::library_out::keep_payable(g, p, cost, std::mem::take(opts));
    Ok(())
}

// ------------------------------------------------------------------ the person's path
/// a person gets priority in the end step of their own turn when the line is open: Near-Death Experience out, Necropotence
/// usable, Teferi's Protection in the hand and at least 2 life (today they get no priority there unless auto-pass is "all")
pub fn person_end_stop(g: &Game, q: PlayerId) -> bool {
    g.player(q).novel_outlets
        && !g.player(q).life_locked
        && g.player(q).life >= 2
        && nde_live(g, q).is_some()
        && necro_usable(g, q).is_some()
        && tp_in_hand(g, q).is_some()
}

/// a person gets priority on their own Teferi's Protection on the stack when Near-Death Experience is out, Necropotence is
/// usable and they have at least 2 life (today an own spell gives none unless auto-pass is "all"): they pay Necropotence's life there
pub fn person_spell_window(g: &Game, q: PlayerId, top: &StackItem) -> bool {
    top.controller == q
        && top.kind == StackKind::Spell
        && top.card.is_some_and(|c| &*g.db.get(c).name == TEFERIS_PROTECTION)
        && g.player(q).novel_outlets
        && !g.player(q).life_locked
        && g.player(q).life >= 2
        && nde_live(g, q).is_some()
        && necro_usable(g, q).is_some()
}

// ------------------------------------------------------------------ registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, NDE)?;
    c.upkeep = Some(nde_upkeep);
    *c = c.first(Event::Upkeep); // before its controller's other upkeep triggers (Mana Crypt, The One Ring)
    c.end_step = Some(nde_end_step);
    *c = c.at_once(Event::EndStep); // an action of the AI's end step, not a trigger
    Ok(())
}
